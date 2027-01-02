//! Differential test of expression typing and constant evaluation against
//! Icarus Verilog and Verilator.
//!
//! Generated constant expressions are written into a module three times each:
//! as an untyped `localparam` (which has the type of its expression), as a
//! 12-bit unsigned `localparam` and as a 20-bit signed one. Each reference
//! prints the width and the bits the expression has on its own, its
//! signedness as `< 0`, and the bits it has in each assignment context; this
//! crate evaluates the same expressions and must print the same.
//!
//! Icarus Verilog is four-state, so it checks a set with `x` and `z` in it;
//! Verilator is two-state, so it runs a set whose operands and results are
//! known. The IEEE 1800 constructs are a second pair of sets; the ones Icarus
//! Verilog 13.0 does not read are checked against Verilator alone.
//!
//! Either simulator that is not on `PATH` is reported and skipped. The
//! `pinned-oracles` CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a
//! missing simulator fail the test and requires the version `pins.toml`
//! pins. The simulator versions are printed so a recorded run names them.

mod common;
#[path = "typing_common/mod.rs"]
mod typing_common;

use std::collections::BTreeMap;
use std::path::Path;

use common::read;
use iapyx::typing::{
    DataType, Diagnostics, ElementType, Evaluator, MapScope, Sign, Value, VectorType,
};
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{Language, Parse, SyntaxKind, SyntaxNode};
use typing_common::{
    ARRAY_METHODS, ASSOCIATIVE_DEFAULTS, ASSOCIATIVE_DEFAULT_RESULTS, ASSOCIATIVE_ITERATORS,
    ASSOCIATIVE_KEYS, ASSOCIATIVE_PATTERNS, ASSOCIATIVE_SIZES, ASSOCIATIVE_SIZE_RESULTS,
    BARE_ARRAY_WRITES, BARE_ARRAY_WRITES_BOTH, BARE_ARRAY_WRITE_BOTH_RESULTS,
    BARE_ARRAY_WRITE_RESULTS, NESTED_KEYS, NESTED_ROWS, PATTERN_ARGUMENTS, POP_OPERANDS,
};

#[path = "../../tools/oracle/iverilog.rs"]
mod oracle_iverilog;

#[path = "../../tools/oracle/pin.rs"]
mod oracle_pin;

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

#[path = "../../tools/oracle/verilator.rs"]
mod oracle_verilator;

use oracle_pin::{have_reference, version_banner};
use oracle_scratch::Scratch;

/// A deterministic generator so a failing run can be repeated.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len() as u64) as usize]
    }
}

/// One constant expression to check.
#[derive(Clone, Debug)]
pub struct Case {
    pub id: usize,
    pub text: String,
}

/// The declarations a set of cases stands on.
pub struct Fixture<'a> {
    pub language: Language,
    pub declarations: &'static str,
    pub functions: &'a str,
}

const VERILOG: Fixture = Fixture {
    language: Language::Verilog2005,
    declarations: "localparam u1 = 1'b1, u3 = 3'd5, u4 = 4'd9, u8 = 8'hA5, u12 = 12'hC3A, u17 = 17'h1A2B3, u32 = 32'hDEADBEEF, u40 = 40'h123456789A; \
                   localparam signed s4 = -4'sd3, s8 = -8'sd100, s16 = 16'shF123, s32 = -1; \
                   localparam integer i = -7, j = 100000; \
                   localparam x4 = 4'b1x01, x8 = 8'b1010_01x0, z8 = 8'bzz01_0000, xi = 'x;",
    functions: "function [7:0] f1; input [3:0] a; input [3:0] b; integer i; reg [7:0] acc; \
                begin acc = 8'h00; for (i = 0; i < 4; i = i + 1) begin \
                if (a[i]) acc = acc + (b << i); if (acc[7]) acc = acc ^ 8'h5A; end f1 = acc; end endfunction \
                function integer fact; input [3:0] n; integer k; \
                begin fact = 1; for (k = 2; k <= n; k = k + 1) fact = fact * k; end endfunction \
                function integer pick; input [1:0] s; input x; input y; integer x; integer y; \
                begin case (s) 2'd0: pick = x; 2'd1: pick = y; 2'd2: pick = x + y; default: pick = x - y; endcase end endfunction \
                function real half; input n; integer n; begin half = n / 2.0; end endfunction",
};

/// The leaves a generated expression is built from.
const LEAVES: [&str; 24] = [
    "u1", "u3", "u4", "u8", "u12", "u17", "u32", "u40", "s4", "s8", "s16", "s32", "i", "j", "x4",
    "x8", "z8", "xi", "4'd10", "8'hA5", "12'o777", "'h1F", "5", "(-3)",
];

const KNOWN_LEAVES: [&str; 18] = [
    "u1", "u3", "u4", "u8", "u12", "u17", "u32", "u40", "s4", "s8", "s16", "s32", "i", "j",
    "4'd10", "8'hA5", "5", "(-3)",
];

/// The leaves a concatenation may hold: each has a width of its own.
const SIZED_LEAVES: [&str; 14] = [
    "u3", "u4", "u8", "u12", "u17", "u32", "s4", "s8", "s16", "i", "4'd10", "8'hA5", "12'o777",
    "u1",
];

const BINARY: [&str; 22] = [
    "+", "-", "*", "/", "%", "&", "|", "^", "~^", "<<", ">>", "<<<", ">>>", "**", "==", "!=",
    "===", "!==", "<", "<=", ">", ">=",
];

/// The operators whose operands shall be integral.
const INTEGRAL: [&str; 11] = [
    "&", "|", "^", "~^", "<<", ">>", "<<<", ">>>", "**", "===", "!==",
];

const SHIFT_AMOUNTS: [&str; 7] = ["1", "2", "3", "u3", "s4", "i", "65"];

/// The exponents a power is generated with.
const POWER_EXPONENTS: [&str; 6] = ["3", "4'd3", "u3", "u4", "4'd2", "8'd15"];

const UNARY: [&str; 9] = ["-", "~", "!", "&", "~&", "|", "~|", "^", "~^"];

/// Generates `count` expressions of up to `depth` levels.
pub fn generate(count: usize, depth: u32, known_only: bool, seed: u64) -> Vec<Case> {
    let mut rng = Rng(seed);
    let mut cases = Vec::new();
    while cases.len() < count {
        let text = expression(&mut rng, depth, known_only, false);
        cases.push(Case { id: 0, text });
    }
    for (id, case) in cases.iter_mut().enumerate() {
        case.id = id;
    }
    cases
}

/// One expression. With `integral`, nothing in it gives a real: the
/// operands of the bitwise, shift, case-equality and power operators and of
/// a concatenation are built so.
fn expression(rng: &mut Rng, depth: u32, known_only: bool, integral: bool) -> String {
    let leaves: &[&str] = if known_only { &KNOWN_LEAVES } else { &LEAVES };
    if depth == 0 {
        return rng.pick(leaves).to_owned();
    }
    let any = |rng: &mut Rng| expression(rng, depth - 1, known_only, false);
    let integral_operand = |rng: &mut Rng| expression(rng, depth - 1, known_only, true);
    match rng.below(if integral { 10 } else { 12 }) {
        0..=3 => {
            let operator = rng.pick(&BINARY);
            let left = if INTEGRAL.contains(&operator) {
                integral_operand(rng)
            } else {
                any(rng)
            };
            let right = if ["<<", ">>", "<<<", ">>>"].contains(&operator) {
                rng.pick(&SHIFT_AMOUNTS).to_owned()
            } else if operator == "**" {
                // Icarus Verilog 13.0 aborts on a power whose exponent is a
                // signed or a compound expression; the exponent is an
                // unsigned leaf.
                rng.pick(&POWER_EXPONENTS).to_owned()
            } else if INTEGRAL.contains(&operator) {
                integral_operand(rng)
            } else {
                any(rng)
            };
            format!("({left} {operator} {right})")
        }
        4 => {
            let operator = rng.pick(&UNARY);
            let operand = if operator == "!" {
                any(rng)
            } else {
                integral_operand(rng)
            };
            format!("({operator}{operand})")
        }
        5 => format!("({} ? {} : {})", any(rng), any(rng), any(rng)),
        6 => {
            let count = 1 + rng.below(3);
            let parts: Vec<String> = (0..count).map(|_| sized(rng)).collect();
            format!("{{{}}}", parts.join(", "))
        }
        7 => format!("{{{}{{{}}}}}", 1 + rng.below(3), sized(rng)),
        8 => {
            let base = ["u8", "u12", "u17", "s8", "s16", "i", "u40", "x8"][rng.below(8) as usize];
            match rng.below(4) {
                0 => format!("{}[{}]", base, rng.below(8)),
                1 => {
                    let lsb = rng.below(6);
                    format!("{}[{}:{}]", base, lsb + rng.below(6), lsb)
                }
                2 => format!("{}[{}+:{}]", base, rng.below(6), 1 + rng.below(6)),
                _ => format!("{}[{}-:{}]", base, 3 + rng.below(8), 1 + rng.below(4)),
            }
        }
        9 => match rng.below(4) {
            0 => format!("$signed({})", integral_operand(rng)),
            1 => format!("$unsigned({})", integral_operand(rng)),
            2 => format!("$clog2({})", integral_operand(rng)),
            _ => format!("$bits({})", integral_operand(rng)),
        },
        10 => match rng.below(5) {
            0 => format!("f1({}, {})", integral_operand(rng), integral_operand(rng)),
            1 => format!("fact({})", integral_operand(rng)),
            2 => format!(
                "pick({}, {}, {})",
                integral_operand(rng),
                integral_operand(rng),
                integral_operand(rng)
            ),
            3 => format!("$pow({}, {})", any(rng), any(rng)),
            _ => format!(
                "${}({})",
                rng.pick(&["ln", "sqrt", "floor", "ceil"]),
                any(rng)
            ),
        },
        _ => format!("({} {} {})", any(rng), rng.pick(&["&&", "||"]), any(rng)),
    }
}

/// An operand of a concatenation: a sized leaf, or two of them under an
/// operator that keeps the width known.
fn sized(rng: &mut Rng) -> String {
    match rng.below(3) {
        0 => rng.pick(&SIZED_LEAVES).to_owned(),
        1 => format!(
            "({} {} {})",
            rng.pick(&SIZED_LEAVES),
            rng.pick(&["+", "-", "&", "|", "^", "~^"]),
            rng.pick(&SIZED_LEAVES)
        ),
        _ => format!(
            "({}{})",
            rng.pick(&["-", "~", "&", "|", "^"]),
            rng.pick(&SIZED_LEAVES)
        ),
    }
}

/// The IEEE 1800 expressions, written by hand: the constructs are few, and
/// each is one rule.
fn systemverilog_cases() -> Vec<Case> {
    let texts = [
        "int'(3.7)",
        "int'(-3.7)",
        "int'(u8)",
        "int'(s8)",
        "4'(8'hA5)",
        "8'(8'hA5)",
        "20'('hA5)",
        "8'(u40)",
        "12'(u40)",
        // A size cast keeps the signedness of its operand (IEEE 1800-2017
        // §6.24.1): narrowed and widened, of a signed vector, an integer, a
        // byte and a longint; of an unsigned int, an enum, a `bit` vector, a
        // bitwise expression with an unsigned operand and a part select; and
        // as an operand of a comparison, a shift, a division, an equality, a
        // concatenation, a second size cast and `$bits`.
        "4'(s8)",
        "12'(s8)",
        "20'(s8)",
        "4'(i)",
        "4'(b8)",
        "4'(lg)",
        "4'(iu)",
        "4'(e2)",
        "4'(bit8)",
        "4'(s8 | u8)",
        "4'(s8[7:4])",
        "4'(s8) < 0",
        "12'(s8) < 0",
        "4'(s8) >>> 1",
        "4'(s8) / 2",
        "4'(s8) == -4",
        "{4'(s8), 4'(u4)}",
        "4'(4'(s8))",
        "$bits(4'(s8))",
        "signed'(8'h80)",
        "unsigned'(8'sh80)",
        "byte'(300)",
        "shortint'(70000)",
        "longint'(-1)",
        "byte_t'(u12)",
        "nib_t'(u12)",
        "const'(u8)",
        // Unsized based decimals keep every magnitude bit, with a minimum
        // width of 32 (IEEE 1800-2017 §5.7.1).
        "'d4294967295",
        "'d4294967296",
        "'d4_294_967_297",
        "'d8589934593",
        "'d18446744073709551615",
        "32'd4294967296",
        "'1",
        "'0",
        "'x",
        "'z",
        "{8{'1}}",
        "{3{'0}}",
        "{2{'x}}",
        "u8 & '1",
        "u8 | '0",
        "'1 + 8'h01",
        "u12 ^ '1",
        "8'd0 + '1",
        "{4{u8[7]}} & '1",
        "p.hi",
        "p.lo",
        "p.hi + p.lo",
        "{p.hi, 4'h0}",
        "p == 8'hF5",
        "sp < 0",
        "sp >>> 4",
        "p >>> 4",
        "$signed(sp) + 1",
        "p + 4'd1",
        "e0",
        "e1",
        "e2",
        "e1 + 1",
        "e2 == e2",
        "e0 == 3'd0",
        "state_t'(7)",
        "{e1, e2}",
        "u8 inside {8'hA5, 8'h5A}",
        "u8 inside {8'h5A}",
        "4'd1 inside {8'h11}",
        "8'h11 inside {4'd1}",
        "4'shf inside {[8'd1:8'hff]}",
        "(4'd15 + 4'd1) inside {8'd16}",
        "set_nested()",
        "default_locals()",
        "shortreal_assigned()",
        "named_args(.b(8), .a(4))",
        "named_args(.b(8))",
        "u4 inside {[4'd5:4'd12]}",
        "s8 inside {[-150:-50]}",
        "-2 inside {[$:-1]}",
        "0 inside {[$:-1]}",
        "3 inside {[3:$]}",
        "2 inside {[3:$]}",
        "i inside {[1:2], [3:4], [99:101]}",
        "u8 inside {[8'h0:8'hA4], [8'hA6:8'hFF]}",
        "{<<4{u12}}",
        "{>>4{u12}}",
        "{<<8{u8, u4}}",
        "{>>8{u8, u4}}",
        "{>>{u8, 1'b1 ? 4'h3 : 4'h4}}",
        "{>>{u8, 1'b0 -> 1'b0}}",
        "{<<{u8}}",
        "{>>{u8}}",
        "{<<8{u12, 8'h0F}}",
        "{<<6{u12, u4}}",
        "{<< byte {u12, u8}}",
        "{>> shortint {u40}}",
        "{<< nib_t {u40}}",
        "{<< pair_t {u12}}",
        "{<< state_t {u12, u8}}",
        "{<< real {72'h123456789abcdef123}}",
        "u1 -> u1",
        "u1 -> u3",
        "u3 -> u1",
        "u1 <-> u1",
        "u1 <-> u3",
        "u3 <-> u3",
        "8'b1010_0101 ==? 8'hA?",
        "8'b1010_0101 ==? 8'hB?",
        "8'b1010_0101 ==? 8'hAx",
        "8'b1010_0101 !=? 8'hA?",
        "u8 ==? 8'hA?",
        "u8 ==? 8'h?5",
        "$countones(u12)",
        "$countones(u8)",
        "$onehot(u4)",
        "$onehot(u3)",
        "$onehot0(u4)",
        "$onehot0(8'h80)",
        "$isunknown(u8)",
        "$countbits(u12, '1)",
        "$countbits(u12, '0, 'x)",
        "$countbits(u4, 'z, '1, 'x)",
        "$clog2(u12)",
        "$clog2(u40)",
        "$bits(u40)",
        // A string literal of zero characters is the one NUL character:
        // alone, in parentheses and in a concatenation (IEEE 1800-2017 §5.9).
        "$bits(\"\")",
        "$bits((\"\"))",
        "$bits({\"\"})",
        "$clog2(\"\")",
        "(\"\")",
        "$bits((\"A\"))",
        // A select after a concatenation or after a replication reads the
        // operands as one unsigned vector (IEEE 1800-2017 Annex A.8.1).
        "{u8, u12}[9:2]",
        "{2{u8}}[12:5]",
        "{bit8, bit8}[16]",
        "{2{bit8}}[16]",
        "{2{{u8, u4}[3:0]}}",
        "{u8, u4}[3:0]",
        "{u8, u12}[9-:8]",
        "{u12, u4}[11:4]",
        "{s8, u12}[12+:4]",
        "{ {u8, u12}[9:2], 1'b1 }",
        "{ {2{u4}}[3:0], u8 }",
        "{u8, u12}[9:2] + u8",
        "{i, u8}[15:8]",
        "{b8, u8}[15:8]",
        "{lg, u8}[71:64]",
        "$bits({u8, u12}[9:2])",
        "$bits({2{u8}}[12:5])",
        // Cases the review of the first typing increment found wrong.
        "A8[15]",
        "B8[0:3]",
        "$bits(M2[1])",
        "M2[1]",
        "M2[0]",
        "{<<6{16'h3a04}}",
        "{>>6{16'h3a04}}",
        "$clog2(256'h1 << 200)",
        "$clog2(u8 + u4)",
        "$bits(p)",
        "$bits(e1)",
        "$bits(nib_t'(u12))",
        "$size(s)",
        "$dimensions(s)",
        "$size(int)",
        "$dimensions(int)",
        "$size(pk)",
        "$size(pk, 2)",
        "$left(pk)",
        "$right(pk)",
        "$high(pk, 2)",
        "$low(pk, 2)",
        "$increment(pk)",
        "$increment(pk, 2)",
        "$dimensions(pk)",
        "$ln(2.0) * 2",
        "$pow(2, 10)",
        "$sqrt(144.0)",
        "$floor(u12 / 7.0)",
        "$ceil(-2.5)",
        "$rtoi(3.99) + $rtoi(-3.99)",
        "$itor(s8) / 4",
        "b8 + 1",
        "sh + 1",
        "lg * 2",
        "iu + 1",
        "bit8 + 1",
        "$signed(bit8) - 1",
        // Elements and members of array and struct constants that a
        // positional assignment pattern gives their values, and the reads
        // of a constant function.
        "AGA[0]",
        "AGA[1]",
        "AGA[1] + AGA[0]",
        "AGB[0] + AGB[3]",
        "AGB[1] * 10",
        "$size(AGA)",
        "$size(AGB, 2)",
        "$left(AGB)",
        "$right(AGB)",
        "$high(AGA)",
        "AGC[0]",
        "AGC[1]",
        "AGC[1] + AGC[0]",
        "AGU[0]",
        "AGU[1]",
        "AGU[1] - AGU[0]",
        "AGS.a",
        "AGS.b",
        "AGS.c",
        "AGS.b + AGS.c",
        "AGS.a * AGC[0]",
        "$bits(AGS)",
        "$bits(AGA[0])",
        "AGG(0)",
        "AGG(1)",
        "AGG(2)",
        "AGH(1)",
        "AGP(AGB, 0)",
        "AGP(AGB, 3)",
        "AGP(AGB, 3) + AGG(2)",
        "AGA[160'd1]",
        "AGT[0].lo",
        "AGT[1].hi",
        "AGI(1, AGA)",
        "AGM[0]",
        "AGM[1]",
        "AGN[1]",
        "AGO[1]",
        // Elements of array constants that a keyed assignment pattern gives
        // their values, and a constant function that initializes a local
        // array with one.
        "AGK[0]",
        "AGK[1]",
        "AGK[3]",
        "AGQ[4]",
        "AGQ[5]",
        "AGQ[7]",
        "AGR[7]",
        "AGR[6]",
        "AGR[5]",
        "AGR[4]",
        "AGJ[1]",
        "AGJ[0]",
        "AGJ[3]",
        "AGW[0]",
        "AGW[1]",
        "AGW[3]",
        "AGV[0]",
        "AGV[1]",
        "AGK[1] + AGR[5]",
        "AGJ[1] * 10 + AGK[1]",
        "AGF(0)",
        "AGF(1)",
        "AGF(2)",
        "$size(AGK)",
        "$left(AGQ)",
        "$right(AGR)",
        // Members of struct constants that a keyed assignment pattern gives
        // their values, and a constant function that initializes a local
        // struct with one.
        "AGXS.a",
        "AGXS.b",
        "AGXS.c",
        "AGXS.b + AGXS.c",
        "AGXS.a * 100 + AGXS.b * 10 + AGXS.c",
        "AGXD.a",
        "AGXD.b",
        "AGXD.c",
        "AGXC.a",
        "AGXC.b",
        "AGXC.c",
        "$bits(AGXS)",
        "AGXK(0)",
        "AGXK(1)",
        // Elements and members of a packed array of packed structs, and the
        // dimensions of the array.
        "PSA[1]",
        "PSA[0][3]",
        "PSA[0][3].x",
        "PSA[0][2].y",
        "PSA[0][3:2]",
        "PSA[1 +: 1]",
        "PSA[0][2 +: 2]",
        "PSA[0][3 -: 2]",
        "$bits(PSA[0])",
        "$left(PSA)",
        "$right(PSA)",
        "$size(PSA)",
        "$left(PSA, 2)",
        "$size(PSA, 2)",
        "$size(PSA, 3)",
        "$dimensions(PSA)",
        "PSB[1]",
        "PSB[1] < 0",
        "PS_divide()",
        "PSB < 0",
        "$signed(PSB) < 0",
        "signed'(PSB) < 0",
        "unsigned'(PSB)",
        "$size(signed'(PSB))",
        "$dimensions(signed'(PSB))",
        "$left(unsigned'(PSB))",
        "PSB[1:1] < 0",
        "PSB[1 +: 1] < 0",
        "PSB[1 -: 1] < 0",
        "$size(PSB[1:1])",
        "$left(PSA[0][3:2])",
        "$right(PSA[0][3:2])",
        "PSC[0][3]",
        "PSC[0][2].y",
        "$dimensions(PSC)",
        "PSD[1]",
        "PSD[1][3]",
        "PSD[1][3].x",
        "$size(PSD, 2)",
        // Members of struct constants that a type-keyed assignment pattern
        // gives their values, and a constant function that initializes a
        // local struct with one.
        "AGXT.a",
        "AGXT.b",
        "AGXT.c",
        "AGXT.a * 100 + AGXT.b * 10 + AGXT.c",
        "AGXU.a",
        "AGXU.b",
        "AGXU.c",
        "AGXV.a",
        "AGXV.b",
        "AGXV.c",
        "AGXT_LAST.a",
        "AGXT_REAL.d == 1.5",
        "AG_DEFAULT.nib == 4'd9",
        "AG_TYPED.nib == 4'd9",
        "AG_TYPED.tag",
        "AGXTK(3)",
        "AGXTK(0)",
        // Elements of arrays that a replication in a positional pattern
        // gives their values, alone, beside other values, in a nested
        // pattern and in a local of a constant function.
        "AGRPA[0]",
        "AGRPA[1]",
        "AGRPA[3]",
        "AGRPA[1] + AGRPA[2]",
        "$size(AGRPA)",
        "AGRPB[0]",
        "AGRPB[4]",
        "AGRPB[2] + AGRPB[3]",
        "AGRPC[0]",
        "AGRPC[5]",
        "AGRPC[4] * 10 + AGRPC[2]",
        "AGRPD[7]",
        "AGRPD[3]",
        "AGRPD[4] + AGRPD[1]",
        "$size(AGRPD)",
        "AGRPE[0]",
        "AGRPE[1]",
        "AGRPF[1].a",
        "AGRPF[0].c",
        "AGRPF[1].b",
        "AGRPG[1][1]",
        "AGRPG[0][0] + AGRPG[1][0]",
        "AGRPH[0]",
        "AGRPH[1]",
        "AGRPI[1]",
        "AGRPI[3]",
        "AGRJ2[1][1]",
        "AGRJ2[0][1]",
        "AGRJ3[1][0]",
        "AGRK()",
        "AGRL()",
        "AGRM()",
        // Elements of packed arrays of an enum, a named vector, a signed
        // vector, an integer atom type and a packed union, and the bounds
        // and dimensions of the arrays.
        "QAEV[1]",
        "QAEV[0]",
        "$left(QAEV)",
        "$size(QAEV)",
        "$dimensions(QAEV)",
        "$left(QAEV, 2)",
        "$size(QAEV, 2)",
        "$bits(QAEV)",
        "QAEV[1:0]",
        "$left(QAEV[1:0])",
        "$size(QAEV[1:0])",
        "$dimensions(QAEV[1:0])",
        "$bits(QAEV[1:0])",
        "QATV[3]",
        "QATV[2]",
        "QATV[1]",
        "QATV[0]",
        "QATV[2:1]",
        "$left(QATV)",
        "$size(QATV)",
        "$dimensions(QATV)",
        "$left(QATV, 2)",
        "$size(QATV, 2)",
        "QASE[1]",
        "QASE[0]",
        "QASE[1] < 0",
        "QASE < 0",
        "QASE[1] >>> 1",
        "$left(QASE)",
        "$size(QASE)",
        "$dimensions(QASE)",
        "$size(QASE, 2)",
        "$left(QASE[1:0])",
        "$size(QASE[1:0])",
        "$dimensions(QASE[1:0])",
        "QASE[1:0] < 0",
        "QAUV[1]",
        "QAUV[0]",
        "$left(QAUV)",
        "$size(QAUV)",
        "$left(QAUV, 2)",
        "$size(QAUV, 2)",
        "$bits(QAUV)",
        "QATI[1]",
        "QATI[0]",
        "$left(QATI)",
        "$size(QATI)",
        "$dimensions(QATI)",
        "$size(QATI, 2)",
        // Elements and members that a nested assignment pattern gives their
        // values, and constant functions that initialize a local with one
        // (IEEE 1800-2017 §10.9.2).
        "AGN2[0][1]",
        "AGN2[1][0]",
        "AGN2[1][1] + AGN2[0][0]",
        "AGN3[0].a",
        "AGN3[0].c",
        "AGN3[1].b",
        "AGN3[1].c",
        "AGN4[0][0]",
        "AGN4[0][1]",
        "AGN4[1][0]",
        "AGN4[1][1]",
        "AGN5.a",
        "AGN5.b[0]",
        "AGN5.b[1]",
        "AGN6.b[1]",
        "AGN7.b[0]",
        "AGN7.b[1]",
        "AGN8.s.c",
        "AGN8.x",
        "AGN9.x",
        "AGN9.s.a",
        "AGN9.s.c",
        "AGNB[0][0]",
        "AGNB[0][1]",
        "AGNC[3][5]",
        "AGNC[4][6]",
        "AGNF(0)",
        "AGNF(1)",
        "AGNG()",
        "AGNH()",
        "AGNK(1)",
        "AGWE(1, 5)",
        "AGWE(0, 50)",
        "AGWC()",
        "AGWL()",
        "AGW2(1, 0)",
        "AGW2(0, 1)",
        "AGWT()",
        "AGWB(300)",
        "AGMS(5)",
        "AGMS(300)",
        "AGMC()",
        "AGME(1, 9)",
        "AGME(0, 300)",
        "AGMN()",
        "AGMG()",
        "AGMW()",
        "AGMV()",
        "$size(AGN2, 2)",
        "$left(AGNC, 2)",
        "$right(AGNC, 1)",
        "$bits(AGN8)",
    ];
    texts
        .iter()
        .enumerate()
        .map(|(id, text)| Case {
            id,
            text: text.to_string(),
        })
        .collect()
}

/// Cases checked against Verilator alone. Icarus Verilog 13.0 rejects
/// `inside`, streaming concatenations, `<->`, `const'` and array queries
/// on type keywords, and every select written after a closing brace, which
/// IEEE 1800 Annex A.8.1 takes. In constant expressions it also rejects
/// members of struct parameters and explicit dimensions on array variable
/// queries. It
/// refuses a parameter of an unpacked array or struct type, it misreads a
/// parameter of a packed array of packed structs (`P[1]` prints `0001` for
/// `16'hA55A`), and on a member of an element of one it aborts; it aborts on
/// the enum cast. It also misreads a parameter of a packed array of an enum,
/// a named vector, a signed vector or a packed union (the flat bounds and
/// zero values), and aborts on one of an `int` element. Every case that
/// reads one of those is Verilator's alone.
fn verilator_only(case: &Case) -> bool {
    case.text.contains("inside")
        || case.text.contains("{<<")
        || case.text.contains("{>>")
        || case.text.contains("<->")
        || case.text.contains("const'(")
        || case.text.contains("p.hi")
        || case.text.contains("p.lo")
        || case.text.contains("state_t'(")
        || matches!(case.text.as_str(), "$size(int)" | "$dimensions(int)")
        || case.text.contains("(pk, ")
        || case.text.contains("M2")
        || case.text.contains("}[")
        || reads_struct_array(case)
        || reads_element_array(case)
        || reads_aggregate(case)
}

/// Whether a case reads a constant of [`STRUCT_ARRAYS`]: their names start
/// with `PS`, which no other leaf of a case does.
fn reads_struct_array(case: &Case) -> bool {
    case.text.contains("PS")
}

/// Whether a case reads a constant of [`ELEMENT_ARRAYS`]: their names start
/// with `QA`, which no other leaf of a case does.
fn reads_element_array(case: &Case) -> bool {
    case.text.contains("QA")
}

/// Whether a case reads a constant of [`AGGREGATES`]: its names all start
/// with `AG`, which no other leaf of a case does.
fn reads_aggregate(case: &Case) -> bool {
    case.text.contains("AG")
}

/// Constants of unpacked array and struct types, written with positional,
/// keyed and nested assignment patterns (IEEE 1800-2017 §10.9), and constant
/// functions that read an element of one, initialize a local aggregate with
/// a pattern, or assign an element of an array or a member of a struct.
/// Icarus Verilog 13.0 refuses the declarations (`sorry:
/// unpacked array parameters are not supported yet`), so they are written
/// into a module only when a case that Verilator alone checks reads them.
const AGGREGATES: &str = "typedef struct { int a; byte b; logic [7:0] c; } agg_t; \
    localparam int AGA[2] = '{1, 2}; localparam logic [3:0] AGB[3:0] = '{4, 3, 2, 1}; \
    localparam byte AGC[2] = '{300, -1}; localparam int unsigned AGU[2] = '{-1, 8'hFF}; \
    localparam pair_t AGT[2] = '{8'hab, {2{4'b0101}}}; \
    localparam AGM[2] = '{1'b0, 1'b1}; \
    localparam int AGL[2] = '{3, 9}; \
    localparam int AGN[2] = 1'b1 ? AGL : AGA; \
    localparam int AGO[2] = 1'b0 ? AGL : AGA; \
    localparam int AGK[4] = '{int'(1): 21, default: 7}; \
    localparam int AGQ[4:7] = '{5: 50, default: 7}; localparam int AGR[7:4] = '{5: 50, default: 7}; \
    localparam byte AGJ[4] = '{1: 300, default: -1}; \
    localparam int AGW[4] = '{3: 30, 0: 10, default: 7}; localparam int AGV[2] = '{default: 5}; \
    function automatic int AGI(input int i, b[2]); return b[i]; endfunction \
    localparam agg_t AGS = '{5, 6, 7}; \
    localparam agg_t AGXS = '{c: 8'h12, a: 5, default: 7}; \
    localparam agg_t AGXD = '{default: 300}; localparam agg_t AGXC = '{a: 300, default: -1}; \
    function automatic int AGXK(input int i); agg_t L = '{b: i + 9, c: i, default: 4}; \
    return L.a * 100 + L.b * 10 + L.c; endfunction \
    typedef struct { realtime d; } agg_real_t; localparam agg_real_t AGXT_REAL = '{real: 1.5, default: 0.0}; \
    localparam agg_t AGXT_LAST = '{int: 1, int: 2, default: 0}; \
    localparam agg_t AGXT = '{int: 5, byte: 6, default: 7}; \
    typedef logic signed agg_sbit_t; typedef agg_sbit_t [3:0] agg_nibble_t; \
    typedef struct { agg_nibble_t nib; int tag; } agg_row_t; \
    localparam agg_row_t AG_DEFAULT = '{default: 9}; \
    localparam agg_row_t AG_TYPED = '{int: 7, default: 9}; \
    localparam agg_t AGXU = '{int: 1, a: 5, default: 0}; localparam agg_t AGXV = '{default: 0, int: 5, byte: 2}; \
    function automatic int AGXTK(input int i); agg_t L = '{int: i, byte: i + 1, default: i + 2}; \
    return L.a * 100 + L.b * 10 + L.c; endfunction \
    function automatic int AGG(input int i); int L[3] = '{7, 8, 9}; return L[i]; endfunction \
    function automatic int AGH(input int i); return AGA[i] * 10 + AGB[i]; endfunction \
    function automatic int AGP(input logic [3:0] a[3:0], input int k); return a[k]; endfunction \
    localparam int AG_INDEX = 1; \
    function automatic int AGF(input int i); int L[3] = '{AG_INDEX: i + 5, default: 1}; return L[i]; endfunction \
    localparam int AGN2[2][2] = '{'{1, 2}, '{3, 4}}; \
    localparam agg_t AGN3[2] = '{'{1, 2, 8'hAA}, '{3, 4, 8'hBB}}; \
    localparam int AGN4[2][2] = '{1: '{3, 4}, 0: '{1, 2}, default: '{9, 8}}; \
    typedef struct { int a; int b[2]; } agg_q_t; localparam agg_q_t AGN5 = '{1, '{2, 3}}; \
    localparam agg_q_t AGN6 = '{b: '{2, 3}, a: 1}; localparam agg_q_t AGN7 = '{a: 1, b: '{0: 2, default: 3}}; \
    typedef struct { agg_t s; int x; } agg_p_t; localparam agg_p_t AGN8 = '{x: 1, default: '{2, 3, 8'h44}}; \
    localparam agg_p_t AGN9 = '{int: 7, default: '{6, 7, 8'h88}}; \
    localparam byte AGNB[2][2] = '{'{300, -1}, '{2, 3}}; \
    localparam int AGNC[3:4][5:6] = '{'{1, 2}, '{3, 4}}; \
    function automatic int AGNF(input int i); int L[2][2] = '{'{1, 2}, '{3, 4}}; return L[i][i]; endfunction \
    function automatic int AGNG(); agg_q_t L = '{1, '{2, 3}}; return L.a * 10 + L.b[1]; endfunction \
    function automatic int AGNH(); int L[2][2]; L = '{'{1, 2}, '{3, 4}}; return L[1][0]; endfunction \
    function automatic int AGNK(input int i); agg_p_t L = '{x: 9, default: '{i, i + 1, i + 2}}; \
    return L.s.a * 100 + L.s.b * 10 + L.x; endfunction \
    function automatic int AGWE(input int i, v); int L[3] = '{7, 8, 9}; L[i] = v; return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
    function automatic int AGWC(); int L[3] = '{7, 8, 9}; L[1] += 3; L[2]++; return L[1] * 10 + L[2]; endfunction \
    function automatic int AGWL(); int L[4] = '{1, 2, 3, 4}; int s = 0; \
    for (int i = 0; i < 4; i++) begin L[i] = L[i] * i; s += L[i]; end return s; endfunction \
    function automatic int AGW2(input int i, j); int L[2][2] = '{'{1, 2}, '{3, 4}}; L[i][j] = 9; \
    return L[1][0] * 1000 + L[0][1] * 100 + L[1][1] * 10 + L[0][0]; endfunction \
    function automatic int AGWT(); int L[3] = '{7, 8, 9}; int M[3] = '{1, 1, 1}; M[0] = 4; L = M; \
    return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
    function automatic int AGWB(input int v); byte L[2] = '{1, 2}; L[1] = v; return L[1]; endfunction \
    function automatic int AGMS(input int v); agg_t s = '{1, 2, 3}; s.a = v; s.b = 300; s.c = 8'hA7; \
    return s.a * 10000 + s.b * 100 + s.c; endfunction \
    function automatic int AGMC(); agg_t s = '{7, 8, 9}; s.a += 3; s.b++; return s.a * 100 + s.b; endfunction \
    function automatic int AGME(input int i, v); agg_t a[2] = '{'{1, 2, 3}, '{4, 5, 6}}; a[i].a = v; \
    return a[0].a * 1000 + a[1].a * 100 + a[1].c * 10 + a[0].c; endfunction \
    function automatic int AGMN(); agg_p_t L = '{x: 9, default: '{6, 7, 8'h88}}; L.s.a = 1; L.x = 2; \
    return L.s.a * 1000 + L.s.b * 100 + L.s.c * 10 + L.x; endfunction \
    function automatic int AGMG(); agg_p_t L = '{x: 1, default: '{2, 3, 8'h44}}; agg_t s = '{7, 8, 9}; L.s = s; \
    return L.s.a * 1000 + L.s.b * 100 + L.s.c * 10 + L.x; endfunction \
    function automatic int AGMW(); agg_t s = '{1, 2, 3}; agg_t t = '{9, 9, 9}; s = t; s.a = 5; \
    return s.a * 100 + s.b * 10 + s.c; endfunction \
    function automatic int AGMV(); agg_t s = '{1, 2, 3}; s.a = 5; s = '{9, 8, 7}; \
    return s.a * 100 + s.b * 10 + s.c; endfunction \
    typedef struct { int a; byte b; int c; byte d; } agg_four_t; \
    localparam int AGRPA[4] = '{2{1, 2}}; localparam int AGRPB[5] = '{1, 2{3, 4}}; \
    localparam int AGRPC[6] = '{2{1, 2}, 3, 4}; localparam int AGRPD[8] = '{2{1, 2}, 2{3, 4}}; \
    localparam byte AGRPE[4] = '{2{300, -1}}; localparam agg_t AGRPF[2] = '{2{'{5, 6, 8'hAA}}}; \
    localparam int AGRPG[2][2] = '{2{'{7, 8}}}; localparam int AGRPH[2] = '{1'b1 ? 2 : 0{9}}; \
    localparam logic [3:0] AGRPI[4] = '{2{9, '1}}; \
    localparam int AGRJ2[2][2] = '{0: '{2{3}}, default: '{2{4}}}; \
    localparam int AGRJ3[2][2] = '{default: '{2{5}}}; \
    function automatic int AGRK(); int L[4] = '{2{1, 2}}; \
    return L[0] * 1000 + L[1] * 100 + L[2] * 10 + L[3]; endfunction \
    function automatic int AGRL(); agg_four_t S = '{2{5, 6}}; \
    return S.a * 1000 + S.b * 100 + S.c * 10 + S.d; endfunction \
    function automatic int AGRM(); int L[2][2] = '{2{'{3, 4}}}; \
    return L[0][0] * 1000 + L[0][1] * 100 + L[1][0] * 10 + L[1][1]; endfunction";

const SV_DECLARATIONS: &str = "typedef logic [7:0] byte_t; typedef logic [1:0][3:0] nib_t; \
    typedef struct packed { logic [3:0] hi; logic [3:0] lo; } pair_t; \
    typedef struct packed signed { logic [7:0] whole; } spair_t; \
    typedef enum logic [2:0] { e0 = 3'd0, e1, e2 = 5 } state_t; \
    logic [3:0][7:0] pk; int s; \
    localparam logic [7:0] u1 = 8'd1, u3 = 8'd3, u4 = 8'd4, u8 = 8'hA5, u12 = 12'hC3A, u40 = 40'h123456789A; \
    localparam signed [7:0] s8 = -8'sd100; localparam integer i = -7; \
    localparam pair_t p = 8'hF5; localparam spair_t sp = 8'h85; \
    localparam byte b8 = -5; localparam shortint sh = 300; localparam int unsigned iu = 7; \
    localparam bit [7:0] bit8 = 8'h3C; localparam longint lg = 64'sh123456789; \
    localparam logic [15:8] A8 = 8'h80; localparam logic [0:7] B8 = 8'h80;";

/// A parameter of two packed dimensions, which Icarus Verilog 13.0 does not
/// read (it reports "packed array parameters are not supported yet"): written
/// into a module only when a case that Verilator alone checks names it.
const MULTIDIMENSIONAL: &str = " localparam logic [1:0][3:0] M2 = 8'hA5;";

/// Packed arrays of packed structs: directly, through a typedef of the
/// array's row, and as the element of an unpacked array; and one of a signed
/// struct. Icarus Verilog 13.0 does not read their parameters, so they are
/// written into a module only when a case that Verilator alone checks names
/// them.
const STRUCT_ARRAYS: &str = "typedef struct packed { logic [3:0] x; logic [3:0] y; } cell_t; \
    typedef cell_t [1:0][3:2] grid_t; localparam grid_t PSA = 32'h12345678; \
    typedef cell_t [3:2] srow_t; typedef srow_t [1:0] snest_t; localparam snest_t PSC = 32'h12345678; \
    localparam srow_t PSD [2] = '{8'hA5, 8'h5A}; \
    typedef struct packed signed { logic [3:0] x; } scell_t; typedef scell_t [1:0] srow2_t; \
    localparam srow2_t PSB = 8'h80; \
    function automatic logic [7:0] PS_divide(); srow2_t t = 8'hA5; t[1] /= 2.0; return t; endfunction";

/// Packed arrays whose element is an enum, a named vector, a signed vector,
/// an integer atom type or a packed union. Icarus Verilog 13.0 misreads their
/// parameters, so they are written into a module only when a case that
/// Verilator alone checks names them. An indexed slice and `$dimensions(QAUV)`
/// are not cases: there the references part ways with this crate, as
/// `docs/typing-coverage.md` records.
const ELEMENT_ARRAYS: &str = "typedef enum logic [1:0] { qa_e0, qa_e1, qa_e2 } qa_enum_t; \
    typedef qa_enum_t [1:0] qa_enum_pair_t; localparam qa_enum_pair_t QAEV = 4'b1001; \
    typedef logic [7:0] qa_byte_t; typedef qa_byte_t [3:0] qa_word_t; localparam qa_word_t QATV = 32'h12345678; \
    typedef logic signed [3:0] qa_snib_t; typedef qa_snib_t [1:0] qa_signed_t; localparam qa_signed_t QASE = 8'hA5; \
    typedef union packed { logic [3:0] u; } qa_union_t; typedef qa_union_t [1:0] qa_union_pair_t; \
    localparam qa_union_pair_t QAUV = 8'hA5; \
    typedef int qa_int_t; typedef qa_int_t [1:0] qa_int_pair_t; localparam qa_int_pair_t QATI = 64'h123456789;";

/// The module a set of cases is written into.
pub fn module(fixture: &Fixture<'_>, cases: &[Case]) -> String {
    module_with_header("", "", fixture, cases)
}

/// [`module`] for a module whose header lists `ports` (IEEE 1800-2017
/// §23.2.2), whose types the cases read.
fn module_with_ports(ports: &str, fixture: &Fixture<'_>, cases: &[Case]) -> String {
    module_with_header("", ports, fixture, cases)
}

/// [`module`] for a module whose header lists `params` in its `#( ... )`
/// (IEEE 1800-2017 §A.1.3.1) and `ports` (§23.2.2), whose values and types
/// the cases read.
fn module_with_header(params: &str, ports: &str, fixture: &Fixture<'_>, cases: &[Case]) -> String {
    module_declaring(CONSTANTS, params, ports, fixture, cases)
}

/// What stands before `R<n>`, `C<n>` and `S<n>` where a case is declared as
/// three constants: the first has the type of its expression (IEEE 1800-2017
/// §6.20.2), the others twelve unsigned bits and twenty signed ones.
const CONSTANTS: [&str; 3] = [
    "localparam",
    "localparam [11:0]",
    "localparam signed [19:0]",
];

/// What stands before them where a case is declared as three variables. A
/// variable does not take the type of its initial value as an untyped
/// constant does, so `R<n>` is declared an `int`.
const VARIABLES: [&str; 3] = ["int", "logic [11:0]", "logic signed [19:0]"];

/// The run-time twin of [`module`]: the same module with each case declared
/// as three variables in place of three constants. A variable gets its
/// initial value before any `initial` procedure starts (IEEE 1800-2017
/// §6.8), so a reference runs the function a case calls at run time and
/// prints the line the constants would give. It is the module for function
/// bodies a reference does not evaluate where a constant is needed.
///
/// The twin requires two things of a fixture. The result of every case has
/// the type `int` on its own: that is the type `R<n>` is declared with here,
/// where this crate reads the type of the expression from [`module`]. And
/// the reference reads the fixture's own declarations as they are written:
/// the three declarations of a case are all that differs from [`module`], so
/// a constant of the fixture stays a constant. A test whose reference does
/// not read one rewrites it in the text this returns and gives the text to
/// [`compare_twin`].
fn runtime_module(fixture: &Fixture<'_>, cases: &[Case]) -> String {
    module_declaring(VARIABLES, "", "", fixture, cases)
}

/// [`module_with_header`] with what stands before the three declarations of
/// a case given by `declared`: [`CONSTANTS`] or [`VARIABLES`].
fn module_declaring(
    declared: [&str; 3],
    params: &str,
    ports: &str,
    fixture: &Fixture<'_>,
    cases: &[Case],
) -> String {
    let mut source = String::from("`timescale 1ns/1ps\n");
    source.push_str("module top");
    if !params.is_empty() {
        source.push_str(&format!("#({params})"));
    }
    if ports.is_empty() {
        source.push(';');
    } else {
        source.push_str(&format!("({ports});"));
    }
    source.push('\n');
    source.push_str(fixture.declarations);
    source.push('\n');
    source.push_str(fixture.functions);
    source.push('\n');
    if cases.iter().any(|case| case.text.contains("M2")) {
        source.push_str(MULTIDIMENSIONAL);
    }
    if cases.iter().any(reads_struct_array) {
        source.push_str(STRUCT_ARRAYS);
        source.push('\n');
    }
    if cases.iter().any(reads_element_array) {
        source.push_str(ELEMENT_ARRAYS);
        source.push('\n');
    }
    if cases.iter().any(reads_aggregate) {
        source.push_str(AGGREGATES);
    }
    source.push('\n');
    let [own, narrow, wide] = declared;
    for case in cases {
        source.push_str(&format!(
            "{own} R{id} = ({text}); {narrow} C{id} = ({text}); {wide} S{id} = ({text});\n",
            id = case.id,
            text = case.text
        ));
    }
    source.push_str("initial begin\n");
    for case in cases {
        source.push_str(&format!(
            "$display(\"%0d %0d %0d %b %0d %b %0d %b\", {id}, $bits(R{id}), R{id} < 0, R{id}, $bits(C{id}), C{id}, $bits(S{id}), S{id});\n",
            id = case.id
        ));
    }
    source.push_str("$finish;\nend\nendmodule\n");
    source
}

/// What a reference printed, by case.
fn parse_output(output: &str) -> BTreeMap<usize, String> {
    output
        .lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let id = fields.next()?.parse::<usize>().ok()?;
            Some((id, fields.collect::<Vec<_>>().join(" ")))
        })
        .collect()
}

/// What this crate prints for a case: the line after its id.
fn expected(
    evaluator: &mut Evaluator<'_>,
    expressions: &BTreeMap<usize, SyntaxNode>,
    case: &Case,
) -> Option<String> {
    let expression = expressions.get(&case.id)?;
    let mut diagnostics = Diagnostics::new();
    let ty = evaluator.type_of(expression);
    let own = evaluator.evaluate(expression, None)?;
    let narrow = evaluator.evaluate(expression, Some(&DataType::vector(12, Sign::Unsigned)))?;
    let wide = evaluator.evaluate(expression, Some(&DataType::vector(20, Sign::Signed)))?;
    let _ = &mut diagnostics;
    let bits = |value: &Value| value.bits().map(ToString::to_string);
    // `< 0` on an unknown value is x, whatever the signedness.
    let sign = match &own {
        Value::Int(bits, own_sign) if bits.is_two_state() && *own_sign == Sign::Signed => {
            u8::from(own.to_i128().is_some_and(|number| number < 0)).to_string()
        }
        Value::Int(bits, _) if bits.is_two_state() => "0".to_owned(),
        Value::Int(_, _) => "x".to_owned(),
        _ => return None,
    };
    Some(format!(
        "{} {sign} {} 12 {} 20 {}",
        ty.bit_width()?,
        bits(&own)?,
        bits(&narrow)?,
        bits(&wide)?
    ))
}

/// The `R<n>`, `C<n>` and `S<n>` parameters of the generated module, and an
/// evaluator over the module's own constants.
fn read_module(
    source: &str,
    language: Language,
) -> (MapScope, BTreeMap<usize, SyntaxNode>, Vec<String>) {
    let parse: Parse = language.parse(source);
    assert!(
        parse.is_ok(),
        "the generated module does not parse:\n{}\n{}",
        parse.render("top.v"),
        source.lines().take(6).collect::<Vec<_>>().join("\n")
    );
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    let module = ast::ModuleDecl::cast(
        parse
            .syntax()
            .child_node(SyntaxKind::MODULE_DECL)
            .expect("a module"),
    )
    .expect("a module declaration");
    let mut expressions = BTreeMap::new();
    let mut reported = Vec::new();
    // The parameters and the ports of the header are the scope's before
    // the items of the body.
    scope.add_ports(&module, &mut diagnostics);
    reported.extend(diagnostics.messages());
    diagnostics = Diagnostics::new();
    // `items` does not give the `timeunit` declarations of the body.
    for declaration in module.timeunits() {
        scope.add_item(&ast::Item::Timeunit(declaration), &mut diagnostics);
    }
    for item in module.items() {
        if let ast::Item::Param(decl) = &item {
            for assign in decl.assignments() {
                let name = assign.name().unwrap_or_default().to_owned();
                if let Some(rest) = name
                    .strip_prefix('R')
                    .and_then(|rest| rest.parse::<usize>().ok())
                {
                    if let Some(value) = assign.value() {
                        expressions.insert(rest, value);
                    }
                }
            }
        }
        scope.add_item(&item, &mut diagnostics);
        reported.extend(diagnostics.messages());
        diagnostics = Diagnostics::new();
    }
    (scope, expressions, reported)
}

/// Whether this is an expression with `$clog2` of a negative value: Icarus
/// Verilog 13.0 gives it 32, and Verilator and this crate the bits its
/// unsigned reading needs. The standard sets no value for a negative
/// argument, so the references are not compared with each other on it, and
/// nothing of the expression is compared with Icarus.
fn clog2_of_negative(text: &str) -> bool {
    [
        "$clog2(s4)",
        "$clog2(s8)",
        "$clog2(s16)",
        "$clog2(s32)",
        "$clog2(i)",
        "$clog2((-3))",
    ]
    .iter()
    .any(|argument| text.contains(argument))
}

/// Whether this is an expression where Icarus Verilog 13.0 and the standard
/// part ways on the value of an untyped parameter, which has the type of
/// its expression. Icarus Verilog keeps what `+`, `-`, `*`, `**` and a
/// shift carry past the width Table 5-22 gives them (`8'hFF + 8'h01` is
/// nine bits, `0x100`; the standard and Verilator give eight, `0x00`). Such
/// an expression is compared with Icarus in its two assignment contexts
/// alone, where the two agree.
fn icarus_diverges(text: &str) -> bool {
    [" + ", " - ", " * ", " ** ", " << ", " <<< "]
        .iter()
        .any(|operator| text.contains(operator))
        || clog2_of_negative(text)
}

/// The fields of a printed line that shall be compared: the three of the
/// expression on its own, and the four of the assignment contexts.
const OWN_FIELDS: usize = 3;

fn is_stream(text: &str) -> bool {
    text.starts_with("{<<") || text.starts_with("{>>")
}

/// Verilator 5.054 extends a stream on the left in the value of a wider
/// `localparam`, where the standard left-justifies it (IEEE 1800-2017
/// §11.4.14). Moves the zeros of each such field of its line to the right.
/// A field of any other shape is left as printed, to be compared as it is.
fn left_justified(line: &str) -> String {
    let mut fields: Vec<String> = line.split(' ').map(str::to_owned).collect();
    let Some(own) = fields.get(2).cloned() else {
        return line.to_owned();
    };
    // The values in the 12-bit and the 20-bit constants.
    for (index, width) in [(4, 12), (6, 20)] {
        let Some(zeros) = width_above(width, own.len()) else {
            continue;
        };
        if let Some(field) = fields.get_mut(index) {
            if *field == format!("{zeros}{own}") {
                *field = format!("{own}{zeros}");
            }
        }
    }
    fields.join(" ")
}

/// The zeros that fill a value of `own` bits to `width`, when it is wider.
fn width_above(width: usize, own: usize) -> Option<String> {
    width.checked_sub(own).map(|count| "0".repeat(count))
}

/// Compares a reference's output with this crate's, returning the
/// mismatches and the number of expressions compared. With `own_width`
/// false, an expression where the reference diverges from the standard on
/// an untyped parameter is compared in its assignment contexts alone.
fn compare(
    name: &str,
    fixture: &Fixture<'_>,
    cases: &[Case],
    source: &str,
    output: &str,
    own_width: bool,
) -> (Vec<String>, usize) {
    let (scope, expressions, reported) = read_module(source, fixture.language);
    let seen = parse_output(output);
    let mut mismatches = Vec::new();
    let mut checked = 0;
    for case in cases {
        // `$clog2` of a negative value is 32 in Icarus Verilog 13.0, and the
        // bits of its unsigned reading in Verilator and here: nothing of such
        // an expression can be compared with Icarus.
        if !own_width && clog2_of_negative(&case.text) {
            continue;
        }
        let mut case_diagnostics = Diagnostics::new();
        let own = expected(
            &mut Evaluator::new(&scope, &mut case_diagnostics),
            &expressions,
            case,
        );
        let reported_now = case_diagnostics.messages();
        let Some(own) = own.filter(|_| reported_now.is_empty()) else {
            // A case chosen for the references is one this crate shall read.
            mismatches.push(format!(
                "{name}: case {} `{}`: this crate gave no value, or reported {reported_now:?}",
                case.id, case.text
            ));
            checked += 1;
            continue;
        };
        let skip_own = !own_width && icarus_diverges(&case.text);
        checked += 1;
        let actual = seen.get(&case.id);
        let differs = match actual {
            None => true,
            Some(actual) => {
                let actual = if name == "verilator" && is_stream(&case.text) {
                    left_justified(actual)
                } else {
                    actual.clone()
                };
                let mine: Vec<&str> = own.split(' ').collect();
                let theirs: Vec<&str> = actual.split(' ').collect();
                mine.len() != theirs.len()
                    || mine
                        .iter()
                        .zip(&theirs)
                        .enumerate()
                        .any(|(index, (mine, theirs))| {
                            (!skip_own || index >= OWN_FIELDS) && mine != theirs
                        })
            }
        };
        if differs {
            mismatches.push(format!(
                "{name}: case {} `{}`: this crate {own}, {name} {}",
                case.id,
                case.text,
                actual.map(String::as_str).unwrap_or("<nothing>")
            ));
        }
    }
    if !reported.is_empty() {
        mismatches.push(format!(
            "{name}: this crate reported diagnostics on the generated module: {reported:?}"
        ));
    }
    (mismatches, checked)
}

fn run_iverilog(dir: &Scratch, name: &str, source: &str) -> String {
    oracle_iverilog::run(dir.path(), name, source, 400)
}

fn run_verilator(dir: &Scratch, name: &str, source: &str) -> String {
    oracle_verilator::run(
        dir.path(),
        name,
        "sv",
        source,
        &dir.path().join(format!("{name}_obj")),
        Path::new(&format!("{name}_sim")),
    )
}

/// Compares the cases with each of `references` at run time: runs
/// [`runtime_module`] in the reference and compares what it prints with what
/// this crate reads from [`module`], in every field of every case. It prints
/// the number of comparisons, which `counted` words, and the number of
/// mismatches, and fails with every mismatch. `tag` names the scratch
/// directory, which no other test shares, and with `_` for `-` the file in
/// it.
fn compare_at_runtime(
    references: &[&str],
    tag: &str,
    counted: &str,
    fixture: &Fixture<'_>,
    cases: &[Case],
) {
    let runtime = runtime_module(fixture, cases);
    compare_twin(references, tag, counted, fixture, cases, &runtime);
}

/// [`compare_at_runtime`] with the twin given as `runtime`, for a test that
/// rewrote the text of [`runtime_module`]. Where there is more than one
/// reference, the line printed for each names it. A reference that is not on
/// `PATH` is reported and skipped, as `have_reference` does it.
fn compare_twin(
    references: &[&str],
    tag: &str,
    counted: &str,
    fixture: &Fixture<'_>,
    cases: &[Case],
    runtime: &str,
) {
    let source = module(fixture, cases);
    let dir = Scratch::new("iapyx-typing-differential", tag);
    let stem = tag.replace('-', "_");
    let needs = format!("the run compares {counted} with it");
    for &name in references {
        if !have_reference(name, &needs) {
            continue;
        }
        let output = match name {
            "iverilog" => run_iverilog(&dir, &stem, runtime),
            "verilator" => run_verilator(&dir, &stem, runtime),
            _ => panic!("`{name}` is not a reference this suite runs"),
        };
        let (mismatches, comparisons) = compare(name, fixture, cases, &source, &output, true);
        assert_eq!(comparisons, cases.len());
        let against = if references.len() > 1 {
            format!(" against {name}")
        } else {
            String::new()
        };
        eprintln!(
            "{comparisons} {counted}, {} mismatches{against}",
            mismatches.len()
        );
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }
}

/// Whether the case has a real value, which the bits both references print
/// do not describe. The mathematical functions and `$itor` give reals, and so
/// does `half`; a case is chosen by its text alone, never by what this crate
/// makes of it.
fn real_valued(case: &Case) -> bool {
    [
        "$pow(", "$ln(", "$sqrt(", "$floor(", "$ceil(", "$itor(", "half(",
    ]
    .iter()
    .any(|marker| case.text.contains(marker))
}

/// The cases whose bits can be compared: every one that has no real value.
fn comparable(cases: &[Case]) -> Vec<Case> {
    cases
        .iter()
        .filter(|case| !real_valued(case))
        .cloned()
        .collect()
}

/// The cases a four-state reference printed without an `x` or a `z`: the
/// two-state reference is run on those, and which they are is the first
/// reference's to say.
fn known_in(cases: &[Case], output: &str) -> Vec<Case> {
    let seen = parse_output(output);
    cases
        .iter()
        .filter(|case| {
            seen.get(&case.id)
                .is_some_and(|line| !line.contains(['x', 'z']))
        })
        .cloned()
        .collect()
}

const SV: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: SV_DECLARATIONS,
    functions: "function automatic logic [7:0] set_nested(); logic [1:0][3:0] v; \
                v=0; v[1][2]=1'b1; return v; endfunction \
                function automatic logic default_locals(); bit y; return y; endfunction \
                function automatic integer shortreal_assigned(); shortreal s; s = 4'b1x01; return s; endfunction \
                function automatic int named_args(input int a=2, input int b=3); return 10*a+b; endfunction",
};

/// Constant functions that assign elements of a local array, in the
/// notation of IEEE 1800 that both references read where a constant is
/// needed (IEEE 1364-2005 §10.3.5; IEEE 1800-2017 §13.4). The arrays are
/// filled element by element, because Icarus Verilog 13.0 does not evaluate
/// an assignment pattern there, and the element of the two-dimensional array
/// is written through a literal index, because a variable one makes it
/// abort. The forms that Verilator alone reads are in [`AGGREGATES`].
const ELEMENT_WRITES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef enum { RED, BLUE } color_t;",
    functions: "function automatic int ew_put(input int i, v); int L[3]; L[0] = 7; L[1] = 8; L[2] = 9; L[i] = v; return L[i]; endfunction \
                function automatic int ew_whole(input int i, v); int L[3]; L[0] = 7; L[1] = 8; L[2] = 9; L[i] = v; \
                return L[0] * 100 + L[1] * 10 + L[2]; endfunction \
                function automatic int ew_sum(); int L[4]; int s = 0; L[0] = 1; L[1] = 2; L[2] = 3; L[3] = 4; L[2] = 30; \
                for (int i = 0; i < 4; i++) s += L[i]; return s; endfunction \
                function automatic int ew_squares(); int L[4]; int s = 0; \
                for (int i = 0; i < 4; i++) L[i] = i * i; for (int i = 0; i < 4; i++) s += L[i]; return s; endfunction \
                function automatic int ew_two_d(); int L[2][2]; L[0][0] = 1; L[0][1] = 2; L[1][0] = 3; L[1][1] = 4; L[1][0] = 9; \
                return L[1][0] * 1000 + L[0][1] * 100 + L[1][1] * 10 + L[0][0]; endfunction \
                function automatic int ew_ranged(input int i); int L[5:7]; L[5] = 1; L[6] = 2; L[7] = 3; L[i] = 9; \
                return L[5] * 100 + L[6] * 10 + L[7]; endfunction \
                function automatic int ew_descending(input int i); int M[3:1]; M[3] = 1; M[2] = 2; M[1] = 3; M[i] = 9; \
                return M[3] * 100 + M[2] * 10 + M[1]; endfunction \
                function automatic int ew_narrow(input int v); byte unsigned L[2]; L[0] = 1; L[1] = 2; L[1] = v; return L[1]; endfunction \
                function automatic int ew_logic(input logic [3:0] v); logic [3:0] L[2]; L[0] = 4'h3; L[1] = 4'h5; L[1] = v; \
                return {L[0], L[1]}; endfunction \
                function automatic int ew_twice(); int L[3]; L[0] = 7; L[1] = 8; L[2] = 9; L[1] = 5; L[1] = 6; return L[1]; endfunction \
                function automatic int ew_enum(); color_t L[1]; L[0] = BLUE; return L[0]; endfunction \
                function automatic int ew_outside(); int L[3]; L[0] = 1; L[1] = 2; L[2] = 3; L[7] = 5; \
                return L[0] * 100 + L[1] * 10 + L[2]; endfunction",
};

/// The calls of the constant functions of [`ELEMENT_WRITES`].
fn element_write_cases() -> Vec<Case> {
    [
        "ew_put(1, 5)",
        "ew_put(0, 50)",
        "ew_whole(1, 5)",
        "ew_whole(0, 50)",
        "ew_whole(2, 300)",
        "ew_sum()",
        "ew_squares()",
        "ew_two_d()",
        "ew_ranged(6)",
        "ew_ranged(5)",
        "ew_descending(2)",
        "ew_descending(1)",
        "ew_narrow(300)",
        "ew_narrow(513)",
        "ew_logic(8'hFA)",
        "ew_twice()",
        "ew_enum()",
        "ew_outside()",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// Constant functions that assign a member of a packed struct, in the
/// notation both references read where a constant is needed (IEEE 1800-2017
/// §7.2.1, §13.4). Icarus Verilog 13.0 reads no unpacked struct, nor a
/// member of a packed struct that is an element of an unpacked array, and
/// aborts on a member of an element a variable index names; Verilator 5.054
/// reports `Select LHS isn't simple variable` for the element of an unpacked
/// array too. The unpacked forms Verilator alone reads are in
/// [`AGGREGATES`].
const MEMBER_WRITES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct packed { logic [3:0] x; logic [3:0] y; } mw_pair_t; \
                   typedef mw_pair_t [1:0] mw_two_t; \
                   typedef struct packed { mw_pair_t p; logic [7:0] n; } mw_outer_t;",
    functions: "function automatic int mw_members(); mw_pair_t p = 8'h12; p.x = 4'hA; p.y = 4'hB; return p; endfunction \
                function automatic int mw_bit(); mw_pair_t p = 8'h12; p.x = 4'hA; p.y[1] = 1'b1; return p; endfunction \
                function automatic int mw_part(); mw_pair_t p = 8'h12; p.y[3:2] = 2'b11; return p; endfunction \
                function automatic int mw_compound(); mw_pair_t p = 8'h12; p.x++; p.x += 2; return p; endfunction \
                function automatic int mw_element(); mw_two_t q = 16'h1234; q[1].x = 4'hF; return q; endfunction \
                function automatic int mw_elements(); mw_two_t q = 16'h1234; q[1].x = 4'hF; q[0].y = 4'hE; return q; endfunction \
                function automatic int mw_element_compound(); mw_two_t q = 16'h1234; q[1].x += 2; q[0].y++; return q; endfunction \
                function automatic int mw_element_whole(); mw_two_t q = 16'h1234; q[1].x = 4'hF; q[1] = 8'hAB; return q; endfunction \
                function automatic int mw_whole_between(); mw_pair_t p = 8'h12; p.x = 4'hA; p = 8'h00; p.y = 4'hB; return p; endfunction \
                function automatic int mw_whole_after(); mw_pair_t p = 8'h12; p.x = 4'hA; p = 8'h34; return p; endfunction \
                function automatic int mw_narrow(); mw_pair_t p = 8'h12; p.y = -1; return p; endfunction \
                function automatic int mw_nested(); mw_outer_t o = 16'h1234; o.p.x = 4'hA; o.n = 8'hFF; return o; endfunction \
                function automatic int mw_nested_bit(); mw_outer_t o = 16'h1234; o.p.y[1] = 1'b1; return o; endfunction \
                function automatic int mw_nested_whole(); mw_outer_t o = 16'h1234; o.p = 8'hAB; o.p.y++; return o; endfunction",
};

/// The calls of the constant functions of [`MEMBER_WRITES`].
fn member_write_cases() -> Vec<Case> {
    [
        "mw_members()",
        "mw_bit()",
        "mw_part()",
        "mw_compound()",
        "mw_element()",
        "mw_elements()",
        "mw_element_compound()",
        "mw_element_whole()",
        "mw_whole_between()",
        "mw_whole_after()",
        "mw_narrow()",
        "mw_nested()",
        "mw_nested_bit()",
        "mw_nested_whole()",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// Constant functions with a `foreach` over a one-dimensional fixed-size
/// array, in the notation both references read where a constant is needed
/// (IEEE 1800-2017 §12.7.5, §13.4). The arrays are filled element by
/// element, because Icarus Verilog 13.0 does not evaluate an assignment
/// pattern there. Icarus Verilog 13.0 aborts on an element of a
/// multidimensional array that a variable index names, so those forms are
/// in [`FOREACH_DIMENSIONS`].
const FOREACH_LOOPS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef enum logic [1:0] { fa, fb } fe_t;",
    functions: "function automatic int fe_read(); int L[4]; int s = 0; L[0] = 1; L[1] = 2; L[2] = 3; L[3] = 4; \
                foreach (L[i]) s += L[i]; return s; endfunction \
                function automatic int fe_fill(); int L[4]; int s = 0; foreach (L[i]) begin L[i] = i * i; s += L[i]; end \
                return s; endfunction \
                function automatic int fe_descending(); int L[5:1]; int s = 0; \
                foreach (L[i]) begin L[i] = i * 10; s = s * 100 + i; end return s; endfunction \
                function automatic int fe_ascending(); int L[1:5]; foreach (L[i]) L[i] = i * 10; \
                return L[1] * 1000 + L[5]; endfunction \
                function automatic int fe_ranged(); int L[5:7]; int s = 0; foreach (L[i]) begin L[i] = i; s = s * 10 + i; end \
                return s * 10 + L[6]; endfunction \
                function automatic int fe_negative(); int L[-2:1]; int s = 0; \
                foreach (L[i]) begin L[i] = -i; s = s * 10 + (i + 3); end return s; endfunction \
                function automatic int fe_narrow(); byte L[3]; int s = 0; \
                foreach (L[i]) begin L[i] = i * 100; s = s * 1000 + L[i]; end return s; endfunction \
                function automatic int fe_twice(); int L[3]; int n = 0; foreach (L[i]) L[i] = i + 1; \
                foreach (L[i]) n = n * 10 + L[i]; return n; endfunction \
                function automatic int fe_break(); int L[6]; int s = 0; \
                foreach (L[i]) begin if (i == 2) continue; if (i == 4) break; L[i] = i; s += i; end return s * 10 + L[3]; endfunction \
                function automatic int fe_return(); int L[6]; foreach (L[i]) begin L[i] = i; if (i == 3) return L[i] * 10; end \
                return -1; endfunction \
                function automatic int fe_shadow(); byte L[3]; int i = 100; int s = 0; \
                foreach (L[i]) begin L[i] = i + 1; s += i; end return s * 100 + i + L[2]; endfunction \
                function automatic int fe_modified(); int L[6]; int n = 0; \
                foreach (L[i]) begin L[i] = i; n = n * 10 + i; i = i + 2; end return n; endfunction \
                function automatic int fe_packed(); logic [3:0][7:0] v; int s; v = 32'h12345678; s = 0; \
                foreach (v[i]) s += v[i]; return s; endfunction \
                function automatic int fe_vector(); logic [3:0] v; int n; n = 0; foreach (v[i]) n = n * 10 + i; return n; endfunction \
                function automatic int fe_int(); int v; int n; n = 0; foreach (v[i]) n += i; return n; endfunction \
                function automatic int fe_byte(); byte v; int n; n = 0; foreach (v[i]) n++; return n; endfunction \
                function automatic int fe_longint(); longint v; int n; n = 0; foreach (v[i]) n++; return n; endfunction \
                function automatic int fe_enum(); fe_t e; int n; n = 0; foreach (e[i]) n = n * 10 + i; return n; endfunction",
};

/// The calls of the constant functions of [`FOREACH_LOOPS`].
fn foreach_loop_cases() -> Vec<Case> {
    [
        "fe_read()",
        "fe_fill()",
        "fe_descending()",
        "fe_ascending()",
        "fe_ranged()",
        "fe_negative()",
        "fe_narrow()",
        "fe_twice()",
        "fe_break()",
        "fe_return()",
        "fe_shadow()",
        "fe_modified()",
        "fe_packed()",
        "fe_vector()",
        "fe_int()",
        "fe_byte()",
        "fe_longint()",
        "fe_enum()",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// Constant functions with a label before a statement, and a `disable` that
/// ends the statement it names (IEEE 1800-2017 §9.3.5, §9.6.2). Icarus
/// Verilog 13.0 does not parse a label there, so only Verilator 5.054 reads
/// these.
const STATEMENT_LABELS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "",
    functions: "function automatic int lb_begin(input int n); int r; r = 1; \
                x: begin if (n == 3) disable x; r = 2; end return r; endfunction \
                function automatic int lb_for(input int n); int r; \
                x: for (int i = 0; i < 5; i++) begin r = i; if (i == n) disable x; end return r; endfunction \
                function automatic int lb_foreach(input int n); int a[4]; int r; \
                x: foreach (a[i]) begin r = i; if (i == n) disable x; end return r; endfunction \
                function automatic int lb_if(input int n); int r; r = 1; \
                x: if (n == 3) begin disable x; r = 2; end return r; endfunction \
                function automatic int lb_case(input int n); int r; r = 1; \
                x: case (n) 3: begin disable x; r = 2; end default: r = 5; endcase return r; endfunction \
                function automatic int lb_repeat(input int n); int r; \
                x: repeat (5) begin r++; if (r == n) disable x; end return r; endfunction \
                function automatic int lb_while(input int n); int r; \
                x: while (r < 9) begin r++; if (r == n) disable x; end return r; endfunction \
                function automatic int lb_do(input int n); int r; \
                x: do begin r++; if (r == n) disable x; end while (r < 9); return r; endfunction \
                function automatic int lb_forever(input int n); int r; \
                x: forever begin r++; if (r == n) disable x; end return r; endfunction \
                function automatic int lb_inner(input int n); int r; \
                x: for (int i = 0; i < 5; i++) begin y: for (int j = 0; j < 5; j++) begin \
                r++; if (j == n) disable y; end end return r; endfunction \
                function automatic int lb_outer(input int n); int r; \
                x: for (int i = 0; i < 5; i++) begin y: for (int j = 0; j < 5; j++) begin \
                r++; if (j == n) disable x; end end return r; endfunction \
                function automatic int lb_path(input int n); int r; \
                x: begin y: begin r = 1; if (n == 3) disable x.y; r = 2; end r += 10; end return r; endfunction \
                function automatic int lb_pass(input int n); int r; \
                for (int i = 0; i < 5; i++) x: begin if (i == n) disable x; r += i; end return r; endfunction \
                function automatic int lb_self(input int n); int r; r = n; x: disable x; r++; return r; endfunction \
                function automatic int lb_twice(input int n); int r; for (int i = 0; i < 2; i++) x: r += n; \
                for (int i = 0; i < 2; i++) x: r += n; return r; endfunction",
};

/// Constant functions with a `foreach` over an array of several dimensions,
/// with an empty loop variable, over an argument, over a constant of the
/// scope and over an element a path names (IEEE 1800-2017 §12.7.5, §13.4).
/// Icarus Verilog 13.0 aborts on an element of a multidimensional array
/// that a variable index names, and refuses an unpacked array parameter, so
/// only Verilator 5.054 reads these.
const FOREACH_DIMENSIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam int FC[0:3] = '{3, 5, 7, 9}; localparam int FD[0:1][0:2] = '{'{1, 2, 3}, '{4, 5, 6}}; \
                   localparam int FA[3] = '{1, 2, 3};",
    functions: "function automatic int fd_two(); int L[0:1][0:2]; int s = 0; \
                foreach (L[i, j]) begin L[i][j] = i * 3 + j; s = s * 10 + L[i][j]; end return s; endfunction \
                function automatic int fd_two_descending(); int L[1:0][2:1]; int n = 0; \
                foreach (L[i, j]) n = n * 10 + (i * 10 + j); return n; endfunction \
                function automatic int fd_three(); int L[0:1][1:2][3:3]; int s = 0; \
                foreach (L[i, j, k]) begin L[i][j][k] = i * 10 + j + k; s = s * 10 + L[i][j][k]; end return s; endfunction \
                function automatic int fd_skip(); int L[0:1][0:2]; int s = 0; foreach (L[i, j]) L[i][j] = i * 3 + j; \
                foreach (L[, j]) s = s * 10 + L[1][j]; return s; endfunction \
                function automatic int fd_skip_middle(); int L[0:1][0:2][0:1]; int s = 0; \
                foreach (L[i, j, k]) L[i][j][k] = i * 100 + j * 10 + k; \
                foreach (L[i, , k]) s = s * 10 + L[i][1][k] / 10; return s; endfunction \
                function automatic int fd_skip_ends(); int L[0:1][0:2][0:1]; int s = 0; \
                foreach (L[, j, k]) s = s * 10 + (j * 10 + k); return s; endfunction \
                function automatic int fd_one_of_two(); int L[0:1][0:2]; int s = 0; foreach (L[i]) s = s * 10 + i + 7; return s; endfunction \
                function automatic int fd_nested(); int L[0:2][0:2]; int s = 0; \
                foreach (L[i]) begin foreach (L[j]) L[i][j] = i * j; end foreach (L[i, j]) s += L[i][j]; return s; endfunction \
                function automatic int fd_break(); int L[2][2]; int n = 0; \
                foreach (L[i]) begin foreach (L[j]) begin if (j == 1) break; n++; end end return n; endfunction \
                function automatic int fd_continue(); int L[2][2]; int n = 0; \
                foreach (L[i, j]) begin if (j == 0) continue; n++; end return n; endfunction \
                function automatic int fd_outer(); int s = 0; foreach (FC[i]) s += FC[i]; return s; endfunction \
                function automatic int fd_outer_two(); int s = 0; foreach (FD[i, j]) s = s * 10 + FD[i][j]; return s; endfunction \
                function automatic int fd_argument(input int a[3]); int s = 0; foreach (a[i]) s = s * 10 + a[i]; return s; endfunction \
                function automatic int fd_element(); int L[0:1][0:2]; int s = 0; L[1][0] = 5; L[1][1] = 6; L[1][2] = 7; \
                foreach (L[1][j]) s = s * 10 + L[1][j]; return s; endfunction \
                function automatic int fd_element_bits(); int L[2]; int n = 0; foreach (L[i, j]) n++; return n; endfunction \
                function automatic int fd_element_rows(); logic [3:0] L[2]; int n = 0; \
                foreach (L[i, j]) n = n * 10 + i * 10 + j; return n; endfunction",
};

/// The calls of the constant functions of [`FOREACH_DIMENSIONS`].
fn foreach_dimension_cases() -> Vec<Case> {
    [
        "fd_two()",
        "fd_two_descending()",
        "fd_three()",
        "fd_skip()",
        "fd_skip_middle()",
        "fd_skip_ends()",
        "fd_one_of_two()",
        "fd_nested()",
        "fd_break()",
        "fd_continue()",
        "fd_outer()",
        "fd_outer_two()",
        "fd_argument(FA)",
        "fd_element()",
        "fd_element_bits()",
        "fd_element_rows()",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// Constant functions with a size cast of an argument, in the notation both
/// references read where a constant is needed (IEEE 1800-2017 §6.24.1,
/// §13.4). A size cast keeps the signedness of its argument. Verilator
/// 5.054 and this crate read it so wherever the function uses it; Icarus
/// Verilog 13.0 does too when the function returns the cast or assigns it
/// to a variable, and reads it as unsigned when the function compares,
/// divides or shifts it. So only Verilator checks these calls, and
/// `docs/typing-coverage.md` records the disagreement.
const SIZE_CAST_FUNCTIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam signed [7:0] sc_signed = -8'sd100; localparam [7:0] sc_unsigned = 8'hFD;",
    functions: "function automatic integer sc_value(input signed [7:0] v); return 4'(v); endfunction \
                function automatic integer sc_negative(input signed [7:0] v); return 4'(v) < 0; endfunction \
                function automatic integer sc_wide(input signed [7:0] v); return 12'(v); endfunction \
                function automatic integer sc_wide_negative(input signed [7:0] v); return 12'(v) < 0; endfunction \
                function automatic integer sc_half(input signed [7:0] v); return 4'(v) / 2; endfunction \
                function automatic integer sc_shift(input signed [7:0] v); return 4'(v) >>> 1; endfunction \
                function automatic integer sc_assigned(input signed [7:0] v); integer r; r = 4'(v); return r; endfunction \
                function automatic integer sc_compared(input signed [7:0] v); reg r; r = (4'(v) < 0); return r; endfunction \
                function automatic integer sc_plain(input logic [7:0] v); return 4'(v) < 0; endfunction \
                function automatic integer sc_plain_value(input logic [7:0] v); return 4'(v); endfunction",
};

/// The calls of the constant functions of [`SIZE_CAST_FUNCTIONS`].
fn size_cast_function_cases() -> Vec<Case> {
    [
        "sc_value(sc_signed)",
        "sc_assigned(sc_signed)",
        "sc_wide(sc_signed)",
        "sc_negative(sc_signed)",
        "sc_wide_negative(sc_signed)",
        "sc_half(sc_signed)",
        "sc_shift(sc_signed)",
        "sc_compared(sc_signed)",
        "sc_value(8'h9C)",
        "sc_plain_value(sc_unsigned)",
        "sc_plain(sc_unsigned)",
        "sc_plain(8'h9C)",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// A signing function returns a one-dimensional packed array (IEEE 1800-2017
/// §11.7), so this crate reads one dimension of it whatever the operand
/// declares, `[0:0]` for one bit. The references disagree, and each outcome is
/// pinned here as `$dimensions` and `$size` of `$signed(V)`: Icarus Verilog
/// 13.0 gives no dimension, and Verilator 5.054 one for a vector and neither a
/// dimension nor a size for a `bit`.
#[test]
fn signing_function_result_shapes_are_pinned_against_both_references() {
    let needs_both = "the run reads the shape of a signing function's result in both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    let declarations = [
        ("vector", "localparam logic [3:6] V = 4'hA;"),
        ("scalar", "localparam bit V = 1'b1;"),
    ];
    let queries = ["$dimensions($signed(V))", "$size($signed(V))"];
    for ((name, declaration), (ours, iverilog, verilator)) in declarations
        .into_iter()
        .zip([([1, 4], "0 4", "1 4"), ([1, 1], "0 1", "0 0")])
    {
        let scope = typing_common::scope_of_sv(declaration);
        let read = queries.map(|query| typing_common::eval_sv(&scope, query).to_i128());
        assert_eq!(read, ours.map(Some), "{declaration}");
        let source = format!(
            "module top; {declaration} initial begin $display(\"%0d %0d\", {}, {}); $finish; end endmodule\n",
            queries[0], queries[1]
        );
        let dir = Scratch::new("iapyx-typing-differential", &format!("signing-{name}"));
        if have_iverilog {
            let output = run_iverilog(&dir, name, &source);
            assert_eq!(output.lines().next(), Some(iverilog), "{declaration}");
        }
        if have_verilator {
            let output = run_verilator(&dir, name, &source);
            assert_eq!(output.lines().next(), Some(verilator), "{declaration}");
        }
    }
}

/// A signing cast gives what `[$bits(x)-1:0]` would hold (IEEE 1800-2017
/// §6.24.1), `[0:0]` for one bit, so this crate reads one dimension of it, as
/// it does of a signing function's result. Both references give a one-bit
/// cast no dimension.
#[test]
fn one_bit_signing_cast_shapes_are_pinned_against_both_references() {
    let needs_both = "the run reads the shape of a one-bit signing cast in both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    let declaration = "localparam logic [0:0] V = 1'b1;";
    let queries = ["$dimensions(signed'(V))", "$dimensions(unsigned'(V))"];
    let scope = typing_common::scope_of_sv(declaration);
    let read = queries.map(|query| typing_common::eval_sv(&scope, query).to_i128());
    assert_eq!(read, [Some(1), Some(1)]);
    let source = format!(
        "module top; {declaration} initial begin $display(\"%0d %0d\", {}, {}); $finish; end endmodule\n",
        queries[0], queries[1]
    );
    let dir = Scratch::new("iapyx-typing-differential", "signing-cast-one-bit");
    if have_iverilog {
        let output = run_iverilog(&dir, "cast", &source);
        assert_eq!(output.lines().next(), Some("0 0"));
    }
    if have_verilator {
        let output = run_verilator(&dir, "cast", &source);
        assert_eq!(output.lines().next(), Some("0 0"));
    }
}

#[test]
fn array_element_assignments_match_both_references() {
    let needs_both = "the run compares constant functions that assign an element of an array with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "elements");
    let cases = element_write_cases();
    let source = module(&ELEMENT_WRITES, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "elements", &source)),
        ("verilator", run_verilator(&dir, "elements", &source)),
    ] {
        let (found, count) = compare(name, &ELEMENT_WRITES, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of constant functions that assign an array element, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

#[test]
fn struct_member_assignments_match_both_references() {
    let needs_both = "the run compares constant functions that assign a member of a packed struct with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "members");
    let cases = member_write_cases();
    let source = module(&MEMBER_WRITES, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "members", &source)),
        ("verilator", run_verilator(&dir, "members", &source)),
    ] {
        let (found, count) = compare(name, &MEMBER_WRITES, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of constant functions that assign a struct member, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

#[test]
fn foreach_loops_match_both_references() {
    let needs_both = "the run compares constant functions with a `foreach` over a one-dimensional array with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "foreach");
    let cases = foreach_loop_cases();
    let source = module(&FOREACH_LOOPS, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "foreach", &source)),
        ("verilator", run_verilator(&dir, "foreach", &source)),
    ] {
        let (found, count) = compare(name, &FOREACH_LOOPS, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of constant functions with a `foreach`, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

#[test]
fn foreach_loops_of_several_dimensions_match_verilator() {
    if !have_reference(
        "verilator",
        "the run compares constant functions with a `foreach` over an array of several dimensions with Verilator",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "foreachdimensions");
    let cases = foreach_dimension_cases();
    let source = module(&FOREACH_DIMENSIONS, &cases);
    let output = run_verilator(&dir, "foreachdimensions", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &FOREACH_DIMENSIONS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of constant functions with a `foreach` over an array of several dimensions, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

#[test]
fn type_reference_declarations_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 does not parse type references",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "bit signed [2:6] sample; logic signed [7:0] offset; int i; typedef type(sample) sample_t; \
            localparam sample_t P = '1; localparam type(sample + offset) S = 250; \
            typedef struct packed { logic [4:1] tag; byte v; } rec_t; rec_t data[3:5]; \
            var type(data) other; var type(data[i].tag) tag_copy; \
            localparam type T = type(logic signed [6:2]); T t;",
        functions: "",
    };
    let cases: Vec<_> = [
        "P",
        "S",
        "$bits(P)",
        "$left(P)",
        "$right(P)",
        "$left(other)",
        "$right(other)",
        "$bits(tag_copy)",
        "$left(tag_copy)",
        "$right(tag_copy)",
        "$left(t)",
        "$right(t)",
        "type(sample)'(63)",
    ]
    .iter()
    .enumerate()
    .map(|(id, &text)| Case {
        id,
        text: text.to_owned(),
    })
    .collect();
    let dir = Scratch::new("iapyx-typing-differential", "type-reference");
    let source = module(&fixture, &cases);
    let output = run_verilator(&dir, "type_reference", &source);
    let (mismatches, count) = compare("verilator", &fixture, &cases, &source, &output, true);
    assert_eq!(count, cases.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The declarations the comparison of two type references stands on (IEEE
/// 1800-2017 §6.23): one `bit`, `1` when the two types match as a type key
/// of an assignment pattern matches (§6.22.1). Icarus Verilog 13.0 does not
/// parse it, so Verilator 5.054 alone is compared.
const TYPE_COMPARISONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "bit signed [2:6] sample; logic signed [7:0] offset; int i; int unsigned iu; \
        integer n; time tm; bit [31:0] b32; logic [7:0] l8; logic [3:0][7:0] pk; \
        real r; string s; \
        typedef struct { int a; byte b; } tc_t; typedef struct { int a; byte b; } tc2_t; typedef tc_t tc3_t; \
        tc_t x; tc2_t y; tc3_t z; \
        typedef enum { tc0, tc1 } tce_t; typedef enum { tc2, tc3 } tcf_t; tce_t e; tcf_t f; \
        typedef logic [7:0] tcb_t; tcb_t v; \
        int a[2]; int a02[0:1]; int a20[1:0]; int a3[3]; byte b2[2]; int d[]; int e2[]; int q[$]; \
        int as[string]; int ax[*];",
    functions: "function automatic int tc_fn(); int k; logic [7:0] m; int r = 0; \
        if (type(k) == type(int)) r += 1; \
        if (type(m) != type(int)) r += 10; \
        if (type(i) == type(integer)) r += 100; \
        return r; endfunction \
        function automatic int tc_eq_fn(); int k; logic [7:0] m; int r = 0; \
        if (type(k) === type(int)) r += 1; \
        if (type(m) !== type(int)) r += 10; \
        if (type(i) === type(integer)) r += 100; \
        return r; endfunction \
        function automatic struct packed { bit b; } fs(); return '0; endfunction \
        function automatic struct packed { bit b; } gs(); return '0; endfunction \
        function automatic union packed { bit b; } fu(); return '0; endfunction \
        function automatic enum { E } fe(); return E; endfunction",
};

#[test]
fn type_reference_comparisons_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 does not parse a comparison of type references",
    ) {
        return;
    }
    let cases: Vec<_> = [
        "type(i) == type(int)",
        "type(i) == type(bit signed [31:0])",
        "type(i) == type(logic signed [31:0])",
        "type(i) != type(logic signed [31:0])",
        "type(i) == type(n)",
        "type(iu) == type(bit [31:0])",
        "type(iu) == type(i)",
        "type(b32) == type(iu)",
        "type(tm) == type(bit unsigned [63:0])",
        "type(n) == type(logic [31:0])",
        "type(sample) == type(offset)",
        "type(sample) == type(bit signed [2:6])",
        "type(sample) == type(bit signed [6:2])",
        "type(offset) == type(logic signed [7:0])",
        "type(l8) == type(logic [7:0])",
        "type(l8) == type(bit unsigned [7:0])",
        "type(pk) == type(logic [3:0][7:0])",
        "type(pk) == type(logic [31:0])",
        "type(i[3:0]) == type(bit [3:0])",
        "type(i[3:0]) == type(logic [3:0])",
        "type(i + iu) == type(bit unsigned [31:0])",
        "type(i + iu) == type(int unsigned)",
        "type(i == 0) == type(bit)",
        "type(i == 0) == type(logic)",
        "type(r) == type(realtime)",
        "type(s) == type(string)",
        "type(x) == type(z)",
        "type(x) == type(tc_t)",
        "type(x) == type(y)",
        "type(e) == type(tce_t)",
        "type(e) == type(f)",
        "type(v) == type(logic [7:0])",
        "type(v) == type(tcb_t)",
        "type(a) == type(a02)",
        "type(a) == type(a20)",
        "type(a) == type(a3)",
        "type(a) == type(b2)",
        "type(d) == type(e2)",
        "type(a) == type(d)",
        "type(q) == type(e2)",
        "type(as) == type(as)",
        "type(ax) == type(as)",
        "type(logic signed [6:2]) == type(logic signed [6:2])",
        "type(logic signed [6:2]) == type(logic [5:0])",
        "(type(i) == type(n)) ? 5 : 6",
        "(type(i) == type(int)) ? 5 : 6",
        "(type(i) == type(n)) + 3",
        "$bits(type(i) == type(int))",
        "type(type(i) == type(int)) == type(bit)",
        "type(type(i) == type(int)) == type(logic)",
        "type(fs()) == type(fs())",
        "type(fu()) == type(fu())",
        "type(fe()) == type(fe())",
        "type(fs()) == type(gs())",
        "tc_fn()",
        "type(i) === type(int)",
        "type(i) !== type(int)",
        "type(i) === type(n)",
        "type(i) !== type(n)",
        "type(sample) === type(bit signed [2:6])",
        "type(sample) !== type(bit signed [6:2])",
        "type(x) === type(z)",
        "type(x) === type(y)",
        "(type(i) !== type(n)) ? 5 : 6",
        "type(type(i) === type(int)) === type(bit)",
        "tc_eq_fn()",
    ]
    .iter()
    .enumerate()
    .map(|(id, &text)| Case {
        id,
        text: text.to_owned(),
    })
    .collect();
    let dir = Scratch::new("iapyx-typing-differential", "type-comparisons");
    let source = module(&TYPE_COMPARISONS, &cases);
    let output = run_verilator(&dir, "type_comparisons", &source);
    let (mismatches, count) = compare(
        "verilator",
        &TYPE_COMPARISONS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{count} comparisons of type references, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert_eq!(count, cases.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The declarations the comparison of two unpacked values stands on (IEEE
/// 1800-2017 §11.2.2, §11.4.5): two fixed-size arrays of one and of two dimensions,
/// two structs and two arrays of a two-state element, each array pair equal
/// or differing in one element. Icarus Verilog 13.0 reads no unpacked array
/// as an operand of a parameter, so Verilator 5.054 alone is compared, and
/// it reads `x` as 0, so no operand holds one; it stops on a comparison of
/// two struct parameters that differ in a parameter initializer, so the two
/// structs agree.
const UNPACKED_EQUALITY: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct { int a; byte b; } ue_t; \
        localparam int D[2] = '{5, 6}; localparam int E[2] = '{7, 8}; localparam int F[2] = '{5, 6}; \
        localparam int H[-1:0] = '{5, 6}; \
        localparam int M[2][2] = '{'{1, 2}, '{3, 4}}; localparam int N[2][2] = '{'{1, 2}, '{3, 5}}; \
        localparam ue_t S = '{1, 2}; localparam ue_t T = '{1, 2}; \
        localparam bit B[2] = '{1, 0}; localparam bit B2[2] = '{1, 0}; localparam bit B3[2] = '{1, 1};",
    functions: "",
};

const STRING_CASE_EQUALITY: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string A = \"ab\"; localparam string B = \"ab\"; \
        localparam string C = \"abc\";",
    functions: "",
};

#[test]
fn case_equality_of_strings_matches_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 refuses `===` on a string operand",
    ) {
        return;
    }
    let cases = cases_of(&[
        "A === B",
        "A !== B",
        "A === C",
        "A !== C",
        "A === \"ab\"",
        "\"ac\" !== A",
        "A === 16'h6162",
        "type(A === B) == type(bit)",
        "(A === C) ? 5 : 6",
        "(A !== C) + 3",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "string-case-equality");
    let source = module(&STRING_CASE_EQUALITY, &cases);
    let output = run_verilator(&dir, "string_case_equality", &source);
    let (mismatches, count) = compare(
        "verilator",
        &STRING_CASE_EQUALITY,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!("string case equality: {count} comparisons with Verilator");
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// Unpacked arrays and structs for the streams taken from them.
const STREAM_OPERANDS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct { byte a; logic [3:0] b[2]; } row_t; \
        localparam byte UP[2] = '{8'h12, 8'h34}; localparam byte DOWN[1:0] = '{8'h56, 8'h78}; \
        localparam logic [3:0] GRID[2][2] = '{'{1, 2}, '{3, 4}}; \
        localparam row_t ROW = '{8'hab, '{4'hc, 4'hd}};",
    functions: "",
};

/// A stream of a queue or a dynamic array in a constant function, into a
/// target of its own width, against Verilator at run time (IEEE 1800-2017
/// §11.4.14.1). A wider target is not compared: the two place the stream
/// differently, as `docs/typing-coverage.md` records. Verilator refuses a
/// string and an associative array as operands.
#[test]
fn streams_of_dynamically_sized_operands_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 rejects a streaming concatenation",
    ) {
        return;
    }
    let body = "function automatic logic [23:0] queued(input byte first); \
        byte v[$]; logic [23:0] x; v.push_back(first); v.push_back(2); v.push_back(3); \
        x = {>>{v}}; return x; endfunction \
        function automatic logic [15:0] reversed(input byte first); \
        byte v[]; logic [15:0] x; v = new [2]; v[0] = first; v[1] = 2; \
        x = {<<byte{v}}; return x; endfunction";
    let scope = typing_common::scope_of_sv(body);
    let runtime = format!(
        "module top; {body}\ninitial begin\nbyte first = 8'h12;\n\
         $display(\"0 %h\", queued(first));\n$display(\"1 %h\", reversed(first));\n\
         $finish;\nend\nendmodule\n"
    );
    let dir = Scratch::new("iapyx-typing-differential", "stream-dynamic");
    let seen = parse_output(&run_verilator(&dir, "stream_dynamic", &runtime));
    for (id, call, value) in [
        (0, "queued(8'h12)", "120203"),
        (1, "reversed(8'h12)", "0212"),
    ] {
        let width = value.len() * 4;
        assert_eq!(
            typing_common::eval_sv(&scope, call),
            typing_common::eval_sv(&scope, &format!("{width}'h{value}")),
            "{call}"
        );
        assert_eq!(seen[&id], value, "{call}");
    }
}

/// Verilator 5.054 folds no stream of an unpacked operand into a constant
/// (`Unknown node type in emitInitializerBody`), so it reads the streams
/// from variables at run time.
#[test]
fn streams_of_unpacked_operands_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 rejects a streaming concatenation",
    ) {
        return;
    }
    let cases = cases_of(&[
        "{>>{UP}}",
        "{>>{DOWN}}",
        "{<<byte{UP}}",
        "{<<4{DOWN}}",
        "{>>{GRID}}",
        "{>>{ROW}}",
        "{<<4{ROW}}",
    ]);
    let source = module(&STREAM_OPERANDS, &cases);
    let (scope, expressions, reported) = read_module(&source, STREAM_OPERANDS.language);
    assert!(reported.is_empty(), "{reported:?}");
    let mut runtime = String::from(
        "module top; typedef struct { byte a; logic [3:0] b[2]; } row_t; \
         byte UP[2] = '{8'h12, 8'h34}; byte DOWN[1:0] = '{8'h56, 8'h78}; \
         logic [3:0] GRID[2][2] = '{'{1, 2}, '{3, 4}}; \
         row_t ROW = '{8'hab, '{4'hc, 4'hd}};\n",
    );
    for case in &cases {
        runtime.push_str(&format!("logic [15:0] R{};\n", case.id));
    }
    runtime.push_str("initial begin\n#1;\n");
    for case in &cases {
        let Case { id, text } = case;
        runtime.push_str(&format!("R{id} = {text}; $display(\"{id} %b\", R{id});\n"));
    }
    runtime.push_str("$finish;\nend\nendmodule\n");
    let dir = Scratch::new("iapyx-typing-differential", "stream-unpacked");
    let seen = parse_output(&run_verilator(&dir, "stream_unpacked", &runtime));
    for case in &cases {
        let mut diagnostics = Diagnostics::new();
        let own = expected(
            &mut Evaluator::new(&scope, &mut diagnostics),
            &expressions,
            case,
        )
        .unwrap_or_else(|| panic!("{}: {:?}", case.text, diagnostics.messages()));
        let mut fields = own.split_whitespace();
        assert_eq!(fields.next(), Some("16"), "{}", case.text);
        let bits = fields.nth(1).expect("the bits");
        assert_eq!(bits, seen[&case.id], "{}", case.text);
    }
    // A wider destination takes the stream at its left, in an assignment
    // of a constant function too (IEEE 1800-2017 §11.4.14). Verilator runs
    // the same body at run time.
    let body = "function automatic logic [23:0] wide(input byte first); \
        byte a[2]; logic [23:0] result; a[0] = first; a[1] = 8'h34; \
        result = {>>{a}}; return result; endfunction";
    let scope = typing_common::scope_of_sv(body);
    let own = typing_common::eval_sv(&scope, "wide(8'h12)");
    assert_eq!(own, typing_common::eval_sv(&scope, "24'h123400"));
    let runtime = format!(
        "module top; {body}\ninitial begin\nbyte first = 8'h12;\n\
         $display(\"0 %h\", wide(first));\n$finish;\nend\nendmodule\n"
    );
    let dir = Scratch::new("iapyx-typing-differential", "stream-wider");
    let seen = parse_output(&run_verilator(&dir, "stream_wider", &runtime));
    assert_eq!(seen[&0], "123400");
    eprintln!(
        "streams of unpacked operands: {} comparisons with Verilator",
        cases.len()
    );
}

/// Icarus Verilog 13.0 and Verilator 5.054 both reject a stream's `with`
/// range. The range behaves as a slice of its array (IEEE 1800-2017
/// §11.4.14.4). Give Verilator the selected elements explicitly, in array
/// order, so the comparison checks which elements iapyx selects.
#[test]
fn with_ranges_match_verilators_stream_of_the_elements_they_name() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 rejects a streaming concatenation",
    ) {
        return;
    }
    // The width of the stream, the stream with its range and the same
    // elements written out.
    let cases = [
        (16, "{>>{A with [1:2]}}", "{>>{A[1], A[2]}}"),
        (16, "{<<byte{A with [1:2]}}", "{<<byte{A[1], A[2]}}"),
        (8, "{>>{A with [3]}}", "{>>{A[3]}}"),
        (16, "{>>{A with [1+:2]}}", "{>>{A[1], A[2]}}"),
        (16, "{>>{A with [2-:2]}}", "{>>{A[1], A[2]}}"),
        (24, "{>>{A with [0:2]}}", "{>>{A[0], A[1], A[2]}}"),
        (16, "{>>{D with [2:1]}}", "{>>{D[2], D[1]}}"),
        (16, "{<<4{D with [1+:2]}}", "{<<4{D[2], D[1]}}"),
        (16, "{>>{D with [3-:2]}}", "{>>{D[3], D[2]}}"),
        (16, "{>>{Q with [1:$]}}", "{>>{Q[1], Q[2]}}"),
        (16, "{<<byte{Q with [0+:2]}}", "{<<byte{Q[0], Q[1]}}"),
        (
            24,
            "{>>{8'haa, Q with [2:2], 8'hbb}}",
            "{>>{8'haa, Q[2], 8'hbb}}",
        ),
    ];
    // Constants here, and variables in the reference.
    let arrays = |keyword: &str| {
        [
            "A[4] = '{8'h11, 8'h22, 8'h33, 8'h44}",
            "D[3:0] = '{8'h11, 8'h22, 8'h33, 8'h44}",
            "Q[$] = '{8'h11, 8'h22, 8'h33}",
        ]
        .map(|array| format!("{keyword}byte {array}; "))
        .concat()
    };
    let scope = typing_common::scope_of_sv(&arrays("localparam "));
    let mut runtime = format!("module top; {}\n", arrays(""));
    for (id, (width, _, _)) in cases.iter().enumerate() {
        runtime.push_str(&format!("logic [{}:0] R{id};\n", width - 1));
    }
    runtime.push_str("initial begin\n#1;\n");
    for (id, (_, _, written_out)) in cases.iter().enumerate() {
        runtime.push_str(&format!(
            "R{id} = {written_out}; $display(\"{id} %h\", R{id});\n"
        ));
    }
    runtime.push_str("$finish;\nend\nendmodule\n");
    let dir = Scratch::new("iapyx-typing-differential", "stream-with");
    let seen = parse_output(&run_verilator(&dir, "stream_with", &runtime));
    for (id, (width, ranged, _)) in cases.iter().enumerate() {
        assert_eq!(
            typing_common::eval_sv(&scope, &format!("{width}'({ranged})")),
            typing_common::eval_sv(&scope, &format!("{width}'h{}", seen[&id])),
            "{ranged}"
        );
    }
    eprintln!(
        "with ranges of stream expressions: {} comparisons with Verilator",
        cases.len()
    );
}

#[test]
fn equality_of_unpacked_values_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no unpacked array as an operand of `==`",
    ) {
        return;
    }
    let cases = cases_of(&[
        "D == F",
        "D == E",
        "D != F",
        "D != E",
        "D == H",
        "H == E",
        "M == M",
        "M == N",
        "M != N",
        "S == T",
        "B == B2",
        "B == B3",
        "D === F",
        "D === E",
        "D !== F",
        "D !== E",
        "H === D",
        "M !== N",
        "S === T",
        "S !== T",
        "B === B3",
        "type(D === F) == type(bit)",
        "(D == F) ? 5 : 6",
        "(D == E) ? 5 : 6",
        "(D == F) + 3",
        "(M != N) * 7",
        "$bits(D == F)",
        "type(D == F) == type(bit)",
        "type(S == T) == type(bit)",
        "type(D == F) == type(logic)",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "unpacked-equality");
    let source = module(&UNPACKED_EQUALITY, &cases);
    let output = run_verilator(&dir, "unpacked_equality", &source);
    let (mismatches, count) = compare(
        "verilator",
        &UNPACKED_EQUALITY,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{count} comparisons of unpacked values, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert_eq!(count, cases.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The declarations the bit-vector queries of an unpacked value stand on
/// (IEEE 1800-2017 §20.9, §6.24.3): fixed-size arrays of one and of two
/// dimensions, of `int`, `bit`, `byte` and `logic` elements, a struct and an
/// array of structs. Of the five queries Verilator 5.054 reads
/// `$isunknown` alone of such an operand, and it reads `x` as 0, so the
/// cases are that query over operands without an unknown bit. Icarus
/// Verilog 13.0 refuses each query (`` `$isunknown`'s argument must be
/// numeric. ``).
const UNPACKED_QUERIES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct { byte a; bit [3:0] b; } uq_t; \
        localparam int BVA[2] = '{0, 1}; localparam int BVF[2] = '{3, 7}; \
        localparam bit BVG[3] = '{1, 0, 1}; localparam byte BVH[2] = '{-1, 0}; \
        localparam logic BVL[2] = '{1'b1, 1'b0}; \
        localparam int BVM[2][2] = '{'{1, 2}, '{3, 4}}; \
        localparam uq_t BVS = '{a: 8'd5, b: 4'h3}; \
        localparam uq_t BVT[2] = '{'{0, 4'h1}, '{8'd2, 4'hE}};",
    functions: "",
};

/// Verilator 5.054 reads `$isunknown` of a fixed-size unpacked value and
/// gives 0 where no bit is unknown, as this crate does. It refuses the other
/// four queries of such an operand, and Icarus Verilog 13.0 refuses the five,
/// so the counts are checked against the standard in `tests/typing_sv.rs`
/// alone.
#[test]
fn isunknown_of_unpacked_values_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no bit-vector query of an unpacked value",
    ) {
        return;
    }
    let cases = cases_of(&[
        "$isunknown(BVA)",
        "$isunknown(BVF)",
        "$isunknown(BVG)",
        "$isunknown(BVH)",
        "$isunknown(BVL)",
        "$isunknown(BVM)",
        "$isunknown(BVS)",
        "$isunknown(BVT)",
        "$isunknown(BVM[1])",
        "$isunknown(BVT[0])",
        "($isunknown(BVA) ? 5 : 6)",
        "($isunknown(BVS) + 3)",
        "{$isunknown(BVM), 2'b01}",
        "$bits($isunknown(BVT))",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "unpacked-queries");
    let source = module(&UNPACKED_QUERIES, &cases);
    let output = run_verilator(&dir, "unpacked_queries", &source);
    let (mismatches, count) = compare(
        "verilator",
        &UNPACKED_QUERIES,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{count} comparisons of `$isunknown` of an unpacked value, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert_eq!(count, cases.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// `$isunknown` of a dynamically sized bit-stream in a constant function
/// (IEEE 1800-2017 §20.9, §6.24.3): a string, a queue, a dynamic array, an
/// associative array and an aggregate that holds one. Verilator 5.054 reads
/// the same function bodies at run time, `$isunknown` alone of the five
/// queries and in its two-state world, so the cases are operands without an
/// unknown bit; where a constant is needed it rejects a call that names a
/// queue or a dynamic array as non-constant. Icarus Verilog 13.0 refuses
/// `$isunknown` of each kind, `` `$isunknown`'s argument must be numeric. ``,
/// and parses no associative array. All self-determined results in this
/// fixture have the return type `int`.
#[test]
fn isunknown_of_dynamically_sized_values_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no `$isunknown` of a dynamically sized bit-stream",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { string s; int q[$]; } dq_t;",
        functions: r#"function automatic int dq_string(input string s); return $isunknown(s); endfunction
                       function automatic int dq_queue(); int q[$] = '{1, 2}; return $isunknown(q); endfunction
                       function automatic int dq_dynamic(); int d[] = '{3, 5}; return $isunknown(d); endfunction
                       function automatic int dq_assoc(); int a[string]; a["k"] = 1; a["j"] = 2; return $isunknown(a); endfunction
                       function automatic int dq_struct(); dq_t S; S.s = "A"; S.q = '{1, 2}; return $isunknown(S); endfunction
                       function automatic int dq_strings(); string s[2] = '{"a", "A"}; return $isunknown(s); endfunction
                       function automatic int dq_empty(); int q[$]; string e = ""; return $isunknown(q) * 10 + $isunknown(e); endfunction
                       function automatic int dq_mixed(); logic l[2] = '{1'b1, 1'b0}; int d[] = '{1, 2}; return $isunknown(l) * 10 + $isunknown(d); endfunction"#,
    };
    let cases = cases_of(&[
        "dq_string(\"A\")",
        "dq_string(\"\")",
        "dq_queue()",
        "dq_dynamic()",
        "dq_assoc()",
        "dq_struct()",
        "dq_strings()",
        "dq_empty()",
        "dq_mixed()",
        "1 ? dq_queue() : 9",
        "dq_queue() + dq_dynamic()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "dynamic-queries",
        "comparisons of `$isunknown` of a dynamically sized bit-stream",
        &fixture,
        &cases,
    );
}

/// Names an enum name with a range declares (IEEE 1800-2017 §6.19, Annex
/// A.2.2.1): `[n]` appends `0` to `n - 1` to the name and `[n:m]` appends
/// `n` to `m`, a descending range included; the written value is that of the
/// first name of the sequence, and each next one is one more than the name
/// before it. Both references read it; Icarus Verilog 13.0 reads no method
/// of an enum value, so the cases are names alone.
/// Names an enum name with a range declares (IEEE 1800-2017 §6.19, Annex
/// A.2.2.1): `[n]` appends `0` to `n - 1` to the name and `[n:m]` appends
/// `n` to `m`, a descending range included; the written value is that of the
/// first name of the sequence, and each next one is one more than the name
/// before it. Both references read it. Icarus Verilog 13.0 reads no method
/// of an enum value and does not parse a name qualified by its enum type,
/// so the cases are unqualified names alone.
const ENUM_RANGES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef enum logic [3:0] { P[3] = 1, Q, T[2:4] = 8 } er_t; \
         typedef enum { U = 5, V[2], W } er_after_t; \
         typedef enum { Y[4:2] = 8 } er_down_t; \
         typedef enum logic [1:0] { Z[2'd2] = 1 } er_sized_t;",
    functions: "",
};

#[test]
fn enum_name_ranges_match_both_references() {
    let needs_both = "the run compares the names a range of an enum declares with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let cases = cases_of(&[
        "P0",
        "P2",
        "Q",
        "T2",
        "T4",
        "$bits(P1)",
        "V0",
        "V1",
        "W",
        "Y4",
        "Y3",
        "Y2",
        "Z0",
        "Z1",
        "$bits(Z1)",
        "$bits(W)",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "enum-ranges");
    let source = module(&ENUM_RANGES, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "enum_ranges", &source)),
        ("verilator", run_verilator(&dir, "enum_ranges", &source)),
    ] {
        let (found, count) = compare(name, &ENUM_RANGES, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of the names a range of an enum declares, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The names of an enum a declaration writes as its type are the scope's
/// (IEEE 1800-2017 §6.19): a variable, an array of them, a `const`
/// variable, a net, a parameter and a function's return type bind them as a
/// typedef does, and the initializer of the same declaration reads them.
/// Both references read these forms alike. Icarus Verilog 13.0 reads no
/// method of an enum value and keeps the carry of a sum past the width
/// Table 5-22 gives it, so the cases are names and values alone.
const DECLARED_ENUMS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "enum { de_a, de_b = 5, de_c } de_v; \
         enum { de_d[2] = 6, de_e } de_arr [2]; \
         enum logic [3:0] { de_f = 4'd3, de_g } de_four; \
         enum { de_h, de_i } de_init = de_i, de_other = de_h; \
         const enum { de_k0 = 4, de_k1 } de_const = de_k1; \
         wire enum logic [1:0] { de_n0, de_n1 } de_net = de_n0; \
         parameter enum { de_u = 3, de_v2 } de_par = de_u; \
         localparam enum { de_x = 8, de_y } de_lpar = de_y; \
         function automatic enum { de_r = 7, de_s } de_ret(); return de_r; endfunction",
    functions: "",
};

#[test]
fn enums_written_in_declarations_match_both_references() {
    let needs_both =
        "the run compares the names of an enum a declaration writes with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let cases = cases_of(&[
        "de_a",
        "de_b",
        "de_c",
        "$bits(de_a)",
        "$bits(de_v)",
        "de_d0",
        "de_d1",
        "de_e",
        "$size(de_arr)",
        "de_f",
        "de_g",
        "$bits(de_f)",
        "de_h",
        "de_i",
        "de_k0",
        "de_k1",
        "de_n0",
        "de_n1",
        "$bits(de_n1)",
        "$bits(de_net)",
        "de_u",
        "de_v2",
        "int'(de_par)",
        "$bits(de_par)",
        "de_x",
        "de_y",
        "de_r",
        "de_s",
        "int'(de_ret())",
        "$bits(de_ret())",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "declared-enums");
    let source = module(&DECLARED_ENUMS, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "declared_enums", &source)),
        ("verilator", run_verilator(&dir, "declared_enums", &source)),
    ] {
        let (found, count) = compare(name, &DECLARED_ENUMS, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of the names of an enum a declaration writes, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The cases of the texts, numbered in order.
fn cases_of(texts: &[&str]) -> Vec<Case> {
    texts
        .iter()
        .enumerate()
        .map(|(id, &text)| Case {
            id,
            text: text.to_owned(),
        })
        .collect()
}

/// Names that one scope of a constant function does not declare twice: a
/// port the body declares without a type and the declaration that gives it
/// its type (IEEE 1364-2005 §10.3.1), the name of the function as a local,
/// a block, each arm of a branch, a loop variable and the variable of a
/// `foreach` declaring their names afresh, and an argument beside a
/// variable of the module. Both references read these forms alike.
const NAMES_ANEW: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "function integer na_fact; input n; integer n; \
        begin if (n <= 1) na_fact = 1; else na_fact = n * na_fact(n - 1); end endfunction \
        function integer na_ports; input n, m; integer n; integer m; na_ports = n * 10 + m; \
        endfunction \
        function automatic integer na_range; input [7:0] a, n; reg [7:0] n; na_range = a + n; endfunction \
        function automatic integer na_signed; input signed n; reg signed n; na_signed = n; endfunction \
        function automatic integer na_integer; input signed n; integer n; na_integer = n; endfunction \
        function automatic int na_own(); int na_own = 2; return na_own; endfunction \
        function automatic int na_block(); int x = 1; begin int x = 2; x = x + 1; end return x; \
        endfunction \
        function automatic int na_arms(); int x; if (1) begin int x; x = 2; end else begin int x; \
        x = 3; end return x; endfunction \
        function automatic int na_loop(); int i = 5; for (int i = 0; i < 2; i++) i = 1; return i; \
        endfunction \
        function automatic int na_foreach(); int s = 3; int q[2]; q[0] = 1; q[1] = 2; \
        foreach (q[s]) s += q[s]; return s; endfunction \
        int x; function automatic int na_arg(input int x); return x + 1; endfunction \
        localparam int na_scope = na_arg(4);",
    functions: "",
};

#[test]
fn names_declared_afresh_in_a_function_match_both_references() {
    let needs_both = "the run compares names a scope of a constant function does not declare twice with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let cases = cases_of(&[
        "na_fact(5)",
        "na_fact(0)",
        "na_ports(1, 2)",
        "na_range(1, 7)",
        "na_signed(1)",
        "na_integer(7)",
        "na_own()",
        "na_block()",
        "na_arms()",
        "na_loop()",
        "na_foreach()",
        "na_scope",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "names-anew");
    let source = module(&NAMES_ANEW, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "names_anew", &source)),
        ("verilator", run_verilator(&dir, "names_anew", &source)),
    ] {
        let (found, count) = compare(name, &NAMES_ANEW, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of names a scope does not declare twice, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// The ports of a module's header in parameter initializers (IEEE
/// 1364-2005 §12.3.3; IEEE 1800-2017 §6.19, §23.2.2): the names of an enum
/// written as a port's type are constants of the enum's type in the module,
/// and the type of a port answers `$bits` and the array query functions.
/// Both references read them alike. Neither reads a method of an enum
/// called on one of its names in a constant expression, as `A.next()`, and
/// Icarus Verilog 13.0 stops on an assertion there.
const PORT_TYPES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam integer W = 2 * $bits(y);",
    functions: "function automatic integer width(); width = W; endfunction
        function automatic logic [7:0] seven(); return W - 1; endfunction",
};

/// The header the cases of the ports read.
const PORT_HEADER: &str = "input enum { A, B = 5, C } p, input logic [width()-1:0] d, \
    input logic [3:0][2:0] m, input byte n = seven(), output logic [3:0] y, wire b, c, \
    output logic [7:0] z, tri e, f";

#[test]
fn ports_of_a_header_match_both_references() {
    let needs_both = "the run compares the ports of a module's header with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let cases = cases_of(&[
        "A",
        "B",
        "C",
        "$bits(p)",
        "$size(d)",
        "$left(d)",
        "$right(d)",
        "$high(d)",
        "$low(d)",
        "$bits(m)",
        "$bits(n)",
        "$bits(B)",
        "B == 5",
        "C == 6",
        "$bits(y)",
        "$bits(b)",
        "$bits(c)",
        "$bits(z)",
        "$bits(e)",
        "$bits(f)",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "ports");
    let source = module_with_ports(PORT_HEADER, &PORT_TYPES, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "ports", &source)),
        ("verilator", run_verilator(&dir, "ports", &source)),
    ] {
        let (found, count) = compare(name, &PORT_TYPES, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of the ports of a module's header, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// The module of the cases of a header's parameters, with nothing of its own.
const PARAMETER_TYPES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "",
    functions: "",
};

/// The parameters of a module's `#( ... )` list (IEEE 1364-2005 §12.2.1,
/// §3.11; IEEE 1800-2017 §A.1.3.1, §6.20.2, §6.20.3): an untyped parameter,
/// typed parameters that read it, a `localparam`, a type parameter whose
/// type a port takes, integer atom types, a signing, a packed range and a
/// name alone after a ranged declaration, each where the instance leaves it
/// its default value.
const PARAMETERS: &str = "parameter W = 8, parameter int N = W + 1, localparam int L = W * 2, \
    parameter type T = logic [3:0], parameter int K = 3, parameter integer I = -7, \
    parameter signed [3:0] S = -1, parameter bit [3:0] B = 3, parameter logic [7:0] V = 8'hA5, \
    parameter int unsigned U = -1, parameter [3:0] F = 4'hB, G = 9, \
    parameter signed [7:0] H = -4'd3, J = 8'd9";

/// The ports of that header, whose ranges read its parameters.
const PARAMETER_PORTS: &str = "input logic [W-1:0] a, output T y, input logic [N-1:0] b";

/// The parameters of a header that the ports then read by type and by
/// range. Both references read them alike. An untyped parameter whose
/// default is a sum or a product is left to the Verilator run: Icarus
/// Verilog 13.0 keeps the carry of the operation past the width of Table
/// 5-22, as the record of disagreements says.
#[test]
fn parameter_ports_of_a_header_match_both_references() {
    let needs_both = "the run compares the parameters of a module's header with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let cases = cases_of(&[
        "W", "N", "L", "K", "I", "S", "$bits(B)", "$bits(V)", "V", "U", "$bits(U)", "F",
        "$bits(F)", "G", "$bits(G)", "H", "J", "$bits(J)", "$bits(a)", "$bits(y)", "$bits(b)",
        "T'(8'h5)",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "parameters");
    let source = module_with_header(PARAMETERS, PARAMETER_PORTS, &PARAMETER_TYPES, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "parameters", &source)),
        ("verilator", run_verilator(&dir, "parameters", &source)),
    ] {
        let (found, count) = compare(name, &PARAMETER_TYPES, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of the parameters of a module's header, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// Compare the strings themselves for built-in types and the result of an
/// alias query for a type whose printed spelling differs between tools (§20.6.1).
#[test]
fn typename_queries_match_verilator() {
    if !have_reference("verilator", "compare constant $typename queries") {
        return;
    }
    let declarations = "typedef logic [3:0] word_t; word_t word_var; int unsigned idx; \
                        string q[$]; function automatic byte f(); return $random; endfunction";
    let mut body = declarations.to_owned();
    let queries = [
        "$typename(integer)",
        "$typename(idx)",
        "$typename(q[idx])",
        "$typename(word_var[idx])",
        "$typename(f())",
        "$typename($typename(q))",
        r#"($typename(word_t) == $typename(word_var)) ? "same" : "different""#,
    ];
    for (id, query) in queries.iter().enumerate() {
        body.push_str(&format!("\nlocalparam string P{id} = {query};"));
    }
    let scope = typing_common::scope_of_sv(&body);
    let mut source = format!("module top; {body}\ninitial begin\n");
    let mut expected = BTreeMap::new();
    for (id, query) in queries.iter().enumerate() {
        let Value::Str(bytes) = typing_common::eval_sv(&scope, &format!("P{id}")) else {
            panic!("{query}")
        };
        expected.insert(id, String::from_utf8(bytes).unwrap());
        source.push_str(&format!("$display(\"{id} %s\", P{id});\n"));
    }
    source.push_str("$finish; end endmodule\n");
    let dir = Scratch::new("iapyx-typing-differential", "typename");
    assert_eq!(
        parse_output(&run_verilator(&dir, "typename", &source)),
        expected
    );
}

/// A parameter port with neither a type nor a default value (IEEE 1800-2017
/// §A.1.3.1, §6.20.1) has the type and the value of the override an instance
/// gives it: both references print the same five values, and the elaborator
/// reads the same. An instance that gives it none is refused by both
/// references and by the elaborator, while the flat scope declares the name
/// and reports each read of it.
#[test]
fn parameter_ports_without_a_type_or_a_default_match_both_references() {
    use iapyx::design::{Const, Found, ObjKind};
    use iapyx::elab::{elaborate, SourceFile};

    let task = "compare a parameter port with neither a type nor a default value with a reference";
    let have_iverilog = have_reference("iverilog", task);
    let have_verilator = have_reference("verilator", task);
    if !have_iverilog && !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "parameter-without-default");
    let module = "module m #(parameter U, parameter W = U + 1, parameter int B = $bits(U), \
                 parameter signed S, parameter int SW = $bits(S)) \
                 (output int o, output int w, output int b, output int s, output int sw);\n  \
                 assign o = U; assign w = W; assign b = B; assign s = S; assign sw = SW;\nendmodule\n";
    let display = "  initial $display(\"%0d %0d %0d %0d %0d\", o, w, b, s, sw);\n";
    // Instantiated without an override: each reference refuses the instance.
    let refused = format!(
        "{module}module top;\n  int o, w, b, s, sw;\n  \
         m u (.o(o), .w(w), .b(b), .s(s), .sw(sw));\n{display}endmodule\n"
    );
    let file = dir.path().join("without_default.sv");
    std::fs::write(&file, &refused).unwrap();
    let mut refused_by = 0;
    if have_iverilog {
        let built = std::process::Command::new("iverilog")
            .args(["-g2012", "-o", "without_default"])
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run iverilog");
        let said = String::from_utf8_lossy(&built.stderr);
        assert!(
            !built.status.success() && said.contains("Missing value for parameter `U`."),
            "Icarus Verilog reads an instance that gives `U` no value:\n{said}"
        );
        refused_by += 1;
    }
    if have_verilator {
        let built = std::process::Command::new("verilator")
            .args([
                "--lint-only",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(dir.path().join("without_default_obj"))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let said = String::from_utf8_lossy(&built.stderr);
        assert!(
            !built.status.success()
                && said.contains("Parameter without default value is never given value")
                && said.contains("variable isn't const: 'U'"),
            "Verilator reads an instance that gives `U` no value:\n{said}"
        );
        refused_by += 1;
    }
    // The flat scope declares the name and reports each read of it; the
    // elaborator reports the instance that gives the parameter no value.
    let parse = Language::SystemVerilog.parse(&refused);
    let (_, diagnostics) = typing_common::header_reporting_of(&parse);
    let errors = diagnostics.errors();
    assert_eq!(errors.len(), 3, "{diagnostics:?}");
    for (at, read) in [("U + 1", "U"), ("$bits(U)", "U"), ("$bits(S)", "S")] {
        assert!(
            errors.iter().any(|error| error.range.start.as_usize()
                == refused.rfind(at).unwrap() + at.find(read).unwrap()),
            "{at}: {diagnostics:?}"
        );
    }
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{diagnostics:?}"
    );
    let found = elaborate(
        vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&refused),
        )],
        None,
    );
    let missing = |name: &str| {
        format!(
            "top.sv:6:5: error: parameter `{name}` has no value: `u` gives no override and the \
             declaration has no default"
        )
    };
    assert_eq!(
        found.render().trim(),
        format!("{}\n{}", missing("U"), missing("S"))
    );

    // Instantiated with an override: the parameter takes its type and its
    // value from it, in each reference and in the elaborator.
    let overridden = format!(
        "{module}module top;\n  int o, w, b, s, sw;\n  \
         m #(.U(4), .S(8'sd5)) u (.o(o), .w(w), .b(b), .s(s), .sw(sw));\n{display}endmodule\n"
    );
    for (name, output) in [
        (
            "iverilog",
            have_iverilog.then(|| run_iverilog(&dir, "with_default", &overridden)),
        ),
        (
            "verilator",
            have_verilator.then(|| run_verilator(&dir, "with_default", &overridden)),
        ),
    ] {
        let Some(output) = output else { continue };
        let printed: Vec<&str> = output
            .lines()
            .next()
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        assert_eq!(printed, ["4", "5", "32", "5", "8"], "{name}: {output}");
    }
    let found = elaborate(
        vec![SourceFile::new(
            "top.sv",
            Language::SystemVerilog.parse(&overridden),
        )],
        None,
    );
    assert!(!found.has_errors(), "{}", found.render());
    for (name, expected) in [("U", 4), ("W", 5), ("B", 32), ("S", 5), ("SW", 8)] {
        let Some(Found::Object(id)) = found.design.find(&format!("top.u.{name}")) else {
            panic!("no parameter `top.u.{name}`")
        };
        let ObjKind::Param {
            value: Some(Const::Int { value, .. }),
            ..
        } = &found.design.object(id).kind
        else {
            panic!("`top.u.{name}` has no value")
        };
        assert_eq!(value.to_u128(), Some(expected), "{name}");
    }
    eprintln!("{refused_by} references refuse the instance without an override");
}

/// Empty braces that no unpacked array takes (IEEE 1800-2017 §10.10,
/// §11.4.12; Annex A.8.1, footnote 35) are refused by this crate at the
/// braces, as each reference that refuses the program does: Icarus Verilog
/// 13.0 with `Concatenation/replication may not have zero width in this
/// context`, Verilator 5.054 with `empty queue ('{}')`. The references
/// disagree on `$bits({})`, which Icarus Verilog reads as 0 and Verilator
/// refuses; the braces have no self-determined type (§10.10.2), so no width
/// is theirs, and this crate refuses them with Verilator.
/// `docs/typing-coverage.md` records the disagreement.
#[test]
fn empty_braces_no_unpacked_array_takes_are_refused_as_the_references_refuse_them() {
    use iapyx::elab::{elaborate, SourceFile};

    let task = "compare empty braces that no unpacked array takes with a reference";
    let have_iverilog = have_reference("iverilog", task);
    let have_verilator = have_reference("verilator", task);
    if !have_iverilog && !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "empty-braces");
    let zero_width = "Concatenation/replication may not have zero width in this context.";
    let assigned = "empty queue ('{}') in this assign context";
    let elsewhere = "empty queue ('{}') in this context";
    let function = |body: &str| {
        format!(
            "  function automatic int f();\n    int x;\n    {body}\n  endfunction\n  \
             localparam int P = f();\n  initial $display(\"P = %0d\", P);\n"
        )
    };
    // The body of `top`, where this crate reports the braces, whether
    // Icarus Verilog refuses the program, and the words of Verilator.
    let rows = [
        (
            "initializer",
            "  int z = {};\n".to_owned(),
            (2, 11),
            true,
            assigned,
        ),
        (
            "assignment",
            function("x = {};\n    return x + 1;"),
            (4, 9),
            true,
            assigned,
        ),
        (
            "bits",
            function("return $bits({});"),
            (4, 18),
            false,
            elsewhere,
        ),
        (
            "vector",
            "  logic [7:0] z = {};\n".to_owned(),
            (2, 19),
            true,
            assigned,
        ),
        (
            "operand",
            function("return {1'b1, {}};"),
            (4, 19),
            true,
            elsewhere,
        ),
    ];
    let (mut refused, mut read) = (0, 0);
    for (name, body, (line, column), icarus_refuses, verilator_says) in &rows {
        let source = format!("module top;\n{body}endmodule\n");
        let file = dir.path().join(format!("{name}.sv"));
        std::fs::write(&file, &source).unwrap();
        if have_iverilog && *icarus_refuses {
            let built = std::process::Command::new("iverilog")
                .args(["-g2012", "-o"])
                .arg(dir.path().join(format!("{name}.vvp")))
                .arg(&file)
                .current_dir(dir.path())
                .output()
                .expect("run iverilog");
            let said = String::from_utf8_lossy(&built.stderr);
            assert!(
                !built.status.success() && said.contains(zero_width),
                "{name}: Icarus Verilog reads the program or refuses it otherwise:\n{said}"
            );
            refused += 1;
        } else if have_iverilog {
            // The one program Icarus Verilog reads: the braces are of no
            // bits to it.
            let printed = run_iverilog(&dir, name, &source);
            assert_eq!(printed.trim(), "P = 0", "{name}");
            read += 1;
        }
        if have_verilator {
            let built = std::process::Command::new("verilator")
                .args([
                    "--lint-only",
                    "-Wno-fatal",
                    "-Wno-lint",
                    "-Wno-style",
                    "--Mdir",
                ])
                .arg(dir.path().join(format!("{name}_obj")))
                .arg(&file)
                .current_dir(dir.path())
                .output()
                .expect("run verilator");
            let said = String::from_utf8_lossy(&built.stderr);
            assert!(
                !built.status.success() && said.contains(verilator_says),
                "{name}: Verilator reads the program or refuses it otherwise:\n{said}"
            );
            refused += 1;
        }
        // This crate: the program parses, and elaboration reports the one
        // error of the design at the braces.
        let parse = Language::SystemVerilog.parse(&source);
        assert!(parse.is_ok(), "{name}: {}", parse.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parse)], None);
        assert_eq!(
            found.render(),
            format!(
                "top.sv:{line}:{column}: error: `{{}}` is an empty unpacked array concatenation, \
                 which only an assignment to an unpacked array takes: a vector or a string \
                 concatenation has at least one operand\n"
            ),
            "{name}"
        );
    }
    eprintln!(
        "{} programs with empty braces no unpacked array takes: {refused} refusals by a \
         reference, {read} read by Icarus Verilog",
        rows.len()
    );
}

/// An inline enum in a type parameter default introduces its names in
/// the module scope (IEEE 1800-2017 §6.19).
#[test]
fn parameter_ports_enum_defaults_match_both_references() {
    let needs_both = "the run compares enumerators of a type parameter with both references";
    if !have_reference("iverilog", needs_both) || !have_reference("verilator", needs_both) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: "",
    };
    let cases = cases_of(&["A", "B", "W"]);
    let dir = Scratch::new("iapyx-typing-differential", "enum_parameter_defaults");
    let source = module_with_header(
        "parameter type T = enum { A = 3, B }, parameter int W = B",
        "",
        &fixture,
        &cases,
    );
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "enum_defaults", &source)),
        ("verilator", run_verilator(&dir, "enum_defaults", &source)),
    ] {
        let (mismatches, comparisons) = compare(name, &fixture, &cases, &source, &output, true);
        assert_eq!(comparisons, cases.len());
        assert!(mismatches.is_empty(), "{name}: {mismatches:?}");
    }
}

/// Both time literals belong to the same time scope (§3.14.2, §5.8).
/// Without a timescale directive Icarus Verilog 13.0 gives W=0, V=2000,
/// while Verilator 5.054 gives W=V=2000.
#[test]
fn parameter_ports_use_module_timeunit_like_verilator() {
    let needs_verilator = "the run compares time literals of a module's header with Verilator";
    if !have_reference("verilator", needs_verilator) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "timeunit 1ps; timeprecision 1ps; localparam time V = 2ns;",
        functions: "",
    };
    let cases = cases_of(&["W", "V"]);
    let dir = Scratch::new("iapyx-typing-differential", "parameter_timeunit");
    let source = module_with_header("parameter time W = 2ns", "", &fixture, &cases);
    let source = source.strip_prefix("`timescale 1ns/1ps\n").unwrap();
    let output = run_verilator(&dir, "parameter_timeunit", source);
    let (mismatches, comparisons) = compare("verilator", &fixture, &cases, source, &output, true);
    assert_eq!(comparisons, cases.len());
    assert!(mismatches.is_empty(), "{mismatches:?}");
}

/// `timeprecision` before `timeunit` leaves the precision the first gave
/// (IEEE 1800-2017 §3.14.2), as Icarus Verilog 13.0 and Verilator read it: a
/// time literal of a quarter of the unit keeps its value.
#[test]
fn a_timeunit_after_a_timeprecision_keeps_the_precision_like_the_references() {
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "timeprecision 1ps; timeunit 1us; localparam real P = 250ns;",
        functions: "",
    };
    compare_at_runtime(
        &["iverilog", "verilator"],
        "timeprecision-first",
        "a time literal after a timeprecision and a timeunit",
        &fixture,
        &cases_of(&["$rtoi(P * 100)"]),
    );
}

/// Unpacked array and struct parameters of a header, a name continuing a
/// typed declaration, an enum written as a parameter's type and an untyped
/// parameter whose default sums (IEEE 1800-2017 §6.19, §6.20.2, §A.1.3.1).
/// Icarus Verilog 13.0 reports `sorry: unpacked array parameters are not
/// supported yet` and `sorry: Unpacked structs not supported.`, so Verilator
/// 5.054 is the one reference. Neither reads a method of an enum on one of
/// its names in a constant expression, as `AB.num()`.
#[test]
fn aggregate_parameter_ports_of_a_header_match_verilator() {
    let needs_verilator =
        "the run compares aggregate parameters of a module's header with Verilator";
    if !have_reference("verilator", needs_verilator) {
        return;
    }
    let cases = cases_of(&[
        "AV[1]",
        "$bits(AV)",
        "AS.a",
        "AS2.b",
        "$bits(AS)",
        "AL[0]",
        "AM[1]",
        "$bits(AL)",
        "AE",
        "AF",
        "AB + AC",
        "N",
        "$bits(N)",
        "L",
        "$bits(L)",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "aggregate_parameters");
    let source = module_with_header(AGGREGATE_PARAMETERS, "", &PARAMETER_TYPES, &cases);
    let output = run_verilator(&dir, "aggregate_parameters", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &PARAMETER_TYPES,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of aggregate parameters of a module's header with Verilator, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// The aggregate and enum parameters of a header (IEEE 1800-2017 §6.19,
/// §6.20.2, §A.1.3.1).
const AGGREGATE_PARAMETERS: &str = "parameter W = 8, N = W + 1, L = W * 2, \
    parameter logic [7:0] AV[2] = '{8'h01, 8'h23}, \
    parameter struct { int a; byte b; } AS = '{1, 2}, AS2 = '{3, 4}, \
    parameter byte AL[2] = '{5, 6}, AM[2] = AL, \
    parameter enum { AA = 3, AB = 5, AC } AE = AB, AF = AC";

/// The assignment patterns for a packed value that both references read
/// (IEEE 1800-2017 §10.9): a positional pattern for a packed struct, one
/// value per member, and for a vector, one value per bit. Icarus Verilog
/// 13.0 reads neither a replication nor a keyed pattern, and no member of
/// a struct parameter in a constant expression.
const PACKED_POSITIONAL: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct packed { logic [3:0] a; logic [3:0] b; } pp_t; \
        localparam pp_t P = '{4'h1, 4'h2}; localparam pp_t Q = '{4'hF, 4'h0}; \
        typedef struct packed { bit [7:0] hi; byte lo; } pq_t; localparam pq_t T = '{8'hAB, -1}; \
        typedef struct packed signed { logic [3:0] a; logic [3:0] b; } pr_t; localparam pr_t R = '{4'hF, 4'hE}; \
        localparam logic [3:0] V = '{1'b1, 1'b0, 1'b1, 1'b1}; localparam logic [0:3] U = '{1'b1, 1'b0, 1'b1, 1'b1}; \
        typedef struct packed { pp_t inner; logic [3:0] q; } pn_t; localparam pn_t N = '{'{4'h3, 4'h4}, 4'h5};",
    functions: "",
};

#[test]
fn packed_positional_patterns_match_both_references() {
    let needs_both = "the run compares positional assignment patterns for packed structs and vectors with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let cases = cases_of(&["P", "Q", "T", "R", "R < 0", "V", "V[3]", "V[2]", "N"]);
    let dir = Scratch::new("iapyx-typing-differential", "packed-positional");
    let source = module(&PACKED_POSITIONAL, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "packed_positional", &source)),
        (
            "verilator",
            run_verilator(&dir, "packed_positional", &source),
        ),
    ] {
        let (found, count) = compare(name, &PACKED_POSITIONAL, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of positional patterns for packed values, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// A positional pattern for a vector of an ascending range gives the first
/// value to the left bound, as to the first element of an unpacked array
/// (IEEE 1800-2017 §10.9, §7.4.1). Icarus Verilog 13.0 reads it so;
/// Verilator 5.054 gives the first value to the right bound, so its
/// `1101` for `'{1'b1, 1'b0, 1'b1, 1'b1}` is not compared.
#[test]
fn ascending_vector_patterns_match_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "Verilator 5.054 places the values of a pattern for an ascending range from its right bound",
    ) {
        return;
    }
    let cases = cases_of(&["U", "U[0]", "U[1]", "U[3]"]);
    let dir = Scratch::new("iapyx-typing-differential", "packed-ascending");
    let source = module(&PACKED_POSITIONAL, &cases);
    let output = run_iverilog(&dir, "packed_ascending", &source);
    let (mismatches, count) = compare(
        "iverilog",
        &PACKED_POSITIONAL,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{count} comparisons of patterns for a vector of an ascending range, {} mismatches",
        mismatches.len()
    );
    assert_eq!(count, cases.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn explicitly_typed_assignment_patterns_against_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog does not parse explicitly typed patterns",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct packed { logic [3:0] a, b; } pair_t;
            typedef byte row_t[2];
            typedef logic [0:3] ascending_t;
            localparam V = ascending_t'{1'b1, 1'b0, 1'b0, 1'b0};
            localparam P = pair_t'{b: 4'hc, a: 4'h3};
            localparam pair_t FIELDS = P;
            row_t row;
            localparam row_t R = type(row)'{1, -2};
            localparam int WIDE = byte'{default: 1'b1};",
        functions: "function automatic int sum(input row_t r); return r[0] + r[1]; endfunction",
    };
    let cases = cases_of(&[
        "P",
        "FIELDS.a",
        "FIELDS.b",
        "R[1]",
        "sum(row_t'{7, 8})",
        "V[0]",
        "$left(V)",
        "WIDE",
    ]);
    let source = module(&fixture, &cases);
    let dir = Scratch::new("iapyx-typing-differential", "typed-patterns");
    let output = run_verilator(&dir, "typed_patterns", &source);
    let (widened, common) = cases.split_last().unwrap();
    let (left, common) = common.split_last().unwrap();
    let (mismatches, count) = compare("verilator", &fixture, common, &source, &output, true);
    assert_eq!(count, common.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));

    // The prefix supplies the range and signing (§6.20.2, §10.9).
    // Verilator 5.054 reports a descending range and zero-extends the byte.
    let seen = parse_output(&output);
    assert_eq!(
        seen[&left.id],
        format!("32 0 {0:032b} 12 {0:012b} 20 {0:020b}", 3)
    );
    assert_eq!(
        seen[&widened.id],
        format!("32 0 {0:032b} 12 {0:012b} 20 {0:020b}", 255)
    );
    let (scope, _, _) = read_module(&source, fixture.language);
    assert_eq!(
        scope
            .get(&format!("R{}", left.id))
            .unwrap()
            .value()
            .unwrap()
            .to_i128(),
        Some(0)
    );
    assert_eq!(
        scope.get("WIDE").unwrap().value().unwrap().to_i128(),
        Some(-1)
    );
}

/// A function body that writes through an assignment pattern after its
/// type (IEEE 1800-2017 §10.9, Annex A.6.7.1): each member takes the element
/// at its position. Verilator 5.054 runs the bodies at run time and this
/// crate reads them as constant functions. Icarus Verilog 13.0 parses no
/// pattern target ([`iverilog_reads_no_pattern_target`]).
const PATTERN_TARGETS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations:
        "typedef int pt_t[2]; typedef logic [1:0] bits_t; typedef logic [1:0][3:0] rows_t;",
    functions: "function automatic int pt_forward(); int a, b; int c[2] = '{3, 4}; \
                pt_t'{a, b} = c; return 10*a+b; endfunction \
                function automatic int pt_reverse(); int a, b; int c[2] = '{3, 4}; \
                pt_t'{b, a} = c; return 10*a+b; endfunction \
                function automatic int pt_context(); int a, b; \
                pt_t'{a, b} = '{3, 4}; return 10*a+b; endfunction \
                function automatic int pt_arguments(input int x, input int y); int a, b; int c[2]; \
                c[0] = x; c[1] = y; pt_t'{b, a} = c; return 10*a+b; endfunction \
                function automatic int pt_elements(); int r[2]; int c[2] = '{3, 4}; \
                pt_t'{r[1], r[0]} = c; return 10*r[0]+r[1]; endfunction \
                function automatic int pt_conditional(); logic x, y; \
                bits_t'{x, y} = 1 ? '{1'b1, 1'b0} : '{1'b0, 1'b1}; return 10*x+y; endfunction \
                function automatic int pt_fill(); logic [3:0] x, y; \
                rows_t'{x, y} = '1; return 16*x+y; endfunction \
                function automatic int pt_choose_fill(input bit s); logic [3:0] x, y; \
                rows_t'{x, y} = s ? '1 : '0; return 16*x+y; endfunction \
                function automatic int pt_byte(); byte v; bit a, b, c, d, e, f, g, h; \
                v = 8'h96; byte'{a, b, c, d, e, f, g, h} = v; \
                return {a, b, c, d, e, f, g, h}; endfunction",
};

#[test]
fn typed_pattern_targets_match_verilator_at_runtime() {
    let cases = cases_of(&[
        "pt_forward()",
        "pt_reverse()",
        "pt_context()",
        "pt_arguments(3, 4)",
        "pt_arguments(7, 2)",
        "pt_elements()",
        "pt_forward() - pt_reverse()",
        "pt_conditional()",
        "pt_fill()",
        "pt_choose_fill(1)",
        "pt_choose_fill(0)",
        "pt_byte()",
    ]);
    // The two orders of the targets give 34 and 43 here, whatever a
    // reference prints.
    let (scope, expressions, _) =
        read_module(&module(&PATTERN_TARGETS, &cases), PATTERN_TARGETS.language);
    for (case, expected) in cases
        .iter()
        .zip([34, 43, 34, 43, 27, 43, -9, 10, 255, 255, 0, 0x96])
    {
        let mut diagnostics = Diagnostics::new();
        let value = Evaluator::new(&scope, &mut diagnostics).evaluate(&expressions[&case.id], None);
        assert_eq!(
            value.and_then(|value| value.to_i128()),
            Some(expected),
            "{}: {diagnostics:?}",
            case.text
        );
    }
    compare_at_runtime(
        &["verilator"],
        "pattern-targets",
        "calls that write through an assignment pattern after its type",
        &PATTERN_TARGETS,
        &cases,
    );
}

/// Where Verilator 5.054 parts from IEEE 1800-2017 §10.9 on a pattern
/// target, pinned as it reads each:
///
/// - a pattern without a type, `'{a, b} = c;`, is refused as unsupported,
///   where §10.9 makes it one side of an assignment whose other side has a
///   type of its own; this crate reads 34 and 43 for the two orders;
/// - `pt_t'{b, a} = '{a, b};` is run member by member, each read after the
///   write before it, and gives 33 for `a = 3` and `b = 4`; the right-hand
///   side is a value before the assignment writes (§10.4.1, §10.9), so this
///   crate swaps the two and gives 43;
/// - a `byte` member that takes an `int` element is read with a width
///   warning alone, where §10.9 requires of a member as many bits as its
///   element has; this crate reports the member.
#[test]
fn verilator_parts_from_the_standard_on_a_pattern_target() {
    if !have_reference("verilator", "pin how it reads a pattern target") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "pattern-target-parts");
    let module_of = |body: &str, call: &str| {
        format!(
            "module m;\ntypedef int pt_t[2];\n{body}\n\
             initial begin $display(\"%0d\", {call}); $finish; end\nendmodule\n"
        )
    };
    let own = |body: &str| {
        let source = format!(
            "module m;\ntypedef int pt_t[2];\n{body}\nlocalparam int R = f();\nendmodule\n"
        );
        let (scope, diagnostics) = typing_common::module_reporting_sv(&source);
        let value = scope
            .get("R")
            .and_then(|binding| binding.value())
            .and_then(|value| value.to_i128());
        (value, diagnostics)
    };
    let lint = |name: &str, source: &str| {
        let file = dir.path().join(format!("{name}.sv"));
        std::fs::write(&file, source).unwrap();
        std::process::Command::new("verilator")
            .args(["--lint-only", "-Wno-fatal", "-Wall"])
            .arg("--Mdir")
            .arg(dir.path().join(format!("{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator")
    };

    for (name, order, expected) in [("bare_forward", "a, b", 34), ("bare_reverse", "b, a", 43)] {
        let body = format!(
            "function automatic int f(); int a, b; int c[2] = '{{3, 4}}; \
             '{{{order}}} = c; return 10*a+b; endfunction"
        );
        let (value, diagnostics) = own(&body);
        assert_eq!(value, Some(expected), "{name}: {diagnostics:?}");
        let out = lint(name, &module_of(&body, "f()"));
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name}: Verilator reads it");
        assert!(
            stderr.contains("Assignment pattern member not underneath a supported construct"),
            "{name}: {stderr}"
        );
    }

    let swap = "function automatic int f(); int a, b; a = 3; b = 4; \
                pt_t'{b, a} = '{a, b}; return 10*a+b; endfunction";
    let (value, diagnostics) = own(swap);
    assert_eq!(value, Some(43), "{diagnostics:?}");
    let output = run_verilator(&dir, "pattern_target_swap", &module_of(swap, "f()"));
    assert_eq!(output.lines().next(), Some("33"), "{output}");

    let narrow = "function automatic int f(); int a; byte b; int c[2] = '{3, 4}; \
                  pt_t'{a, b} = c; return 10*a+b; endfunction";
    let (_, diagnostics) = own(narrow);
    let [error] = diagnostics.errors() else {
        panic!("{diagnostics:?}")
    };
    assert!(
        error.message.contains("`b` has 8 bits"),
        "{}",
        error.message
    );
    let out = lint("narrow_member", &module_of(narrow, "f()"));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stderr}");
    assert!(stderr.contains("WIDTHEXPAND"), "{stderr}");
}

/// Verilator 5.054 parses no assignment pattern as the target of a
/// continuous assignment, with its type or without, where IEEE 1800-2017
/// Annex A.8.5 gives `net_lvalue` the pattern (A.6.7.1
/// `assignment_pattern_net_lvalue`). This crate parses both.
#[test]
fn verilator_parses_no_pattern_target_of_a_continuous_assignment() {
    if !have_reference("verilator", "pin that it parses no pattern net target") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "pattern-net-target");
    for (name, target) in [("typed", "pt_t'{a, b}"), ("bare", "'{a, b}")] {
        let source = format!(
            "module m;\ntypedef logic [31:0] pt_t [2];\nwire [31:0] a, b;\nwire [31:0] c[2];\n\
             assign {target} = c;\nendmodule\n"
        );
        assert!(Language::SystemVerilog.parse(&source).is_ok(), "{name}");
        let file = dir.path().join(format!("net_{name}.sv"));
        std::fs::write(&file, &source).unwrap();
        let out = std::process::Command::new("verilator")
            .args(["--lint-only", "-Wno-fatal"])
            .arg("--Mdir")
            .arg(dir.path().join(format!("net_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name}: Verilator reads it");
        assert!(stderr.contains("syntax error"), "{name}: {stderr}");
    }
}

/// Icarus Verilog 13.0 parses no assignment pattern as a target (IEEE
/// 1800-2017 §10.9, Annex A.8.5): a blocking, a nonblocking and a
/// continuous assignment to one, with its type or without, are each a
/// syntax error, so it is no reference for what they write.
#[test]
fn iverilog_reads_no_pattern_target() {
    if !have_reference("iverilog", "pin that it parses no pattern target") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "pattern-target-iverilog");
    for (name, write) in [
        ("blocking_bare", "initial '{a, b} = c;"),
        ("blocking_typed", "initial pt_t'{a, b} = c;"),
        ("nonblocking_bare", "initial '{a, b} <= c;"),
        ("nonblocking_typed", "initial pt_t'{a, b} <= c;"),
        ("continuous_bare", "assign '{x, y} = z;"),
        ("continuous_typed", "assign pn_t'{x, y} = z;"),
    ] {
        let source = format!(
            "module m;\ntypedef int pt_t[2];\ntypedef logic [31:0] pn_t [2];\nint a, b;\n\
             int c[2];\nwire [31:0] x, y;\nwire [31:0] z[2];\n{write}\nendmodule\n"
        );
        assert!(Language::SystemVerilog.parse(&source).is_ok(), "{name}");
        let file = dir.path().join(format!("{name}.sv"));
        std::fs::write(&file, &source).unwrap();
        let out = std::process::Command::new("iverilog")
            .args(["-g2012", "-s", "m", "-o"])
            .arg(dir.path().join(format!("{name}.vvp")))
            .arg(&file)
            .output()
            .expect("run iverilog");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name}: Icarus Verilog reads it");
        assert!(stderr.contains("syntax error"), "{name}: {stderr}");
    }
}

/// A pattern in a branch of a conditional and in a corner of a
/// `min:typ:max` (IEEE 1800-2017 §10.8, §10.9), which the target of the
/// assignment-like context around it gives its type: in the value of a typed
/// constant, beside a branch that has a type of its own, in a nested
/// conditional, as the value of an entry of another pattern, for a struct
/// and for a vector, and in a function in an assignment, the initializer of
/// a local, an argument, a `return` and for a queue.
const BRANCH_PATTERNS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam int bp_w = 0; \
        localparam int bp_a[2] = 1 ? '{1, 2} : '{3, 4}; \
        localparam int bp_b[2] = bp_w ? '{1, 2} : '{3, 4}; \
        localparam int bp_c[2] = bp_w ? bp_a : '{5, 6}; \
        localparam int bp_d[2] = 1 ? ('{1, 2}) : (bp_w ? '{3, 4} : '{5, 6}); \
        localparam int bp_e[2][2] = '{'{1, 2}, 1 ? '{5, 6} : '{3, 4}}; \
        localparam int bp_m[2] = ('{1, 2} : '{3, 4} : '{5, 6}); \
        typedef struct { int a; int b; } bp_s_t; \
        localparam bp_s_t bp_s = bp_w ? '{a: 1, b: 2} : '{default: 9}; \
        localparam logic [1:0] bp_q = bp_w ? '{1'b1, 1'b0} : '{1'b0, 1'b1}; \
        typedef int bp_a_t[2];",
    functions: "function automatic int bp_assigned(input int c); int a[2]; \
        a = c ? '{1, 2} : '{3, 4}; return a[0] * 10 + a[1]; endfunction \
        function automatic int bp_initialized(input int c); int a[2] = c ? '{1, 2} : '{3, 4}; \
        return a[0] * 10 + a[1]; endfunction \
        function automatic int bp_sum(input int v[2]); return v[0] * 10 + v[1]; endfunction \
        function automatic bp_a_t bp_made(input int c); return c ? '{1, 2} : '{3, 4}; endfunction \
        function automatic int bp_returned(input int c); bp_a_t r = bp_made(c); \
        return r[0] * 10 + r[1]; endfunction \
        function automatic int bp_queue(input int c); int q[$]; q = c ? '{1, 2, 3} : '{7}; \
        return q.size() * 10 + q[0]; endfunction",
};

/// A pattern in a branch of a conditional or in a corner of a `min:typ:max`
/// takes the type of the target around it (IEEE 1800-2017 §10.8, §10.9),
/// and Verilator 5.054 reads each of [`BRANCH_PATTERNS`] as this crate
/// does, the constants where they are declared and the function bodies at
/// run time. Of a `min:typ:max` it reads the `typ` corner, as this crate
/// does by default. Icarus Verilog 13.0 reads no unpacked array parameter
/// (`sorry: unpacked array parameters are not supported yet`) and no
/// pattern in a branch (`sorry: I do not know how to elaborate assignment
/// patterns using old method`), so it is not asked. Every result has the
/// type `int` on its own.
#[test]
fn patterns_in_a_branch_or_a_corner_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare patterns in a branch of a conditional or a corner of a min:typ:max",
    ) {
        return;
    }
    let cases = cases_of(&[
        "bp_a[0] * 10 + bp_a[1]",
        "bp_b[0] * 10 + bp_b[1]",
        "bp_c[0] * 10 + bp_c[1]",
        "bp_d[0] * 10 + bp_d[1]",
        "bp_e[1][0] * 10 + bp_e[1][1]",
        "bp_m[0] * 10 + bp_m[1]",
        "bp_s.a * 10 + bp_s.b",
        "int'(bp_q)",
        "bp_assigned(1)",
        "bp_assigned(0)",
        "bp_initialized(1)",
        "bp_initialized(0)",
        "bp_sum(1 ? '{1, 2} : '{3, 4})",
        "bp_sum(bp_w ? '{1, 2} : '{3, 4})",
        "bp_returned(1)",
        "bp_returned(0)",
        "bp_queue(1)",
        "bp_queue(0)",
    ]);
    compare_at_runtime(
        &["verilator"],
        "branch-patterns",
        "values of patterns in a branch or a corner",
        &BRANCH_PATTERNS,
        &cases,
    );
    // The values themselves, so that an agreement on a wrong one would show.
    let scope = typing_common::scope_of_sv(&format!(
        "{} {}",
        BRANCH_PATTERNS.declarations, BRANCH_PATTERNS.functions
    ));
    let read: Vec<Option<i128>> = cases
        .iter()
        .map(|case| typing_common::eval_sv(&scope, &case.text).to_i128())
        .collect();
    let expected = [
        12, 34, 56, 12, 56, 34, 99, 1, 12, 34, 12, 34, 12, 34, 12, 34, 31, 17,
    ];
    assert_eq!(read, expected.map(Some));
}

/// Where Verilator 5.054 and the standard part on an assignment pattern.
/// A pattern has no self-determined type and stands as a side of an
/// assignment-like context (IEEE 1800-2017 §10.9), and §10.8 lists those
/// contexts and admits no other: an operand of `==` is none. This crate
/// reports the pattern there, one error of the language at the pattern;
/// Verilator gives it the type of the other operand and prints `1`. Icarus
/// Verilog 13.0 reads no unpacked array parameter, and is not asked.
#[test]
fn verilator_gives_a_pattern_beside_an_equality_the_type_of_the_other_operand() {
    if !have_reference("verilator", "pin what it makes of a pattern beside `==`") {
        return;
    }
    let items = "localparam int B[2] = '{1, 2};\nlocalparam bit P = (B == '{1, 2});";
    let dir = Scratch::new("iapyx-typing-differential", "pattern-equality");
    let output = run_verilator(
        &dir,
        "pattern_equality",
        &format!(
            "module m;\n{items}\ninitial begin $display(\"%0d\", P); $finish; end\nendmodule\n"
        ),
    );
    assert_eq!(output.lines().next().map(str::trim), Some("1"), "{output}");
    let source = format!("module m;\n{items}\nendmodule\n");
    let (_, diagnostics) = typing_common::module_reporting_sv(&source);
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{diagnostics:?}"
    );
    let [error] = diagnostics.errors() else {
        panic!("{diagnostics:?}");
    };
    assert!(
        error.message.contains("has no type of its own"),
        "{}",
        error.message
    );
    let (start, end) = error.range.as_usize();
    assert_eq!(&source[start..end], "'{1, 2}");
}

/// What Verilator 5.054 says of the text `items` make the body of a
/// module, read with `--lint-only`: `None` when it reads the module.
fn verilator_refusal(dir: &Scratch, name: &str, items: &str) -> Option<String> {
    let file = dir.path().join(format!("{name}.sv"));
    std::fs::write(&file, format!("module m;\n{items}\nendmodule\n")).unwrap();
    let out = std::process::Command::new("verilator")
        .args([
            "--lint-only",
            "-Wno-fatal",
            "-Wno-lint",
            "-Wno-style",
            "--Mdir",
        ])
        .arg(dir.path().join(format!("{name}_obj")))
        .arg(&file)
        .current_dir(dir.path())
        .output()
        .expect("run verilator");
    (!out.status.success()).then(|| String::from_utf8_lossy(&out.stderr).into_owned())
}

/// The one error this crate reports of the module `items` make the body
/// of, which reports nothing as unsupported: its words and the text it is
/// reported at.
fn one_pattern_error(name: &str, items: &str) -> (String, String) {
    let source = format!("module m;\n{items}\nendmodule\n");
    let (_, diagnostics) = typing_common::module_reporting_sv(&source);
    assert!(
        diagnostics.unsupported_constructs().is_empty(),
        "{name}: {diagnostics:?}"
    );
    let [error] = diagnostics.errors() else {
        panic!("{name}: {diagnostics:?}");
    };
    let (start, end) = error.range.as_usize();
    (error.message.clone(), source[start..end].to_owned())
}

/// An assignment pattern gives values to the elements of an array or to the
/// members of a structure (IEEE 1800-2017 §10.9.1, §10.9.2), and a union is
/// neither. Verilator 5.054 refuses a pattern for one, unpacked or packed,
/// positional, keyed by a member or by `default`, in a constant and in a
/// procedural assignment (`Assignment pattern cannot be used for union`),
/// and this crate reports each as one error of the language at the pattern,
/// and nothing as unsupported. What the reference says is matched by the
/// word `union` alone, its wording being its own. Icarus Verilog 13.0 reads
/// no unpacked union (`sorry: Unpacked structs not supported`) and no keyed
/// pattern, so it is not asked.
#[test]
fn verilator_refuses_an_assignment_pattern_for_a_union() {
    if !have_reference(
        "verilator",
        "compare what a pattern for a union is refused as",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "union-patterns");
    let unpacked = "typedef union { int a; bit b; } u_t;";
    let packed = "typedef union packed { logic [7:0] a; logic [7:0] b; } u_t;";
    let mut refused = 0;
    for (name, items, at) in [
        (
            "positional",
            format!("{unpacked} localparam u_t U = '{{1, 0}};"),
            "'{1, 0}",
        ),
        (
            "member",
            format!("{unpacked} localparam u_t U = '{{a: 5}};"),
            "'{a: 5}",
        ),
        (
            "packed_member",
            format!("{packed} localparam u_t U = '{{a: 8'd3}};"),
            "'{a: 8'd3}",
        ),
        (
            "packed_default",
            format!("{packed} localparam u_t U = '{{default: 8'd3}};"),
            "'{default: 8'd3}",
        ),
        (
            "packed_positional",
            format!("{packed} localparam u_t U = '{{8'd3, 8'd4}};"),
            "'{8'd3, 8'd4}",
        ),
        (
            "assigned",
            format!(
                "{unpacked} function automatic int f(); u_t v; v = '{{a: 5}}; return v.a; \
                 endfunction localparam int P = f();"
            ),
            "'{a: 5}",
        ),
    ] {
        let (message, reported) = one_pattern_error(name, &items);
        assert!(
            message.contains("constructs an array or a structure") && message.contains("union"),
            "{name}: {message}"
        );
        assert_eq!(reported, at, "{name}: {message}");
        let Some(said) = verilator_refusal(&dir, &format!("union_{name}"), &items) else {
            panic!("{name}: Verilator reads the pattern");
        };
        assert!(
            said.to_ascii_lowercase().contains("union"),
            "{name}: Verilator refuses the pattern for another reason:\n{said}"
        );
        refused += 1;
    }
    eprintln!("{refused} patterns for a union refused by Verilator and reported as errors here");
    assert_eq!(refused, 6);
}

/// Icarus Verilog 13.0 reads a positional assignment pattern for a packed
/// union as one for a structure of its members, and keeps the low bits of
/// what that makes: `'{8'd3, 8'd4}` for a union of two bytes is `4`, in 8
/// bits. IEEE 1800-2017 §10.9.1 and §10.9.2 give a pattern to an array and
/// to a structure alone, so this crate reports the pattern as an error, as
/// Verilator 5.054 does
/// (`verilator_refuses_an_assignment_pattern_for_a_union`).
#[test]
fn iverilog_reads_a_positional_pattern_for_a_packed_union_as_one_for_a_structure() {
    if !have_reference(
        "iverilog",
        "pin how it reads a positional pattern for a packed union",
    ) {
        return;
    }
    let items = "typedef union packed { logic [7:0] a; logic [7:0] b; } u_t; \
                 localparam u_t U = '{8'd3, 8'd4};";
    let (message, reported) = one_pattern_error("packed_positional", items);
    assert!(
        message.contains("constructs an array or a structure") && message.contains("union"),
        "{message}"
    );
    assert_eq!(reported, "'{8'd3, 8'd4}");
    let dir = Scratch::new("iapyx-typing-differential", "union-pattern-iverilog");
    let source = format!(
        "module top; {items} initial begin $display(\"%0d %0d\", $bits(U), U); $finish; end endmodule\n"
    );
    let output = run_iverilog(&dir, "packed_positional", &source);
    assert_eq!(output.lines().next(), Some("8 4"), "{output}");
}

/// An assignment pattern that no assignment-like context gives a type has
/// none (IEEE 1800-2017 §10.9, §10.8). Verilator 5.054 refuses one as the
/// value of a parameter written without a type, as an operand of `+`, as
/// the argument of `$bits`, as the operand of a cast and as the condition
/// of an `if`, each in its own words about an assignment pattern, and this
/// crate reports each as one error of the language at the pattern, and
/// nothing as unsupported. Where Verilator reads one, beside `==`, is in
/// `verilator_gives_a_pattern_beside_an_equality_the_type_of_the_other_operand`.
/// Icarus Verilog 13.0 stops on each with an internal fault (`sorry: I do
/// not know how to elaborate assignment patterns using old method`), or
/// reads `$bits` of one as 1, and is not asked.
#[test]
fn verilator_refuses_an_assignment_pattern_that_nothing_gives_a_type() {
    if !have_reference(
        "verilator",
        "compare what a pattern with no type from its context is refused as",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "untyped-patterns");
    let mut refused = 0;
    for (name, items, at) in [
        ("untyped", "localparam P = '{1, 2};", "'{1, 2}"),
        (
            "operand",
            "localparam [7:0] a = 1; localparam P = '{1, 2} + a;",
            "'{1, 2}",
        ),
        ("bits", "localparam int P = $bits('{1, 2});", "'{1, 2}"),
        (
            "cast",
            "typedef int a_t[2]; localparam a_t A = a_t'('{1, 2});",
            "'{1, 2}",
        ),
        (
            "condition",
            "function automatic int f(); if ('{1, 2}) return 1; return 0; endfunction \
             localparam int P = f();",
            "'{1, 2}",
        ),
    ] {
        let (message, reported) = one_pattern_error(name, items);
        assert!(
            message.contains("has no type of its own"),
            "{name}: {message}"
        );
        assert_eq!(reported, at, "{name}: {message}");
        let Some(said) = verilator_refusal(&dir, &format!("untyped_{name}"), items) else {
            panic!("{name}: Verilator reads the pattern");
        };
        assert!(
            said.to_ascii_lowercase().contains("assignment pattern"),
            "{name}: Verilator refuses the pattern for another reason:\n{said}"
        );
        refused += 1;
    }
    eprintln!(
        "{refused} patterns with no type from their context refused by Verilator and reported \
         as errors here"
    );
    assert_eq!(refused, 5);
}

/// The assignment patterns for a packed value that Verilator 5.054 alone
/// reads (IEEE 1800-2017 §10.9): a replication, a name key, a `default` and
/// an index key, a packed array, an integer atom type, and a pattern for a
/// packed member or element inside a pattern for an unpacked aggregate or
/// in a local of a constant function. Icarus Verilog 13.0 parses no keyed
/// pattern and no replication, and refuses an unpacked array parameter.
const PACKED_KEYED: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct packed { logic [3:0] a; logic [3:0] b; } pk_t; \
        localparam pk_t A = '{b: 4'h2, a: 4'h1}; localparam pk_t B = '{default: 4'h7}; \
        localparam pk_t C = '{a: 4'h3, default: 4'h1}; localparam pk_t D = '{2{4'h6}}; \
        localparam logic [3:0] V = '{3: 1'b1, default: 1'b0}; localparam logic [3:0] X = '{default: 1'b1}; \
        localparam bit [7:0] Y = '{2: 1'b1, 5: 1'b1, default: 1'b0}; localparam logic [7:0] Z = '{2{1'b1, 1'b0, 1'b0, 1'b1}}; \
        localparam int I = '{32{1'b1}}; localparam byte Z8 = '{8{1'b0}}; localparam shortint S = '{16{1'b1}}; \
        localparam longint L = '{64{1'b0}}; localparam integer G = '{32{1'b0}}; localparam time T = '{64{1'b1}}; \
        localparam logic [1:0][3:0] M = '{4'h1, 4'h2}; localparam int J = '{0: 1'b1, default: 1'b0}; \
        localparam int unsigned K = '{8{1'b1, 1'b0, 1'b1, 1'b0}}; \
        typedef struct packed { pk_t inner; logic [3:0] q; } pn_t; localparam pn_t N = '{'{4'h1, 4'h2}, 4'h3}; \
        localparam pk_t R[2] = '{'{4'h3, 4'h4}, '{4'h5, 4'h6}}; \
        typedef struct { pk_t p; int q; } po_t; localparam po_t O = '{'{4'h9, 4'hA}, 7}; \
        localparam logic [3:0] VV[2] = '{'{1'b1, 1'b0, 1'b1, 1'b0}, '{default: 1'b1}}; \
        localparam pk_t RS[2] = '{2{'{4'h1, 4'h2}}}; localparam pk_t RD[4] = '{2{8'h11, 8'h22}}; \
        localparam pk_t E[2] = '{default: '{4'h7, 4'h8}}; \
        typedef struct packed { logic [3:0] x; logic [3:0] y; } pc_t; \
        localparam pc_t RC[1:0] = '{'{4'h1, 4'h2}, '{4'h3, 4'h4}}; \
        typedef enum logic [1:0] { PE0, PE1 } pe_t; \
        typedef struct packed { pe_t c; logic [3:0] v; } pe_u_t; localparam pe_u_t F = '{PE1, 4'hA};",
    functions: "function automatic int pk_fn(); pk_t L = '{4'h5, 4'h6}; return L; endfunction \
        function automatic int pk_rep(); int K = '{32{1'b1}}; return K; endfunction \
        function automatic int pk_whole(); pk_t L; L = '{4'hB, 4'hC}; return L; endfunction",
};

#[test]
fn keyed_and_replicated_patterns_of_packed_values_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 parses no keyed pattern and no replication",
    ) {
        return;
    }
    let cases = cases_of(&[
        "A",
        "B",
        "C",
        "D",
        "V",
        "X",
        "Y",
        "Z",
        "I",
        "Z8",
        "S",
        "L",
        "G",
        "T",
        "M",
        "J",
        "K",
        "N",
        "N.inner.a",
        "R[0]",
        "R[1]",
        "R[1].a",
        "O.p",
        "O.p.b",
        "O.q",
        "RS[0]",
        "RS[1]",
        "RD[0]",
        "RD[3]",
        "E[1]",
        "RC[0]",
        "RC[1].x",
        "F",
        "F.c",
        "VV[0]",
        "VV[1]",
        "pk_fn()",
        "pk_rep()",
        "pk_whole()",
    ]);
    let dir = Scratch::new("iapyx-typing-differential", "packed-keyed");
    let source = module(&PACKED_KEYED, &cases);
    let output = run_verilator(&dir, "packed_keyed", &source);
    let (mismatches, count) = compare("verilator", &PACKED_KEYED, &cases, &source, &output, true);
    eprintln!(
        "{count} comparisons of keyed and replicated patterns for packed values, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert_eq!(count, cases.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The structure rules apply to each packed struct in an array (§6.11.1,
/// §10.9.1, §10.9.2). Verilator 5.054 converts the scalar to the whole
/// element. Both evaluators take a default of the struct's type as a whole.
#[test]
fn packed_struct_array_defaults_are_matched_member_by_member() {
    let declarations = "typedef struct packed { byte hi; byte lo; } pair_t;
        typedef struct packed { logic [3:0] h, l; } octet_t;
        localparam pair_t word = 16'h1234;
        localparam pair_t a[1] = '{default: 1};
        localparam pair_t b[2] = '{default: 8'h12, 0: 8'ha5};
        localparam pair_t c[1] = '{default: word};
        localparam octet_t d[2] = '{default: 8'ha5};";
    let scope = typing_common::scope_of_sv(declarations);
    for (expression, expected) in [
        ("a[0]", 0x0101),
        ("b[1]", 0x1212),
        ("c[0]", 0x1234),
        ("d[0]", 0x55),
    ] {
        let value = typing_common::eval_sv(&scope, expression);
        assert_eq!(value.to_i128(), Some(expected), "{expression}");
    }
    if have_reference(
        "verilator",
        "Icarus Verilog 13.0 rejects the unpacked array parameters",
    ) {
        let source = format!(
            "module top; {declarations}
             initial $display(\"%h %h %h %h\", a[0], b[1], c[0], d[0]); endmodule"
        );
        let dir = Scratch::new("iapyx-typing-differential", "packed-struct-defaults");
        let output = run_verilator(&dir, "packed_defaults", &source);
        assert_eq!(output.lines().next(), Some("0001 0012 1234 a5"));
    }
}

#[test]
fn size_casts_in_constant_functions_match_verilator() {
    if !have_reference(
        "verilator",
        "the run compares constant functions with a size cast of an argument with Verilator",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "sizecasts");
    let cases = size_cast_function_cases();
    let source = module(&SIZE_CAST_FUNCTIONS, &cases);
    let output = run_verilator(&dir, "sizecasts", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &SIZE_CAST_FUNCTIONS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of constant functions with a size cast, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// A size cast of a real operand, alone, compared and divided, in a
/// parameter initializer and in a constant function. IEEE 1800-2017 §6.24.1
/// casts an integral expression, and a real is none: Icarus Verilog 13.0
/// refuses the cast, `Cast base expression must be a vector type.`, and
/// Verilator 5.054 rounds the real to the nearest integer (IEEE 1364-2005
/// §4.8.2) and reads that integer signed. So only Verilator checks these
/// expressions, and `docs/typing-coverage.md` records the disagreement.
const SIZE_CASTS_OF_REALS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam real sr_negative = -0.5; localparam real sr_positive = 3.7;",
    functions: "function automatic integer sc_real_value(input real v); return 4'(v); endfunction \
                function automatic integer sc_real_negative(input real v); return 4'(v) < 0; endfunction \
                function automatic integer sc_real_half(input real v); return 4'(v) / 2; endfunction",
};

/// The size casts of a real of [`SIZE_CASTS_OF_REALS`].
fn size_cast_of_real_cases() -> Vec<Case> {
    [
        "4'(sr_negative)",
        "4'(sr_negative) < 0",
        "4'(sr_negative) / 2",
        "12'(sr_negative) < 0",
        "12'(sr_negative) / 2",
        "4'(sr_positive)",
        "4'(sr_positive) < 0",
        "4'(sr_positive) / 2",
        "4'(-0.5) < 0",
        "4'(0.5) / 2",
        "sc_real_value(sr_negative)",
        "sc_real_negative(sr_negative)",
        "sc_real_half(sr_negative)",
        "sc_real_value(sr_positive)",
        "sc_real_negative(sr_positive)",
        "sc_real_half(sr_positive)",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

#[test]
fn size_casts_of_a_real_operand_match_verilator() {
    if !have_reference(
        "verilator",
        "the run compares a size cast of a real operand with Verilator",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "sizecasts-reals");
    let cases = size_cast_of_real_cases();
    let source = module(&SIZE_CASTS_OF_REALS, &cases);
    let output = run_verilator(&dir, "sizecastsreals", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &SIZE_CASTS_OF_REALS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of a size cast of a real operand, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// The methods of a string and of an enum value in constant expressions
/// (IEEE 1800-2017 §6.16.3 to §6.16.12, §6.19.4). Icarus Verilog 13.0 reads
/// `len` alone of them, so the rest is compared with Verilator 5.054 alone.
/// Verilator 5.054 does not read `first`, `last`, `next` and `prev` in a
/// parameter initializer, so they are read in constant functions here.
const STRING_METHODS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string ms = \"Hello, World\"; localparam string mt = \"hello, world\"; \
        localparam string mp = \"Hello\"; localparam string me = \"\"; localparam string mn = \"  -12ab\"; \
        localparam string mh = \"0x1A\"; localparam string mo = \"17\"; localparam string mb = \"101\"; \
        localparam string mrr = \"-2.5e1\"; \
        localparam string mu = ms.toupper(); localparam string ml = ms.tolower(); localparam string mx = ms.substr(7, 11); \
        localparam int mul = mu.len(); localparam int mll = ml.len(); localparam int mxl = mx.len(); localparam int mug = mu.getc(1); \
        localparam int mi = int'(mrr.atoreal()); \
        typedef enum { ma, mbb, mc, md } m_e_t; localparam m_e_t mv = mbb;",
    functions: "function automatic m_e_t m_next(input m_e_t v); return v.next; endfunction \
        function automatic m_e_t m_next2(input m_e_t v); return v.next(2); endfunction \
        function automatic m_e_t m_prev(input m_e_t v); return v.prev; endfunction \
        function automatic m_e_t m_first(input m_e_t v); return v.first; endfunction \
        function automatic m_e_t m_last(input m_e_t v); return v.last; endfunction \
        function automatic int m_num(input m_e_t v); return v.num; endfunction \
        function automatic int m_is_b(input m_e_t v); return v.name == \"mbb\"; endfunction \
        function automatic int m_len(input string s); return s.len(); endfunction",
};

/// `len` of strings that are not empty, which both references read. Icarus
/// Verilog 13.0 gives an empty string literal four NUL characters, against
/// IEEE 1364-2005 §2.6.1, and aborts on a sum of two `len` calls assigned
/// to a sized `localparam`, so neither is a case.
const STRING_LENGTHS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string ls = \"Hello, World\"; localparam string lt = \"ab\"; \
        localparam string lu = \"A\"; localparam string lv = \"The quick brown fox\";",
    functions: "",
};

/// The calls of the methods of [`STRING_METHODS`].
fn string_method_cases() -> Vec<Case> {
    [
        "ms.len()",
        "m_len(ms)",
        "mul",
        "mll",
        "mxl",
        "mug",
        "ms.getc(0)",
        "ms.getc(11)",
        "ms.getc(12)",
        "ms.getc(-1)",
        "me.getc(0)",
        "ms.compare(mp)",
        "ms.compare(mt)",
        "mt.compare(ms)",
        "ms.icompare(mt)",
        "ms.icompare(mp)",
        "ms.compare(me)",
        "me.compare(ms)",
        "me.atoi()",
        "ms.len",
        "mo.atooct()",
        "mb.atobin()",
        "mi",
        "mv.num",
        "m_num(mv)",
        "m_next(mv)",
        "m_next2(mv)",
        "m_prev(mv)",
        "m_first(mv)",
        "m_last(mv)",
        "m_next(m_last(mv))",
        "m_is_b(mv)",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// The calls of `len` of [`STRING_LENGTHS`].
fn string_length_cases() -> Vec<Case> {
    ["ls.len()", "lt.len()", "lu.len()", "lv.len()"]
        .iter()
        .enumerate()
        .map(|(id, text)| Case {
            id,
            text: text.to_string(),
        })
        .collect()
}

#[test]
fn string_lengths_match_both_references() {
    let needs_both = "the run compares `len` of a string with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringlengths");
    let cases = string_length_cases();
    let source = module(&STRING_LENGTHS, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "stringlengths", &source)),
        ("verilator", run_verilator(&dir, "stringlengths", &source)),
    ] {
        let (found, count) = compare(name, &STRING_LENGTHS, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of `len` of a string, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

#[test]
fn string_and_enum_methods_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads `len` alone of the methods of a string, and no method of an enum",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringmethods");
    let cases = string_method_cases();
    let source = module(&STRING_METHODS, &cases);
    let output = run_verilator(&dir, "stringmethods", &source);
    let (mismatches, comparisons) =
        compare("verilator", &STRING_METHODS, &cases, &source, &output, true);
    eprintln!(
        "{comparisons} comparisons of the methods of strings and enums, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// An index of a string (IEEE 1800-2017 §6.16, Table 6-9): a byte, the ASCII
/// code at the index, and 0 outside the string, read of a string parameter,
/// of a local and of an argument of a constant function. Icarus Verilog 13.0
/// reads the index in a parameter initializer as one bit of the vector of
/// the characters, and aborts on an assertion where a sum or a comparison
/// takes such an index, so Verilator 5.054 alone is the reference; what
/// Icarus Verilog prints for three plain indexes is recorded by
/// [`ICARUS_STRING_INDEXES`].
const STRING_INDEXES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string ns = \"ab\"; localparam string ne = \"\"; \
        localparam string nh = 24'h6162ff;",
    functions: "function automatic int si_local(); string s = \"hello\"; return s[1]; endfunction \
        function automatic int si_argument(input string s, input int i); return s[i]; endfunction \
        function automatic int si_wide(input string s, input int i); int c; c = s[i]; return c; endfunction \
        function automatic int si_loop(); string s = \"abcd\"; int i; int t = 0; \
        for (i = 0; i < 4; i++) t = t * 10 + (s[i] - 96); return t; endfunction",
};

/// The declarations of the indexes Icarus Verilog 13.0 prints.
const ICARUS_STRING_INDEX: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string ns = \"ab\";",
    functions: "",
};

/// What Icarus Verilog 13.0 prints for a plain index of `ns`, as measured:
/// it reads the index as one bit of the vector of the characters,
/// `16'h6162`, so `$bits` is 1, `ns[1]` is bit 1, `ns[2]` is 0 and `ns[-1]`
/// is `x`. The standard gives 8 and the bytes 98 and 0, as Verilator 5.054
/// and this crate do.
const ICARUS_STRING_INDEXES: [(&str, &str); 3] = [
    ("ns[1]", "1 0 1 12 000000000001 20 00000000000000000001"),
    ("ns[2]", "1 0 0 12 000000000000 20 00000000000000000000"),
    ("ns[-1]", "1 x x 12 00000000000x 20 0000000000000000000x"),
];

/// The calls of [`STRING_INDEXES`] that agree with Verilator 5.054, followed
/// by the measured output of each evaluator for calls that differ in the
/// sign of the byte (§6.16.3, §6.11.1) or the width of a unary index.
fn string_index_cases() -> (Vec<Case>, Vec<(Case, &'static str, &'static str)>) {
    let mut id = 0;
    let mut case = |text: &str| {
        let case = Case {
            id,
            text: text.to_string(),
        };
        id += 1;
        case
    };
    let unsigned = "8 0 11111111 12 000011111111 20 00000000000011111111";
    let signed = "8 1 11111111 12 111111111111 20 11111111111111111111";
    let wide_unsigned =
        "32 0 00000000000000000000000011111111 12 000011111111 20 00000000000011111111";
    let wide_signed =
        "32 1 11111111111111111111111111111111 12 111111111111 20 11111111111111111111";
    let byte_a = "8 0 01100001 12 000001100001 20 00000000000001100001";
    let byte_b = "8 0 01100010 12 000001100010 20 00000000000001100010";
    let out_of_range = "8 0 00000000 12 000000000000 20 00000000000000000000";
    let alike = [
        "ns[0]",
        "ns[1]",
        "ns[2]",
        "ns[-1]",
        "ne[0]",
        "nh[1]",
        "byte'(nh[2])",
        "int'(ns[1])",
        "ns[1][6]",
        "ns[ns[1] - 98]",
        "ns[1] == ns.getc(1)",
        // An index wider than an `int` is converted to one, as the argument
        // of `getc` is (§6.16.3): bit 32 of the index does not count.
        "ns[64'h1_0000_0001]",
        "ns.getc(64'h1_0000_0001)",
        "ns[64'h1_0000_0001] == ns.getc(64'h1_0000_0001)",
        // Bits above the 32nd are dropped before the rest are read, so
        // unknown bits there do not make the index unknown; `'1` is an
        // `int` of all ones, which is -1.
        "ns[64'hxxxx_xxxx_0000_0001]",
        "ns.getc(64'hxxxx_xxxx_0000_0001)",
        "ns['1]",
        "ns.getc('1)",
        // For these unary expressions both evaluators select the same byte.
        "ns[('1)]",
        "ns.getc(('1))",
        "ns[+'1]",
        "ns.getc(+'1)",
        "ns[-'1]",
        "ns.getc(-'1)",
        "ns[~'1]",
        "ns.getc(~'1)",
        "ns[8'hff + 8'd2]",
        "ns[1 ? '1 : '1]",
        "si_local()",
        "si_argument(ns, 1)",
        "si_argument(ns, 5)",
        "si_argument(ne, 0)",
        "si_wide(ns, 1)",
        "si_loop()",
    ]
    .into_iter()
    .map(&mut case)
    .collect();
    let recorded = [
        ("nh[2]", unsigned, signed),
        (
            "nh[2] < 0",
            "1 0 0 12 000000000000 20 00000000000000000000",
            "1 0 1 12 000000000001 20 00000000000000000001",
        ),
        ("int'(nh[2])", wide_unsigned, wide_signed),
        ("si_wide(nh, 2)", wide_unsigned, wide_signed),
        // Verilator selects byte 0 or 1 of "ab". At the 32-bit index width
        // these expressions give -1 or -2, both outside the string.
        ("ns[~('0)]", byte_b, out_of_range),
        ("ns[~'0]", byte_b, out_of_range),
        ("ns[-(-'1)]", byte_b, out_of_range),
        ("ns[~(~'1)]", byte_b, out_of_range),
        ("ns[~-'1]", byte_a, out_of_range),
    ]
    .into_iter()
    .map(|(text, verilator, here)| (case(text), verilator, here))
    .collect();
    (alike, recorded)
}

/// An index of a string reads the byte `getc` returns (IEEE 1800-2017 §6.16,
/// Table 6-9). Compare matching calls with Verilator 5.054 and check each
/// side's recorded output where byte signedness or index width changes the
/// result. Also check what Icarus Verilog 13.0 prints for a plain index.
#[test]
fn an_index_of_a_string_matches_verilator() {
    let needs_both = "the run compares an index of a string with Verilator, and records \
                      what Icarus Verilog reads of it";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringindex");
    let (alike, recorded) = string_index_cases();
    let mut cases = alike.clone();
    cases.extend(recorded.iter().map(|(case, _, _)| case.clone()));
    let source = module(&STRING_INDEXES, &cases);
    let output = run_verilator(&dir, "stringindex", &source);
    let (mut problems, comparisons) =
        compare("verilator", &STRING_INDEXES, &alike, &source, &output, true);
    let (scope, expressions, _) = read_module(&source, STRING_INDEXES.language);
    let seen = parse_output(&output);
    for (case, verilator, here) in &recorded {
        let own = expected(
            &mut Evaluator::new(&scope, &mut Diagnostics::new()),
            &expressions,
            case,
        );
        if own.as_deref() != Some(*here) {
            problems.push(format!(
                "case {} `{}`: this crate prints {own:?}, not `{here}` as the standard reads it",
                case.id, case.text
            ));
        }
        let printed = seen.get(&case.id);
        if printed.map(String::as_str) != Some(*verilator) {
            problems.push(format!(
                "case {} `{}`: Verilator prints {printed:?}, not `{verilator}` as measured on 5.054",
                case.id, case.text
            ));
        }
    }
    let icarus_cases = cases_of(&ICARUS_STRING_INDEXES.map(|(text, _)| text));
    let icarus_source = module(&ICARUS_STRING_INDEX, &icarus_cases);
    let icarus_output = run_iverilog(&dir, "stringindexicarus", &icarus_source);
    let icarus_seen = parse_output(&icarus_output);
    for (id, (text, printed)) in ICARUS_STRING_INDEXES.iter().enumerate() {
        if icarus_seen.get(&id).map(String::as_str) != Some(*printed) {
            problems.push(format!(
                "Icarus Verilog prints {:?} for `{text}`, not `{printed}` as measured on 13.0",
                icarus_seen.get(&id)
            ));
        }
    }
    eprintln!(
        "{comparisons} matching string-index comparisons, {} recorded Verilator disagreements, \
         {} recorded Icarus Verilog results, {} problems",
        recorded.len(),
        ICARUS_STRING_INDEXES.len(),
        problems.len()
    );
    for problem in problems.iter().take(25) {
        eprintln!("{problem}");
    }
    assert!(
        problems.is_empty(),
        "{} problems against Verilator: {problems:?}",
        problems.len()
    );
}

/// Constant functions that call a method of a string that writes the string
/// it is called on, `putc`, `itoa`, `hextoa`, `octtoa`, `bintoa` or
/// `realtoa`, in the notation the pinned Verilator reads where a constant
/// is needed (IEEE 1800-2017 §6.16.2, §6.16.11 to §6.16.15). Each returns
/// what its string holds: its length and its first character. Icarus
/// Verilog 13.0 reads none of the six, so Verilator 5.054 alone is the
/// reference. A receiver behind a select, an element of an array or a
/// member of a struct, and a `realtoa` of more than six significant
/// digits, where Verilator 5.054 parts ways with the standard, are in
/// `tests/typing_sv.rs` alone.
const STRING_WRITES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "",
    functions: "function automatic int sw_putc(); string s = \"abc\"; s.putc(1, \"X\"); return s.len() * 10 + (s == \"aXc\"); endfunction \
                function automatic int sw_putc_end(); string s = \"abc\"; s.putc(3, \"d\"); return s.len() * 10 + (s == \"abc\"); endfunction \
                function automatic int sw_putc_past(); string s = \"abc\"; s.putc(9, \"d\"); return s.len() * 10 + (s == \"abc\"); endfunction \
                function automatic int sw_putc_negative(); string s = \"abc\"; s.putc(-1, \"d\"); return s.len() * 10 + (s == \"abc\"); endfunction \
                function automatic int sw_putc_nul(); string s = \"abc\"; s.putc(1, 0); return s.len() * 10 + (s == \"abc\"); endfunction \
                function automatic int sw_putc_wrap(); string s = \"abc\"; s.putc(1, 321); return s.getc(1); endfunction \
                function automatic int sw_putc_byte(); string s = \"abc\"; byte b = 67; s.putc(0, b); return s.getc(0); endfunction \
                function automatic int sw_putc_real(); string s = \"abc\"; real r = 66.5; s.putc(0, r); return s.getc(0); endfunction \
                function automatic int sw_putc_input(input string a, input int i); a.putc(i, \"G\"); return a.len() * 10 + (a == \"Gello\"); endfunction \
                function automatic int sw_putc_arg(input string a); a.putc(1, \"Z\"); return a.len() * 10 + (a == \"hZllo\"); endfunction \
                function automatic int sw_putc_twice(); string s = \"abc\"; s.putc(0, \"X\"); s.putc(2, \"Z\"); return (s == \"XbZ\") * 10 + s.len(); endfunction \
                function automatic int sw_putc_empty(); string s; s.putc(0, \"X\"); return s.len() * 10 + (s == \"\"); endfunction \
                function automatic int sw_putc_loop(); string s = \"    \"; int i; for (i = 0; i < 4; i++) s.putc(i, \"a\" + i); \
                return (s == \"abcd\") * 10 + s.len(); endfunction \
                function automatic int sw_void_itoa(); string s = \"keep\"; void'(s.itoa(7)); return s.len() * 10 + (s == \"7\"); endfunction \
                function automatic int sw_itoa(); string s = \"keep\"; s.itoa(42); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_negative(); string s; s.itoa(-42); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_zero(); string s = \"keep\"; s.itoa(0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_min(); string s; s.itoa(-2147483648); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_max(); string s; s.itoa(2147483647); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_long(); string s; longint n = 64'h1_0000_0005; s.itoa(n); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_real(); string s; s.itoa(2.5); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_itoa_input(input int v); string s; s.itoa(v); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_hextoa(); string s; s.hextoa(255); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_hextoa_zero(); string s = \"keep\"; s.hextoa(0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_hextoa_negative(); string s; s.hextoa(-1); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_hextoa_wide(); string s; s.hextoa(65535); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_octtoa(); string s; s.octtoa(8); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_octtoa_zero(); string s = \"keep\"; s.octtoa(0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_octtoa_negative(); string s; s.octtoa(-8); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_bintoa(); string s; s.bintoa(5); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_bintoa_zero(); string s = \"keep\"; s.bintoa(0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_bintoa_negative(); string s; s.bintoa(-2); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa(); string s; s.realtoa(3.5); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_neg(); string s; s.realtoa(-0.25); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_tenth(); string s; s.realtoa(0.1); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_zero(); string s = \"keep\"; s.realtoa(0.0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_one(); string s = \"keep\"; s.realtoa(1.0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_big(); string s; s.realtoa(1.0e10); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_small(); string s; s.realtoa(-1.5e-7); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_million(); string s; s.realtoa(1000000.0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_lakh(); string s; s.realtoa(100000.0); return s.len() * 100 + s.getc(0); endfunction \
                function automatic int sw_realtoa_real(input real r); string s; s.realtoa(r); return s.len() * 100 + s.getc(0); endfunction",
};

/// The calls of the constant functions of [`STRING_WRITES`].
fn string_write_cases() -> Vec<Case> {
    [
        "sw_putc()",
        "sw_putc_end()",
        "sw_putc_past()",
        "sw_putc_negative()",
        "sw_putc_nul()",
        "sw_putc_wrap()",
        "sw_putc_byte()",
        "sw_putc_real()",
        "sw_putc_input(\"hello\", 0)",
        "sw_putc_input(\"hello\", 4)",
        "sw_putc_input(\"hello\", 5)",
        "sw_putc_arg(\"hello\")",
        "sw_putc_twice()",
        "sw_putc_empty()",
        "sw_putc_loop()",
        "sw_void_itoa()",
        "sw_itoa()",
        "sw_itoa_negative()",
        "sw_itoa_zero()",
        "sw_itoa_min()",
        "sw_itoa_max()",
        "sw_itoa_long()",
        "sw_itoa_real()",
        "sw_itoa_input(1000)",
        "sw_itoa_input(-7)",
        "sw_hextoa()",
        "sw_hextoa_zero()",
        "sw_hextoa_negative()",
        "sw_hextoa_wide()",
        "sw_octtoa()",
        "sw_octtoa_zero()",
        "sw_octtoa_negative()",
        "sw_bintoa()",
        "sw_bintoa_zero()",
        "sw_bintoa_negative()",
        "sw_realtoa()",
        "sw_realtoa_neg()",
        "sw_realtoa_tenth()",
        "sw_realtoa_zero()",
        "sw_realtoa_one()",
        "sw_realtoa_big()",
        "sw_realtoa_small()",
        "sw_realtoa_million()",
        "sw_realtoa_lakh()",
        "sw_realtoa_real(0.5)",
        "sw_realtoa_real(2.25)",
        "sw_realtoa_real(-12.5)",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

/// The methods of a string that write it give the string it is called on
/// the text the standard gives (IEEE 1800-2017 §6.16.2, §6.16.11 to
/// §6.16.15). Icarus Verilog 13.0 reads none of them, so the calls of
/// [`STRING_WRITES`] are compared with Verilator 5.054 alone.
#[test]
fn string_methods_that_write_their_string_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads none of the methods of a string that write it",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringwrites");
    let cases = string_write_cases();
    let source = module(&STRING_WRITES, &cases);
    let output = run_verilator(&dir, "stringwrites", &source);
    let (mismatches, comparisons) =
        compare("verilator", &STRING_WRITES, &cases, &source, &output, true);
    eprintln!(
        "{comparisons} comparisons of the methods of a string that write it, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

#[test]
fn indexed_string_writes_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare indexed writes to string characters") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: r#"function automatic int edit(input string s, input int i, input int c);
                        s[i] = c;
                        return {s.getc(0), s.getc(1), s.getc(2)};
                      endfunction
                      function automatic int bump(input string s, input int i);
                        s[i]++; s[i] += 2;
                        return {s.getc(0), s.getc(1), s.getc(2)};
                      endfunction"#,
    };
    let cases = cases_of(&[
        r#"edit("abc", 0, "P")"#,
        r#"edit("abc", 1, 'h158)"#,
        r#"edit("abc", 2, 'hff)"#,
        r#"edit("abc", 1, 0)"#,
        r#"edit("abc", -1, "X")"#,
        r#"edit("abc", 3, "X")"#,
        r#"edit("", 0, "X")"#,
        r#"bump("abc", 1)"#,
        r#"bump("abc", 3)"#,
    ]);
    // Verilator 5.054 evaluates the same function bodies at run time but
    // rejects the indexed lvalue in a parameter initializer (GETCREFN).
    // All self-determined results in this fixture have the return type int.
    compare_at_runtime(
        &["verilator"],
        "indexed-string-writes",
        "calls that write a character of a string by index",
        &fixture,
        &cases,
    );
}

/// Parameter initializers that compare a concatenation with an operand of
/// the string type (IEEE 1800-2017 §6.16, §11.4.12), written by both
/// references: Icarus Verilog 13.0 reads the characters as a vector, and
/// Verilator 5.054 as a string. A string that the concatenation gives is
/// read in constant functions, where Icarus Verilog 13.0 stops on it.
const STRING_CONCATENATIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string sa = \"ab\"; localparam string sl = \"The quick brown fox\";",
    functions: "",
};

/// The comparisons of a concatenation with a string operand, and its cast
/// to a named integral type: each comparison with two sides of as many
/// characters, since Icarus Verilog 13.0 stops on an assertion where a
/// comparison joins vectors of different widths.
fn string_concatenation_cases() -> Vec<Case> {
    cases_of(&[
        "int'({sa, \"c\"})",
        "({sa, \"c\"} == \"abc\")",
        "({sa, \"c\"} != \"abc\")",
        "({sa} == sa)",
        "({sa, 8'h41} == \"abA\")",
        "({\"A\", sa} == \"Aab\")",
        "({\"a\", sa} != \"aab\")",
        "({2{sa}} == \"abab\")",
        "({3{sa}} == \"ababab\")",
        "({sa, \"c\"} == {\"a\", \"bc\"})",
        "({sa, \"c\"} != {\"a\", \"bc\"})",
        "({sa, \"c\"} == {sa, \"c\"})",
        "({\"x\", sa, \"y\"} == \"xaby\")",
        "({sa, \"-\", sl} == \"ab-The quick brown fox\")",
        "({sa, sl, sa} == \"abThe quick brown foxab\")",
        "({sa, sl} == \"abThe quick brown fox\")",
        "({2{sa, \"c\"}} == \"abcabc\")",
        "({\"ab\", \"c\", sl} == {sa, \"c\", sl})",
    ])
}

#[test]
fn string_concatenations_match_both_references() {
    let needs_both = "the run compares a concatenation with a string operand with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringconcat");
    let cases = string_concatenation_cases();
    let source = module(&STRING_CONCATENATIONS, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "stringconcat", &source)),
        ("verilator", run_verilator(&dir, "stringconcat", &source)),
    ] {
        let (found, count) = compare(name, &STRING_CONCATENATIONS, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of a concatenation with a string operand, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// Constant functions that read a string a concatenation with an operand
/// of the string type gives, of a local, of an argument, and of a local
/// that grows by it in a loop (IEEE 1800-2017 §6.16, §11.4.12, §13.4). Each
/// returns what its string holds: its length and its characters. A byte of
/// an integral operand that is 0 gives no character, as an assignment of an
/// integral value to a string drops it. Icarus
/// Verilog 13.0 stops on an assertion where a constant function compares
/// or assigns such a string, so Verilator 5.054 alone is the reference. A
/// size cast of the string, which Verilator 5.054 does not read, is in
/// `tests/typing_sv.rs` alone.
const STRING_CONCATENATION_FUNCTIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string sa = \"ab\"; localparam string sl = \"The quick brown fox\"; \
        localparam string se = \"\";",
    functions: "function automatic int sf_joined(input string a, input string b); string t; t = {a, b}; \
        return t.len() * 1000 + t.getc(0); endfunction \
        function automatic int sf_last(input string a, input string b); string t; t = {a, b}; \
        return t.getc(t.len() - 1); endfunction \
        function automatic int sf_literal(input string a); string t; t = {a, \"c\"}; return t.len() * 100 + t.getc(1); endfunction \
        function automatic int sf_first(input string a); string t; t = {\"x\", a}; return t.len() * 100 + t.getc(0); endfunction \
        function automatic int sf_byte(input string a); byte c = \"C\"; string t; t = {a, c, \"d\"}; \
        return t.len() * 100 + t.getc(1); endfunction \
        function automatic int sf_leading(input string a); string t; t = {32'h41, a}; return t.len() * 100 + t.getc(0); endfunction \
        function automatic int sf_nul(input string a); string t; t = {a, 8'h00}; return t.len() * 100 + t.getc(0); endfunction \
        function automatic int sf_grow(input string a); string s; s = a; s = {s, s}; s = {s, s}; return s.len(); endfunction \
        function automatic int sf_loop(input int n); string s; int i; for (i = 0; i < n; i++) s = {s, \"ab\"}; \
        return s.len(); endfunction \
        function automatic int sf_replicated(input string a); string t; t = {3{a}}; return t.len() * 100 + t.getc(2); endfunction \
        function automatic int sf_whole(input string a); string t; t = {a, \"cd\"}; t = {t}; \
        return t.len() * 10 + (t == \"abcd\"); endfunction \
        function automatic int sf_argument(input string a); return {a, \"c\"} == \"abc\"; endfunction \
        function automatic int sf_cast(input string a); return int'({a, \"c\"}); endfunction \
        function automatic int sf_inner_nul(input string a); string t; t = {16'h6100, a}; return t.len() * 100 + t.getc(0); endfunction \
        function automatic int sf_assigned(); string t; t = 16'h6100; return t.len(); endfunction \
        function automatic int sf_method(); string t; t = {sa.toupper(), \"x\"}; return (t == \"ABx\") * 10 + t.len(); endfunction",
};

/// The calls of the constant functions of [`STRING_CONCATENATION_FUNCTIONS`].
fn string_concatenation_function_cases() -> Vec<Case> {
    cases_of(&[
        "sf_joined(sa, sl)",
        "sf_joined(se, sl)",
        "sf_joined(sa, se)",
        "sf_last(sa, sl)",
        "sf_last(sl, sa)",
        "sf_literal(sa)",
        "sf_literal(se)",
        "sf_first(sa)",
        "sf_first(se)",
        "sf_byte(sa)",
        "sf_leading(sa)",
        "sf_nul(sa)",
        "sf_grow(sa)",
        "sf_grow(se)",
        "sf_loop(5)",
        "sf_loop(0)",
        "sf_replicated(sa)",
        "sf_replicated(se)",
        "sf_whole(sa)",
        "sf_argument(sa)",
        "sf_argument(se)",
        "sf_cast(sa)",
        "sf_inner_nul(sa)",
        "sf_assigned()",
        "sf_method()",
    ])
}

#[test]
fn string_concatenations_in_constant_functions_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 stops on a concatenation with a string operand in a constant function",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringconcatfn");
    let cases = string_concatenation_function_cases();
    let source = module(&STRING_CONCATENATION_FUNCTIONS, &cases);
    let output = run_verilator(&dir, "stringconcatfn", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &STRING_CONCATENATION_FUNCTIONS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of a string a concatenation gives in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Parameter initializers that compare two strings with `<`, `<=`, `>` and
/// `>=` (IEEE 1800-2017 §6.16, §11.4.4), written by both references. Icarus
/// Verilog 13.0 compares the characters as vectors of one width. These
/// cases are ones where that comparison agrees with lexicographic order,
/// including some strings of different lengths.
const STRING_RELATIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string ra = \"ab\"; localparam string rb = \"B\"; \
         localparam string rc = \"ho\"; localparam string re = \"\";",
    functions: "",
};

/// The comparisons of strings of [`STRING_RELATIONS`] on which both
/// references agree.
fn string_relation_cases() -> Vec<Case> {
    cases_of(&[
        "ra <= \"ab\"",
        "ra >= \"ab\"",
        "ra < \"ab\"",
        "ra > \"ab\"",
        "ra < \"ho\"",
        "ra <= \"ho\"",
        "ra > \"ho\"",
        "ra >= \"ho\"",
        "\"ho\" > ra",
        "\"ho\" <= ra",
        "ra < rc",
        "rc > ra",
        "rc <= ra",
        "rb < ra",
        "rb <= ra",
        "ra > rb",
        "ra >= rb",
        "re < ra",
        "re <= ra",
        "ra > re",
        "ra >= re",
        "re < rb",
        "rb > re",
        "ra == \"ab\"",
        "ra != \"ho\"",
        "{ra, \"c\"} < \"abd\"",
        "{ra, \"c\"} >= \"abc\"",
        "{ra, \"c\"} > \"abb\"",
        "{ra, \"c\"} <= \"abc\"",
    ])
}

#[test]
fn string_relations_match_both_references() {
    let needs_both = "the run compares a relation of two strings with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringrelations");
    let cases = string_relation_cases();
    let source = module(&STRING_RELATIONS, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "stringrelations", &source)),
        ("verilator", run_verilator(&dir, "stringrelations", &source)),
    ] {
        let (found, count) = compare(name, &STRING_RELATIONS, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of a relation of two strings, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// Parameter initializers that compare strings in the order IEEE 1800-2017
/// §6.16 gives them (§11.4.4): a prefix is less, the empty string is less
/// than any other, and a byte that is 0 gives no character. Numeric
/// values are explicitly converted to strings before ordering (Table
/// 6-9). Icarus Verilog 13.0 compares the characters as vectors of one
/// width, which can differ from lexicographic order; Verilator 5.054
/// alone is the reference.
const STRING_ORDERS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations:
        "localparam string oa = \"ab\"; localparam string ob = \"\"; localparam int on = 99;",
    functions: "",
};

/// The comparisons of strings of [`STRING_ORDERS`].
fn string_order_cases() -> Vec<Case> {
    cases_of(&[
        "oa < \"b\"",
        "\"b\" > oa",
        "oa < \"abc\"",
        "\"abc\" <= oa",
        "\"abc\" < oa",
        "oa > \"abc\"",
        "oa <= \"abc\"",
        "oa > \"a\"",
        "oa >= \"abd\"",
        "oa < \"ab \"",
        "\"ab \" > oa",
        "ob < \"a\"",
        "ob <= \"\"",
        "ob >= \"\"",
        "ob > \"a\"",
        "oa <= \"ab\\0\"",
        "oa < \"ab\\0\"",
        "\"a\\0\" < oa",
        "oa < \"b\\0\"",
        "oa < string'(8'h63)",
        "oa > string'(8'h63)",
        "oa < string'(on)",
        "oa < string'(16'h6200)",
        "oa <= string'(32'h616200)",
        "oa > string'(32'h616200)",
        "ob < string'(8'h63)",
        "ob <= string'(8'h00)",
        "oa > string'(32'sd1)",
        "oa < string'(65)",
        "oa > string'(65)",
        "type(oa < ob) == type(bit)",
        "type(oa <= ob) == type(bit)",
        "type(oa > ob) == type(bit)",
        "type(oa >= ob) == type(bit)",
        "type(oa < ob) == type(logic)",
    ])
}

#[test]
fn string_orders_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 compares the characters of a string as vectors, not in the order §6.16 gives",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringorders");
    let cases = string_order_cases();
    let source = module(&STRING_ORDERS, &cases);
    let output = run_verilator(&dir, "stringorders", &source);
    let (mismatches, comparisons) =
        compare("verilator", &STRING_ORDERS, &cases, &source, &output, true);
    eprintln!(
        "{comparisons} comparisons of the order of two strings, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Constant functions that compare strings (IEEE 1800-2017 §6.16, §13.4):
/// two arguments, a local and an argument, an element of an array of
/// strings and a member of a struct, a loop that counts the strings less
/// than one, and a branch that keeps the least of three. Icarus Verilog
/// 13.0 declines the unpacked struct of the fixture, and where it reads a
/// constant function it compares the characters as vectors, so Verilator
/// 5.054 alone is the reference.
const STRING_ORDER_FUNCTIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string sa = \"ab\"; localparam string se = \"\"; \
         typedef struct { string name; int n; } so_item_t;",
    functions: "function automatic int so_less(input string a, input string b); return a < b; endfunction \
         function automatic int so_prefix(input string a); return a < \"abc\"; endfunction \
         function automatic int so_local(input string a); string t = \"b\"; return t > a; endfunction \
         function automatic int so_least(input string a, input string b, input string c); \
         string m = a; if (b < m) m = b; if (m > c) m = c; return m.len(); endfunction \
         function automatic int so_loop(); string names[3] = '{\"pear\", \"fig\", \"apple\"}; int i; int n = 0; \
         for (i = 0; i < 3; i++) if (names[i] < \"grape\") n++; return n; endfunction \
         function automatic int so_member(); so_item_t it; it.name = \"b\"; return it.name >= \"b\"; endfunction \
         function automatic int so_element(); string names[2]; names[0] = \"ab\"; names[1] = \"abc\"; \
         return names[0] < names[1]; endfunction \
         function automatic int so_converted(input string a); return a < string'(8'h63); endfunction \
         function automatic int so_order(input string a, input string b); \
         return (a < b) * 100 + (a <= b) * 10 + (a > b); endfunction \
         function automatic int so_grow(input string a); string s; s = a; s = {s, \"c\"}; \
         return s >= \"abc\"; endfunction",
};

/// The calls of the constant functions of [`STRING_ORDER_FUNCTIONS`].
fn string_order_function_cases() -> Vec<Case> {
    cases_of(&[
        "so_less(sa, \"b\")",
        "so_less(\"b\", sa)",
        "so_less(se, sa)",
        "so_less(sa, sa)",
        "so_less(sa, \"abc\")",
        "so_prefix(sa)",
        "so_prefix(se)",
        "so_local(\"a\")",
        "so_local(\"b\")",
        "so_local(\"c\")",
        "so_least(\"pear\", \"fig\", \"apple\")",
        "so_least(\"b\", \"b\", \"b\")",
        "so_least(se, \"a\", \"b\")",
        "so_loop()",
        "so_member()",
        "so_element()",
        "so_converted(sa)",
        "so_order(sa, sa)",
        "so_order(sa, \"abc\")",
        "so_order(\"abc\", sa)",
        "so_grow(sa)",
        "so_grow(se)",
    ])
}

#[test]
fn string_orders_in_constant_functions_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 does not read the unpacked struct of the fixture, and compares the characters of a string as vectors in a constant function",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringorderfn");
    let cases = string_order_function_cases();
    let source = module(&STRING_ORDER_FUNCTIONS, &cases);
    let output = run_verilator(&dir, "stringorderfn", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &STRING_ORDER_FUNCTIONS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of the order of two strings in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// A byte of a string at or above 0x80, read through both spellings,
/// `getc` (IEEE 1800-2017 §6.16.3) and an index of a concatenation or of a
/// replication (§6.16, Table 6-9). The standard gives `getc` as
/// `function byte getc(int i)`, the index as returning a byte, and `byte`
/// as signed (§6.11.1), so this crate reads `0xff` as -1, extended with
/// ones where a wider type takes it (§6.11.2). Verilator 5.054 reads both
/// spellings as unsigned, 255, so a call that gives such a byte is not
/// compared for equality: what each prints for it is recorded. A byte below
/// 0x80, an index outside the string, the byte cast to `byte` and a `getc`
/// a constant function stores in a `byte` read the same in both, and are
/// compared. Icarus Verilog 13.0 does not read the fixture: it refuses the
/// integral initializer of a string parameter (`The expression '24'd6382335'
/// cannot be implicitly cast to the target type.`), reads no method of a
/// string but `len` (`Unknown or unsupport string method: getc`), and
/// reads no select after a concatenation (a syntax error).
const STRING_BYTES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string bs = \"ab\"; localparam string bh = 24'h6162ff;",
    functions: "function automatic int sb_byte(input string s, input int i); byte c; c = s.getc(i); return c; endfunction",
};

/// The calls of [`STRING_BYTES`]: those Verilator 5.054 reads as this crate
/// does, and those whose byte is at or above 0x80 as the call gives it,
/// each with what Verilator 5.054 prints for it and what this crate prints:
/// `$bits(R)`, `R < 0` and `R` of the call in the type it gives, then `C`
/// and `S` as a 12-bit unsigned and a 20-bit signed target take it.
/// Verilator extends the byte with zeros, this crate, as `byte` is signed,
/// with its sign bit.
fn string_byte_cases() -> (Vec<Case>, Vec<(Case, &'static str, &'static str)>) {
    let mut id = 0;
    let mut case = |text: &str| {
        let case = Case {
            id,
            text: text.to_string(),
        };
        id += 1;
        case
    };
    let unsigned = "8 0 11111111 12 000011111111 20 00000000000011111111";
    let signed = "8 1 11111111 12 111111111111 20 11111111111111111111";
    let wide_unsigned =
        "32 0 00000000000000000000000011111111 12 000011111111 20 00000000000011111111";
    let wide_signed =
        "32 1 11111111111111111111111111111111 12 111111111111 20 11111111111111111111";
    let alike = [
        "bh.getc(0)",
        "{bs, 8'hff}[1]",
        "bh.getc(3)",
        "{bs, 8'hff}[3]",
        "byte'(bh.getc(2))",
        "byte'({bs, 8'hff}[2])",
        "sb_byte(bh, 2)",
    ]
    .into_iter()
    .map(&mut case)
    .collect();
    let recorded = [
        ("bh.getc(2)", unsigned, signed),
        ("{bs, 8'hff}[2]", unsigned, signed),
        ("{2{bh}}[5]", unsigned, signed),
        (
            "{bs, 8'h80}[2]",
            "8 0 10000000 12 000010000000 20 00000000000010000000",
            "8 1 10000000 12 111110000000 20 11111111111110000000",
        ),
        ("int'(bh.getc(2))", wide_unsigned, wide_signed),
        ("int'({bs, 8'hff}[2])", wide_unsigned, wide_signed),
        (
            "bh.getc(2) < 0",
            "1 0 0 12 000000000000 20 00000000000000000000",
            "1 0 1 12 000000000001 20 00000000000000000001",
        ),
        (
            "{bs, 8'hff}[2] < 0",
            "1 0 0 12 000000000000 20 00000000000000000000",
            "1 0 1 12 000000000001 20 00000000000000000001",
        ),
    ]
    .into_iter()
    .map(|(text, verilator, here)| (case(text), verilator, here))
    .collect();
    (alike, recorded)
}

/// A byte of a string at or above 0x80 is a signed `byte` in this crate
/// and an unsigned one in Verilator 5.054 (IEEE 1800-2017 §6.16.3, §6.16
/// Table 6-9, §6.11.1). The calls Verilator reads alike are compared with
/// it; for each of the others what Verilator prints is asserted as
/// measured, and what this crate prints as the standard reads it, so the
/// disagreement is recorded and a change on either side is seen.
#[test]
fn a_byte_of_a_string_is_signed_here_and_unsigned_in_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 does not read a byte of a string: it has no `getc` and no \
         select after a concatenation, so Verilator alone is the reference",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringbytes");
    let (alike, recorded) = string_byte_cases();
    let mut cases = alike.clone();
    cases.extend(recorded.iter().map(|(case, _, _)| case.clone()));
    let source = module(&STRING_BYTES, &cases);
    let output = run_verilator(&dir, "stringbytes", &source);
    let (mut problems, comparisons) =
        compare("verilator", &STRING_BYTES, &alike, &source, &output, true);
    let (scope, expressions, _) = read_module(&source, STRING_BYTES.language);
    let seen = parse_output(&output);
    for (case, verilator, here) in &recorded {
        let own = expected(
            &mut Evaluator::new(&scope, &mut Diagnostics::new()),
            &expressions,
            case,
        );
        if own.as_deref() != Some(*here) {
            problems.push(format!(
                "case {} `{}`: this crate prints {own:?}, not `{here}` as the standard reads it",
                case.id, case.text
            ));
        }
        let printed = seen.get(&case.id);
        if printed.map(String::as_str) != Some(*verilator) {
            problems.push(format!(
                "case {} `{}`: Verilator prints {printed:?}, not `{verilator}` as measured on 5.054",
                case.id, case.text
            ));
        }
    }
    eprintln!(
        "{comparisons} comparisons of a byte of a string read alike, {} recorded where Verilator \
         reads it unsigned, {} problems",
        recorded.len(),
        problems.len()
    );
    for problem in problems.iter().take(25) {
        eprintln!("{problem}");
    }
    assert!(
        problems.is_empty(),
        "{} problems against Verilator: {problems:?}",
        problems.len()
    );
}

/// The declarations the calls of `$clog2` with a real operand stand on.
const REAL_CLOG2: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam real R = 1e40;",
    functions: "",
};

/// The calls of `$clog2` with a real operand: those both references read
/// alike, an operand that rounds to an integer below 2^32; and those of a
/// larger operand, of a NaN and of an infinity, which only Icarus Verilog
/// 13.0 reads as this crate does. The ids differ between the two.
fn clog2_real_cases() -> (Vec<Case>, Vec<Case>) {
    fn cases(texts: &[&str], first: usize) -> Vec<Case> {
        texts
            .iter()
            .enumerate()
            .map(|(offset, &text)| Case {
                id: first + offset,
                text: text.to_owned(),
            })
            .collect()
    }
    let both = [
        "$clog2(0.0)",
        "$clog2(0.5)",
        "$clog2(1.5)",
        "$clog2(2.5)",
        "$clog2(3.5)",
        "$clog2(7.0)",
        "$clog2(9.0)",
        "$clog2(2.0**31)",
        "$clog2(2.0**31 + 2.0**30)",
    ];
    let icarus = [
        "$clog2(2.0**32)",
        "$clog2(2.0**65)",
        "$clog2(2.0**127)",
        "$clog2(1e40)",
        "$clog2(R)",
        "$clog2(1e308)",
        "$clog2(1.0/0.0)",
        "$clog2(0.0/0.0)",
    ];
    (cases(&both, 0), cases(&icarus, both.len()))
}

/// `$clog2` of a real is rounded to the nearest integer, away from zero at
/// a half, and the bits of that integer are counted at any magnitude (IEEE
/// 1364-2005 §17.11, §4.8.2). Icarus Verilog 13.0 reads it so, and prints
/// `x` for a NaN or an infinity. Verilator 5.054 agrees below 2^32 and
/// parts ways from there on, with `0` for a NaN or an infinity: those
/// calls are compared with Icarus Verilog alone, and
/// `docs/typing-coverage.md` records the disagreement.
#[test]
fn clog2_of_a_real_matches_the_references() {
    let needs_both = "the run compares `$clog2` of a real with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "clog2real");
    let (both, icarus_alone) = clog2_real_cases();
    let both_source = module(&REAL_CLOG2, &both);
    let icarus_alone_source = module(&REAL_CLOG2, &icarus_alone);
    let icarus_both = run_iverilog(&dir, "clog2real", &both_source);
    let verilator_both = run_verilator(&dir, "clog2real", &both_source);
    let icarus_alone_output = run_iverilog(&dir, "clog2realicarus", &icarus_alone_source);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, cases, source, output) in [
        ("iverilog", &both, &both_source, &icarus_both),
        ("verilator", &both, &both_source, &verilator_both),
        (
            "iverilog",
            &icarus_alone,
            &icarus_alone_source,
            &icarus_alone_output,
        ),
    ] {
        let (found, count) = compare(name, &REAL_CLOG2, cases, source, output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    let (icarus_seen, verilator_seen) = (parse_output(&icarus_both), parse_output(&verilator_both));
    let disagreements: Vec<String> = both
        .iter()
        .filter(|case| icarus_seen.get(&case.id) != verilator_seen.get(&case.id))
        .map(|case| {
            format!(
                "case {} `{}`: iverilog {:?}, verilator {:?}",
                case.id,
                case.text,
                icarus_seen.get(&case.id),
                verilator_seen.get(&case.id)
            )
        })
        .collect();
    eprintln!(
        "{comparisons} comparisons of `$clog2` of a real, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        disagreements.is_empty(),
        "the references disagree: {disagreements:?}"
    );
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

#[test]
fn constant_expressions_match_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "the four-state differential run needs Icarus Verilog",
    ) {
        return;
    }
    let cases = comparable(&generate(600, 2, false, 0x5eed_0001));
    let dir = Scratch::new("iapyx-typing-differential", "iverilog");
    let source = module(&VERILOG, &cases);
    let output = run_iverilog(&dir, "four", &source);
    let (mismatches, checked) = compare("iverilog", &VERILOG, &cases, &source, &output, false);
    eprintln!("iverilog: {}", version_banner("iverilog"));
    eprintln!(
        "{checked} four-state expressions checked against Icarus Verilog, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Icarus Verilog",
        mismatches.len()
    );
}

#[test]
fn known_expressions_match_both_references() {
    let needs_both =
        "the two-state differential run compares each expression with both references, \
                      and Icarus Verilog says which expressions have known values";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "known");
    eprintln!("iverilog: {}", version_banner("iverilog"));
    eprintln!("verilator: {}", version_banner("verilator"));
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    let mut distinct = 0;
    // The cases are chosen from their text, and the known ones from what
    // Icarus Verilog prints, before this crate evaluates anything.
    let verilog_all = comparable(&generate(600, 2, true, 0x5eed_0002));
    let verilog_icarus = run_iverilog(&dir, "known", &module(&VERILOG, &verilog_all));
    let verilog = known_in(&verilog_all, &verilog_icarus);
    let sv_all = comparable(&systemverilog_cases());
    let (sv_only, sv_shared): (Vec<Case>, Vec<Case>) = sv_all.into_iter().partition(verilator_only);
    let sv_icarus = run_iverilog(&dir, "knownsv", &module(&SV, &sv_shared));
    let sv_shared = known_in(&sv_shared, &sv_icarus);
    let verilog_source = module(&VERILOG, &verilog);
    let sv_source = module(&SV, &sv_shared);
    let sv_only_source = module(&SV, &sv_only);
    distinct += verilog.len() + sv_shared.len() + sv_only.len();
    let mut outputs = Vec::new();
    for (name, fixture, cases, source, output) in [
        (
            "iverilog",
            &VERILOG,
            &verilog,
            &verilog_source,
            verilog_icarus,
        ),
        ("iverilog", &SV, &sv_shared, &sv_source, sv_icarus),
    ] {
        let (found, count) = compare(name, fixture, cases, source, &output, false);
        mismatches.extend(found);
        comparisons += count;
        outputs.push((
            format!("{name}-{}", fixture.language.is_systemverilog()),
            output,
        ));
    }
    let verilog_verilator = run_verilator(&dir, "known", &verilog_source);
    let sv_verilator = run_verilator(&dir, "knownsv", &sv_source);
    let only_verilator = run_verilator(&dir, "svonly", &sv_only_source);
    for (fixture, cases, source, output) in [
        (&VERILOG, &verilog, &verilog_source, &verilog_verilator),
        (&SV, &sv_shared, &sv_source, &sv_verilator),
        (&SV, &sv_only, &sv_only_source, &only_verilator),
    ] {
        let (found, count) = compare("verilator", fixture, cases, source, output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    // The references are compared with each other on the cases both ran: the
    // Verilog set, and the IEEE 1800 set Icarus Verilog reads.
    let mut disagreements = Vec::new();
    for (cases, icarus, verilator) in [
        (&verilog, &outputs[0].1, &verilog_verilator),
        (&sv_shared, &outputs[1].1, &sv_verilator),
    ] {
        let (left, right) = (parse_output(icarus), parse_output(verilator));
        for case in cases {
            // Where Icarus Verilog parts ways with the standard on an untyped
            // parameter is not a disagreement between the runs.
            if clog2_of_negative(&case.text) || icarus_diverges(&case.text) {
                continue;
            }
            if left.get(&case.id) != right.get(&case.id) {
                disagreements.push(format!(
                    "case {} `{}`: iverilog {:?}, verilator {:?}",
                    case.id,
                    case.text,
                    left.get(&case.id),
                    right.get(&case.id)
                ));
            }
        }
    }
    eprintln!(
        "iverilog and verilator disagree on {} expressions",
        disagreements.len()
    );
    for disagreement in disagreements.iter().take(10) {
        eprintln!("{disagreement}");
    }
    assert!(
        disagreements.is_empty(),
        "the references disagree: {disagreements:?}"
    );
    eprintln!(
        "{distinct} distinct known expressions, {comparisons} comparisons against the \
         references, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the known-value references",
        mismatches.len()
    );
    let doc = "docs/typing-coverage.md";
    let document = read(doc);
    let (_, records) = document
        .split_once("\n## How the table is kept true\n")
        .expect("the typing coverage reproduction section");
    // Read both totals from the bullet that records this test. Other tests
    // report their own comparison counts throughout the document.
    let record = records
        .split("\n- ")
        .find(|entry| entry.contains("`known_expressions_match_both_references`"))
        .expect("the known-expression comparison record")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let recorded = |what: &str| -> usize {
        let at = record
            .find(what)
            .unwrap_or_else(|| panic!("{doc} does not say `{what}`"));
        record[..at]
            .trim_end()
            .chars()
            .rev()
            .take_while(|character| character.is_ascii_digit() || *character == ',')
            .collect::<String>()
            .chars()
            .rev()
            .filter(|character| *character != ',')
            .collect::<String>()
            .parse()
            .expect("a number")
    };
    assert_eq!(
        (distinct, comparisons),
        (
            recorded(" distinct known-value expressions"),
            recorded(" comparisons with zero mismatches"),
        ),
        "{doc} records the distinct known-value expressions and the comparisons \
         otherwise than this run makes them; make the record again"
    );
}

/// A real converted to an integral value: the expression, the parameter it
/// is given to (four-state, of `width` bits, or the two-state `longint`),
/// and whether it is written as a cast.
#[derive(Clone)]
struct WideReal {
    id: usize,
    text: &'static str,
    width: u32,
    two_state: bool,
    cast: bool,
    /// Icarus Verilog 13.0 reads it: an initializer of a parameter whose
    /// value it prints in four states. It refuses a cast of a real, `Cast
    /// base expression must be a vector type.`, and prints `x` where a
    /// two-state parameter takes `0`.
    icarus: bool,
    /// Verilator 5.054 reads it: everything but a four-state parameter given
    /// a NaN or an infinity, which it prints as zeros where the four-state
    /// value is `x`.
    verilator: bool,
}

/// The reals each given to a parameter of 200 bits, as a size cast and as
/// the initializer of the parameter; some of them to narrower parameters,
/// where a cast keeps the low bits; and to a two-state parameter. The last
/// two flags say which reference reads the initializer.
fn wide_real_cases() -> Vec<WideReal> {
    let finite = [
        "-2.5",
        "R",
        "2.5",
        "-0.5",
        "0.5",
        "-1.5",
        "1.5",
        "-3.0",
        "1.5e-5",
        "4503599627370497.0",
        "2.0**127",
        "-(2.0**127)",
        "2.0**128",
        "-(2.0**128)",
        "1e40",
        "-1e40",
        "2.0**200 + 2.0**150",
        "-(2.0**200 + 2.0**150)",
        "1e300",
        "1.7976931348623157e308",
        "2.0**1000",
    ];
    let mut cases = Vec::new();
    for (text, width, two_state, icarus, verilator) in finite
        .iter()
        .map(|&text| (text, 200, false, true, true))
        .chain(
            [
                ("1e40", 130),
                ("1e40", 100),
                ("-(2.0**128)", 129),
                ("2.0**127", 128),
                ("-(2.0**127)", 128),
                ("2.0**200 + 2.0**150", 160),
                ("2.0**128 + 2.0**80", 101),
                ("-2.5", 65),
                ("-2.5", 9),
                ("4503599627370497.0", 53),
                ("4503599627370497.0", 52),
            ]
            .map(|(text, width)| (text, width, false, true, true)),
        )
        .chain(
            finite
                .iter()
                .take(6)
                .map(|&text| (text, 64, true, true, true)),
        )
        .chain(["1.0/0.0", "-1.0/0.0", "0.0/0.0"].iter().flat_map(|&text| {
            [
                (text, 200, false, true, false),
                (text, 64, true, false, true),
            ]
        }))
    {
        for cast in [false, true] {
            cases.push(WideReal {
                id: cases.len(),
                text,
                width,
                two_state,
                cast,
                icarus: icarus && !cast,
                verilator,
            });
        }
    }
    cases
}

/// The module of the wide real cases: each parameter prints its value with
/// `%h`, as the references print it for a value of its width.
fn wide_real_module(cases: &[WideReal]) -> String {
    let mut source = String::from("module top;\nlocalparam real R = -2.5;\n");
    for case in cases {
        let target = if case.two_state {
            "longint".to_owned()
        } else {
            format!("[{}:0]", case.width - 1)
        };
        let initializer = if case.cast {
            let cast = if case.two_state {
                "longint".to_owned()
            } else {
                case.width.to_string()
            };
            format!("{cast}'({})", case.text)
        } else {
            case.text.to_owned()
        };
        source.push_str(&format!(
            "localparam {target} P{} = {initializer};\n",
            case.id
        ));
    }
    source.push_str("initial begin\n");
    for case in cases {
        source.push_str(&format!(
            "$display(\"%0d %h\", {}, P{});\n",
            case.id, case.id
        ));
    }
    source.push_str("$finish;\nend\nendmodule\n");
    source
}

/// The bits of an integral value as `%h` prints them inside their width: a
/// digit for each four bits, zero padded, and `x` for a digit with an
/// unknown bit.
fn printed_hex(value: &Value) -> Option<String> {
    let Value::Int(bits, _) = value else {
        return None;
    };
    let text = bits.to_string();
    let pad = (4 - text.len() % 4) % 4;
    let padded = format!("{}{text}", "0".repeat(pad));
    Some(
        padded
            .as_bytes()
            .chunks(4)
            .map(|nibble| {
                match u8::from_str_radix(std::str::from_utf8(nibble).expect("ascii"), 2) {
                    Ok(digit) => format!("{digit:x}"),
                    Err(_) => "x".to_owned(),
                }
            })
            .collect(),
    )
}

/// Compares a reference's output with this crate's: each parameter's value
/// in its own type. Returns the mismatches and the cases compared.
fn compare_wide_reals(
    name: &str,
    cases: &[WideReal],
    source: &str,
    output: &str,
) -> (Vec<String>, usize) {
    let parse: Parse = Language::SystemVerilog.parse(source);
    assert!(
        parse.is_ok(),
        "the generated module does not parse:\n{}\n{}",
        parse.render("top.v"),
        source.lines().take(6).collect::<Vec<_>>().join("\n")
    );
    let module = ast::ModuleDecl::cast(
        parse
            .syntax()
            .child_node(SyntaxKind::MODULE_DECL)
            .expect("a module"),
    )
    .expect("a module declaration");
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    let mut expressions = BTreeMap::new();
    let mut reported = Vec::new();
    for item in module.items() {
        if let ast::Item::Param(decl) = &item {
            for assign in decl.assignments() {
                let id = assign
                    .name()
                    .unwrap_or_default()
                    .strip_prefix('P')
                    .and_then(|rest| rest.parse::<usize>().ok());
                if let (Some(id), Some(value)) = (id, assign.value()) {
                    expressions.insert(id, value);
                }
            }
        }
        scope.add_item(&item, &mut diagnostics);
        reported.extend(diagnostics.messages());
        diagnostics = Diagnostics::new();
    }
    let longint = DataType::Vector(VectorType::scalar(ElementType::Longint));
    let seen = parse_output(output);
    let mut mismatches = Vec::new();
    for case in cases {
        let ty = if case.two_state {
            longint.clone()
        } else {
            DataType::vector(case.width, Sign::Unsigned)
        };
        let what = format!(
            "case {} `{}` {} a {}-bit {} parameter",
            case.id,
            case.text,
            if case.cast { "cast to" } else { "given to" },
            case.width,
            if case.two_state {
                "two-state"
            } else {
                "four-state"
            }
        );
        let Some(expression) = expressions.get(&case.id) else {
            mismatches.push(format!("{what}: no parameter in the module"));
            continue;
        };
        let mut diagnostics = Diagnostics::new();
        let value = Evaluator::new(&scope, &mut diagnostics).evaluate(expression, Some(&ty));
        let Some(value) = value else {
            mismatches.push(format!(
                "{what}: no value here, {:?}",
                diagnostics.messages()
            ));
            continue;
        };
        let Some(expected) = printed_hex(&value) else {
            mismatches.push(format!("{what}: not an integral value here"));
            continue;
        };
        match seen.get(&case.id) {
            Some(found) if *found == expected => {}
            _ => mismatches.push(format!(
                "{name}: {what}: this crate prints {expected}, {name} {:?}",
                seen.get(&case.id)
            )),
        }
    }
    if !reported.is_empty() {
        mismatches.push(format!(
            "{name}: this crate reported diagnostics on the generated module: {reported:?}"
        ));
    }
    (mismatches, cases.len())
}

/// A real converted to an integral value is rounded to the nearest integer,
/// away from zero at a half, and written in two's complement in the
/// target's width (IEEE 1364-2005 §4.8.2, §5.4.1; IEEE 1800-2017 §6.24.1
/// for a cast), beyond 128 bits as below them, and a NaN or an infinity
/// names no integer. Icarus Verilog 13.0 refuses a size cast whose operand
/// is a real, so the casts are compared with Verilator 5.054 alone. For a
/// NaN or an infinity Icarus Verilog 13.0 prints `x` where Verilator 5.054
/// prints `0`: a four-state parameter is compared with Icarus Verilog 13.0
/// and a two-state one with Verilator 5.054 (IEEE 1800-2017 §6.11.2).
#[test]
fn reals_converted_to_wide_values_match_the_references() {
    let needs_both = "the run compares a real converted to an integral value with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "widereals");
    let cases = wide_real_cases();
    let read_by = |flag: fn(&WideReal) -> bool| -> Vec<WideReal> {
        cases.iter().filter(|case| flag(case)).cloned().collect()
    };
    let verilator_cases = read_by(|case| case.verilator);
    let icarus_cases = read_by(|case| case.icarus);
    let verilator_source = wide_real_module(&verilator_cases);
    let icarus_source = wide_real_module(&icarus_cases);
    let verilator_output = run_verilator(&dir, "widereals", &verilator_source);
    let icarus_output = run_iverilog(&dir, "widerealsicarus", &icarus_source);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, cases, source, output) in [
        (
            "verilator",
            &verilator_cases,
            &verilator_source,
            &verilator_output,
        ),
        ("iverilog", &icarus_cases, &icarus_source, &icarus_output),
    ] {
        let (found, count) = compare_wide_reals(name, cases, source, output);
        mismatches.extend(found);
        comparisons += count;
    }
    // The references are compared with each other on the cases both ran.
    let (icarus_seen, verilator_seen) = (
        parse_output(&icarus_output),
        parse_output(&verilator_output),
    );
    let disagreements: Vec<String> = icarus_cases
        .iter()
        .filter(|case| case.verilator)
        .filter(|case| icarus_seen.get(&case.id) != verilator_seen.get(&case.id))
        .map(|case| {
            format!(
                "`{}` in {} bits: iverilog {:?}, verilator {:?}",
                case.text,
                case.width,
                icarus_seen.get(&case.id),
                verilator_seen.get(&case.id)
            )
        })
        .collect();
    eprintln!(
        "{comparisons} comparisons of a real converted to an integral value, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        disagreements.is_empty(),
        "the references disagree: {disagreements:?}"
    );
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// Parameter initializers with `$bits` of a value of the string type (IEEE
/// 1800-2017 §20.6, §6.16): 8 for each of its characters. Icarus Verilog
/// 13.0 reads them of a string parameter that is not empty; it prints 8 for
/// an empty string and 1 for a string local or argument of a constant
/// function, so those are in [`STRING_SIZE_FUNCTIONS`], compared with
/// Verilator 5.054 alone.
const STRING_SIZES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string zs = \"Hello, World\"; localparam string zt = \"ab\"; \
         localparam string zu = \"The quick brown fox\";",
    functions: "",
};

/// The `$bits` of the strings of [`STRING_SIZES`].
fn string_size_cases() -> Vec<Case> {
    cases_of(&[
        "$bits(zs)",
        "$bits(zt)",
        "$bits(zu)",
        "$bits({zs, \"!\"})",
        "$bits(zs) == 8 * zs.len()",
    ])
}

#[test]
fn bits_of_a_string_value_match_both_references() {
    let needs_both = "the run compares `$bits` of a string value with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringsizes");
    let cases = string_size_cases();
    let source = module(&STRING_SIZES, &cases);
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, output) in [
        ("iverilog", run_iverilog(&dir, "stringsizes", &source)),
        ("verilator", run_verilator(&dir, "stringsizes", &source)),
    ] {
        let (found, count) = compare(name, &STRING_SIZES, &cases, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of `$bits` of a string value, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// `$bits` of a string in a constant function, and of a string that is
/// empty or built from an integral value (IEEE 1800-2017 §20.6, §6.16,
/// §13.4). Icarus Verilog 13.0 prints 1 for `$bits` of a string local or
/// argument of a constant function and 8 for an empty string, and refuses
/// the integral initializer of a string parameter, so Verilator 5.054 alone
/// is the reference.
const STRING_SIZE_FUNCTIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations:
        "localparam string zf = \"Hello, World\"; localparam string ze = \"\"; localparam string zh = 24'h6162ff;",
    functions: "function automatic int zf_argument(input string s); return $bits(s); endfunction \
         function automatic int zf_local(); string t = \"abcd\"; return $bits(t); endfunction \
         function automatic int zf_grow(input string s); string t; t = s; t = {t, \"c\"}; return $bits(t); endfunction \
         function automatic int zf_element(); string names[2]; names[0] = \"ab\"; names[1] = \"c\"; \
         return $bits(names[1]); endfunction",
};

/// The `$bits` of the strings of [`STRING_SIZE_FUNCTIONS`].
fn string_size_function_cases() -> Vec<Case> {
    cases_of(&[
        "$bits(ze)",
        "$bits(zh)",
        "$bits(zf.toupper())",
        "$bits(zf.substr(7, 11))",
        "zf_argument(zf)",
        "zf_argument(ze)",
        "zf_local()",
        "zf_grow(zf)",
        "zf_grow(ze)",
        "zf_element()",
    ])
}

#[test]
fn bits_of_strings_in_constant_functions_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 prints 1 for `$bits` of a string local or argument of a constant function and 8 for an empty string",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringsizefn");
    let cases = string_size_function_cases();
    let source = module(&STRING_SIZE_FUNCTIONS, &cases);
    let output = run_verilator(&dir, "stringsizefn", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &STRING_SIZE_FUNCTIONS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of `$bits` of a string in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Parameter initializers with `inside` over strings (IEEE 1800-2017
/// §11.4.13, §6.16, Table 6-9): each member is compared by `==` and each
/// range by its bounds, an integral member taking the conversion an
/// assignment to a string makes. Icarus Verilog 13.0 reads no `inside`
/// expression (`sorry: "inside" expressions not supported yet`), so
/// Verilator 5.054 alone is the reference. A range of bare integral bounds
/// beside a string, which Verilator 5.054 reads as no match and this crate
/// reports as the error Table 6-9 gives the ordering, is not a case.
/// The rule tests also cover selectors whose membership changes when
/// Verilator widens their arithmetic to 64 bits before string conversion.
const STRING_SETS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations:
        "localparam string ns = \"ab\"; localparam string ne = \"\"; localparam string nb = \"b\"; \
         localparam string nl = \"aa\"; localparam string nh = \"ac\"; \
         localparam string nf = 16'hffff; localparam string mark = \"!\";",
    functions: "",
};

/// The `inside` of the strings of [`STRING_SETS`].
fn string_set_cases() -> Vec<Case> {
    cases_of(&[
        "(4'hf + 4'h1) inside {4'h0, 8'h80}",
        "(4'hf + 4'h1) inside {4'h0, 8'h80, ns}",
        "8'shff inside {nf}",
        "8'shff inside {16'sh7fff}",
        "8'shff inside {nf, 16'sh7fff}",
        "8'shff inside {16'sh7fff, nf}",
        "((8'h61 << 10) >> 10) inside {mark, 16'h7fff}",
        "((8'h61 << 10) >> 10) inside {16'h7fff, mark}",
        "ns inside {\"ab\", \"c\"}",
        "ns inside {\"c\"}",
        "ns inside {ns, \"c\"}",
        "ne inside {\"\"}",
        "ne inside {ne}",
        "ne inside {\"c\"}",
        "nb inside {\"ab\", \"c\"}",
        "ns inside {8'h63}",
        "ns inside {16'h6162}",
        "ns inside {24'h610062}",
        "nb inside {8'h62}",
        "nb inside {32'h00000062}",
        "8'h62 inside {ns, nb}",
        "8'h63 inside {ns, nb}",
        "\"ab\" inside {ns}",
        "\"b\" inside {ns, nb}",
        "ns inside {[\"aa\":\"ac\"]}",
        "ns inside {[\"ab\":\"ab\"]}",
        "ns inside {[\"ac\":\"ae\"]}",
        "ns inside {\"zz\", [\"aa\":\"ab\"]}",
        "ne inside {[\"\":\"a\"]}",
        "ne inside {[\"a\":\"c\"]}",
        "ns inside {[nl:nh]}",
        "ns inside {[\"aa\":nh]}",
        "{ns, \"c\"} inside {\"abc\"}",
    ])
}

#[test]
fn inside_of_strings_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no `inside` expression",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringsets");
    let cases = string_set_cases();
    let source = module(&STRING_SETS, &cases);
    let output = run_verilator(&dir, "stringsets", &source);
    let (mismatches, comparisons) =
        compare("verilator", &STRING_SETS, &cases, &source, &output, true);
    assert_eq!(comparisons, cases.len());
    eprintln!(
        "{comparisons} comparisons of `inside` of strings, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// `inside` of integral operands with string literals (IEEE 1364-2005
/// §2.6.1; IEEE 1800-2017 §11.4.13): a literal is the unsigned constant it
/// stands for, as the operand and as a member, beside other values and
/// ranges. Icarus Verilog 13.0 reads no `inside` expression, so Verilator
/// 5.054 alone is the reference.
const LITERAL_SETS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "",
    functions: "",
};

/// The `inside` of string literals of [`LITERAL_SETS`].
fn literal_set_cases() -> Vec<Case> {
    cases_of(&[
        "8'h61 inside {\"a\", 8'h62}",
        "8'h63 inside {\"a\", 8'h62}",
        "\"a\" inside {\"a\"}",
        "97 inside {\"a\", \"b\"}",
        "16'h6162 inside {\"ab\"}",
        "\"ab\" inside {\"aa\", \"ab\"}",
        "\"a\" inside {[\"a\":\"b\"]}",
        "\"b\" inside {[\"a\":\"b\"]}",
        "8'h61 inside {1, \"a\", [97:98]}",
        "8'h64 inside {1, \"a\", [97:98]}",
    ])
}

#[test]
fn inside_of_string_literals_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no `inside` expression",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "literalsets");
    let cases = literal_set_cases();
    let source = module(&LITERAL_SETS, &cases);
    let output = run_verilator(&dir, "literalsets", &source);
    let (mismatches, comparisons) =
        compare("verilator", &LITERAL_SETS, &cases, &source, &output, true);
    assert_eq!(comparisons, cases.len());
    eprintln!(
        "{comparisons} comparisons of `inside` of string literals, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Constant functions with `inside` over strings (IEEE 1800-2017 §11.4.13,
/// §13.4, §6.16): of two arguments, of a local, of an element of an array
/// of strings and of a member of a struct, with a range whose bounds are
/// arguments, in a loop and in a string grown by a concatenation. Icarus
/// Verilog 13.0 reads no `inside` expression, so Verilator 5.054 alone is
/// the reference.
const STRING_SET_FUNCTIONS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string fs = \"ab\"; localparam string fe = \"\"; \
         typedef struct { string name; int n; } fs_item_t;",
    functions: "function automatic int fs_member(input string a, input string b); return a inside {\"ab\", b}; endfunction \
         function automatic int fs_range(input string a); return a inside {[\"aa\":\"ac\"]}; endfunction \
         function automatic int fs_bounds(input string a, input string low, input string high); \
         return a inside {[low:high]}; endfunction \
         function automatic int fs_local(); string t = \"ab\"; string u = \"\"; \
         return (t inside {\"c\", [\"aa\":\"ab\"]}) * 10 + (u inside {[\"\":\"a\"]}); endfunction \
         function automatic int fs_loop(); string names[3] = '{\"pear\", \"fig\", \"apple\"}; int i; int hits = 0; \
         for (i = 0; i < 3; i++) if (names[i] inside {\"fig\", \"plum\"}) hits++; return hits; endfunction \
         function automatic int fs_struct(input string s); fs_item_t it; it.name = s; return it.name inside {\"ab\"}; endfunction \
         function automatic int fs_grow(input string a); string s; s = a; s = {s, \"c\"}; return s inside {\"abc\"}; endfunction \
         function automatic int fs_number(input string a); return 8'h62 inside {a, 8'h63}; endfunction",
};

/// The calls of the constant functions of [`STRING_SET_FUNCTIONS`].
fn string_set_function_cases() -> Vec<Case> {
    cases_of(&[
        "fs_member(fs, \"ho\")",
        "fs_member(\"b\", \"c\")",
        "fs_member(\"b\", \"b\")",
        "fs_member(fe, fe)",
        "fs_range(fs)",
        "fs_range(\"b\")",
        "fs_range(\"ac\")",
        "fs_range(\"ad\")",
        "fs_bounds(fs, \"aa\", \"ac\")",
        "fs_bounds(fs, \"b\", \"ac\")",
        "fs_bounds(fe, fe, \"aa\")",
        "fs_local()",
        "fs_loop()",
        "fs_struct(\"ab\")",
        "fs_struct(\"aa\")",
        "fs_grow(fs)",
        "fs_grow(fe)",
        "fs_number(\"ab\")",
        "fs_number(\"b\")",
        "fs_number(\"c\")",
    ])
}

#[test]
fn inside_of_strings_in_constant_functions_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no `inside` expression",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringsetfn");
    let cases = string_set_function_cases();
    let source = module(&STRING_SET_FUNCTIONS, &cases);
    let output = run_verilator(&dir, "stringsetfn", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &STRING_SET_FUNCTIONS,
        &cases,
        &source,
        &output,
        true,
    );
    assert_eq!(comparisons, cases.len());
    eprintln!(
        "{comparisons} comparisons of `inside` of strings in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Constant functions with a `case` whose selector is a string (IEEE
/// 1800-2017 §12.5, §13.4, §6.16): an argument, a local, a literal, an
/// element of an array of strings and a member of a struct; arms of string
/// literals, of a string parameter and of an integral value; several
/// expressions in one arm; `default`; no arm that matches; `casez` and
/// `casex`; a loop and a nested `case`; and an integral selector beside a
/// string arm. Icarus Verilog 13.0 aborts on an assertion where a constant
/// function runs a `case` with a string selector, so Verilator 5.054 alone
/// is the reference.
const STRING_CASES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string cs = \"ab\"; localparam string ce = \"\"; \
         typedef struct { string name; int n; } cs_item_t;",
    functions: "function automatic int sc_arm(input string s); \
         case (s) \"ab\": return 1; \"c\", \"d\": return 2; cs: return 3; default: return 0; endcase endfunction \
         function automatic int sc_default(input string s); case (s) \"zz\": return 1; default: return 9; endcase endfunction \
         function automatic int sc_fall(input string s); case (s) \"zz\": return 1; endcase return 7; endfunction \
         function automatic int sc_local(); string t = \"c\"; case (t) \"ab\": return 1; \"c\": return 2; default: return 0; endcase endfunction \
         function automatic int sc_literal(); case (\"ab\") cs: return 1; default: return 0; endcase endfunction \
         function automatic int sc_integral(input string s); case (s) 8'h62: return 2; \"ab\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_number(input int x); case (x) cs: return 5; \"a\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_casez(input string s); casez (s) \"ab\": return 1; \"c\": return 2; default: return 0; endcase endfunction \
         function automatic int sc_casex(input string s); casex (s) \"ab\": return 1; \"c\": return 2; default: return 0; endcase endfunction \
         function automatic int sc_member(input string s); cs_item_t it; it.name = s; \
         case (it.name) \"ab\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_loop(); string names[2]; int i; int n; names[0] = \"ab\"; names[1] = \"cd\"; n = 0; \
         for (i = 0; i < 2; i++) begin case (names[i]) \"ab\": n++; \"cd\": n += 10; endcase end return n; endfunction \
         function automatic int sc_concat(input string s); case ({s, \"c\"}) \"abc\": return 1; default: return 0; endcase endfunction \
         function automatic int sc_nested(input string s); case (s) \"ab\": begin case (s) \"zz\": return 9; default: return 1; endcase end \
         default: return 0; endcase endfunction \
         function automatic int sc_empty(input string s); case (s) ce: return 1; \"\": return 2; default: return 0; endcase endfunction",
};

/// The calls of the constant functions of [`STRING_CASES`].
fn string_case_cases() -> Vec<Case> {
    cases_of(&[
        "sc_arm(\"ab\")",
        "sc_arm(\"c\")",
        "sc_arm(\"d\")",
        "sc_arm(cs)",
        "sc_arm(\"x\")",
        "sc_default(\"zz\")",
        "sc_default(\"q\")",
        "sc_fall(\"zz\")",
        "sc_fall(\"q\")",
        "sc_local()",
        "sc_literal()",
        "sc_integral(\"b\")",
        "sc_integral(\"ab\")",
        "sc_integral(\"x\")",
        "sc_number(97)",
        "sc_number(16'h6162)",
        "sc_number(24'h006162)",
        "sc_number(5)",
        "sc_casez(\"ab\")",
        "sc_casez(\"c\")",
        "sc_casez(\"x\")",
        "sc_casex(\"ab\")",
        "sc_casex(\"c\")",
        "sc_casex(\"x\")",
        "sc_member(\"ab\")",
        "sc_member(\"aa\")",
        "sc_loop()",
        "sc_concat(\"ab\")",
        "sc_concat(\"x\")",
        "sc_nested(\"ab\")",
        "sc_nested(\"zz\")",
        "sc_empty(\"\")",
        "sc_empty(\"a\")",
    ])
}

#[test]
fn cases_of_strings_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 aborts where a constant function runs a `case` with a string selector",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "stringcases");
    let cases = string_case_cases();
    let source = module(&STRING_CASES, &cases);
    let output = run_verilator(&dir, "stringcases", &source);
    let (mismatches, comparisons) =
        compare("verilator", &STRING_CASES, &cases, &source, &output, true);
    assert_eq!(comparisons, cases.len());
    eprintln!(
        "{comparisons} comparisons of a `case` of strings in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// `case ... inside` in a constant function (IEEE 1800-2017 §12.5.2):
/// integral values of one and of several widths beside an `int` selector, a
/// negative value, a value computed from a parameter, a string selector
/// beside string literals and a string parameter, `default`, and no arm
/// that matches. Verilator 5.054 reads no range of an arm where a constant
/// is needed, and reads no arm with a `?` as matching there; Icarus
/// Verilog 13.0 does not parse `case ... inside`. Verilator 5.054 alone is
/// the reference, and the ranges and the wildcards are checked against the
/// standard in `tests/typing_sv.rs`.
const INSIDE_CASES: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "localparam string ns = \"ab\"; localparam int nb = 2;",
    functions: "function automatic int ic_values(input int x); \
         case (x) inside 1, 2: return 1; nb + 1: return 2; default: return 0; endcase endfunction \
         function automatic int ic_signed(input int x); case (x) inside -1: return 1; 0: return 2; default: return 0; endcase endfunction \
         function automatic int ic_narrow(input int x); case (x) inside 8'h7f: return 1; 16'h0100: return 2; default: return 0; endcase endfunction \
         function automatic int ic_wide(input logic [15:0] x); case (x) inside 16'h00ff: return 1; 8'hfe: return 2; default: return 0; endcase endfunction \
         function automatic int ic_string(input string s); case (s) inside \"ab\": return 1; \"c\", \"d\": return 2; ns: return 3; default: return 0; endcase endfunction \
         function automatic int ic_fall(input int x); case (x) inside 7: return 1; endcase return 4; endfunction",
};

/// The calls of the constant functions of [`INSIDE_CASES`].
fn inside_case_cases() -> Vec<Case> {
    cases_of(&[
        "ic_values(0)",
        "ic_values(1)",
        "ic_values(2)",
        "ic_values(3)",
        "ic_values(5)",
        "ic_signed(-1)",
        "ic_signed(0)",
        "ic_signed(1)",
        "ic_narrow(127)",
        "ic_narrow(256)",
        "ic_narrow(1)",
        "ic_wide(16'h00ff)",
        "ic_wide(16'h00fe)",
        "ic_wide(16'hfffe)",
        "ic_wide(1)",
        "ic_string(\"ab\")",
        "ic_string(\"c\")",
        "ic_string(\"d\")",
        "ic_string(\"x\")",
        "ic_fall(7)",
        "ic_fall(1)",
    ])
}

#[test]
fn cases_inside_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 does not parse `case ... inside`",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "insidecases");
    let cases = inside_case_cases();
    let source = module(&INSIDE_CASES, &cases);
    let output = run_verilator(&dir, "insidecases", &source);
    let (mismatches, comparisons) =
        compare("verilator", &INSIDE_CASES, &cases, &source, &output, true);
    assert_eq!(comparisons, cases.len());
    eprintln!(
        "{comparisons} comparisons of a `case ... inside` in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Neither reference accepts a tagged union (§7.3.2). Run the same
/// computation with separate variables for the discriminator and payloads.
#[test]
fn unpacked_tagged_choices_match_explicit_branches() {
    let cases = cases_of(&["f(0)", "f(1)", "f(2)", "f(-1)", "f(255)", "f(257)"]);
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: r#"function automatic int f(input int n);
            typedef union tagged { void Empty; string Text; byte Num; } choice_t;
            choice_t u;
            if (n == 0) u = tagged Empty;
            else if (n == 1) u = tagged Text "abc";
            else u = tagged Num n;
            case (u) matches
              tagged Empty: return 42;
              tagged Text .s: return s.len();
              tagged Num .b: return b;
            endcase
          endfunction"#,
    };
    let explicit = Fixture {
        functions: r#"function automatic int f(input int n);
            int kind;
            string s;
            byte b;
            if (n == 0) kind = 0;
            else if (n == 1) begin kind = 1; s = "abc"; end
            else begin kind = 2; b = n; end
            case (kind)
              0: return 42;
              1: return s.len();
              default: return b;
            endcase
          endfunction"#,
        ..fixture
    };
    compare_twin(
        &["iverilog", "verilator"],
        "unpacked-tagged",
        "unpacked tagged choices",
        &fixture,
        &cases,
        &runtime_module(&explicit, &cases),
    );
}

/// A cast of an unpacked array or struct to a type that matches its own or
/// is equivalent to it gives what a variable of that type holds once
/// assigned the operand (IEEE 1800-2017 §6.22.2, §6.24.1). Both references
/// reject the casts with explicit targets. Verilator runs the same functions
/// with plain assignments. Icarus Verilog 13.0 rejects unpacked structs.
/// The struct is a type of the module, as Verilator 5.054
/// stops with an internal error on a typedef in a function it runs
/// (`Unknown node type reached emitter: TYPEDEF`).
#[test]
fn casts_to_an_equivalent_unpacked_type_match_the_plain_assignment() {
    let cases = cases_of(&["ec_array()", "ec_struct()", "ec_bounds()", "ec_const()"]);
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } ec_s_t;",
        functions: "function automatic int ec_array(); int b[2] = '{1, 2}; int a[2]; \
            a = type(a)'(b); return a[0] * 10 + a[1]; endfunction \
            function automatic int ec_struct(); ec_s_t b = '{3, 4}; ec_s_t a; \
            a = ec_s_t'(b); return 10 * a.x + a.y; endfunction \
            function automatic int ec_bounds(); int b[3:2] = '{7, 9}; int a[0:1]; \
            a = type(a)'(b); return $left(a) * 100 + a[0] * 10 + a[1]; endfunction \
            function automatic int ec_const(); int b[2] = '{5, 6}; int a[2]; \
            a = const'(b); return a[0] * 10 + a[1]; endfunction",
    };
    let plain = runtime_module(&fixture, &cases)
        .replace("type(a)'(b)", "b")
        .replace("ec_s_t'(b)", "b")
        .replace("const'(b)", "b");
    assert_eq!(plain.matches(" a = b;").count(), cases.len(), "{plain}");
    compare_twin(
        &["verilator"],
        "equivalent-casts",
        "casts to an equivalent unpacked type",
        &fixture,
        &cases,
        &plain,
    );
}

/// Verilator 5.054 reads the `const'` cast itself at run time (§6.24.1).
/// Icarus Verilog 13.0 rejects the syntax.
#[test]
fn a_const_cast_of_a_queue_conditional_matches_verilator() {
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: "function automatic int pick_queue(input bit take_short);
                      int a[$:1] = '{1};
                      int b[$] = '{7, 8, 9};
                      int r[$];
                      r = const'(take_short ? a : b);
                      return 10 * r.size() + r[$];
                    endfunction",
    };
    compare_at_runtime(
        &["verilator"],
        "const-queue-cast",
        "const casts of a queue conditional",
        &fixture,
        &cases_of(&["pick_queue(0)", "pick_queue(1)"]),
    );
}

/// The cast and plain assignment keep the first two rows in left-to-right
/// order (§6.24.1, §7.6, §7.10.5). Verilator 5.054 reverses each row on
/// assignment when its range changes direction inside a queue. Icarus
/// Verilog 13.0 rejects the declarations.
#[test]
fn a_queue_cast_keeps_element_order_when_the_bound_and_ranges_change() {
    let cast = "function automatic int f();
        int b[$][3:2] = '{'{7, 9}, '{4, 5}, '{1, 2}};
        int a[$:1][0:1];
        a = type(a)'(b);
        return 100 * a.size() + 10 * a[0][0] + a[0][1];
    endfunction";
    let plain = cast.replace("type(a)'(b)", "b");
    for function in [cast, &plain] {
        let scope = typing_common::scope_of_sv(function);
        assert_eq!(typing_common::eval_sv(&scope, "f()").to_i128(), Some(279));
    }
    if have_reference("verilator", "check the order of a queue's array elements") {
        let dir = Scratch::new("iapyx-typing-differential", "queue-cast");
        let source = format!(
            "module top; {plain} initial begin $display(\"result %0d\", f()); $finish; end endmodule\n"
        );
        let output = run_verilator(&dir, "queue_cast", &source);
        assert!(output.lines().any(|line| line == "result 297"), "{output}");
    }
}

/// Each function casts to a queue (IEEE 1800-2017 §6.24.3), the one
/// bit-stream cast to an unpacked type both references read. Icarus Verilog
/// 13.0 stops on a failed assertion where the function is automatic.
#[test]
fn bit_stream_casts_to_a_queue_match_the_references() {
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef byte bq_t[$]; typedef shortint hq_t[$];",
        functions: "function int bytes(input int bits); bq_t q; q = bq_t'(bits); \
                      return 1000 * q.size() + q[0] + 2 * q[3]; endfunction \
                    function int halves(input int bits); hq_t q; q = hq_t'(bits); \
                      return q[0] - 2 * q[1] + q.size(); endfunction",
    };
    compare_at_runtime(
        &["iverilog", "verilator"],
        "queue-bit-stream",
        "bit-stream casts to a queue",
        &fixture,
        &cases_of(&[
            "bytes(32'h12345678)",
            "bytes(32'hff0102fe)",
            "halves(32'h12345678)",
            "halves(32'hfffe0003)",
        ]),
    );
}

/// The functions cast as this crate reads it (IEEE 1800-2017 §6.24.3) and,
/// in the twin Verilator 5.054 runs, unpack the same bits with a streaming
/// concatenation on the left-hand side (§11.4.14.3), pack them with one on
/// the right, or copy the elements of the array one by one: Verilator stops
/// with an internal error on the assignment of a fixed-size array to a
/// queue (§7.6). Icarus Verilog 13.0 reads neither streaming concatenations
/// nor unpacked structs.
#[test]
fn bit_stream_casts_match_verilators_streams() {
    let mut twin = String::new();
    let mut cast = String::new();
    let mut calls = Vec::new();
    for (name, body, written, streamed) in [
        (
            "fixed",
            "byte a[4]; @ return a[0] * 1000 + a[1] - a[2] + 7 * a[3];",
            "a = type(a)'(bits);",
            "{>>{a}} = bits;",
        ),
        (
            "down",
            "byte a[3:0]; @ return a[0] * 1000 + a[1] - a[2] + 7 * a[3];",
            "a = type(a)'(bits);",
            "{>>{a}} = bits;",
        ),
        (
            "record",
            "bs_s_t r; @ return 3 * r.hi + r.b - 5 * r.lo;",
            "r = bs_s_t'(bits);",
            "{>>{r}} = bits;",
        ),
        (
            "grown",
            "shortint a[]; @ return a[0] * 10 + a[1] + a.size();",
            "a = type(a)'(bits);",
            "{>>{a}} = bits;",
        ),
        (
            "packed_array",
            "shortint h[2]; int x; h[0] = bits[15:0]; h[1] = bits[31:16]; @ return x;",
            "x = int'(h);",
            "x = {>>{h}};",
        ),
        (
            "packed_queue",
            "byte q[$]; int x; for (int i = 0; i < 4; i++) q.push_front(bits[8*i +: 8] + i); \
             @ return x;",
            "x = int'(q);",
            "x = {>>{q}};",
        ),
        (
            "regrouped",
            "byte a[4]; shortint h[2]; int x; for (int i = 0; i < 4; i++) a[i] = bits[8*i +: 8]; \
             @ return 3 * h[0] + h[1];",
            "h = type(h)'(a);",
            "x = {>>{a}}; {>>{h}} = x;",
        ),
        (
            "kind",
            "int a[2]; int q[$]; a[0] = bits; a[1] = 9; @ return q.size() * 100 + q[0] - q[1];",
            "q = type(q)'(a);",
            "foreach (a[i]) q.push_back(a[i]);",
        ),
    ] {
        for (functions, statement) in [(&mut cast, written), (&mut twin, streamed)] {
            functions.push_str(&format!(
                "function automatic int bs_{name}(input logic [31:0] bits); {} endfunction\n",
                body.replace('@', statement)
            ));
        }
        for bits in ["32'h12345678", "32'hfe01807f"] {
            calls.push(format!("bs_{name}({bits})"));
        }
    }
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    let cases = cases_of(&calls);
    let declarations = "typedef struct { shortint hi; byte b; byte lo; } bs_s_t;";
    let fixture = |functions| Fixture {
        language: Language::SystemVerilog,
        declarations,
        functions,
    };
    compare_twin(
        &["verilator"],
        "bit-stream-casts",
        "bit-stream casts",
        &fixture(&cast),
        &cases,
        &runtime_module(&fixture(&twin), &cases),
    );
}

/// What each reference says of a cast of an unpacked array or struct to its
/// own type (IEEE 1800-2017 §6.24.1), which this crate reads: Verilator
/// 5.054 takes the operand of a cast for a number and does not cast a
/// struct, and Icarus Verilog 13.0 parses no `type(a)'(b)` and reads no
/// unpacked struct.
#[test]
fn the_references_refuse_a_cast_to_an_equivalent_unpacked_type() {
    assert_references_refuse(
        "equivalent-casts-refused",
        &[
            (
                "array",
                "int b[2] = '{1, 2}; int a[2]; a = type(a)'(b); return a[0] * 10 + a[1];",
                "syntax error",
                "Operator CAST expects a numeric Cast expr operand",
            ),
            (
                "struct",
                "typedef struct { int x; int y; } s_t; s_t b = '{3, 4}; s_t a; a = s_t'(b); \
                 return 10 * a.x + a.y;",
                "Unpacked structs not supported",
                "Casting non-simple data type",
            ),
        ],
    );
}

/// What each reference says of the bit-stream casts (IEEE 1800-2017
/// §6.24.3) and of a cast between kinds of array (§6.24.1, §7.6) that this
/// crate reads and it does not.
#[test]
fn the_references_refuse_most_bit_stream_casts() {
    assert_references_refuse(
        "bit-stream-casts-refused",
        &[
            (
                "to_array",
                "typedef byte b_t[4]; b_t a; a = b_t'(32'h12345678); return a[0];",
                "",
                "Unsupported: static cast to 'byte$[0:3]' from",
            ),
            (
                "to_struct",
                "typedef struct { shortint hi; shortint lo; } s_t; s_t s; \
                 s = s_t'(32'h12345678); return s.hi;",
                "Unpacked structs not supported",
                "Casting non-simple data type",
            ),
            (
                "from_array",
                "byte a[4] = '{1, 2, 3, 4}; return int'(a);",
                "needs an array index here",
                "Unsupported: static cast to 'int' from 'byte$[0:3]'",
            ),
            (
                "to_kind",
                "typedef int q_t[$]; int b[2] = '{7, 9}; q_t q; q = q_t'(b); return q[1];",
                "needs an array index here",
                "Unsupported: static cast to 'int$[$]' from 'int$[0:1]'",
            ),
        ],
    );
}

/// Asserts that each reference refuses the body of a constant function with
/// the words given for it, Icarus Verilog's before Verilator's.
fn assert_references_refuse(tag: &str, rows: &[(&str, &str, &str, &str)]) {
    let task = "record what the reference says of a cast of an unpacked array or struct";
    let icarus = have_reference("iverilog", task);
    let verilator = have_reference("verilator", task);
    let dir = Scratch::new("iapyx-typing-differential", tag);
    for (name, body, icarus_says, verilator_says) in rows {
        let file = dir.path().join(format!("{name}.sv"));
        std::fs::write(
            &file,
            format!(
                "module m;\nfunction automatic int f(); {body} endfunction\n\
                 initial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
            ),
        )
        .unwrap();
        if icarus {
            let out = std::process::Command::new("iverilog")
                .args(["-g2012", "-s", "m", "-o"])
                .arg(dir.path().join(format!("{name}.vvp")))
                .arg(&file)
                .output()
                .expect("run iverilog");
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{name}: Icarus Verilog reads it");
            assert!(said.contains(icarus_says), "{name}: {said}");
        }
        if verilator {
            let out = std::process::Command::new("verilator")
                .args(["--lint-only", "-Wno-fatal", "--Mdir"])
                .arg(dir.path().join(format!("{name}_obj")))
                .arg(&file)
                .current_dir(dir.path())
                .output()
                .expect("run verilator");
            let said = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{name}: Verilator reads it:\n{said}");
            assert!(said.contains(verilator_says), "{name}: {said}");
        }
    }
}

/// Neither reference accepts `tagged`. Give them the equivalent packed
/// vectors (§7.3.2), with one tag bit above the four payload bits. Icarus
/// Verilog also rejects `inside`, so only Verilator checks those cases.
#[test]
fn tagged_comparisons_match_the_packed_layout() {
    let cases = cases_of(&[
        "f(tagged A 4'b0011)",
        "f(tagged B 4'b0011)",
        "f(tagged A 4'b0101)",
        "f(tagged B 4'b0101)",
        "f(tagged B 4'b1101)",
    ]);
    for (references, name, body) in [
        (
            &["iverilog", "verilator"][..],
            "tagged-case",
            "case (x)
               tagged A 4'b0011: return 1;
               tagged B 4'b0011: return 2;
               default: return (x ==? tagged B 4'b01??) ? 3 : (x < tagged B 4'b0000) ? 4 : 5;
             endcase",
        ),
        (
            &["verilator"][..],
            "tagged-inside",
            "case (x) inside
               [tagged A 4'b0010:tagged A 4'b0110]: return 1;
               tagged B 4'b01??: return 2;
               default: return x inside {tagged B 4'b0011};
             endcase",
        ),
    ] {
        let fixture = Fixture {
            language: Language::SystemVerilog,
            declarations: "typedef union tagged packed { logic [3:0] A, B; } u_t;",
            functions: &format!("function automatic int f(input u_t x); {body} endfunction"),
        };
        let packed = runtime_module(&fixture, &cases)
            .replace(fixture.declarations, "typedef logic [4:0] u_t;")
            .replace("tagged A 4'b", "5'b0")
            .replace("tagged B 4'b", "5'b1");
        compare_twin(
            references,
            name,
            "tagged comparisons",
            &fixture,
            &cases,
            &packed,
        );
    }
}

/// IEEE 1800-2017 §10.9.1. Neither pinned reference executes these keyed
/// patterns. Check each compiler's rejection on the same function for
/// which the evaluator checks the length and element values.
#[test]
fn keyed_dynamic_patterns_against_the_pinned_references() {
    let task = "compare keyed patterns for dynamic arrays and queues";
    let icarus = have_reference("iverilog", task);
    let verilator = have_reference("verilator", task);
    let dir = Scratch::new("iapyx-typing-differential", "keyed-dynamic");
    for (dimension, entries, expected, verilator_message) in [
        (
            "[]",
            "1: 6, 0: 2",
            226,
            "key cannot be used for dynamic array",
        ),
        (
            "[]",
            "3: 8, default: 5",
            455,
            "default cannot be used for dynamic array",
        ),
        ("[$]", "default: 5", 0, "default cannot be used for queue"),
        (
            "[$:1]",
            "2: 6, 0: 3, 1: 9",
            239,
            "key cannot be used for queue",
        ),
    ] {
        let function = format!(
            "function automatic int f(); int a{dimension} = '{{{entries}}};\n\
             if (a.size() == 0) return 0;\n\
             return a.size()*100 + a[0]*10 + a[1]; endfunction"
        );
        let scope = typing_common::scope_of_sv(&function);
        assert_eq!(
            typing_common::eval_sv(&scope, "f()").to_i128(),
            Some(expected),
            "{function}"
        );
        let source =
            format!("module top;\n{function}\ninitial $display(\"%0d\", f()); endmodule\n");
        let file = dir.path().join("pattern.sv");
        std::fs::write(&file, source).unwrap();
        for (tool, available, args, message) in [
            (
                "iverilog",
                icarus,
                &["-g2012", "-tnull"][..],
                "syntax error",
            ),
            (
                "verilator",
                verilator,
                &["--lint-only", "-Wno-fatal"][..],
                verilator_message,
            ),
        ] {
            if available {
                let output = std::process::Command::new(tool)
                    .args(args)
                    .arg(&file)
                    .current_dir(dir.path())
                    .output()
                    .unwrap();
                let diagnostics = String::from_utf8_lossy(&output.stderr);
                assert!(
                    !output.status.success() && diagnostics.contains(message),
                    "{tool} on {function}: {diagnostics}"
                );
            }
        }
    }
}

/// IEEE 1800-2017 §10.9.1. A `default` that reaches a dynamic array or a
/// queue through a fixed-size dimension leaves it empty. Neither pinned
/// reference executes it: Icarus Verilog rejects the syntax, and Verilator
/// passes lint and fails to build a model.
#[test]
fn defaults_through_variable_size_dimensions_against_the_pinned_references() {
    let task = "compare defaults reaching dynamic arrays and queues";
    let icarus = have_reference("iverilog", task);
    let verilator = have_reference("verilator", task);
    let dir = Scratch::new("iapyx-typing-differential", "default-variable-size");
    for dimension in ["[]", "[$]"] {
        let function = format!(
            "function automatic int f(); int a[2]{dimension} = '{{default: 3}};\n\
             return a[1].size(); endfunction"
        );
        let scope = typing_common::scope_of_sv(&function);
        assert_eq!(
            typing_common::eval_sv(&scope, "f()").to_i128(),
            Some(0),
            "{function}"
        );
        let source =
            format!("module top;\n{function}\ninitial $display(\"%0d\", f()); endmodule\n");
        let file = dir.path().join("pattern.sv");
        std::fs::write(&file, source).unwrap();
        let run = |tool: &str, args: &[&str]| {
            std::process::Command::new(tool)
                .args(args)
                .arg(&file)
                .current_dir(dir.path())
                .output()
                .unwrap()
        };
        if icarus {
            let output = run("iverilog", &["-g2012", "-tnull"]);
            let diagnostics = String::from_utf8_lossy(&output.stderr);
            assert!(
                !output.status.success() && diagnostics.contains("syntax error"),
                "iverilog on {function}: {diagnostics}"
            );
        }
        if verilator {
            let lint = run("verilator", &["--lint-only", "-Wno-fatal"]);
            assert!(
                lint.status.success(),
                "verilator lint on {function}: {}",
                String::from_utf8_lossy(&lint.stderr)
            );
            let build = run("verilator", &["--binary", "--timing", "-Wno-fatal"]);
            let diagnostics = String::from_utf8_lossy(&build.stderr);
            assert!(
                !build.status.success() && diagnostics.contains("error:"),
                "verilator build of {function}: {diagnostics}"
            );
        }
    }
}

/// IEEE 1800-2017 §12.6.1. Neither pinned simulator executes a
/// pattern-matching case, including one with just a constant pattern.
#[test]
fn case_patterns_against_the_pinned_references() {
    let task = "compare pattern-matching case arms";
    let dir = Scratch::new("iapyx-typing-differential", "case-patterns");
    let file = dir.path().join("top.sv");
    let icarus = have_reference("iverilog", task);
    let verilator = have_reference("verilator", task);
    for (selector, arm, expected, verilator_message) in [
        ("x", "3'd5: return 2;", 2, "Unsupported: case matches"),
        ("x", ".n: return n + 1;", 6, "Unsupported: case matches"),
        ("x", ".*: return 3;", 3, "Unsupported: case matches"),
        (
            "x",
            "3'd5 &&& x[0]: return 4;",
            4,
            "Unsupported: &&& expression",
        ),
        (
            "s",
            "'{a: 3'd5, b: .n}: return n;",
            5,
            "Unsupported: case matches",
        ),
    ] {
        let function = format!(
            "function automatic int f(input logic [2:0] x); \
            struct packed {{ logic [2:0] a; logic [2:0] b; }} s = {{x, x}}; \
            case ({selector}) matches {arm} default: return 0; endcase endfunction"
        );
        let scope = typing_common::scope_of_sv(&function);
        assert_eq!(
            typing_common::eval_sv(&scope, "f(5)").to_i128(),
            Some(expected),
            "{arm}"
        );
        std::fs::write(
            &file,
            format!("module top; {function} localparam int P = f(5); endmodule"),
        )
        .unwrap();
        for (enabled, tool, args, message) in [
            (
                icarus,
                "iverilog",
                &["-g2012", "-tnull"][..],
                "syntax error",
            ),
            (
                verilator,
                "verilator",
                &["--lint-only", "-Wno-fatal"][..],
                verilator_message,
            ),
        ] {
            if enabled {
                let output = std::process::Command::new(tool)
                    .args(args)
                    .arg(&file)
                    .current_dir(dir.path())
                    .output()
                    .unwrap();
                let diagnostic = String::from_utf8_lossy(&output.stderr);
                assert!(
                    !output.status.success() && diagnostic.contains(message),
                    "{tool} on {arm}: {diagnostic}"
                );
            }
        }
    }
}

/// The value of a dynamic array and of a queue in a constant function
/// (IEEE 1800-2017 §7.5, §7.10, §10.9, §12.7.5): a pattern gives the array
/// its elements, an element is read and written by index, `size` counts the
/// elements, an array of another kind gives it its elements, and `foreach`
/// runs over them. Verilator 5.054 reads the same function bodies at run
/// time, and rejects a parameter of either type (`can't convert a
/// CONSDYNARRAY to constant`). Icarus Verilog 13.0 compiles the bodies and
/// aborts on an assertion in `vthread.cc` where it runs them. All
/// self-determined results in this fixture have the return type `int`.
#[test]
fn dynamic_arrays_and_queues_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare dynamic arrays and queues") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } rec_t;",
        functions: r#"function automatic int filled();
                        int d[] = '{7, 8, 9};
                        int e[];
                        e = d; d[1] = 5; d[7] = 6;
                        return d.size() * 1000 + d[1] * 100 + d[7] * 10 + e[1];
                      endfunction
                      function automatic int queued();
                        int q[$];
                        int n = 0;
                        q = '{3, 4, 5};
                        foreach (q[i]) n = n * 10 + q[i];
                        return n * 100 + q.size();
                      endfunction
                      function automatic int element(input int i, input int v);
                        int d[] = '{5, 6, 7};
                        d[i] = v;
                        return d.size() * 1000 + d[1] * 100 + d[i];
                      endfunction
                      function automatic int bumped();
                        int d[] = '{1, 2};
                        d[1] += 5; d[0]++; d[1]++;
                        return d[1] * 10 + d[0];
                      endfunction
                      function automatic int kinds(input int k);
                        int a[2] = '{1, 2};
                        int d[];
                        int q[$];
                        d = a; q = d; q[k] = 9;
                        return d.size() * 1000 + q.size() * 100 + q[k] * 10 + q[1];
                      endfunction
                      function automatic int sizes();
                        int d[];
                        int q[$];
                        int r = d.size();
                        q = '{};
                        r = r * 10 + q.size();
                        d = '{1, 2, 3};
                        r = r * 10 + d.size();
                        return r;
                      endfunction
                      function automatic int each();
                        int d[] = '{3, 4, 5};
                        int n = 0;
                        foreach (d[i]) n += d[i] * (i + 1);
                        return n;
                      endfunction
                      function automatic int emptied();
                        int d[] = '{1, 2};
                        int n = 0;
                        d = '{};
                        foreach (d[i]) n++;
                        return n * 10 + d.size() + d[0];
                      endfunction
                      function automatic int appended();
                        int q[$] = '{7};
                        q[q.size()] = 8;
                        return 100 * q.size() + q[1];
                      endfunction
                      function automatic int compound_append();
                        int q[$];
                        q[q.size()] += 4;
                        return 100 * q.size() + q[0];
                      endfunction
                      function automatic int increment_append();
                        int q[$];
                        q[q.size()]++;
                        return 100 * q.size() + q[0];
                      endfunction
                      function automatic int bounded_compound();
                        int q[$:1] = '{7, 8};
                        q[q.size()] += 4;
                        return 100 * q.size() + q[1];
                      endfunction
                      function automatic int bounded_increment();
                        int q[$:1] = '{7, 8};
                        q[q.size()]++;
                        return 100 * q.size() + q[1];
                      endfunction
                      function automatic int bounded_full();
                        int q[$:1] = '{7, 8};
                        return 100 * q.size() + q[1];
                      endfunction
                      function automatic int bounded_cut();
                        int u[$] = '{7, 8, 9};
                        int q[$:1];
                        q = u;
                        return 100 * q.size() + q[1];
                      endfunction
                      function automatic int bounded_append();
                        int q[$:1] = '{7, 8};
                        q[q.size()] = 9;
                        return 100 * q.size() + q[1];
                      endfunction
                      function automatic int part_append();
                        bit [7:0] q[$];
                        q[q.size()][3:0] = 4'd5;
                        return 100 * q.size() + q[0];
                      endfunction
                      function automatic int member_append(input int increment);
                        rec_t q[$];
                        if (increment) q[q.size()].x++;
                        else q[q.size()].x = 7;
                        return 100 * q.size() + 10 * q[0].y + q[0].x;
                      endfunction
                      function automatic int row_append();
                        int q[$][2];
                        q[q.size()][1] = 7;
                        return 100 * q.size() + 10 * q[0][0] + q[0][1];
                      endfunction
                      function automatic int nested_queue_append();
                        int q[$][$];
                        q[q.size()][0] += 7;
                        return 100 * q.size() + 10 * q[0].size() + q[0][0];
                      endfunction
                      function automatic int dynamic_row_append();
                        int q[$][];
                        q[q.size()][0] = 7;
                        return 100 * q.size() + q[0].size();
                      endfunction
                      function automatic int string_append();
                        string q[$];
                        q[q.size()][0] = 65;
                        return 100 * q.size() + q[0].len();
                      endfunction
                      function automatic int dynamic_append();
                        int d[] = '{7};
                        d[d.size()] = 8;
                        return 100 * d.size() + d[1];
                      endfunction"#,
    };
    let cases = cases_of(&[
        "compound_append()",
        "increment_append()",
        "bounded_compound()",
        "bounded_increment()",
        "appended()",
        "bounded_full()",
        "bounded_cut()",
        "bounded_append()",
        "dynamic_append()",
        "part_append()",
        "member_append(0)",
        "member_append(1)",
        "row_append()",
        "nested_queue_append()",
        "dynamic_row_append()",
        "string_append()",
        "filled()",
        "queued()",
        "element(1, 9)",
        "element(5, 9)",
        "element(-1, 1)",
        "bumped()",
        "kinds(0)",
        "kinds(1)",
        "kinds(5)",
        "sizes()",
        "each()",
        "emptied()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "dynamic-arrays",
        "calls that read or write a dynamic array or a queue",
        &fixture,
        &cases,
    );
}

/// Queue bounds affect writes, including input arguments, and do not
/// restrict the arms of a conditional (§6.22.2, §7.6, §7.10.5). Icarus
/// Verilog 13.0 rejects a queue as an array element. Across different
/// bounds Verilator 5.054 fails to build queue equality and assignments
/// within queues or associative arrays.
#[test]
fn queue_bounds_match_verilator_at_runtime() {
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: typing_common::QUEUE_BOUNDS,
        functions: "",
    };
    let cases = cases_of(&typing_common::QUEUE_BOUND_RESULTS.map(|(call, _)| call));
    compare_at_runtime(
        &["verilator"],
        "queue-bounds",
        "copies and choices between queues of different bounds",
        &fixture,
        &cases,
    );
}

/// IEEE 1800-2017 §10.10, §7.10.4. Verilator 5.054 folds fixed-size
/// arrays and reads dynamic arrays and queues at run time. Icarus Verilog
/// 13.0 cannot elaborate the fixed-size assignments or fold the queue.
#[test]
fn unpacked_concatenations_match_verilator() {
    let fixed = Fixture {
        language: Language::SystemVerilog,
        declarations: "localparam int A[3] = {1, 2, 3};",
        functions: "function automatic int joined();
                      int a[2] = {1, 2};
                      int b[3];
                      b = {a, 3};
                      return b[0]*100 + b[1]*10 + b[2];
                    endfunction
                    function automatic int widened();
                      byte b[2];
                      b = {4'h6, 4'hf};
                      return b[0]*100 + b[1];
                    endfunction",
    };
    let cases = cases_of(&["A[0]*100 + A[1]*10 + A[2]", "joined()", "widened()"]);
    compare_twin(
        &["verilator"],
        "fixed-concatenation",
        "constant unpacked array concatenations",
        &fixed,
        &cases,
        &module(&fixed, &cases),
    );
    let dynamic = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: "function automatic int ends();
                      int q[$];
                      q = {q, 7};
                      q = {3, q};
                      return q[0]*10 + q[1];
                    endfunction
                    function automatic int splice(input int pos);
                      int q[$] = {1, 2, 4};
                      int n;
                      q = {q[0:pos-1], 3, q[pos:$]};
                      n = q[0]*1000 + q[1]*100 + q[2]*10 + q[3];
                      q = {q[0:1], q[3:$]};
                      return n*1000 + q[0]*100 + q[1]*10 + q[2];
                    endfunction
                    function automatic int grow();
                      int d[] = {1, 2, 3};
                      d = {d, 5};
                      return d.size()*1000 + d[0]*100 + d[2]*10 + d[3];
                    endfunction
                    function automatic int converted();
                      int q[$] = {1'b1 + 1'b1, 8'd200 + 8'd100, 1.5, 2.5};
                      return q[0]*10000 + q[1]*100 + q[2]*10 + q[3];
                    endfunction
                    function automatic int allocated();
                      int d[];
                      d = new[2]({1, 2});
                      return d[0]*10 + d[1];
                    endfunction
                    function automatic int associative();
                      int aa[int];
                      int q[$];
                      aa[3] = 1;
                      aa[1] = 2;
                      q = {aa};
                      return q.size()*100 + q[0]*10 + q[1];
                    endfunction",
    };
    let cases = cases_of(&[
        "ends()",
        "splice(2)",
        "grow()",
        "converted()",
        "allocated()",
        "associative()",
    ]);
    // Verilator 5.054 cannot build the direct associative splice. Its
    // foreach visits these nonnegative keys in index order (§7.8).
    let runtime = runtime_module(&dynamic, &cases)
        .replace("q = {aa};", "foreach (aa[k]) q.push_back(aa[k]);");
    compare_twin(
        &["verilator"],
        "variable-concatenation",
        "queue and dynamic array concatenations",
        &dynamic,
        &cases,
        &runtime,
    );
}

/// The methods that write a dynamic array and a queue in a constant
/// function (IEEE 1800-2017 §7.5, §7.10.2, §7.10.3): `push_back`,
/// `push_front`, `insert`, `delete`, and `pop_front` and `pop_back` as the
/// whole of the value an assignment, an initializer or a condition takes,
/// over a local, an argument, a member of a struct, an element of an array
/// and a queue a select appends to. Verilator 5.054 reads the same function
/// bodies at run time and warns where a bounded queue overflows; Icarus
/// Verilog 13.0 aborts on an assertion in `vthread.cc` where it runs them.
/// All self-determined results in this fixture have the return type `int`.
#[test]
fn methods_that_write_an_array_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare the methods that write an array") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: ARRAY_METHODS,
        functions: r#"function automatic int pop_last();
                        int a[$] = '{4, 5, 6};
                        return pop_return(a);
                      endfunction
                      function automatic int arg_three();
                        int a[$] = '{5, 6, 7};
                        return arg_queue(a);
                      endfunction"#,
    };
    let cases = cases_of(&[
        "push_back()",
        "push_front()",
        "pop_front_value()",
        "pop_back_value()",
        "pop_empty()",
        "insert_middle()",
        "insert_end()",
        "insert_out_of_range()",
        "insert_negative()",
        "pop_into_stale_append()",
        "pop_into_stale_member_append()",
        "pop_into_stale_bounded_append()",
        "pop_into_stale_compound_append()",
        "pop_into_other_queue_append()",
        "delete_all()",
        "delete_index()",
        "delete_out_of_range()",
        "delete_negative()",
        "dynamic_delete()",
        "bounded_push_back_full()",
        "bounded_push_front_full()",
        "bounded_insert_front_full()",
        "bounded_insert_middle_full()",
        "bounded_insert_end_full()",
        "bounded_pop_push()",
        "conversions()",
        "compound_pop()",
        "string_pop()",
        "rec_pop()",
        "foreach_after_push()",
        "insert_index_expr()",
        "push_expr_arg()",
        "push_self_element()",
        "pop_statement()",
        "void_cast()",
        "sum_loop()",
        "pop_condition()",
        "pop_last()",
        "arg_three()",
        "nested_member()",
        "nested_fixed()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "array-methods",
        "calls of a method that writes an array",
        &fixture,
        &cases,
    );
}

/// A `pop_front` or `pop_back` written as an operand of a larger expression
/// (IEEE 1800-2017 §7.10.2), the functions of [`POP_OPERANDS`] run by
/// Verilator at run time: the pop is read where it is written, and the queue
/// loses its element before an operand after it and before an element the
/// assignment gives a value to. Verilator 5.054 reads `0` where a four-state
/// element of a queue that holds none is popped, so that function is left
/// to the rule test; Icarus Verilog 13.0 aborts on an assertion where it
/// runs such bodies. All results have the return type `int`.
#[test]
fn pops_as_operands_of_a_larger_expression_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare a pop as an operand of a larger expression",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: POP_OPERANDS,
    };
    let cases = cases_of(&[
        "sum()",
        "product()",
        "return_sum()",
        "both_ends()",
        "with_size()",
        "then_element()",
        "compared()",
        "empty()",
        "narrowed()",
        "condition()",
        "taken_branch()",
        "untaken_branch()",
        "as_argument()",
        "through_argument()",
        "as_index()",
        "in_loop()",
        "member()",
        "element()",
        "queue_of_queues()",
        "string_element()",
        "bits_operand()",
        "into_stale_slot()",
        "into_stale_compound()",
        "compound_destination()",
        "or_skips_the_pop()",
        "and_skips_the_pop()",
        "or_reads_the_pop()",
        "and_reads_the_pop()",
        "index_of_the_same_queue()",
        "index_of_member_queue()",
        "index_of_inner_queue()",
        "pop_in_both_indices()",
        "last_inner_queue()",
        "slice_after_pop()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "pop-operands",
        "calls of a pop as an operand of a larger expression",
        &fixture,
        &cases,
    );
}

/// A method that writes an array called without its parentheses in a
/// constant function (IEEE 1800-2017 Annex A.8.2, §7.5.3, §7.9.2, §7.10.2),
/// the functions of [`BARE_ARRAY_WRITES`] run by Verilator at run time:
/// `delete` of a queue, a dynamic array and an associative array as a
/// statement, and `pop_front` and `pop_back` as a statement, under a `void'`
/// cast and where a value is read, over a local, an argument, a member of a
/// struct, an element of an array and an entry of an associative array.
/// Verilator 5.054 reads each as it reads the call with its parentheses.
/// No expression of the fixture pops twice: of `q.pop_front + 10 *
/// q.pop_front` on `'{4, 5, 6}` Icarus Verilog 13.0 gives 54, the left
/// operand popped first, and Verilator 5.054 gives 45, the right one first.
/// This crate reads the left one first, as it does with the parentheses.
/// Icarus Verilog 13.0 runs none of these automatic functions;
/// `methods_without_parentheses_match_both_references_at_runtime` holds
/// what it runs. All results have the return type `int`.
#[test]
fn methods_that_write_an_array_without_parentheses_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare the methods that write an array, called without parentheses",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: BARE_ARRAY_WRITES,
    };
    let calls: Vec<&str> = BARE_ARRAY_WRITE_RESULTS
        .iter()
        .map(|(call, _)| *call)
        .collect();
    let cases = cases_of(&calls);
    let source = module(&fixture, &cases);
    let runtime = source
        .replace("localparam R", "int R")
        .replace("localparam ", "logic ");
    let dir = Scratch::new("iapyx-typing-differential", "bare-array-writes");
    let output = run_verilator(&dir, "bare_array_writes", &runtime);
    let (mismatches, comparisons) = compare("verilator", &fixture, &cases, &source, &output, true);
    assert_eq!(comparisons, cases.len());
    eprintln!(
        "{comparisons} calls of a method that writes an array without its parentheses, {} \
         mismatches",
        mismatches.len()
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// The same methods without their parentheses over a queue and a dynamic
/// array in a function of the static lifetime, the functions of
/// [`BARE_ARRAY_WRITES_BOTH`], which both references run at run time.
/// Icarus Verilog 13.0 warns that a pop written as a statement is a
/// function called as a task, and reads it. All results have the return
/// type `int`.
#[test]
fn methods_without_parentheses_match_both_references_at_runtime() {
    let task = "compare the methods that write an array, called without parentheses";
    if !have_reference("iverilog", task) || !have_reference("verilator", task) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: BARE_ARRAY_WRITES_BOTH,
    };
    let calls: Vec<&str> = BARE_ARRAY_WRITE_BOTH_RESULTS
        .iter()
        .map(|(call, _)| *call)
        .collect();
    let cases = cases_of(&calls);
    let source = module(&fixture, &cases);
    let runtime = source
        .replace("localparam R", "int R")
        .replace("localparam ", "logic ");
    let dir = Scratch::new("iapyx-typing-differential", "bare-array-writes-both");
    for (name, output) in [
        (
            "iverilog",
            run_iverilog(&dir, "bare_array_writes_both", &runtime),
        ),
        (
            "verilator",
            run_verilator(&dir, "bare_array_writes_both", &runtime),
        ),
    ] {
        let (mismatches, comparisons) = compare(name, &fixture, &cases, &source, &output, true);
        assert_eq!(comparisons, cases.len());
        eprintln!(
            "{comparisons} calls of a method that writes an array without its parentheses, {} \
             mismatches against {name}",
            mismatches.len()
        );
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }
}

/// The functions that give a dynamic array its elements with `new` and
/// then read them, which Icarus Verilog 13.0 runs at run time: integral and
/// real elements, and a copy from a dynamic array.
const NEW_BOTH: &str = r#"function automatic int new_plain();
                        int d[];
                        d = new[3];
                        return d.size() * 1000 + d[0] * 100 + d[2] * 10 + d[5];
                      endfunction
                      function automatic int new_zero();
                        int d[] = '{1};
                        d = new[0];
                        return 100 * d.size() + (d.size() ? d[0] : 77);
                      endfunction
                      function automatic int new_sized(input int n);
                        int d[];
                        d = new[n];
                        return 100 * d.size() + d[0];
                      endfunction
                      function automatic int new_computed();
                        int d[];
                        d = new[2 * 3 + 1];
                        return d.size();
                      endfunction
                      function automatic int new_many();
                        int d[];
                        d = new[1000];
                        return d.size();
                      endfunction
                      function automatic int new_declared();
                        int d[] = new[3];
                        d[2] = 9;
                        return 1000 * d.size() + 100 * d[0] + d[2];
                      endfunction
                      function automatic int new_twice();
                        int d[] = new[2];
                        d[0] = 5;
                        d = new[4];
                        return 1000 * d.size() + 10 * d[0] + d[1];
                      endfunction
                      function automatic int new_bit();
                        bit [7:0] d[];
                        d = new[2];
                        return 10 * d.size() + d[1];
                      endfunction
                      function automatic int new_byte();
                        byte d[];
                        d = new[2];
                        return 10 * d.size() + d[1];
                      endfunction
                      function automatic int new_real();
                        real d[];
                        d = new[2];
                        return 10 * d.size() + int'(d[1]);
                      endfunction
                      function automatic int new_then_write();
                        int d[];
                        d = new[2];
                        d[1] = 4;
                        return 10 * d.size() + d[1];
                      endfunction
                      function automatic int new_from_dynamic();
                        int a[] = '{1, 2, 3};
                        int d[];
                        d = new[5](a);
                        return 100000 * d.size() + 10000 * d[0] + 1000 * d[1] + 100 * d[2] + 10 * d[3] + d[4];
                      endfunction
                      function automatic int new_from_dynamic_short();
                        int a[] = '{1, 2, 3, 4};
                        int d[];
                        d = new[2](a);
                        return 1000 * d.size() + 100 * d[0] + 10 * d[1] + d[2];
                      endfunction
                      function automatic int new_from_self();
                        int d[] = '{1, 2, 3};
                        d = new[5](d);
                        return 100000 * d.size() + 10000 * d[0] + 1000 * d[1] + 100 * d[2] + 10 * d[3] + d[4];
                      endfunction
                      function automatic int new_from_self_short();
                        int d[] = '{1, 2, 3};
                        d = new[2](d);
                        return 1000 * d.size() + 100 * d[0] + 10 * d[1] + d[2];
                      endfunction
                      function automatic int new_copy_independent();
                        int a[] = '{1, 2};
                        int d[];
                        d = new[2](a);
                        d[0] = 9;
                        return 10 * a[0] + d[0];
                      endfunction
                      function automatic int new_after_delete();
                        int d[] = '{1, 2};
                        d.delete();
                        d = new[1];
                        return 10 * d.size() + d[0];
                      endfunction"#;

const NEW_BOTH_CASES: [&str; 18] = [
    "new_plain()",
    "new_zero()",
    "new_sized(1)",
    "new_sized(7)",
    "new_computed()",
    "new_many()",
    "new_declared()",
    "new_twice()",
    "new_bit()",
    "new_byte()",
    "new_real()",
    "new_then_write()",
    "new_from_dynamic()",
    "new_from_dynamic_short()",
    "new_from_self()",
    "new_from_self_short()",
    "new_copy_independent()",
    "new_after_delete()",
];

/// `new` with a size in a constant function, for integral and real
/// elements and a copy from a dynamic array (IEEE 1800-2017 §7.5.1, §7.6):
/// a dynamic array gets as many elements as `new` gives it, each the
/// default value of the element type, or the elements of the array the
/// value in parentheses names, in order. Both references run the same
/// function bodies at run time. Icarus Verilog 13.0 reads none of it in a
/// parameter initializer, where it aborts on an assertion, and does not
/// compile `new` with a fixed-size array as the source. All
/// self-determined results in this fixture have the return type `int`.
#[test]
fn new_gives_a_dynamic_array_its_elements_as_both_references_do_at_runtime() {
    if !have_reference("iverilog", "compare `new` with a size")
        || !have_reference("verilator", "compare `new` with a size")
    {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: NEW_BOTH,
    };
    let cases = cases_of(&NEW_BOTH_CASES);
    compare_at_runtime(
        &["iverilog", "verilator"],
        "new-both",
        "calls of `new` with a size",
        &fixture,
        &cases,
    );
}

/// The size of `new` is read in the context of a `longint` (IEEE 1800-2017
/// §7.5.1), so `new[4'd15 + 4'd1]` gives sixteen elements, not the none a
/// four-bit sum that wrapped would give. Icarus Verilog 13.0 gives sixteen;
/// Verilator 5.054 wraps the sum to 0, which the standard does not say, so
/// this crate follows Icarus Verilog here and the standard decides.
#[test]
fn the_size_of_new_is_read_in_a_wide_context_as_icarus_verilog_does_at_runtime() {
    if !have_reference("iverilog", "compare the size of `new`") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: "function automatic int new_wide_size();
                      int d[];
                      d = new[4'd15 + 4'd1];
                      return d.size();
                    endfunction",
    };
    let cases = cases_of(&["new_wide_size()"]);
    compare_at_runtime(
        &["iverilog"],
        "new-wide-size",
        "calls of `new` with a size read in a wide context",
        &fixture,
        &cases,
    );
}

/// The last element of a queue through `$`, and `new` for elements and
/// sources Icarus Verilog 13.0 does not read (IEEE 1800-2017 §7.5.1, §7.6,
/// §7.10.1, §7.10.2): `q[$]` reads and writes the last element a queue
/// holds, and on the left-hand side of an assignment it is read after the
/// right-hand side, where a pop may remove the element it named. Verilator
/// 5.054 runs the same function bodies at run time; it does not compile
/// `new` with a value in parentheses that is not an array, and reads 0
/// where this crate reads the default value of a four-state element. Icarus
/// Verilog 13.0 aborts on an assertion where it runs a queue, where it
/// elaborates a write through `$`, and where it elaborates `new` from a
/// fixed-size array. All self-determined results in this fixture have the
/// return type `int`.
#[test]
fn the_last_element_of_a_queue_and_the_other_forms_of_new_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare the last element of a queue and the other forms of `new`",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } rec_t; \
                       typedef struct { int q[$]; int z; } holder_t;",
        functions: r#"function automatic int fold(input int q[$]);
                        int n = 0;
                        foreach (q[i]) n = n * 10 + q[i];
                        return q.size() * 100000 + n;
                      endfunction
                      function automatic int last_read();
                        int q[$] = '{3, 7, 9};
                        return 100 * q.size() + q[$];
                      endfunction
                      function automatic int last_grown();
                        int q[$];
                        q[0] = 1; q[1] = 2; q.push_back(3);
                        return 100 * q.size() + q[$];
                      endfunction
                      function automatic int last_shrunk();
                        int q[$] = '{1, 2, 3};
                        int x = q.pop_back();
                        return 1000 * x + 10 * q.size() + q[$];
                      endfunction
                      function automatic int last_after_delete();
                        int q[$] = '{1, 2, 3, 4};
                        q.delete(3); q.delete(0);
                        return 10 * q.size() + q[$];
                      endfunction
                      function automatic int last_written();
                        int q[$] = '{3, 7, 9};
                        q[$] = 5;
                        return fold(q);
                      endfunction
                      function automatic int last_compound();
                        int q[$] = '{3, 7, 9};
                        q[$] += 5; q[$]++;
                        return 100 * q.size() + q[2];
                      endfunction
                      function automatic int last_part_written();
                        bit [7:0] q[$] = '{8'h12, 8'h34};
                        q[$][3:0] = 4'd5;
                        return 10 * q.size() + int'(q[1]);
                      endfunction
                      function automatic int last_member_written();
                        holder_t s;
                        s.q = '{4, 5, 6};
                        s.q[$] = 7;
                        return 10 * s.q.size() + s.q[2];
                      endfunction
                      function automatic int last_argument(input int q[$]);
                        return 10 * q.size() + q[$];
                      endfunction
                      function automatic int last_argument_call();
                        int q[$] = '{2, 3};
                        return last_argument(q);
                      endfunction
                      function automatic int last_nested();
                        int qq[$][$];
                        qq = '{'{1, 2}, '{3, 4, 5}};
                        return 100 * qq[$].size() + 10 * qq[$][$] + qq[0][$];
                      endfunction
                      function automatic int last_nested_written();
                        int qq[$][$];
                        qq = '{'{1, 2}, '{3, 4, 5}};
                        qq[$][$] = 9; qq[0][$] = 7;
                        return 10 * qq[1][2] + qq[0][1];
                      endfunction
                      function automatic int last_string();
                        string q[$] = '{"ab", "cde"};
                        return 10 * q.size() + q[$].len();
                      endfunction
                      function automatic int last_struct();
                        rec_t q[$];
                        q = '{'{1, 2}, '{3, 4}};
                        return 10 * q.size() + q[$].y;
                      endfunction
                      function automatic int last_bounded();
                        int q[$:1] = '{1, 2};
                        q[$] = 3;
                        return 10 * q.size() + q[1];
                      endfunction
                      function automatic int last_pop_back_right();
                        int q[$] = '{1, 2, 3};
                        q[$] = q.pop_back();
                        return fold(q);
                      endfunction
                      function automatic int last_pop_front_right();
                        int q[$] = '{1, 2, 3};
                        q[$] = q.pop_front();
                        return fold(q);
                      endfunction
                      function automatic int last_compound_pop();
                        int q[$] = '{1, 2, 3};
                        q[$] += q.pop_back();
                        return fold(q);
                      endfunction
                      function automatic int last_bounded_pop_right();
                        int q[$:1] = '{1, 2};
                        q[$] = q.pop_back();
                        return 10 * q.size() + q[0];
                      endfunction
                      function automatic int last_empty_read();
                        int q[$];
                        return 100 * q.size() + q[$];
                      endfunction
                      function automatic int last_empty_written();
                        int q[$];
                        q[$] = 5;
                        return 10 * q.size() + q.size();
                      endfunction
                      function automatic int last_empty_compound();
                        int q[$];
                        q[$] += 5; q[$]++;
                        return q.size();
                      endfunction
                      function automatic int last_after_push();
                        int q[$] = '{1, 2};
                        q[$] = 3; q.push_back(4);
                        return 10 * q.size() + q[$];
                      endfunction
                      function automatic int new_string();
                        string d[];
                        d = new[2];
                        return 10 * d.size() + d[1].len();
                      endfunction
                      function automatic int new_struct();
                        rec_t d[];
                        d = new[2];
                        return 10 * d.size() + d[1].y;
                      endfunction
                      function automatic int new_nested();
                        int d[][];
                        d = new[2];
                        return 100 * d.size() + 10 * d[0].size() + d[1].size();
                      endfunction
                      function automatic int new_from_fixed();
                        int a[3] = '{7, 8, 9};
                        int d[];
                        d = new[5](a);
                        return 100000 * d.size() + 10000 * d[0] + 1000 * d[1] + 100 * d[2] + 10 * d[3] + d[4];
                      endfunction
                      function automatic int new_from_queue();
                        int q[$] = '{1, 2};
                        int d[];
                        d = new[2](q);
                        return 100 * d.size() + 10 * d[0] + d[1];
                      endfunction
                      function automatic int new_from_fixed_empty();
                        int a[3] = '{7, 8, 9};
                        int d[];
                        d = new[0](a);
                        return 100 * d.size() + (d.size() ? d[0] : 77);
                      endfunction
                      function automatic int new_then_queue_last();
                        int d[];
                        int q[$];
                        d = new[2];
                        d[1] = 6;
                        q = d;
                        return 10 * q.size() + q[$];
                      endfunction"#,
    };
    let cases = cases_of(&[
        "last_read()",
        "last_grown()",
        "last_shrunk()",
        "last_after_delete()",
        "last_written()",
        "last_compound()",
        "last_part_written()",
        "last_member_written()",
        "last_argument_call()",
        "last_nested()",
        "last_nested_written()",
        "last_string()",
        "last_struct()",
        "last_bounded()",
        "last_pop_back_right()",
        "last_pop_front_right()",
        "last_compound_pop()",
        "last_bounded_pop_right()",
        "last_empty_read()",
        "last_empty_written()",
        "last_empty_compound()",
        "last_after_push()",
        "new_string()",
        "new_struct()",
        "new_nested()",
        "new_from_fixed()",
        "new_from_queue()",
        "new_from_fixed_empty()",
        "new_then_queue_last()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "last-element",
        "calls of the last element of a queue and of the other forms of `new`",
        &fixture,
        &cases,
    );
}

/// `$` as an operand in an index or a slice bound of a queue (IEEE
/// 1800-2017 §7.10.1). Verilator 5.054 runs the same function bodies at run
/// time; it does not read `$` under `+` or `/` there, so those forms are
/// checked against the standard in `tests/typing_sv.rs` alone. Icarus
/// Verilog 13.0 reports a syntax error at `q[$-1]`.
#[test]
fn dollar_as_an_operand_of_a_queue_index_matches_verilator_at_runtime() {
    if !have_reference("verilator", "compare `$` as an operand of a queue index") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: r#"function automatic int read(input int i);
                        int q[$] = '{10, 20, 30};
                        case (i)
                          0: return q[$-1];
                          1: return q[$ - 0];
                          2: return q[$-2] + q[$];
                          3: return q[$-5];
                          default: return q[q[$-2] / 10 - 1];
                        endcase
                      endfunction
                      function automatic int written();
                        int q[$] = '{10, 20, 30};
                        q[$-1] = 5; q[$-2] += 1; q[$-1]++; q[$-9] = 4;
                        return q.size() * 1000000 + q[0] * 10000 + q[1] * 100 + q[2];
                      endfunction
                      function automatic int sliced();
                        int q[$] = '{10, 20, 30};
                        int r[$];
                        int s[$];
                        r = q[1:$-1]; s = q[$-1:$];
                        return r.size() * 1000000 + r[0] * 10000 + s[0] * 100 + s[1];
                      endfunction
                      function automatic int slice_written();
                        int q[$] = '{10, 20, 30};
                        q[$-1:$] = '{1, 2};
                        return q[0] * 10000 + q[1] * 100 + q[2];
                      endfunction
                      function automatic int after_pop(input int i);
                        int q[$] = '{10, 20, 30};
                        case (i)
                          0: q[$-1] = q.pop_back();
                          1: q[$-1] += q.pop_back();
                          2: q[$-1] += q.pop_front();
                          3: q[$-1] = q.pop_front();
                          4: q[$-1:$] = '{q.pop_back(), 99};
                          5: q[$-2] = q.pop_back();
                          6: q[$-1] = q.pop_back() + q.pop_back();
                          default: q[$-0] = q.pop_back + 1;
                        endcase
                        return q.size() * 1000000 + q[0] * 10000 + q[1] * 100 + q[2];
                      endfunction
                      function automatic int kept(input int i);
                        typedef struct packed { int pop_front; } record_t;
                        int q[$] = '{1, 0, 2};
                        int low = 0;
                        record_t r = '{0};
                        case (i)
                          0: q[low:$-0] = '{q.pop_back(), 9};
                          1: q[$-1:q[0]] = '{q.pop_front(), 9};
                          2: q[$-r.pop_front] = q.pop_back();
                          default: q[$-r.pop_front] += q.pop_front();
                        endcase
                        return q.size() * 1000000 + q[0] * 10000 + q[1] * 100 + q[2];
                      endfunction
                      function automatic int nested();
                        int p[$][$];
                        p = '{'{1, 2}, '{3, 4, 5}};
                        return p[$-1][$] * 10 + p[$][$-2];
                      endfunction"#,
    };
    let cases = cases_of(&[
        "read(0)",
        "read(1)",
        "read(2)",
        "read(3)",
        "read(4)",
        "written()",
        "sliced()",
        "slice_written()",
        "after_pop(0)",
        "after_pop(1)",
        "after_pop(2)",
        "after_pop(3)",
        "after_pop(4)",
        "after_pop(5)",
        "after_pop(6)",
        "after_pop(7)",
        "kept(0)",
        "kept(1)",
        "kept(2)",
        "kept(3)",
        "nested()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "dollar-operand",
        "calls with `$` as an operand of a queue index",
        &fixture,
        &cases,
    );
}

/// The compound assignment reads 20 before the pop and writes to index 0
/// afterwards (§7.10.1, §7.10.2). When the right side also reads q[0],
/// Verilator 5.054 gives a different sum. Pin the two results separately.
#[test]
fn a_compound_queue_write_with_a_second_read_on_the_right() {
    pin_queue_write(
        "queue-compound-pop",
        "int q[$] = '{10, 20, 30}; q[$-1] += q.pop_back() + q[0]; return q[0];",
        60,
        "50",
    );
}

/// A slice bound without a `$` operand is read before the right-hand side,
/// as every ordinary index is, so `q[0]` is 0 and the slice is `[0:1]` at
/// the write (§7.10.1). Verilator 5.054 reads it after the pop, as 1.
#[test]
fn a_queue_slice_write_whose_other_bound_reads_the_popped_queue() {
    for (tag, high) in [("queue-slice-operand", "$-0"), ("queue-slice-last", "$")] {
        pin_queue_write(
            tag,
            &format!(
                "int q[$] = '{{0, 1, 2}}; q[q[0]:{high}] = '{{q.pop_front(), 9}}; \
                 return q.size() * 100 + q[0] * 10 + q[1];"
            ),
            209,
            "210",
        );
    }
}

/// Checks a queue write in a function of `body` that the references read
/// another way: it gives `ours` here and `verilator` in Verilator, and is a
/// syntax error in Icarus Verilog.
fn pin_queue_write(tag: &str, body: &str, ours: i128, verilator: &str) {
    let function = format!("function automatic int f();\n{body}\nendfunction");
    let scope = typing_common::scope_of_sv(&function);
    let found = typing_common::eval_sv(&scope, "f()").to_i128();
    assert_eq!(found, Some(ours), "{body}");
    let source = format!(
        "module m;\n{function}\ninitial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
    );
    let dir = Scratch::new("iapyx-typing-differential", tag);
    let task = "check a queue write with a pop and a second read";
    if have_reference("iverilog", task) {
        let file = dir.path().join("queue.sv");
        std::fs::write(&file, &source).unwrap();
        let out = std::process::Command::new("iverilog")
            .args(["-g2012", "-tnull"])
            .arg(&file)
            .output()
            .expect("run iverilog");
        let diagnostics = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && diagnostics.contains("syntax error"),
            "{diagnostics}"
        );
    }
    if have_reference("verilator", task) {
        let output = run_verilator(&dir, "queue", &source);
        let printed = output.lines().next().map(str::trim);
        assert_eq!(printed, Some(verilator), "{body}\n{output}");
    }
}

/// A slice of a queue in a constant function (IEEE 1800-2017 §7.10.1):
/// `q[lo:hi]` gives a queue with the elements at the indices from `lo` to
/// `hi`, `$` in a bound the last element, a range that reaches past the
/// first or the last element the elements the queue holds there, and a
/// range that names none a queue that holds none; it is assigned to a
/// queue and to a dynamic array, and a select after it reads the slice.
/// Verilator 5.054 runs the same function bodies at run time, and does not
/// parse a method called on a slice. Of `int q[$] = '{3, 7, 9}` it gives
/// the last element for `q[5:9]` and the whole queue for `q[-9:-1]`, where
/// the standard gives none, so a range past the last element is checked
/// against the standard in `tests/typing_sv.rs` alone. A slice of a queue
/// that holds none and a slice assigned to a bounded queue are checked
/// there too, as `docs/typing-coverage.md` records what Verilator does
/// with them. Icarus Verilog 13.0 compiles a slice and aborts on an
/// assertion in `vthread.cc` where it runs one. All self-determined
/// results in this fixture have the return type `int`.
#[test]
fn queue_slices_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare slices of a queue") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } rec_t;",
        functions: r#"function automatic int fold(input int q[$]);
                        int n = 0;
                        foreach (q[i]) n = n * 10 + q[i];
                        return q.size() * 100000 + n;
                      endfunction
                      function automatic int slice_low_high();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[0:1];
                        return fold(b);
                      endfunction
                      function automatic int slice_to_last();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[1:$];
                        return fold(b);
                      endfunction
                      function automatic int slice_reversed();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[2:1];
                        return fold(b);
                      endfunction
                      function automatic int slice_from_negative();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[-2:1];
                        return fold(b);
                      endfunction
                      function automatic int slice_past_last();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[1:9];
                        return fold(b);
                      endfunction
                      function automatic int slice_last_to_last();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[$:$];
                        return fold(b);
                      endfunction
                      function automatic int slice_whole();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[0:$];
                        return fold(b);
                      endfunction
                      function automatic int slice_one();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[1:1];
                        return fold(b);
                      endfunction
                      function automatic int slice_high_before_low();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[9:1];
                        return fold(b);
                      endfunction
                      function automatic int slice_shrunk();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        int x = q.pop_back();
                        b = q[1:$];
                        return 1000000 * x + fold(b);
                      endfunction
                      function automatic int slice_grown();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        q.push_back(4);
                        b = q[2:$];
                        return fold(b);
                      endfunction
                      function automatic int slice_of_argument(input int q[$]);
                        int b[$];
                        b = q[1:$];
                        return fold(b);
                      endfunction
                      function automatic int slice_argument();
                        int q[$] = '{4, 5, 6};
                        return slice_of_argument(q);
                      endfunction
                      function automatic int slice_selected();
                        int q[$] = '{3, 7, 9};
                        return q[1:$][1] * 10 + q[0:1][0] + q[2:1][0];
                      endfunction
                      function automatic int slice_to_dynamic();
                        int q[$] = '{3, 7, 9};
                        int d[];
                        d = q[0:1];
                        return 10 * d.size() + d[1];
                      endfunction
                      function automatic int slice_copied();
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[0:1];
                        b[0] = 5;
                        return 1000 * q.size() + 100 * q[0] + 10 * b.size() + b[0];
                      endfunction
                      function automatic int slice_struct();
                        rec_t q[$];
                        rec_t b[$];
                        q = '{'{1, 2}, '{3, 4}, '{5, 6}};
                        b = q[1:$];
                        return 100 * b.size() + 10 * b[1].x + b[0].y;
                      endfunction
                      function automatic int slice_nested();
                        int qq[$][$];
                        int b[$][$];
                        qq = '{'{1, 2}, '{3, 4, 5}};
                        b = qq[0:0];
                        return 100 * b.size() + 10 * b[0].size() + b[0][1];
                      endfunction
                      function automatic int slice_bytes();
                        bit [7:0] q[$] = '{8'h12, 8'h34};
                        bit [7:0] b[$];
                        b = q[1:$];
                        return 10 * b.size() + int'(b[0]);
                      endfunction
                      function automatic int slice_bounds(input int n);
                        int q[$] = '{3, 7, 9};
                        int b[$];
                        b = q[n:n + 1];
                        return fold(b);
                      endfunction"#,
    };
    let cases = cases_of(&[
        "slice_low_high()",
        "slice_to_last()",
        "slice_reversed()",
        "slice_from_negative()",
        "slice_past_last()",
        "slice_last_to_last()",
        "slice_whole()",
        "slice_one()",
        "slice_high_before_low()",
        "slice_shrunk()",
        "slice_grown()",
        "slice_argument()",
        "slice_selected()",
        "slice_to_dynamic()",
        "slice_copied()",
        "slice_struct()",
        "slice_nested()",
        "slice_bytes()",
        "slice_bounds(0)",
        "slice_bounds(1)",
        "slice_bounds(2)",
    ]);
    compare_at_runtime(
        &["verilator"],
        "queue-slices",
        "calls that slice a queue",
        &fixture,
        &cases,
    );
}

/// Compare in-range queue slice writes (IEEE 1800-2017 §7.10.1) with the
/// same functions running in Verilator 5.054. Each source has the slice's
/// length and comes from a pattern, queue, queue slice or dynamic array.
/// Cases include bounded and nested queues, arguments, struct members,
/// array elements, computed bounds, loops, and `$` after a push or pop.
/// Element types include integers, two-state bits, bytes, strings and structs.
///
/// The separate measurements for mismatched lengths, out-of-range writes
/// and reversed bounds are in `docs/typing-coverage.md`. Icarus Verilog
/// 13.0 compiles a slice write and aborts in `vthread.cc` when it runs.
/// All self-determined results in this fixture have the return type `int`.
#[test]
fn queue_slices_written_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare a slice of a queue on the left-hand side of an assignment",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } rec_t; \
                       typedef struct { int q[$]; int z; } holder_t;",
        functions: r#"function automatic int fold(input int q[$]);
                        int n = 0;
                        foreach (q[i]) n = n * 10 + q[i];
                        return q.size() * 100000 + n;
                      endfunction
                      function automatic int write_low_high();
                        int q[$] = '{3, 7, 9};
                        q[0:1] = '{7, 8};
                        return fold(q);
                      endfunction
                      function automatic int write_one();
                        int q[$] = '{3, 7, 9};
                        q[1:1] = '{5};
                        return fold(q);
                      endfunction
                      function automatic int write_to_last();
                        int q[$] = '{3, 7, 9};
                        q[1:$] = '{7, 8};
                        return fold(q);
                      endfunction
                      function automatic int write_last();
                        int q[$] = '{3, 7, 9};
                        q[$:$] = '{1};
                        return fold(q);
                      endfunction
                      function automatic int write_whole();
                        int q[$] = '{3, 7, 9};
                        q[0:$] = '{1, 2, 3};
                        return fold(q);
                      endfunction
                      function automatic int write_from_slice();
                        int q[$] = '{3, 7, 9};
                        int p[$] = '{4, 5, 6};
                        q[0:1] = p[1:2];
                        return fold(q);
                      endfunction
                      function automatic int write_from_itself();
                        int q[$] = '{3, 7, 9};
                        q[1:2] = q[0:1];
                        return fold(q);
                      endfunction
                      function automatic int write_from_itself_up();
                        int q[$] = '{3, 7, 9};
                        q[0:1] = q[1:2];
                        return fold(q);
                      endfunction
                      function automatic int write_bounds(input int n);
                        int q[$] = '{3, 7, 9};
                        q[n:n + 1] = '{7, 8};
                        return fold(q);
                      endfunction
                      function automatic int write_shrunk();
                        int q[$] = '{3, 7, 9, 11};
                        int x = q.pop_back();
                        q[1:$] = '{7, 8};
                        return 1000000 * x + fold(q);
                      endfunction
                      function automatic int write_grown();
                        int q[$] = '{3};
                        q.push_back(7);
                        q.push_back(9);
                        q[1:2] = '{7, 8};
                        return fold(q);
                      endfunction
                      function automatic int write_of_argument(input int q[$]);
                        q[0:1] = '{7, 8};
                        return fold(q);
                      endfunction
                      function automatic int write_argument();
                        int q[$] = '{3, 7, 9};
                        return write_of_argument(q);
                      endfunction
                      function automatic int write_struct();
                        rec_t q[$];
                        q = '{'{1, 2}, '{3, 4}, '{5, 6}};
                        q[0:1] = '{'{7, 8}, '{9, 10}};
                        return 100 * q.size() + 10 * q[1].x + (q[0].y == 8);
                      endfunction
                      function automatic int write_bytes();
                        bit [7:0] q[$] = '{8'h12, 8'h34};
                        bit [7:0] b[$] = '{8'h56, 8'h78};
                        q[0:1] = b;
                        return 1000 * q.size() + (int'(q[0]) == 86) * 100 + (int'(q[1]) == 120) * 10;
                      endfunction
                      function automatic int write_strings();
                        string q[$] = '{"a", "bc"};
                        q[0:0] = '{"xyz"};
                        return 100 * q.size() + q[0].len() + q[1].len();
                      endfunction
                      function automatic int write_looped();
                        int q[$] = '{0, 0, 0, 0};
                        for (int i = 0; i < 3; i++) q[i:i + 1] = '{i, i};
                        return fold(q);
                      endfunction
                      function automatic int write_bounded();
                        int b[$:1] = '{3, 7};
                        b[0:1] = '{7, 8};
                        return 100 * b.size() + 10 * b[0] + b[1];
                      endfunction
                      function automatic int write_member();
                        holder_t s;
                        s.q = '{3, 7, 9};
                        s.z = 5;
                        s.q[0:1] = '{7, 8};
                        return 10 * fold(s.q) + s.z;
                      endfunction
                      function automatic int write_element();
                        int a[2][$];
                        a[0] = '{3, 7, 9};
                        a[1] = '{1, 2, 3};
                        a[1][0:1] = '{7, 8};
                        return fold(a[0]) + fold(a[1]);
                      endfunction
                      function automatic int write_nested();
                        int qq[$][$];
                        int row[$];
                        row = '{3, 7, 9};
                        qq = '{row};
                        qq[0][1:2] = '{7, 8};
                        return 1000 * qq[0].size() + 100 * qq[0][1] + qq[0][2];
                      endfunction
                      function automatic int write_converted();
                        byte q[$] = '{3, 7, 9};
                        q[0:1] = '{300, -1};
                        return 10000 * q.size() + 100 * (q[0] + 100) + (q[1] + 100);
                      endfunction
                      function automatic int write_from_dynamic();
                        int q[$] = '{3, 7, 9};
                        int d[] = '{7, 8};
                        q[1:2] = d;
                        return fold(q);
                      endfunction
                      function automatic int write_from_queue();
                        int q[$] = '{3, 7, 9};
                        int p[$] = '{7, 8};
                        q[1:2] = p;
                        return fold(q);
                      endfunction"#,
    };
    let cases = cases_of(&[
        "write_low_high()",
        "write_one()",
        "write_to_last()",
        "write_last()",
        "write_whole()",
        "write_from_slice()",
        "write_from_itself()",
        "write_from_itself_up()",
        "write_bounds(0)",
        "write_bounds(1)",
        "write_shrunk()",
        "write_grown()",
        "write_argument()",
        "write_struct()",
        "write_bytes()",
        "write_strings()",
        "write_looped()",
        "write_bounded()",
        "write_member()",
        "write_element()",
        "write_nested()",
        "write_converted()",
        "write_from_dynamic()",
        "write_from_queue()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "queue-slices-written",
        "calls that write a slice of a queue",
        &fixture,
        &cases,
    );
}
/// 1800-2017 §20.7, §7.5.1, §7.10.1): `$size`, `$left`, `$right`, `$high`,
/// `$low` and `$increment` read the outermost dimension from the elements
/// The array query functions over a dynamic array and a queue (IEEE
/// 1800-2017 §20.7, §7.5.1, §7.10.1): `$size`, `$left`, `$right`, `$high`,
/// the array holds, which is `[0:size-1]`: over a local, an argument, a
/// member of a struct, an element of an array, a queue inside a queue and a
/// slice; after `push_back`, a pop, a `delete` and a `new`; of a bounded
/// queue, which reads by what it kept; and for integral, two-state, string
/// and struct elements. Verilator 5.054 reads the same function bodies at
/// run time, but cannot pass a queue of queues to a function, so that one
/// is queried where it is declared. All six functions compare over arrays
/// of every length, including the empty and singleton cases. Icarus
/// Verilog 13.0 aborts on an assertion in `vthread.cc` where it runs such a
/// function, and neither reference reads a constant of either type. All
/// self-determined results in this fixture have the return type `int`.
#[test]
fn array_queries_of_dynamic_arrays_and_queues_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare the array queries of a dynamic array and a queue",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } rec_t; \
                       typedef struct { int q[$]; int z; } holder_t;",
        functions: r#"function automatic int six_d(input int d[]);
                        return 100000 * $size(d) + 10000 * $left(d) + 1000 * ($right(d) + 1)
                             + 100 * ($high(d) + 1) + 10 * $low(d) + ($increment(d) + 1);
                      endfunction
                      function automatic int six_q(input int q[$]);
                        return 100000 * $size(q) + 10000 * $left(q) + 1000 * ($right(q) + 1)
                             + 100 * ($high(q) + 1) + 10 * $low(q) + ($increment(q) + 1);
                      endfunction
                      function automatic int d_three();
                        int d[] = '{10, 20, 30};
                        return six_d(d);
                      endfunction
                      function automatic int q_four();
                        int q[$] = '{3, 7, 9, 11};
                        return six_q(q);
                      endfunction
                      function automatic int d_two();
                        int d[] = '{1, 2};
                        return six_d(d);
                      endfunction
                      function automatic int grown();
                        int q[$] = '{3};
                        q.push_back(4);
                        q.push_back(5);
                        return six_q(q);
                      endfunction
                      function automatic int popped();
                        int q[$] = '{3, 7, 9, 11};
                        int x = q.pop_front();
                        return six_q(q) + x;
                      endfunction
                      function automatic int renewed();
                        int d[];
                        d = new[5];
                        return six_d(d);
                      endfunction
                      function automatic int bounded();
                        int b[$:1] = '{4, 5, 6};
                        return six_q(b);
                      endfunction
                      function automatic int sliced();
                        int q[$] = '{3, 7, 9, 11};
                        int b[$];
                        b = q[1:$];
                        return six_q(b);
                      endfunction
                      function automatic int row();
                        int m[][];
                        m = new[3];
                        m[0] = '{5};
                        m[1] = '{6, 7};
                        m[2] = '{8, 9, 10};
                        return six_d(m[2]) + six_d(m[0]);
                      endfunction
                      function automatic int member();
                        holder_t h;
                        h.q = '{1, 2, 3};
                        return six_q(h.q);
                      endfunction
                      function automatic int element();
                        int m[2][];
                        m[0] = '{1};
                        m[1] = '{2, 3, 4};
                        return six_d(m[1]) + six_d(m[0]);
                      endfunction
                      function automatic int structs();
                        rec_t q[$] = '{'{1, 2}, '{3, 4}, '{5, 6}};
                        return 100000 * $size(q) + 10000 * $left(q) + 1000 * ($right(q) + 1)
                             + 100 * ($high(q) + 1) + 10 * $low(q) + ($increment(q) + 1);
                      endfunction
                      function automatic int strings();
                        string s[] = '{"a", "bb", "ccc"};
                        return 100000 * $size(s) + 10000 * $left(s) + 1000 * ($right(s) + 1)
                             + 100 * ($high(s) + 1) + 10 * $low(s) + ($increment(s) + 1);
                      endfunction
                      function automatic int from_fixed();
                        int a[3] = '{1, 2, 3};
                        int d[] = a;
                        return six_d(d);
                      endfunction
                      function automatic int narrow();
                        bit [3:0] q[$] = '{4'd1, 4'd2, 4'd3, 4'd4};
                        return 100000 * $size(q) + 10000 * $left(q) + 1000 * ($right(q) + 1)
                             + 100 * ($high(q) + 1) + 10 * $low(q) + ($increment(q) + 1);
                      endfunction
                      function automatic int nested();
                        int qq[$][$];
                        qq = '{'{1, 2}, '{3, 4, 5}};
                        return 1000 * (100000 * $size(qq) + 10000 * $left(qq)
                                       + 100 * ($right(qq) + 1) + ($increment(qq) + 1))
                               + 10 * $size(qq[1]) + $low(qq[1]) + ($high(qq[1]) + 1);
                      endfunction
                      function automatic int emptied_d();
                        int d[] = '{1, 2, 3};
                        d.delete();
                        return six_d(d);
                      endfunction
                      function automatic int emptied_q();
                        int q[$] = '{1, 2};
                        q.delete();
                        return six_q(q);
                      endfunction
                      function automatic int empty_d();
                        int d[];
                        return six_d(d);
                      endfunction
                      function automatic int empty_q();
                        int q[$];
                        return six_q(q);
                      endfunction
                      function automatic int one_d();
                        int d[] = '{42};
                        return six_d(d);
                      endfunction
                      function automatic int one_q();
                        int q[$] = '{7};
                        return six_q(q);
                      endfunction
                      function automatic int dims();
                        int d[] = '{1, 2};
                        int q[$] = '{1};
                        int m[][];
                        m = new[2];
                        return 100 * $dimensions(d) + 10 * $unpacked_dimensions(d) + $dimensions(m);
                      endfunction"#,
    };
    let cases = cases_of(&[
        "d_three()",
        "q_four()",
        "d_two()",
        "grown()",
        "popped()",
        "renewed()",
        "bounded()",
        "sliced()",
        "row()",
        "member()",
        "element()",
        "structs()",
        "strings()",
        "from_fixed()",
        "narrow()",
        "nested()",
        "emptied_d()",
        "emptied_q()",
        "empty_d()",
        "empty_q()",
        "one_d()",
        "one_q()",
        "dims()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "array-queries",
        "calls that query a dynamic array or a queue",
        &fixture,
        &cases,
    );
}

/// An associative array of a constant function (IEEE 1800-2017 §7.8): an
/// element is written and read by its key, of a string, an `int`, a `byte`
/// and an enum index type and of the wildcard `*`, over a local, a member of
/// a struct and an element of an array, for integral, real, string and
/// struct elements, with a select inside the element, by a compound
/// assignment and `++`, in a loop and in a branch; a whole array is copied
/// by an assignment and by an `input` argument; `num` counts the entries,
/// `exists` whether a key names one and `delete` removes one or all. A key
/// no write gave an element is read only where no later call asks how many
/// entries the array holds, since Verilator 5.050 gives a read one, and a
/// key that is not known is not written, since Verilator 5.050 reads it as
/// 0. Verilator 5.050 reads the same function bodies at run time; Icarus
/// Verilog 13.0 does not parse `int a[*]` and reports `Type names are not
/// valid expressions here` for `int a[string]`, and neither reference reads
/// a constant of the type. All self-determined results in this fixture have
/// the return type `int`.
#[test]
fn associative_arrays_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare associative arrays") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int x; int y; } rec_t; \
                       typedef struct { int a[string]; int z; } holder_t; \
                       typedef enum int { E0, E1 } e_t;",
        functions: &[
            ASSOCIATIVE_KEYS,
            r#"function automatic int strings();
                        int a[string];
                        a["x"] = 1; a["y"] = 2; a["x"] = 5;
                        return a.num() * 1000 + a["x"] * 10 + a["y"];
                      endfunction
                      function automatic int by_int();
                        int a[int];
                        a[5] = 50; a[-3] = 7; a[5] += 5;
                        return a.num() * 1000 + a[5] * 10 + a[-3];
                      endfunction
                      function automatic int any_key();
                        int a[*];
                        a[8'd200] = 5; a[-1] = 7; a[3] = 3;
                        return a.num() * 1000 + a[200] * 100 + a[32'd4294967295] * 10 + a[8'd3];
                      endfunction
                      function automatic int byte_key();
                        int a[byte];
                        a[200] = 5;
                        return a[-56] * 10 + a.num();
                      endfunction
                      function automatic int enum_key();
                        int a[e_t];
                        a[E1] = 5;
                        return a[E1] * 10 + a.num();
                      endfunction
                      function automatic int exists_key();
                        int a[string];
                        a["x"] = 1;
                        return a.exists("x") * 100 + a.exists("z") * 10 + a.num();
                      endfunction
                      function automatic int exists_int();
                        int a[int];
                        a[200] = 1;
                        return a.exists(8'd200) * 100 + a.exists(8'd201) * 10 + a.exists(64'sd200);
                      endfunction
                      function automatic int exists_any();
                        int a[*];
                        a[8'd3] = 1;
                        return a.exists(3) * 100 + a.exists(8'd4) * 10 + a.exists(8'sd3);
                      endfunction
                      function automatic int deleted();
                        int a[string];
                        a["x"] = 1; a["y"] = 2; a.delete("x");
                        return a.num() * 100 + a.exists("x") * 10 + a["y"];
                      endfunction
                      function automatic int deleted_all();
                        int a[string];
                        a["x"] = 1; a["y"] = 2; a.delete();
                        return a.num() * 10 + a.exists("y");
                      endfunction
                      function automatic int deleted_then_written();
                        int a[string];
                        a["x"] = 1; a.delete(); a["y"] = 4;
                        return a.num() * 10 + a["y"];
                      endfunction
                      function automatic int delete_missing();
                        int a[string];
                        a["x"] = 1; a.delete("y"); a.delete("x"); a.delete("x");
                        return a.num();
                      endfunction
                      function automatic int bare_num();
                        int a[string];
                        a["x"] = 1;
                        return a.num;
                      endfunction
                      function automatic int compound();
                        int a[string];
                        a["x"] = 1; a["x"] += 5; a["y"]++;
                        return a["x"] * 100 + a["y"] * 10 + a.num();
                      endfunction
                      function automatic int copied();
                        int a[string]; int b[string];
                        a["x"] = 1; b = a; b["x"] = 2; b["y"] = 3;
                        return a.num() * 100 + a["x"] * 10 + b["x"] + b.num();
                      endfunction
                      function automatic int real_elt();
                        real a[string];
                        a["x"] = 1.5; a["x"] += 0.25;
                        return int'(a["x"] * 10) * 10 + a.num();
                      endfunction
                      function automatic int string_elt();
                        string a[string];
                        a["k"] = "val"; a["k"] = {a["k"], "ue"};
                        return a["k"].len() * 10 + a.num();
                      endfunction
                      function automatic int struct_elt();
                        rec_t a[string];
                        a["x"].y = 7;
                        return a["x"].x * 100 + a["x"].y * 10 + a.num();
                      endfunction
                      function automatic int nested();
                        int a[2][string];
                        a[0]["x"] = 1; a[1]["y"] = 2;
                        return a[0].num() * 100 + a[1].num() * 10 + a[0]["x"] + a[1]["y"];
                      endfunction
                      function automatic int of_queue();
                        int q[string][$];
                        q["x"].push_back(3);
                        return q["x"].size() * 10 + q["x"][0];
                      endfunction
                      function automatic int in_struct();
                        holder_t h;
                        h.a["x"] = 3;
                        return h.a["x"] * 10 + h.a.num();
                      endfunction
                      function automatic int part_write();
                        logic [7:0] a[string];
                        a["x"][7:4] = 4'hA; a["x"][3:0] = 4'h5;
                        return a.num() * 1000 + a["x"];
                      endfunction
                      function automatic int built_key(input string p);
                        int a[string];
                        a[{p, "b"}] = 1; a[{p, "c"}] = 2;
                        return a.num() * 100 + a[{p, "b"}] * 10 + a[{p, "c"}];
                      endfunction
                      function automatic int in_loop();
                        int a[int]; int n = 0; int i;
                        for (i = 0; i < 5; i++) a[i] = i * i;
                        for (i = 0; i < 5; i++) n = n * 10 + a[i];
                        return a.num() * 100000 + n;
                      endfunction
                      function automatic int in_branch(input int k);
                        int a[string];
                        if (k) a["x"] = 1; else a["y"] = 2;
                        return a.num() * 10 + a.exists("x") + a.exists("y") * 5;
                      endfunction
                      function automatic int by_value(input int a[string], input string k);
                        return a.num() * 100 + a[k] * 10 + a.exists("z");
                      endfunction
                      function automatic int by_value_call();
                        int a[string];
                        a["x"] = 4;
                        return by_value(a, "x");
                      endfunction
                      function automatic int writes_copy(input int a[string]);
                        a["w"] = 9;
                        return a.num();
                      endfunction
                      function automatic int copy_in();
                        int a[string]; int r;
                        a["x"] = 1;
                        r = writes_copy(a);
                        return r * 10 + a.num();
                      endfunction
                      function automatic int deleted_entry();
                        rec_t a[string];
                        a["k"].y = 7; a.delete("k"); a["k"].x = 2;
                        return a.num() * 100 + a["k"].x * 10 + a["k"].y;
                      endfunction"#,
        ]
        .concat(),
    };
    let cases = cases_of(&[
        "strings()",
        "by_int()",
        "any_key()",
        "wildcard_key(0)",
        "wildcard_key(1)",
        "inline_key()",
        "temporary_key()",
        "byte_key()",
        "enum_key()",
        "exists_key()",
        "exists_int()",
        "exists_any()",
        "deleted()",
        "deleted_all()",
        "deleted_then_written()",
        "delete_missing()",
        "bare_num()",
        "compound()",
        "copied()",
        "real_elt()",
        "string_elt()",
        "struct_elt()",
        "nested()",
        "of_queue()",
        "in_struct()",
        "part_write()",
        "built_key(\"a\")",
        "in_loop()",
        "in_branch(0)",
        "in_branch(1)",
        "by_value_call()",
        "copy_in()",
        "deleted_entry()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "associative-arrays",
        "calls that read or write an associative array",
        &fixture,
        &cases,
    );
}

/// The functions that find a key of an associative array with `first`,
/// `last`, `next` and `prev`, and iterate one with `foreach` (IEEE 1800-2017
/// §7.8, §12.7.5), for Verilator: every key is nonnegative and `next` and
/// `prev` are called on a key the array holds or where no key follows or
/// precedes, since Verilator 5.050 reads none from an index that is not a
/// key and misorders an array that holds a negative key, and the variable
/// the key is written into is a local, an argument or a member of a struct,
/// since Verilator 5.050 does not write one into an element of an array.
const VERILATOR_ASSOCIATIVE_ITERATORS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: ASSOCIATIVE_ITERATORS,
    functions: r#"function automatic int statement();
                    int a[int]; int k; int r;
                    a[4] = 4; a[8] = 8;
                    a.first(k);
                    r = k;
                    void'(a.last(k));
                    return r * 10 + k;
                  endfunction"#,
};

/// `first`, `last`, `next` and `prev` of an associative array in a constant
/// function (IEEE 1800-2017 §7.8): the key each finds is written into the
/// variable that is its argument and the call gives whether one was found,
/// for a string, an `int`, a `byte` and an enum index type, over a local, an
/// argument and a member of a struct, into a local, an argument and a
/// member, as a statement, as `void'( ... )` and in a condition. Verilator
/// 5.050 reads the same function bodies at run time; it gives 0 for `next`
/// and `prev` called on an index that is not a key, where §7.8 finds the
/// next key, so the calls here start from a key the array holds. All
/// self-determined results in this fixture have the return type `int`.
#[test]
fn associative_array_iterators_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare associative array iterators") {
        return;
    }
    let fixture = VERILATOR_ASSOCIATIVE_ITERATORS;
    let cases = cases_of(&[
        "first_last_strings()",
        "next_prev_strings()",
        "ints()",
        "bytes()",
        "enums()",
        "member()",
        "through_call()",
        "statement()",
        "walked()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "associative-iterators",
        "calls that find a key of an associative array",
        &fixture,
        &cases,
    );
}

/// A `foreach` whose loop variable takes the elements of a dynamic array or
/// a queue nested in another dimension of its array, in a constant function
/// (IEEE 1800-2017 §12.7.5, §7.5.1, §7.10.1): under a dynamic array, a
/// fixed-size array, a queue and an associative array, above a fixed size
/// and a packed dimension, at three levels, over a member of a struct and a
/// constant of the scope, over arrays that hold none, with a
/// loop variable the body assigns and with `break`, `continue` and
/// `return`. Verilator 5.050 reads the same function bodies at run time. A
/// loop whose body changes the size of the array it iterates has results
/// the standard leaves undefined (§12.7.5), and Verilator reads it
/// otherwise: that loop is in `tests/typing_sv.rs` alone. The rule tests
/// also check fixed dimensions with bounds [4:5], [-2:-1] and [3:2] in
/// nested positions. Verilator 5.050 gave incorrect visit counts for
/// `fixed_offset` and `fixed_middle`, and crashed running `fixed_negative`.
#[test]
fn foreach_over_nested_dynamic_arrays_and_queues_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare a foreach over a nested dynamic array") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: NESTED_ROWS,
    };
    let cases = cases_of(&[
        "passes()",
        "written()",
        "fixed_outer()",
        "fixed_descending()",
        "queue_rows()",
        "fixed_queue()",
        "dyn_queue()",
        "fixed_inner()",
        "three_levels()",
        "of_member()",
        "of_constant()",
        "keyed_outer()",
        "none()",
        "empty_rows()",
        "resized_before()",
        "assigned_variable()",
        "leaves()",
        "leaves_with_return()",
        "packed_after()",
    ]);
    // The constant of two dynamic dimensions is a variable initialized
    // where it is declared in the reference, which reads no constant of
    // either type: a call that passes it to a function is compared with
    // nothing.
    let runtime = runtime_module(&fixture, &cases).replace("localparam int A[][]", "int A[][]");
    compare_twin(
        &["verilator"],
        "nested-foreach",
        "calls of a foreach over a nested dynamic array or queue",
        &fixture,
        &cases,
        &runtime,
    );
}

/// A `foreach` over an associative array in a constant function (IEEE
/// 1800-2017 §12.7.5, §7.8): the body runs once for each key in the order
/// of the index type, the loop variable having the index type, for a
/// string, an `int`, a `byte` and an enum index type, over a local, an
/// argument and a member of a struct, with a second loop variable over the
/// element's dimension, `break` and `continue`, a loop variable the body
/// assigns and one that shadows a local. Verilator 5.050 reads the same
/// function bodies at run time; it ends the loop after a pass that deletes
/// an entry, which this crate still visits, so that case is in
/// `tests/typing_sv.rs` alone.
#[test]
fn foreach_over_associative_arrays_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare a foreach over an associative array") {
        return;
    }
    let fixture = VERILATOR_ASSOCIATIVE_ITERATORS;
    let cases = cases_of(&[
        "fe_strings()",
        "fe_ints()",
        "fe_assigned()",
        "fe_break()",
        "fe_nested()",
        "fe_member()",
        "fe_bytes()",
        "fe_enums()",
        "fe_call()",
        "fe_shadow()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "foreach-associative",
        "calls that iterate an associative array",
        &fixture,
        &cases,
    );
}

/// A `foreach` whose loop variable takes the keys of an associative array
/// in a dimension after the first the loop variables of its array name, in
/// a constant function (IEEE 1800-2017 §12.7.5, §7.8): under a fixed-size
/// array with the bounds [4:5], a queue, a dynamic array and an associative
/// array, above a fixed-size and a packed dimension, at three levels, over
/// a member of a struct, an element of an array, an argument and a type
/// named by a typedef, with a string, an `int`, a `byte` and an enum index
/// type, over arrays that hold no entry, with a loop variable the body
/// assigns and with `break`, `continue` and `return`, and an entry the loop
/// before gives a later element and one the loop over it gives its own.
/// Verilator 5.054 reads the same function bodies at run time. It orders
/// the negative keys of an associative array after its other keys, and
/// ends a loop over the keys after a pass that deletes an entry, so those
/// calls are in `tests/typing_sv.rs` alone.
#[test]
fn foreach_over_nested_associative_arrays_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare a foreach over a nested associative array",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: NESTED_KEYS,
    };
    let cases = cases_of(&[
        "passes()",
        "read()",
        "written()",
        "fixed_offset()",
        "queue_rows()",
        "dynamic_rows()",
        "keyed_outer()",
        "three_levels()",
        "middle()",
        "packed_after()",
        "string_keys()",
        "int_keys()",
        "byte_keys()",
        "enum_keys()",
        "of_member()",
        "through_call()",
        "of_element()",
        "through_typedef()",
        "none()",
        "some_empty()",
        "leaves()",
        "leaves_with_return()",
        "assigned_variable()",
        "shadowed()",
        "shadowed_selector(0)",
        "shadowed_selector(1)",
        "shadowed_selector_rows()",
        "selector_without_outer()",
        "string_selector()",
        "added_before()",
        "added_inside()",
        "untaken(0)",
        "untaken(1)",
    ]);
    compare_at_runtime(
        &["verilator"],
        "foreach-nested-associative",
        "calls that iterate an associative array nested in another dimension",
        &fixture,
        &cases,
    );
}

/// An assignment pattern that gives an associative array its entries, in a
/// constant function (IEEE 1800-2017 §10.9.2, §7.8): each entry `key: value`
/// gives its key an entry, for a string, an `int`, a `byte` and an enum index
/// type and the wildcard `*`, in the initializer of a local and by an
/// assignment, over a member of a struct and an element of an array, for
/// `int`, string and struct elements, with a key and a value converted to
/// the index type and the element type, read by key, by `num`, by `first`
/// and `next`, by `foreach`, after a `delete`, and through an `input`
/// argument. Each key is a literal, an enum member or a parameter, since
/// Verilator 5.050 parses no other expression before a key's colon; no
/// pattern writes a key twice, a type key or a `default`, which it reads
/// another way, as `docs/typing-coverage.md` records. Verilator 5.050 reads
/// the same function bodies at run time; Icarus Verilog 13.0 does not parse
/// a keyed pattern and reads no associative array, and neither reference
/// reads a constant of the type. All self-determined results in this fixture
/// have the return type `int`.
#[test]
fn assignment_patterns_for_associative_arrays_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare assignment patterns for associative arrays",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: ASSOCIATIVE_PATTERNS,
    };
    let cases = cases_of(&[
        "ap_strings()",
        "ap_initialized()",
        "ap_ints()",
        "ap_bytes()",
        "ap_enums()",
        "ap_wildcard()",
        "ap_empty()",
        "ap_structs()",
        "ap_member()",
        "ap_through_call()",
        "ap_then_written()",
        "ap_looped()",
        "ap_converted()",
        "ap_replaced()",
        "ap_in_a_branch(1)",
        "ap_in_a_branch(0)",
        "ap_in_a_loop()",
        "ap_element()",
        "ap_string_elements()",
        "ap_deleted()",
        "ap_parameter_key()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "assoc-patterns",
        "calls that give an associative array its entries by a pattern",
        &fixture,
        &cases,
    );
}

/// The `default` entry of an assignment pattern for an associative array,
/// in a constant function (IEEE 1800-2017 §10.9, §7.8): its value is what a
/// read of a key without an entry takes, alone, after the entries and
/// before them, for `int`, `byte`, `real`, string, struct and queue
/// elements and the wildcard `*`, over a member of a struct and an element
/// of an array; `num`, `exists`, `first` and `foreach` see the entries
/// alone; `++`, a compound assignment and a write to a member, to bits and
/// through a method start from it; `delete` leaves it, a copy and an
/// `input` argument take it, a pattern without one ends it, and `==`
/// compares the entries alone. No function asks how many entries its array
/// holds after it read a key without one, since Verilator 5.050 gives the
/// key an entry there, and no entry is an array of a fixed size, which it
/// does not compile; `tests/typing_sv.rs` checks those against the standard.
/// Verilator 5.050 reads the same function bodies at run time; Icarus
/// Verilog 13.0 does not parse a keyed pattern and reads no associative
/// array, and neither reference reads a constant of the type. All
/// self-determined results in this fixture have the return type `int`.
#[test]
fn defaults_of_associative_array_patterns_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare the defaults of assignment patterns for associative arrays",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: ASSOCIATIVE_DEFAULTS,
    };
    let calls: Vec<&str> = ASSOCIATIVE_DEFAULT_RESULTS
        .iter()
        .map(|(call, _)| *call)
        .collect();
    let cases = cases_of(&calls);
    compare_at_runtime(
        &["verilator"],
        "assoc-defaults",
        "calls that read the default of an associative array",
        &fixture,
        &cases,
    );
}

/// `size` of an associative array in a constant function (IEEE 1800-2017
/// §7.9.1): the number of entries the array holds, as `num` gives, an `int`,
/// with and without its parentheses, of a string, an `int`, a `byte` and a
/// `longint` index type and of the wildcard `*`, over a local, an argument,
/// a member of a struct, an element of an array and an entry that is a
/// queue, of an array that holds none, after a write, a `delete` of a key
/// and of every entry and a pattern with a `default`, in a condition and
/// under `$bits`. Verilator 5.054 reads the same function bodies at run
/// time; Icarus Verilog 13.0 reads no associative array, and neither
/// reference reads a constant of the type, so `A.size()` of a local
/// parameter is in `tests/typing_sv.rs` alone. All self-determined results
/// in this fixture have the return type `int`.
#[test]
fn size_of_associative_arrays_matches_verilator_at_runtime() {
    if !have_reference("verilator", "compare the size of associative arrays") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: ASSOCIATIVE_SIZES,
    };
    let calls: Vec<&str> = ASSOCIATIVE_SIZE_RESULTS
        .iter()
        .map(|(call, _)| *call)
        .collect();
    let cases = cases_of(&calls);
    compare_at_runtime(
        &["verilator"],
        "assoc-sizes",
        "calls that count the entries of an associative array with `size`",
        &fixture,
        &cases,
    );
}

/// An associative array with the wildcard index type shall not be used in
/// a `foreach` or with a method that gives an index (IEEE 1800-2017
/// §7.8.1): Verilator 5.054 refuses `first`, `last`, `next` and `prev` of
/// one (`Array method 'first' not legal on wildcard associative arrays`)
/// and a `foreach` over one (`Illegal 'foreach' loop on WILDCARDARRAYDTYPE
/// data type`), and this crate reports each as an error of the language at
/// the method name or at the loop variable, and nothing as unsupported.
/// What the reference says is matched by the word `wildcard` alone, its
/// wording being its own. Icarus Verilog 13.0 does not parse `int a[*]`, so
/// what it refuses is the declaration and it is not asked.
#[test]
fn verilator_refuses_a_key_iterator_and_a_foreach_for_the_wildcard_index_type() {
    if !have_reference(
        "verilator",
        "compare what the wildcard index type of an associative array refuses",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "assoc-wildcard");
    let mut refused = 0;
    for (name, body, at) in [
        ("first", "int k; a[3] = 1; return a.first(k);", "first"),
        ("last", "int k; a[3] = 1; return a.last(k);", "last"),
        ("next", "int k = 0; a[3] = 1; return a.next(k);", "next"),
        ("prev", "int k = 9; a[3] = 1; return a.prev(k);", "prev"),
        (
            "foreach",
            "int n = 0; a[3] = 1; foreach (a[i]) n++; return n;",
            "i",
        ),
    ] {
        let function = format!("function automatic int f(); int a[*]; {body} endfunction");
        // This crate: one error of the language, where the construct is
        // written, and no construct reported as unsupported.
        let source = format!("module m;\n{function}\nlocalparam int R = f();\nendmodule\n");
        let (_, diagnostics) = typing_common::module_reporting_sv(&source);
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{name}: {diagnostics:?}"
        );
        let [error] = diagnostics.errors() else {
            panic!("{name}: {diagnostics:?}");
        };
        assert!(
            error.message.contains("wildcard index type `*`"),
            "{name}: {}",
            error.message
        );
        let (start, end) = error.range.as_usize();
        assert_eq!(&source[start..end], at, "{name}: {}", error.message);

        // The reference: it refuses the same function called at run time.
        let runtime = format!(
            "module m;\n{function}\ninitial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
        );
        let file = dir.path().join(format!("wildcard_{name}.sv"));
        std::fs::write(&file, runtime).unwrap();
        let out = std::process::Command::new("verilator")
            .args([
                "--lint-only",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(dir.path().join(format!("wildcard_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{name}: Verilator reads the function:\n{said}"
        );
        assert!(
            said.to_ascii_lowercase().contains("wildcard"),
            "{name}: Verilator refuses the function for another reason:\n{said}"
        );
        refused += 1;
    }
    eprintln!(
        "{refused} uses of the wildcard index type refused by Verilator and reported as errors here"
    );
    assert_eq!(refused, 5);
}

/// The reduction methods of an unpacked array in a constant function (IEEE
/// 1800-2017 §7.12.3, §7.12.4): the five over a fixed-size array, a dynamic
/// array, a queue and an associative array, by the bare name, with empty
/// parentheses, in parentheses and with a `with` clause, the index of an
/// element of a dynamic array, a queue and an associative array, a clause
/// inside a clause, a struct element read by a member, a sign that is seen
/// where the result is widened, and an array that holds no element, which
/// both read as 0. Verilator 5.054 reads the same bodies at run time;
/// Icarus Verilog 13.0 has none of the methods
/// (`iverilog_has_no_reduction_method`). Where Verilator parts from the
/// standard is in `verilator_parts_from_the_standard_on_a_reduction`.
#[test]
fn reductions_of_unpacked_arrays_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare the reductions of unpacked arrays") {
        return;
    }
    let mut functions = String::new();
    let mut calls = Vec::new();
    for (kind, declaration) in [
        ("fixed", "byte a[3]; a = '{2, 3, 5};"),
        ("dynamic", "byte a[]; a = '{2, 3, 5};"),
        ("queue", "byte a[$]; a = '{2, 3, 5};"),
        ("assoc", "byte a[int]; a[7] = 2; a[-4] = 3; a[900] = 5;"),
        ("wildcard", "byte a[*]; a[7] = 2; a[4] = 3; a[900] = 5;"),
        ("none", "byte a[$];"),
        ("no_entry", "byte a[int];"),
    ] {
        for method in ["sum", "product", "and", "or", "xor"] {
            for (form, call) in [
                ("bare", format!("a.{method}")),
                ("empty", format!("a.{method}()")),
                ("parens", format!("(a).{method}")),
                ("item", format!("a.{method} with (int'(item) * 2 + 1)")),
                ("named", format!("a.{method}(v) with (int'(v) * 2 + 1)")),
            ] {
                let name = format!("red_{kind}_{method}_{form}");
                functions.push_str(&format!(
                    "function automatic int {name}(); {declaration} return {call}; endfunction\n"
                ));
                calls.push(format!("{name}()"));
            }
        }
    }
    functions.push_str(
        r#"function automatic int red_assoc_index();
             int a[int]; a[5] = 2; a[11] = 3; a[-9] = 5;
             return a.sum(v) with (v * v.index);
           endfunction
           function automatic int red_queue_index();
             int q[$]; q = '{10, 20, 30}; return q.sum(v) with (v * v.index);
           endfunction
           function automatic int red_dynamic_index();
             int d[]; d = '{10, 20, 30}; return d.sum with (item * item.index);
           endfunction
           function automatic int red_nested();
             int a[2][2]; a = '{'{1, 2}, '{3, 4}};
             return a.sum with (item.sum with (item));
           endfunction
           function automatic int red_struct();
             rec_t a[2]; a[0].score = 3; a[1].score = 7; return a.sum with (item.score);
           endfunction
           function automatic int red_signed();
             byte a[2]; a = '{-8'sd3, 8'sd1}; return a.sum;
           endfunction
           function automatic int red_signed_clause();
             byte a[2]; a = '{-8'sd3, 8'sd1}; return a.sum with (4'(item));
           endfunction
           function automatic int red_hidden();
             int q[$]; int v; q = '{1, 2, 3}; v = 100;
             return q.sum(v) with (v) + v;
           endfunction
           function automatic int red_discarded();
             int a[2]; a = '{1, 2}; a.sum(); void'(a.sum()); return a.sum();
           endfunction
           function automatic int red_bits();
             bit [3:0] a[2]; a = '{15, 2};
             return $bits(a.sum) * 100 + $bits(a.sum with (int'(item)));
           endfunction
           function automatic int red_carry();
             bit [3:0] a[2]; a = '{15, 2}; return a.sum with (int'(item));
           endfunction
           function automatic int red_conditional();
             int a[2]; a = '{4, 6}; return a.sum(v) with (v == 4 ? v : 0);
           endfunction
           function automatic int red_logical_and();
             int a[3]; a = '{0, 4, 9}; return a.sum with (int'(item > 0 && item < 8));
           endfunction
           function automatic int red_logical_or();
             int a[3]; a = '{0, 4, 9}; return a.sum(v) with (int'(v == 0 || v > 8));
           endfunction
"#,
    );
    calls.extend(
        [
            "red_assoc_index()",
            "red_queue_index()",
            "red_dynamic_index()",
            "red_nested()",
            "red_struct()",
            "red_signed()",
            "red_signed_clause()",
            "red_hidden()",
            "red_discarded()",
            "red_bits()",
            "red_carry()",
            "red_conditional()",
            "red_logical_and()",
            "red_logical_or()",
        ]
        .map(str::to_owned),
    );
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int score; } rec_t;",
        functions: &functions,
    };
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    let cases = cases_of(&calls);
    assert_eq!(cases.len(), 7 * 5 * 5 + 14);
    compare_at_runtime(
        &["verilator"],
        "reductions",
        "calls that reduce an unpacked array",
        &fixture,
        &cases,
    );
}

/// Where Verilator 5.054 and the standard part on a reduction, pinned as
/// each reads it. The index of an element of a fixed-size array is its
/// declared index (IEEE 1800-2017 §7.12.4), where Verilator gives 0. The
/// result has the type of the element (§7.12.3), so the sum of a fixed-size
/// array of four-bit elements wraps whatever it is assigned to, where
/// Verilator widens it, though not that of a queue or of a clause. A bitwise
/// reduction takes no real (§11.4.8), where Verilator gives one. And the sum
/// of a queue of `int` is signed, where Verilator prints it as unsigned in a
/// `$display` unless it is the first argument.
#[test]
fn verilator_parts_from_the_standard_on_a_reduction() {
    if !have_reference("verilator", "pin what it makes of a reduction") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "reduction-disagreements");
    for (name, declaration, call, printed, own) in [
        (
            "fixed_index",
            "int a[5:3]; int r; a = '{10, 20, 30};",
            "a.sum(v) with (v * v.index)",
            "0",
            Some(220),
        ),
        (
            "widened",
            "bit [3:0] a[2]; logic [15:0] r; a = '{15, 2};",
            "a.sum",
            "17",
            Some(1),
        ),
        (
            "real_and",
            "real a[2]; real r; a = '{1.5, 2.25};",
            "a.and",
            "2",
            None,
        ),
    ] {
        let body = format!("{declaration} r = {call};");
        let output = run_verilator(
            &dir,
            name,
            &format!(
                "module m;\ninitial begin automatic {} $display(\"%0g\", r); $finish; end\n\
                 endmodule\n",
                body.replacen("; ", "; automatic ", 1)
            ),
        );
        assert_eq!(
            output.lines().next().map(str::trim),
            Some(printed),
            "{name}: {output}"
        );
        let (scope, diagnostics) = typing_common::module_reporting_sv(&format!(
            "module m; function automatic int f(); {body} return r; endfunction \
             localparam int R = f(); endmodule"
        ));
        let value = scope.get("R").and_then(|binding| binding.value());
        assert_eq!(value.and_then(|value| value.to_i128()), own, "{name}");
        assert_eq!(
            diagnostics.errors().len(),
            usize::from(own.is_none()),
            "{name}: {diagnostics:?}"
        );
    }
    let output = run_verilator(
        &dir,
        "displayed_sign",
        "module m;\nint q[$];\ninitial begin q = '{-5, 2}; \
         $display(\"%0d %0d\", q.sum, q.sum); $finish; end\nendmodule\n",
    );
    assert_eq!(output.lines().next().map(str::trim), Some("-3 4294967293"));
}

/// A method that writes through the iterator of a reduction in a constant
/// function (IEEE 1800-2017 §7.12): a pop of a queue the iterator is, with
/// and without its parentheses, of a named iterator and of a queue that is
/// a member of a struct element, and `first`, `last`, `next` and `prev`
/// with the iterator, a named one and a member of a struct element as the
/// variable that takes the key. §7.12 says that a side effect of the `with`
/// expression may give unpredictable results and names none. Verilator
/// 5.054 gives the iterator a copy of each element, and so does this crate:
/// what the clause reads after the write sees it, and the array is as it
/// was, which each function reads back after the reduction. The keys given
/// to `next` and `prev` are ones the array holds, and the iterator that
/// selects a queue to pop steps through a queue and a dynamic array: where
/// Verilator parts from this crate is in
/// `verilator_parts_from_this_crate_on_a_write_through_an_iterator`. Icarus
/// Verilog 13.0 reads no `with` clause (`iverilog_has_no_reduction_method`).
#[test]
fn writes_through_the_iterator_of_a_reduction_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare the writes through the iterator of a reduction",
    ) {
        return;
    }
    let queues = "int q[2][$]; q[0] = '{1, 2}; q[1] = '{3, 4};";
    let kept = "* 100 + q[0].size() * 10 + q[1].size()";
    let keys = |first: &str| {
        format!("int ks[2]; int a[int]; ks = '{{{first}}}; a[3] = 30; a[6] = 60; a[9] = 90;")
    };
    let unwritten = "* 100 + ks[0] * 10 + ks[1]";
    let records = "wr_t s[2]; int a[int]; s[0].k = 3; s[1].k = 6; s[0].q = '{1, 2}; \
                   s[1].q = '{3, 4}; a[3] = 30; a[6] = 60; a[9] = 90;";
    let bodies = [
        (
            "pop_front",
            format!("{queues} return q.sum with (item.pop_front()) {kept};"),
        ),
        (
            "pop_back",
            format!("{queues} return q.sum with (item.pop_back()) {kept};"),
        ),
        (
            "pop_bare",
            format!("{queues} return q.sum with (item.pop_front) {kept};"),
        ),
        (
            "pop_named",
            format!("{queues} return q.sum(v) with (v.pop_back()) {kept};"),
        ),
        (
            "pop_then_size",
            format!("{queues} return q.sum with (item.pop_front() * 10 + item.size());"),
        ),
        (
            "pop_both",
            format!("{queues} return q.sum with (item.pop_front() * 100 + item.pop_back());"),
        ),
        (
            "pop_in_an_arm",
            format!(
                "{queues} return q.sum with (item.size() == 2 && item.pop_front() == 3 \
                 ? item.pop_back() * 10 + item.size() : item.size());"
            ),
        ),
        (
            "pop_of_none",
            "int q[2][$]; return q.sum with (item.pop_front()) + q.sum with (item.size()) + 7;"
                .to_owned(),
        ),
        (
            "pop_member",
            format!(
                "{records} return s.sum with (item.q.pop_front()) * 100 + s[0].q.size() * 10 \
                 + s[1].q.size();"
            ),
        ),
        (
            "pop_selected_queue",
            "int q[$][$]; q.push_back('{1, 2}); q.push_back('{3, 4}); \
             return q.sum with (q[item.index].pop_front()) * 100 + q[0].size() * 10 \
             + q[1].size();"
                .to_owned(),
        ),
        (
            "pop_selected_dynamic",
            "int q[][$]; q = new[2]; q[0] = '{1, 2}; q[1] = '{3, 4}; \
             return q.sum with (q[item.index].pop_front()) * 100 + q[0].size() * 10 \
             + q[1].size();"
                .to_owned(),
        ),
        (
            "key_first",
            format!(
                "{} return ks.sum with (a.first(item) * 100 + item) {unwritten};",
                keys("5, 7")
            ),
        ),
        (
            "key_last",
            format!(
                "{} return ks.sum with (a.last(item) * 100 + item) {unwritten};",
                keys("5, 7")
            ),
        ),
        (
            "key_next",
            format!(
                "{} return ks.sum with (a.next(item) * 100 + item) {unwritten};",
                keys("3, 6")
            ),
        ),
        (
            "key_prev",
            format!(
                "{} return ks.sum with (a.prev(item) * 100 + item) {unwritten};",
                keys("6, 9")
            ),
        ),
        (
            "key_named",
            format!(
                "{} return ks.sum(k) with (a.next(k) * 100 + k) {unwritten};",
                keys("3, 6")
            ),
        ),
        (
            "key_constant",
            "int a[int]; a[3] = 30; a[6] = 60; a[9] = 90; \
             return WR_KEYS.sum with (a.next(item) * 100 + item) * 100 + WR_KEYS[0] * 10 \
             + WR_KEYS[1];"
                .to_owned(),
        ),
        (
            "key_member",
            format!(
                "{records} return s.sum with (a.next(item.k) * 100 + item.k) * 100 + s[0].k * 10 \
                 + s[1].k;"
            ),
        ),
    ];
    let mut functions = String::new();
    let mut calls = Vec::new();
    for (name, body) in &bodies {
        functions.push_str(&format!(
            "function automatic int wr_{name}(); {body} endfunction\n"
        ));
        calls.push(format!("wr_{name}()"));
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "typedef struct { int k; int q[$]; } wr_t; \
                       localparam int WR_KEYS[2] = '{3, 6};",
        functions: &functions,
    };
    let calls: Vec<&str> = calls.iter().map(String::as_str).collect();
    let cases = cases_of(&calls);
    assert_eq!(cases.len(), 18);
    compare_at_runtime(
        &["verilator"],
        "iterator-writes",
        "calls that write through the iterator of a reduction",
        &fixture,
        &cases,
    );
    // What both give, so that a value neither was meant to have is seen:
    // the sums of the reference table, and each array as it was.
    let source = module(&fixture, &cases);
    let (scope, expressions, reported) = read_module(&source, fixture.language);
    assert!(reported.is_empty(), "{reported:?}");
    for (case, value) in cases.iter().zip([
        422, 622, 422, 622, 42, 406, 41, 7, 422, 411, 411, 20657, 21857, 21536, 20969, 21536,
        21536, 21536,
    ]) {
        let mut diagnostics = Diagnostics::new();
        let own = Evaluator::new(&scope, &mut diagnostics).evaluate(&expressions[&case.id], None);
        assert!(diagnostics.messages().is_empty(), "{}", case.text);
        assert_eq!(
            own.and_then(|own| own.to_i128()),
            Some(value),
            "{}",
            case.text
        );
    }
}

/// Where Verilator 5.054 and this crate part on a write through the
/// iterator of a reduction, pinned as each reads it.
///
/// - `next` of a key the array does not hold finds the smallest key after
///   it (IEEE 1800-2017 §7.9.6), where Verilator gives 0 and leaves the
///   variable, as it does for a variable that is no iterator.
/// - The iterator that selects a queue is the declared index of its element
///   in a fixed-size array (§7.12.4), where Verilator gives 0 for each, so
///   its two pops are of the first queue.
/// - An iterator narrower than the index type takes the key truncated, and
///   the method gives -1 (§7.9.8), where Verilator refuses the call.
/// - The `index` of an iterator is a value and takes no key (§7.12.4),
///   where Verilator reads the call.
/// - Verilator has no `index` with an argument, so it refuses `index(1)`,
///   which this crate reads, as it refuses `index(2)`, which is an error
///   here: the iterator steps through the first dimension alone (§7.12.4).
#[test]
fn verilator_parts_from_this_crate_on_a_write_through_an_iterator() {
    if !have_reference(
        "verilator",
        "pin what it makes of a write through an iterator",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "iterator-write-disagreements");
    let constant = |body: &str| {
        typing_common::module_reporting_sv(&format!(
            "module m; function automatic int f(); {body} endfunction \
             localparam int R = f(); endmodule"
        ))
    };
    let own_value = |body: &str| {
        let (scope, diagnostics) = constant(body);
        assert!(diagnostics.all().is_empty(), "{body}: {diagnostics:?}");
        scope
            .get("R")
            .and_then(|binding| binding.value())
            .and_then(|value| value.to_i128())
    };
    // Values each gives.
    for (name, body, printed, own) in [
        (
            "absent_key",
            "int ks[2]; int a[int]; ks = '{5, 7}; a[3] = 30; a[6] = 60; a[9] = 90; \
             return ks.sum with (a.next(item) * 100 + item);",
            "12",
            215,
        ),
        (
            "fixed_index",
            "int q[2][$]; q[0] = '{1, 2}; q[1] = '{3, 4}; \
             return q.sum with (q[item.index].pop_front()) * 100 + q[0].size() * 10 \
             + q[1].size();",
            "302",
            411,
        ),
    ] {
        let output = run_verilator(
            &dir,
            name,
            &format!(
                "module m;\nfunction automatic int f(); {body} endfunction\n\
                 initial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
            ),
        );
        assert_eq!(
            output.lines().next().map(str::trim),
            Some(printed),
            "{name}: {output}"
        );
        assert_eq!(own_value(body), Some(own), "{name}");
    }
    // Calls one of the two refuses. `Some` is what Verilator says of the
    // call it refuses, and `Ok` the value this crate gives.
    for (name, body, verilator, own) in [
        (
            "narrow_key",
            "byte kb[2]; int w[int]; w[300] = 1; \
             return kb.sum with (w.first(item) * 100 + item);",
            Some("Non-variable on LHS of built-in method 'first'"),
            Ok(-112),
        ),
        (
            "index_key",
            "int ks[2]; int a[int]; ks = '{5, 7}; a[3] = 30; a[9] = 90; \
             return ks.sum with (a.first(item.index));",
            None,
            Err("the `index` of an iterator is a value"),
        ),
        (
            "index_1",
            "int A[5:4][1:0]; A[5] = '{1, 2}; A[4] = '{3, 4}; \
             return A.sum(v) with (v.index(1));",
            Some("Unknown built-in array method 'index'"),
            Ok(9),
        ),
        (
            "index_2",
            "int A[5:4][1:0]; A[5] = '{1, 2}; A[4] = '{3, 4}; \
             return A.sum(v) with (v.index(2));",
            Some("Unknown built-in array method 'index'"),
            Err("(IEEE 1800-2017 §7.12.4)"),
        ),
    ] {
        match own {
            Ok(value) => assert_eq!(own_value(body), Some(value), "{name}"),
            Err(said) => {
                let (_, diagnostics) = constant(body);
                assert!(
                    diagnostics.unsupported_constructs().is_empty(),
                    "{name}: {diagnostics:?}"
                );
                let [error] = diagnostics.errors() else {
                    panic!("{name}: {diagnostics:?}");
                };
                assert!(error.message.contains(said), "{name}: {}", error.message);
            }
        }
        let file = dir.path().join(format!("refused_{name}.sv"));
        std::fs::write(
            &file,
            format!(
                "module m;\nfunction automatic int f(); {body} endfunction\n\
                 initial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
            ),
        )
        .unwrap();
        let out = std::process::Command::new("verilator")
            .args(["--lint-only", "-Wno-fatal", "-Wno-lint", "-Wno-style"])
            .arg("--Mdir")
            .arg(dir.path().join(format!("refused_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let stderr = String::from_utf8_lossy(&out.stderr);
        match verilator {
            Some(said) => {
                assert!(!out.status.success(), "{name}: Verilator reads it");
                assert!(stderr.contains(said), "{name}: {stderr}");
            }
            None => assert!(out.status.success(), "{name}: {stderr}"),
        }
    }
}

/// Icarus Verilog 13.0 reads no `with` clause, so it is no reference for a
/// write through the iterator of a reduction (IEEE 1800-2017 §7.12): a pop
/// of the iterator, a key iterator that takes it and an `index` with a
/// dimension are each a syntax error.
#[test]
fn iverilog_reads_no_write_through_an_iterator() {
    if !have_reference("iverilog", "pin that it reads no write through an iterator") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "iterator-write-iverilog");
    for (name, body) in [
        ("pop", "int q[2][$]; return q.sum with (item.pop_front());"),
        (
            "key",
            "int ks[2]; int a[int]; return ks.sum with (a.first(item));",
        ),
        ("index", "int A[2][2]; return A.sum(v) with (v.index(2));"),
    ] {
        let file = dir.path().join(format!("{name}.sv"));
        std::fs::write(
            &file,
            format!(
                "module m;\nfunction automatic int f(); {body} endfunction\n\
                 initial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
            ),
        )
        .unwrap();
        let out = std::process::Command::new("iverilog")
            .args(["-g2012", "-s", "m", "-o"])
            .arg(dir.path().join(format!("{name}.vvp")))
            .arg(&file)
            .output()
            .expect("run iverilog");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name}: Icarus Verilog reads it");
        assert!(stderr.contains("syntax error"), "{name}: {stderr}");
    }
}

/// A reduction Verilator 5.054 refuses as this crate does, in a statement
/// that does not run (IEEE 1800-2017 §7.12, §7.12.3): more arguments than an
/// iterator, an argument without a `with` clause, declared or not, an
/// expression as the iterator, a scope qualifier on an iterator, and an
/// unpacked struct as the operand.
#[test]
fn verilator_refuses_a_malformed_reduction_in_a_statement_that_does_not_run() {
    if !have_reference("verilator", "compare the reductions that are refused") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "reduction-refusals");
    for (name, call, said) in [
        ("two_arguments", "a.sum(1, 2)", "passed to .sum method"),
        ("no_clause", "a.sum(v)", "passed to .sum method"),
        (
            "expression_iterator",
            "a.sum(2) with (item)",
            "expects simple variable name",
        ),
        ("struct_operand", "s.sum()", "expects a numeric"),
        ("selected_struct_operand", "s.sum[0]", "expects a numeric"),
        (
            "qualified_index",
            "a.sum with (item::index() == 1 ? 1 : 2)",
            "Package/class for ':: reference' not found",
        ),
    ] {
        let function = format!(
            "typedef struct {{ int score; }} s_t;\nfunction automatic int f(); int a[2]; \
             s_t s[2]; int v; if (0) return {call}; return 1; endfunction"
        );
        let source = format!("module m;\n{function}\nlocalparam int R = f();\nendmodule\n");
        let (_, diagnostics) = typing_common::module_reporting_sv(&source);
        assert_eq!(diagnostics.errors().len(), 1, "{name}: {diagnostics:?}");

        let file = dir.path().join(format!("reduction_{name}.sv"));
        std::fs::write(
            &file,
            format!(
                "module m;\n{function}\ninitial begin $display(\"%0d\", f()); $finish; end\n\
                 endmodule\n"
            ),
        )
        .unwrap();
        let out = std::process::Command::new("verilator")
            .args(["--lint-only", "-Wno-fatal", "-Wno-lint", "-Wno-style"])
            .arg("--Mdir")
            .arg(dir.path().join(format!("reduction_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success(), "{name}: Verilator reads it");
        assert!(stderr.contains(said), "{name}: {stderr}");
    }
}

/// Icarus Verilog 13.0 has no reduction method (IEEE 1800-2017 §7.12.3): it
/// refuses each of the five of a fixed-size array without the parentheses as
/// an unknown member, and with them `sum` and `product` as an unknown method
/// and `and`, `or` and `xor`, which are keywords, as a syntax error, and it
/// reads no `with` clause after one, so it is no reference for what they
/// give.
#[test]
fn iverilog_has_no_reduction_method() {
    if !have_reference("iverilog", "pin that it has no reduction method") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "reduction-iverilog");
    let mut refused = 0;
    for method in ["sum", "product", "and", "or", "xor"] {
        for (form, call, said) in [
            (
                "call",
                format!("a.{method}()"),
                match method {
                    "sum" | "product" => format!("has no method \"{method}(...)\""),
                    _ => "syntax error".to_owned(),
                },
            ),
            (
                "bare",
                format!("a.{method}"),
                format!("does not have a field named: {method}"),
            ),
            (
                "with",
                format!("a.{method} with (item)"),
                "syntax error".to_owned(),
            ),
        ] {
            let file = dir.path().join(format!("{method}_{form}.sv"));
            std::fs::write(
                &file,
                format!("module m; int a[2]; initial $display(\"%0d\", {call}); endmodule\n"),
            )
            .unwrap();
            let out = std::process::Command::new("iverilog")
                .args(["-g2012", "-s", "m", "-o"])
                .arg(dir.path().join(format!("{method}_{form}.vvp")))
                .arg(&file)
                .output()
                .expect("run iverilog");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(!out.status.success(), "{call}: Icarus Verilog reads it");
            assert!(stderr.contains(&said), "{call}: {stderr}");
            refused += 1;
        }
    }
    assert_eq!(refused, 15);
}

/// A count of arguments no method takes, in a statement that does not run,
/// is refused by Verilator 5.054, which names the method. Icarus Verilog
/// 13.0 reads such a statement and is not asked (IEEE 1800-2017 §7.10.2
/// gives each method its formal arguments).
#[test]
fn verilator_refuses_a_miscounted_method_in_a_statement_that_does_not_run() {
    if !have_reference(
        "verilator",
        "compare the argument counts of methods in statements that do not run",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "method-counts");
    let mut refused = 0;
    for (name, body, method) in [
        ("push_back", "if (0) q.push_back();", "push_back"),
        ("bare_push_back", "if (0) q.push_back;", "push_back"),
        ("insert", "if (0) q.insert(1);", "insert"),
        ("delete", "if (0) q.delete(1, 2);", "delete"),
        ("dynamic_delete", "if (0) d.delete(0);", "delete"),
        ("size", "if (0) x = q.size(3);", "size"),
        ("pop_front", "if (0) x = q.pop_front(1);", "pop_front"),
        ("exists", "if (0) x = a.exists();", "exists"),
        ("len", "if (0) x = s.len(3);", "len"),
        ("putc", "if (0) s.putc();", "putc"),
        ("getc", "if (0) x = s.getc;", "getc"),
        ("next", "if (0) e = e.next(1, 2);", "next"),
    ] {
        let function = format!(
            "typedef enum {{A, B}} e_t;\nfunction automatic int f(); int q[$]; int d[]; \
             int a[string]; string s; e_t e; int x; {body} return 1; endfunction"
        );
        let source = format!("module m;\n{function}\nlocalparam int R = f();\nendmodule\n");
        let (_, diagnostics) = typing_common::module_reporting_sv(&source);
        assert_eq!(diagnostics.errors().len(), 1, "{name}: {diagnostics:?}");

        let runtime = format!(
            "module m;\n{function}\ninitial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
        );
        let file = dir.path().join(format!("count_{name}.sv"));
        std::fs::write(&file, runtime).unwrap();
        let out = std::process::Command::new("verilator")
            .args([
                "--lint-only",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(dir.path().join(format!("count_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{name}: Verilator reads the function:\n{said}"
        );
        assert!(
            said.contains(&format!("passed to .{method} method")),
            "{name}: Verilator refuses the function for another reason:\n{said}"
        );
        refused += 1;
    }
    assert_eq!(refused, 12);
}

/// A name that is no method of the value it is written after, and a method
/// of a constant of the scope given a count of arguments it does not take,
/// in a statement that does not run, is refused by Verilator 5.054, which
/// names the method or its receiver; so is a path that is a statement of
/// its own and ends in such a name, on a string, an enum, a struct, a
/// member of one or a constant of the scope, where the statement runs and
/// where it does not. Icarus Verilog 13.0 reads such a statement and is
/// not asked (IEEE 1800-2017 §6.16, §6.19.5, §7.5, §7.8, §7.10.2; Annex
/// A.8.2, A.6.10).
#[test]
fn verilator_refuses_a_name_that_is_no_method_in_a_statement_that_does_not_run() {
    if !have_reference(
        "verilator",
        "compare the methods a statement that does not run names",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "no-such-method");
    let mut refused = 0;
    for (name, body, said) in [
        ("queue", "if (0) x = q.bogus();", "queue method 'bogus'"),
        ("queue_bare", "if (0) x = q.bogus;", "queue method 'bogus'"),
        ("queue_statement", "if (0) q.bogus;", "queue method 'bogus'"),
        (
            "queue_other_kind",
            "if (0) x = q.len();",
            "queue method 'len'",
        ),
        (
            "queue_slice",
            "if (0) x = qq[$].bogus();",
            "queue method 'bogus'",
        ),
        (
            "dynamic",
            "if (0) x = d.bogus();",
            "dynamic array method 'bogus'",
        ),
        (
            "associative",
            "if (0) x = a.bogus();",
            "associative array method 'bogus'",
        ),
        ("string", "if (0) x = s.bogus();", "string method 'bogus'"),
        (
            "string_bare",
            "if (0) x = s.bogus;",
            "string method 'bogus'",
        ),
        (
            "string_other_kind",
            "if (0) x = s.num();",
            "string method 'num'",
        ),
        ("enum", "if (0) x = e.len();", "enum method 'len'"),
        ("enum_bare", "if (0) x = e.bogus;", "enum method 'bogus'"),
        ("constant", "if (0) x = P.bogus();", "string method 'bogus'"),
        (
            "constant_bare",
            "if (0) x = E.bogus;",
            "enum method 'bogus'",
        ),
        (
            "member",
            "begin struct { string name; } t; if (0) x = t.name.bogus(); end",
            "string method 'bogus'",
        ),
        (
            "constant_count",
            "if (0) x = P.len(3);",
            "passed to .len method",
        ),
        (
            "constant_enum_count",
            "if (0) x = E.next(1, 2);",
            "passed to .next method",
        ),
        (
            "constant_name_count",
            "if (0) x = A.name(1);",
            "Can't find definition of task/function: 'name'",
        ),
        ("string_statement", "s.bogus;", "string method 'bogus'"),
        (
            "string_statement_not_run",
            "if (0) s.bogus;",
            "string method 'bogus'",
        ),
        (
            "string_statement_other_kind",
            "if (0) s.size;",
            "string method 'size'",
        ),
        (
            "enum_statement_not_run",
            "if (0) e.bogus;",
            "enum method 'bogus'",
        ),
        (
            "constant_statement_not_run",
            "if (0) P.bogus;",
            "string method 'bogus'",
        ),
        (
            "constant_enum_statement_not_run",
            "if (0) E.bogus;",
            "enum method 'bogus'",
        ),
        (
            "struct_statement_not_run",
            "begin struct { int a; string name; } t; if (0) t.bogus; end",
            "Member call on object",
        ),
        (
            "struct_member_statement_not_run",
            "begin struct { int a; string name; } t; if (0) t.a; end",
            "Member call on object",
        ),
        (
            "member_statement_not_run",
            "begin struct { int a; string name; } t; if (0) t.name.bogus; end",
            "string method 'bogus'",
        ),
    ] {
        let function = format!(
            "typedef enum {{A, B}} e_t;\nlocalparam e_t E = B;\nlocalparam string P = \"abc\";\n\
             function automatic int f(); int q[$]; int qq[$][$]; int d[]; int a[string]; \
             string s; e_t e; int x; {body} return 1; endfunction"
        );
        let source = format!("module m;\n{function}\nlocalparam int R = f();\nendmodule\n");
        let (_, diagnostics) = typing_common::module_reporting_sv(&source);
        assert_eq!(diagnostics.errors().len(), 1, "{name}: {diagnostics:?}");
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{name}: {diagnostics:?}"
        );

        let runtime = format!(
            "module m;\n{function}\ninitial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
        );
        let file = dir.path().join(format!("method_{name}.sv"));
        std::fs::write(&file, runtime).unwrap();
        let out = std::process::Command::new("verilator")
            .args([
                "--lint-only",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(dir.path().join(format!("method_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let output = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{name}: Verilator reads the function:\n{output}"
        );
        assert!(
            output.contains(said),
            "{name}: Verilator refuses the function for another reason:\n{output}"
        );
        refused += 1;
    }
    assert_eq!(refused, 27);
}

/// A constant system function called as a statement of a constant
/// function, alone and under `void'` (IEEE 1800-2017 §13.4.1, Annex A.6.10,
/// A.8.2): the call is read and its value done without. Both references read
/// the same function bodies at run time.
#[test]
fn system_functions_as_statements_match_both_references_at_runtime() {
    let task = "compare the system functions called as statements";
    if !have_reference("iverilog", task) || !have_reference("verilator", task) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: SYSTEM_STATEMENTS,
    };
    let cases = cases_of(&["system_alone(5)", "system_void(5)", "system_branch(0)"]);
    compare_at_runtime(
        &["iverilog", "verilator"],
        "system-statements",
        task,
        &fixture,
        &cases,
    );
}

/// The functions of
/// [`system_functions_as_statements_match_both_references_at_runtime`].
const SYSTEM_STATEMENTS: &str = r#"function automatic int system_alone(int x);
                         $clog2(x);
                         return x + 1;
                       endfunction
                       function automatic int system_void(int x);
                         void'($clog2(x));
                         void'($bits(x));
                         void'($signed(x));
                         void'($rtoi(1.5));
                         return x + 2;
                       endfunction
                       function automatic int system_branch(int x);
                         for (int i = 0; i < 3; i++)
                           if (i == x) void'($clog2(i)); else x = x + 1;
                         return x;
                       endfunction"#;

/// A method that gives a value, written as a statement without its
/// parentheses in a constant function (IEEE 1800-2017 Annex A.8.2; §6.16,
/// §6.19.5, §7.5, §7.8): the method is read and its value done without, on a
/// local, an argument, a member of a struct and a constant of the scope, as
/// a statement of its own and under `void'`, after a method call, in a
/// branch and in a loop. Verilator 5.054 reads the same function bodies at
/// run time; Icarus Verilog 13.0 reports `Enable of unknown task` for a
/// method of a string or of an enum and for one of an associative array,
/// so it is not asked. All results have the return type `int`.
#[test]
fn methods_that_give_a_value_without_parentheses_match_verilator_at_runtime() {
    let task = "compare the methods that give a value, called without parentheses";
    if !have_reference("verilator", task) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "localparam string P = \"abc\";",
        functions: BARE_VALUE_METHODS,
    };
    let cases = cases_of(&BARE_VALUE_METHOD_CASES);
    compare_at_runtime(&["verilator"], "bare-value-methods", task, &fixture, &cases);
}

/// The functions of [`BARE_VALUE_METHODS`] and the calls that read them.
const BARE_VALUE_METHODS: &str = r#"function automatic int bare_len();
                         string s = "hello";
                         s.len;
                         return 10 * s.len() + (s == "hello");
                       endfunction
                       function automatic int bare_toupper();
                         string s = "hello";
                         s.toupper;
                         return 10 * s.len() + (s == "hello");
                       endfunction
                       function automatic int bare_atoi();
                         string s = "42x";
                         s.atoi;
                         return s.atoi();
                       endfunction
                       function automatic int bare_enum_next();
                         typedef enum {A, B} e_t;
                         e_t e = A;
                         e.next;
                         return 10 * e.num() + (e == A);
                       endfunction
                       function automatic int bare_enum_name();
                         typedef enum {A, B} e_t;
                         e_t e = B;
                         e.name;
                         return (e == B) + (e.name() == "B");
                       endfunction
                       function automatic int bare_queue_size();
                         int q[$];
                         q = '{1, 2, 3};
                         q.size;
                         return 10 * q.size() + q[1];
                       endfunction
                       function automatic int bare_dynamic_size();
                         int d[];
                         d = new[2];
                         d.size;
                         return 10 * d.size() + d[1];
                       endfunction
                       function automatic int bare_assoc_num();
                         int a[string];
                         a["k"] = 7;
                         a.num;
                         a.size;
                         return 10 * a.num() + a["k"];
                       endfunction
                       function automatic int bare_void_len();
                         string s = "hello";
                         void'(s.len);
                         return 10 * s.len() + (s == "hello");
                       endfunction
                       function automatic int bare_constant_len();
                         P.len;
                         return P.len();
                       endfunction
                       function automatic int bare_member_len();
                         struct { string name; } t;
                         t.name = "abcd";
                         t.name.len;
                         return t.name.len();
                       endfunction
                       function automatic int bare_arg_len(string a);
                         a.len;
                         return a.len();
                       endfunction
                       function automatic int bare_branch_len();
                         string s = "hello";
                         if (s == "hello") s.len;
                         for (int i = 0; i < 2; i++) s.len;
                         return s.len();
                       endfunction
                       function automatic int bare_chain_len();
                         string s = "hello";
                         s.substr(0, 1).len;
                         void'(s.substr(2, 3).len);
                         return s.len();
                       endfunction"#;

const BARE_VALUE_METHOD_CASES: [&str; 14] = [
    "bare_len()",
    "bare_toupper()",
    "bare_atoi()",
    "bare_enum_next()",
    "bare_enum_name()",
    "bare_queue_size()",
    "bare_dynamic_size()",
    "bare_assoc_num()",
    "bare_void_len()",
    "bare_constant_len()",
    "bare_member_len()",
    "bare_arg_len(\"wxyz\")",
    "bare_branch_len()",
    "bare_chain_len()",
];

/// `size` of a queue and of a dynamic array written as a statement without
/// its parentheses, as a statement of its own and under `void'`, in a
/// function of the static lifetime, which both references run at run time
/// (IEEE 1800-2017 Annex A.8.2, §7.5.3, §7.10.2). Icarus Verilog 13.0 warns
/// that a method function is called as a task, and reads it. All results
/// have the return type `int`.
#[test]
fn size_without_parentheses_matches_both_references_at_runtime() {
    let task = "compare `size` called without parentheses";
    if !have_reference("iverilog", task) || !have_reference("verilator", task) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: r#"function int bs_q_size();
                       int q[$];
                       q = '{1, 2, 3};
                       q.size;
                       return 10 * q.size() + q[1];
                     endfunction
                     function int bs_d_size();
                       int d[];
                       d = new[3];
                       d.size;
                       return 10 * d.size() + d[1];
                     endfunction
                     function int bs_void_q_size();
                       int q[$];
                       q = '{1, 2, 3};
                       void'(q.size);
                       return 10 * q.size() + q[1];
                     endfunction"#,
    };
    let cases = cases_of(&["bs_q_size()", "bs_d_size()", "bs_void_q_size()"]);
    compare_at_runtime(
        &["iverilog", "verilator"],
        "bare-size-both",
        task,
        &fixture,
        &cases,
    );
}

/// `$bits` of a pop reads the pop for its type, and reads its value only
/// where the width depends on it (IEEE 1800-2017 §20.6, §7.10.2): of a queue
/// of strings the element is read for its characters and removed, and of a
/// queue of `int`, whose type has its width, nothing is read and the queue
/// keeps its element, with the parentheses and without them. A string a
/// function gives is read the same way. Verilator 5.054 reads the same
/// function bodies at run time; Icarus Verilog 13.0 aborts in `vthread.cc`
/// where it runs these automatic functions, so it is not asked. All results
/// have the return type `int`. Measured on 2026-12-28.
#[test]
fn bits_of_a_pop_matches_verilator_at_runtime() {
    let task = "compare `$bits` of a pop";
    if !have_reference("verilator", task) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: r#"function automatic int bits_pop_string();
                       string q[$];
                       int width, left;
                       q = '{"abcdefghijklmnopqrst", "bc"};
                       width = $bits(q.pop_front());
                       left = q.size();
                       return 100 * width + left;
                     endfunction
                     function automatic int bits_pop_int();
                       int q[$];
                       int width, left;
                       q = '{1, 2};
                       width = $bits(q.pop_front());
                       left = q.size();
                       return 100 * width + left;
                     endfunction
                     function automatic int bits_pop_int_bare();
                       int q[$];
                       int width, left;
                       q = '{1, 2};
                       width = $bits(q.pop_front);
                       left = q.size();
                       return 100 * width + left;
                     endfunction
                     function automatic string give_string(); return "abc"; endfunction
                     function automatic int bits_pop_function();
                       int n;
                       n = $bits(give_string());
                       return n;
                     endfunction
                     function automatic int bits_pop_after_write();
                       string q[$];
                       int width, left, empty_width;
                       q = '{"abc"};
                       width = $bits(q.pop_back());
                       left = q.size();
                       empty_width = $bits(q.pop_back());
                       return 1000 * width + 100 * left + (empty_width == 0);
                     endfunction"#,
    };
    let cases = cases_of(&[
        "bits_pop_string()",
        "bits_pop_int()",
        "bits_pop_int_bare()",
        "bits_pop_function()",
        "bits_pop_after_write()",
    ]);
    compare_at_runtime(&["verilator"], "bits-of-a-pop", task, &fixture, &cases);
}

/// A path that is a statement of its own and is one name alone, `x;`, is a
/// call of a task or a function by its name (IEEE 1800-2017 Annex A.6.10,
/// A.8.2) of a name that is none: Verilator 5.054 refuses it at compile time
/// as a variable or an enum name where a task or a function is expected,
/// where the statement runs and where it does not, and Icarus Verilog 13.0
/// at elaboration as an unknown task, where the statement runs alone; it
/// reads a statement that does not run. This crate reports one error at the
/// name in each.
#[test]
fn the_references_refuse_a_name_alone_in_a_statement() {
    let task = "compare a name alone in a statement";
    if !have_reference("verilator", task) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "name-alone");
    let mut refused = 0;
    for (name, body, at, said, runs) in [
        (
            "local",
            "x;",
            "x",
            "Found definition of 'x' as a VAR but expected a task/function",
            true,
        ),
        (
            "argument",
            "arg;",
            "arg",
            "Found definition of 'arg' as a VAR but expected a task/function",
            true,
        ),
        (
            "block",
            "begin int y; y; end",
            "y",
            "Found definition of 'y' as a VAR but expected a task/function",
            true,
        ),
        (
            "select",
            "begin string s2 = \"q\"; s2[0]; end",
            "s2[0]",
            // A select is no task name the grammar of A.8.2 admits.
            "syntax error",
            true,
        ),
        (
            "constant",
            "P;",
            "P",
            "Found definition of 'P' as a VAR but expected a task/function",
            true,
        ),
        (
            "enum_name",
            "A;",
            "A",
            "Found definition of 'A' as a ENUMITEM but expected a task/function",
            true,
        ),
        (
            "not_run",
            "if (0) x;",
            "x",
            "Found definition of 'x' as a VAR but expected a task/function",
            false,
        ),
        (
            "not_run_constant",
            "while (0) P;",
            "P",
            "Found definition of 'P' as a VAR but expected a task/function",
            false,
        ),
        (
            "not_run_enum_name",
            "if (0) A;",
            "A",
            "Found definition of 'A' as a ENUMITEM but expected a task/function",
            false,
        ),
    ] {
        let function = format!(
            "typedef enum {{A, B}} e_t;\nlocalparam string P = \"abc\";\n\
             function automatic int f(string arg); int x; {body} return 1; endfunction"
        );
        let source = format!("module m;\n{function}\nlocalparam int R = f(\"a\");\nendmodule\n");
        let (_, diagnostics) = typing_common::module_reporting_sv(&source);
        assert_eq!(diagnostics.errors().len(), 1, "{name}: {diagnostics:?}");
        let error = &diagnostics.errors()[0];
        assert!(
            diagnostics.unsupported_constructs().is_empty(),
            "{name}: {diagnostics:?}"
        );
        assert!(
            error
                .message
                .ends_with("not a task or a function, and no statement can call it"),
            "{name}: {}",
            error.message
        );
        let (start, end) = error.range.as_usize();
        assert_eq!(&source[start..end], at, "{name}: {}", error.message);

        let runtime = format!(
            "module m;\n{function}\ninitial begin $display(\"%0d\", f(\"a\")); $finish; end\nendmodule\n"
        );
        let file = dir.path().join(format!("alone_{name}.sv"));
        std::fs::write(&file, runtime).unwrap();
        let out = std::process::Command::new("verilator")
            .args([
                "--lint-only",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(dir.path().join(format!("alone_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let output = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{name}: Verilator reads the function:\n{output}"
        );
        assert!(
            output.contains(said),
            "{name}: Verilator refuses the function for another reason:\n{output}"
        );
        if runs && have_reference("iverilog", task) {
            let built = std::process::Command::new("iverilog")
                .args(["-g2012", "-o", "alone"])
                .arg(&file)
                .current_dir(dir.path())
                .output()
                .expect("run iverilog");
            assert!(
                !built.status.success(),
                "{name}: Icarus Verilog reads the function"
            );
            let said = String::from_utf8_lossy(&built.stderr);
            assert!(
                said.contains("Enable of unknown task"),
                "{name}: Icarus Verilog refuses the function for another reason:\n{said}"
            );
        }
        refused += 1;
    }
    assert_eq!(refused, 9);
}

/// A `disable` ends the statement its label names in a constant function as
/// it does where Verilator calls the function at run time, for each kind of
/// statement, with a call that reaches the `disable` and one that does not.
#[test]
fn a_disable_of_a_labelled_statement_matches_verilator_at_runtime() {
    if !have_reference("verilator", "compare the labels of statements") {
        return;
    }
    let cases = cases_of(&[
        "lb_begin(3)",
        "lb_begin(1)",
        "lb_for(3)",
        "lb_for(9)",
        "lb_foreach(2)",
        "lb_foreach(9)",
        "lb_if(3)",
        "lb_if(1)",
        "lb_case(3)",
        "lb_case(1)",
        "lb_repeat(3)",
        "lb_repeat(9)",
        "lb_while(3)",
        "lb_while(0)",
        "lb_do(3)",
        "lb_do(0)",
        "lb_forever(3)",
        "lb_inner(2)",
        "lb_outer(2)",
        "lb_path(3)",
        "lb_path(1)",
        "lb_pass(3)",
        "lb_self(3)",
        "lb_twice(3)",
    ]);
    compare_at_runtime(
        &["verilator"],
        "statement-labels",
        "calls that disable a labelled statement",
        &STATEMENT_LABELS,
        &cases,
    );
}

/// Constant functions whose `for` header holds several declarations, each
/// with a type of its own (IEEE 1800-2017 §12.7.1, Annex A.6.8
/// `for_variable_declaration`): a type named by a typedef after a comma,
/// one first, a name alone that goes on with the type before it, and `var`
/// before each type. `f` is the function of #1510 as it is written there.
/// The others tell a variable of the named type from one of the type before
/// it: by its width, by the value a `byte` wraps to, by the initializers
/// running once and in the order written, and by a later one reading an
/// earlier variable. All results have the return type `int`.
const FOR_HEADER_TYPES: &str = "typedef int row_t[2]; typedef byte b_t; \
    function automatic int f(); \
      for (int i = 0, b_t k = 2, m = 3, row_t r = '{1, 2}; i < 1; i++) \
        return $bits(i) + $bits(k) + $bits(m) + 10 * r[0] + r[1]; \
      return -1; \
    endfunction \
    function automatic int fh_five(); \
      for (int i = 0, j = 1, b_t k = 2, m = 3, bit c = 1; i < 1; i++) \
        return $bits(i) + 2 * $bits(j) + 4 * $bits(k) + 8 * $bits(m) + 1000 * $bits(c) \
          + j + 10 * k + 100 * m + 10000 * c; \
      return -1; \
    endfunction \
    function automatic int fh_once(); int s = 0; \
      for (int i = 0, b_t k = 2, m = 3; i < 3; i++) begin k++; s = 10 * k + m; end \
      return s; \
    endfunction \
    function automatic int fh_wraps(); int s = 0; \
      for (int i = 0, b_t k = 127, m = 127; i < 1; i++) begin k++; m += 2; s = 1000 * k + m; end \
      return s; \
    endfunction \
    function automatic int fh_order(); \
      for (int i = 4, b_t k = i + 1, m = k + 1, bit c = m[0]; i < 5; i++) \
        return 100 * k + 10 * m + c; \
      return -1; \
    endfunction \
    function automatic int fh_first(); int s = 0; \
      for (b_t k = 2, int i = 0, row_t r = '{3, 4}; i < 2; i++) begin k += r[i]; s = 100 * $bits(k) + k; end \
      return s; \
    endfunction \
    function automatic int fh_var(); \
      for (var int i = 0, var b_t k = 2, m = 3; i < 1; i++) return $bits(k) + $bits(m) + k + m; \
      return -1; \
    endfunction \
    function automatic int fh_copy(); row_t src = '{5, 6}; \
      for (int i = 0, row_t r = src; i < 1; i++) return 10 * r[0] + r[1] + 100 * $size(r); \
      return -1; \
    endfunction";

/// A `for` header with declarations of several types in a constant function
/// (IEEE 1800-2017 §12.7.1, Annex A.6.8), the functions of
/// [`FOR_HEADER_TYPES`] run by Verilator 5.054 at run time. `f()` is 60 as
/// #1510 writes it: 32 bits of `i`, 8 of `k`, 8 of `m`, which a name alone
/// after `b_t k = 2` declares as a `b_t`, and the two elements of the
/// pattern. The value is checked here before Verilator is asked, so a run
/// without it still holds it. Icarus Verilog 13.0 refuses a `for` header
/// that declares more than one variable, so it is not asked;
/// `tests/elaboration_differential/for_header_declarations.rs` pins that.
#[test]
fn for_headers_that_declare_several_types_match_verilator_at_runtime() {
    let scope = typing_common::scope_of_sv(FOR_HEADER_TYPES);
    let ours = [
        ("f()", 60),
        ("fh_five()", 11_513),
        ("fh_once()", 53),
        ("fh_wraps()", -128_127),
        ("fh_order()", 560),
        ("fh_first()", 809),
        ("fh_var()", 21),
        ("fh_copy()", 256),
    ];
    for (call, value) in ours {
        assert_eq!(
            typing_common::eval_sv(&scope, call).to_i128(),
            Some(value),
            "{call}"
        );
    }
    if !have_reference(
        "verilator",
        "compare a `for` header that declares several types",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: FOR_HEADER_TYPES,
    };
    let cases = cases_of(&ours.map(|(call, _)| call));
    compare_at_runtime(
        &["verilator"],
        "for-header-types",
        "calls of a function whose `for` header declares several types",
        &fixture,
        &cases,
    );
}

/// An assignment pattern as an actual argument of a call takes the type of
/// the formal argument (IEEE 1800-2017 §10.9, §13.5). Neither reference
/// reads such a call as a constant; Verilator reads the forms at run time,
/// and Icarus Verilog 13.0 does not parse a pattern where an argument
/// stands.
#[test]
fn assignment_patterns_as_call_arguments_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare assignment patterns as call arguments") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: PATTERN_ARGUMENTS,
    };
    let cases = cases_of(&[
        "pa_positional()",
        "pa_keyed()",
        "pa_pair()",
        "pa_pair_default()",
        "pa_nested()",
        "pa_nested_keyed()",
        "pa_unpacked()",
        "pa_queue()",
        "pa_table()",
        "pa_vector()",
        "pa_bits()",
        "pa_bytes()",
        "pa_omitted()",
        "pa_omitted_keyed()",
        "pa_through()",
        "pa_replicated()",
        "pa_converted()",
        "pa_in_a_loop()",
        "pa_in_a_branch(1)",
        "pa_in_a_branch(0)",
        "pa_by_name()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "pattern-arguments",
        "calls that pass an assignment pattern as an argument",
        &fixture,
        &cases,
    );
}

/// Constant functions that call a method on the value of an expression
/// (IEEE 1800-2017 Annex A.8.1; §6.16, §6.19.5, §6.24, §7.5, §7.8,
/// §7.10.2): what stands before the `.` is the value of a method call,
/// `s.substr(0, 1).len()`, of a parenthesized expression, `(s).len()`, of a
/// cast, `e_t'(2).name()`, or of a member or a select of one of those. The
/// methods are those of a string, of an enum value, of a queue, of a
/// dynamic array and of an associative array. All results have the return
/// type `int`.
const EXPRESSION_METHODS: &str = "typedef enum { A, B, C } e_t; \
    function automatic e_t em_ek(input int n); return e_t'(n); endfunction \
    typedef struct packed { int a; } em_packed_t; \
    function automatic em_packed_t em_mk(input int n); return em_packed_t'(n); endfunction \
    function automatic int em_packed_member(); return em_mk(7).a; endfunction \
    function automatic int em_enum_query(); e_t q[$] = '{A}; int n; \
      n = q.pop_front().num(); return 10*n + q.size(); endfunction \
    function automatic int em_iterator_select(); int q[$] = '{1, 2}; int a[int]; \
      a[9] = 1; return q[(a).first(q[1])]; endfunction \
    function automatic int em_iterator_argument(); int a[int]; int b[int]; \
      a[3] = 1; return b.exists((a).first(b[1])); endfunction \
    function automatic int em_iterator_grouped_receiver(); int a[int]; int b[int]; \
      a[3] = 1; return (b).exists(a.first(b[1])); endfunction \
    function automatic int em_chain(); string s = \"abcdef\"; return s.substr(0, 1).len(); endfunction \
    function automatic int em_paren(); string s = \"abcdef\"; return (s).len(); endfunction \
    function automatic int em_twice(); string s = \"abcdef\"; return ((s)).len(); endfunction \
    function automatic int em_paren_call(); string s = \"abcdef\"; return (s.substr(0, 1)).len(); endfunction \
    function automatic int em_three(); string s = \"abcdef\"; return s.toupper().tolower().len(); endfunction \
    function automatic int em_chain_value(); string s = \"abcdef\"; return s.toupper().substr(1, 2).len() * 10 + s.substr(1, 3).tolower().compare(\"bcd\"); endfunction \
    function automatic int em_byte(); string s = \"abcdef\"; return s.substr(0, 1)[0]; endfunction \
    function automatic int em_byte_outside(); string s = \"abcdef\"; return s.substr(0, 1)[7]; endfunction \
    function automatic int em_byte_of_chain(); string s = \"abcdef\"; return s.substr(4, 5).toupper()[0]; endfunction \
    function automatic int em_enum_next(); return em_ek(0).next(); endfunction \
    function automatic int em_enum_prev(); return em_ek(2).prev(); endfunction \
    function automatic int em_enum_name(); return em_ek(1).name().len(); endfunction \
    function automatic int em_enum_cast_name(); return e_t'(2).name().len(); endfunction \
    function automatic int em_enum_cast_first(); return e_t'(B).first(); endfunction \
    function automatic int em_enum_cast_chain(); return e_t'(A).next().next().last(); endfunction \
    function automatic int em_queue_size(); int q[$] = '{1, 2, 3}; return (q).size(); endfunction \
    function automatic int em_queue_written(); int q[$]; q.push_back(4); q.push_back(5); q.push_back(6); return (q).size(); endfunction \
    function automatic int em_dynamic_size(); int d[]; d = new[2]; return (d).size(); endfunction \
    function automatic int em_assoc_num(); int a[string]; a[\"x\"] = 1; a[\"y\"] = 2; return (a).num(); endfunction \
    function automatic int em_assoc_exists(); int a[string]; a[\"x\"] = 1; return (a).exists(\"x\") * 10 + (a).exists(\"z\"); endfunction \
    function automatic int em_assoc_iterator(); int a[string]; string k; a[\"x\"] = 1; a[\"y\"] = 2; \
      if ((a).first(k)) begin if ((a).next(k)) return (k == \"y\") ? 1 : 2; return 3; end return 4; endfunction \
    function automatic int em_statement(); string s = \"abcdef\"; s.substr(0, 1).len(); return 7; endfunction \
    function automatic int em_void(); string s = \"abcdef\"; void'(s.substr(0, 1).len()); return 8; endfunction \
    function automatic int em_step(); string s = \"abcdef\"; int n = 0; for (int i = 0; i < 2; i = s.substr(0, 1).len()) begin n = n + 1; end return n; endfunction \
    function automatic int em_condition(); string s = \"abcdef\"; if (s.substr(0, 1) == \"ab\" && s.toupper().substr(0, 1) == \"A\") return 1; return 0; endfunction \
    function automatic int em_compare(); string s = \"abcdef\"; return s.substr(0, 1).compare(\"ab\"); endfunction";

/// A method called on the value of an expression (IEEE 1800-2017 Annex
/// A.8.1), the functions of [`EXPRESSION_METHODS`] run by Verilator 5.054
/// at run time: on the value of a method call, of a parenthesized
/// expression and of a cast, with a chain of calls, a select of the value,
/// a call as a statement, under `void'`, as a step of a `for` and in a
/// condition; the methods of a string, of an enum value, of a queue, of a
/// dynamic array and of an associative array, a key iterator included.
/// This includes a packed-struct return value, a type-only enum query,
/// and selectors or arguments that write through an associative iterator.
/// Verilator's parser and receiver restrictions have their own cases in
/// `verilator_refuses_receivers_of_a_method`.
/// Icarus Verilog 13.0 does not parse a method called on the value of an
/// expression, so it is not asked.
#[test]
fn methods_on_the_value_of_an_expression_match_verilator_at_runtime() {
    if !have_reference(
        "verilator",
        "compare a method called on the value of an expression",
    ) {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: EXPRESSION_METHODS,
    };
    let cases = cases_of(&[
        "em_packed_member()",
        "em_enum_query()",
        "em_iterator_select()",
        "em_iterator_argument()",
        "em_iterator_grouped_receiver()",
        "em_chain()",
        "em_paren()",
        "em_twice()",
        "em_paren_call()",
        "em_three()",
        "em_chain_value()",
        "em_byte()",
        "em_byte_outside()",
        "em_byte_of_chain()",
        "em_enum_next()",
        "em_enum_prev()",
        "em_enum_name()",
        "em_enum_cast_name()",
        "em_enum_cast_first()",
        "em_enum_cast_chain()",
        "em_queue_size()",
        "em_queue_written()",
        "em_dynamic_size()",
        "em_assoc_num()",
        "em_assoc_exists()",
        "em_assoc_iterator()",
        "em_statement()",
        "em_void()",
        "em_step()",
        "em_condition()",
        "em_compare()",
    ]);
    compare_at_runtime(
        &["verilator"],
        "expression-methods",
        "calls of a method on the value of an expression",
        &fixture,
        &cases,
    );
}

/// Receivers of a method that the grammar of a `primary` reads (IEEE
/// 1800-2017 Annex A.8.1; §6.24) and Verilator 5.054 refuses: a string cast,
/// a select after a parenthesized expression, a string literal, a
/// concatenation and a system function call written before the `.` or the
/// `[`. This crate reads the cast and refuses the others as the parser
/// does, which Verilator shares.
#[test]
fn verilator_refuses_receivers_of_a_method() {
    if !have_reference("verilator", "compare the receivers of a method") {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "method-receivers");
    let mut refused = 0;
    for (name, body, said) in [
        (
            "string_cast",
            "return string'(s).toupper().len();",
            "CVTPACKSTRING under a DOT",
        ),
        (
            "select_after_paren",
            "int q[$] = '{1}; return (q)[0];",
            "syntax error, unexpected '['",
        ),
        ("literal", "return \"abc\".len();", "CONST under a DOT"),
        (
            "concatenation",
            "return {s, \"g\"}.toupper().len();",
            "under a DOT in dotted expression",
        ),
        (
            "system_function",
            "return $sformatf(\"%0d\", 1).len();",
            "SFORMATF under a DOT",
        ),
    ] {
        let function =
            format!("function automatic int f(); string s = \"abc\"; {body} endfunction");
        let runtime = format!(
            "module m;\n{function}\ninitial begin $display(\"%0d\", f()); $finish; end\nendmodule\n"
        );
        let file = dir.path().join(format!("receiver_{name}.sv"));
        std::fs::write(&file, runtime).unwrap();
        let out = std::process::Command::new("verilator")
            .args([
                "--lint-only",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(dir.path().join(format!("receiver_{name}_obj")))
            .arg(&file)
            .current_dir(dir.path())
            .output()
            .expect("run verilator");
        let output = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "{name}: Verilator reads the function:\n{output}"
        );
        assert!(
            output.contains(said),
            "{name}: Verilator refuses the function for another reason:\n{output}"
        );
        refused += 1;
    }
    assert_eq!(refused, 5);
}

const AGGREGATE_RETURNS: &str = "typedef struct { int a; byte b; } ar_t; \
    typedef struct { int a[2]; string s; } ar_n_t; \
    typedef int ar_arr_t[3]; \
    function automatic string ar_greet(input int n); string s; \
      for (int i = 0; i < n; i++) s = {s, \"a\"}; return s; endfunction \
    function automatic string ar_fall(); string s; s = \"x\"; endfunction \
    function automatic string ar_name(); ar_name = \"a\"; ar_name = {ar_name, \"b\"}; endfunction \
    function automatic string ar_rep(input int n); if (n == 0) return \"\"; return {ar_rep(n - 1), \"z\"}; endfunction \
    function automatic string ar_pass(input string s); return s; endfunction \
    function automatic int ar_len(input string s); return s.len(); endfunction \
    function automatic ar_t ar_mk(input int a); ar_t v; v.a = a; v.b = 3; return v; endfunction \
    function automatic int ar_geta(input ar_t v); return v.a; endfunction \
    function automatic int ar_getb(input ar_t v); return v.b; endfunction \
    function automatic ar_n_t ar_nested(input int a); ar_n_t v; v.a = '{a, a + 1}; v.s = \"hi\"; return v; endfunction \
    function automatic ar_arr_t ar_arr(input int a); ar_arr_t v; \
      for (int i = 0; i < 3; i++) v[i] = a + i; return v; endfunction \
    function automatic int ar_total(input ar_arr_t v); int t = 0; \
      foreach (v[i]) t += v[i]; return t; endfunction \
    function automatic int ar_string_case(input int n); \
      case (n) 1: return \"one\"; default: return \"other\"; endcase endfunction \
    function automatic int ar_eq(input string s); return (ar_greet(3) == s) ? 1 : 0; endfunction \
    function automatic int ar_getc(); return ar_greet(3).getc(1); endfunction \
    function automatic int ar_byte(); return ar_greet(3)[0]; endfunction \
    function automatic int ar_inside(); return (ar_greet(1) inside {\"a\"}) ? 1 : 0; endfunction \
    function automatic int ar_concat(); return ({ar_greet(2), \"c\"} == \"aac\") ? 1 : 0; endfunction \
    function automatic int ar_member_b(); return ar_mk(7).b; endfunction \
    typedef int ar_q_t[$]; typedef int ar_d_t[]; typedef int ar_aa_t[string]; \
    function automatic ar_q_t ar_queue(input int n); ar_q_t v; \
      for (int i = 0; i < n; i++) v.push_back(i * 10); return v; endfunction \
    function automatic ar_d_t ar_dynamic(input int n); ar_d_t v; v = new[n]; \
      for (int i = 0; i < n; i++) v[i] = i + 1; return v; endfunction \
    function automatic ar_aa_t ar_assoc(); ar_aa_t v; v[\"x\"] = 1; v[\"y\"] = 2; return v; endfunction";

/// A constant function whose return type is a string, an unpacked struct, a
/// fixed-size unpacked array, a queue, a dynamic array or an associative
/// array (IEEE 1800-2017 §13.4, §13.4.1; §6.16, §6.8, §7.4, §7.5, §7.8,
/// §7.10), the functions of [`AGGREGATE_RETURNS`] run by Verilator 5.054 at
/// run time: the string built in a loop and read by its methods, compared,
/// concatenated, passed on and returned by a function that falls off its
/// end or assigns to its own name; a struct read by member and passed as an
/// argument whole; an array read by element and passed to a `foreach`; a
/// queue, a dynamic array and an associative array read by index and by
/// key and by `size`, `num` and `exists`. Verilator 5.054 reads the last
/// three where a variable is initialized and refuses them where a parameter
/// is. Icarus Verilog 13.0 aborts on a constant function that returns a
/// string and does not read unpacked structs, so it is not asked.
#[test]
fn functions_that_return_an_aggregate_match_verilator_at_runtime() {
    if !have_reference("verilator", "compare a function that returns an aggregate") {
        return;
    }
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: AGGREGATE_RETURNS,
    };
    let cases = cases_of(&[
        "ar_greet(3).len()",
        "ar_greet(0).len()",
        "ar_eq(\"aaa\")",
        "ar_eq(\"aa\")",
        "ar_greet(2).toupper().len()",
        "ar_greet(3).compare(\"aaa\")",
        "ar_getc()",
        "ar_byte()",
        "ar_greet(3).substr(1, 1).len()",
        "$bits(ar_greet(2))",
        "ar_inside()",
        "ar_concat()",
        "ar_fall().len()",
        "ar_name().len()",
        "ar_rep(4).len()",
        "ar_pass(ar_greet(5)).len()",
        "ar_len(ar_greet(6))",
        "ar_mk(7).a",
        "ar_member_b()",
        "ar_mk(7).a * 10 + ar_mk(7).b",
        "ar_geta(ar_mk(9)) * 10 + ar_getb(ar_mk(9))",
        "ar_nested(4).a[1]",
        "ar_nested(4).s.len()",
        "ar_arr(10)[2]",
        "ar_arr(10)[0]",
        "ar_total(ar_arr(10))",
        "ar_total(ar_arr(1))",
        "ar_queue(3).size()",
        "ar_queue(3)[2]",
        "ar_queue(3)[7]",
        "ar_queue(0).size()",
        "ar_dynamic(4).size()",
        "ar_dynamic(4)[3]",
        "ar_dynamic(4)[7]",
        "ar_assoc().num()",
        "ar_assoc().exists(\"y\") * 10 + ar_assoc().exists(\"z\")",
    ]);
    compare_at_runtime(
        &["verilator"],
        "aggregate-returns",
        "calls of a function that returns an aggregate",
        &fixture,
        &cases,
    );
}

/// Constant functions that assign a concatenation (IEEE 1364-2005 §9.2,
/// Annex A.8.5; IEEE 1800-2017 §10.4.1, §11.4.12), in the forms both
/// references read where a constant is needed: operands that are variables,
/// bit and part selects, elements of an array, a member of a packed struct,
/// an enum and the name of the function, a nested concatenation, and
/// right-hand sides narrower and wider than the concatenation, signed and
/// unsigned, with an `x` and a `z`. The forms one reference alone reads are
/// in [`CONCAT_TARGET_OPERATORS`], and those the references give two values
/// for in `overlapping_concatenation_targets_differ_between_the_references`.
const CONCAT_TARGETS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "typedef struct packed { logic [3:0] hi; logic [3:0] lo; } ct_pair_t; \
                   typedef enum logic [1:0] { CT_A, CT_B, CT_C } ct_enum_t;",
    functions: "function automatic int ct_split(input int a); logic [1:0] r, q; {r, q} = a; return {r, 2'b00, q}; endfunction \
                function automatic int ct_signed(); logic [3:0] hi, lo; {hi, lo} = 4'sb1010; return {hi, lo}; endfunction \
                function automatic int ct_unsigned(); logic [3:0] hi, lo; {hi, lo} = 4'b1010; return {hi, lo}; endfunction \
                function automatic int ct_carry(input logic [3:0] a, b); logic c; logic [3:0] s; {c, s} = a + b; return {c, s}; endfunction \
                function automatic int ct_nested(); logic [7:0] v; logic [3:0] n; logic b; v = 8'h00; \
                {v[5:2], {n, b}} = 9'b1_0110_1101; return {v, n, b}; endfunction \
                function automatic int ct_truncated(); logic [3:0] hi, lo; {hi, lo} = 12'hABC; return {hi, lo}; endfunction \
                function automatic logic [7:0] ct_result(input int a); logic [3:0] hi; {hi, ct_result} = 12'hABC; \
                ct_result = ct_result + hi; endfunction \
                function automatic logic [7:0] ct_unknown(); logic [3:0] hi, lo; {hi, lo} = 8'b1x0z_01xz; return {lo, hi}; endfunction \
                function automatic int ct_swapped(); logic [3:0] hi, lo; hi = 4'h3; lo = 4'h9; {hi, lo} = {lo, hi}; return {hi, lo}; endfunction \
                function automatic longint ct_wide(); int a; integer b; {a, b} = 64'h0000_0001_0000_0002; return {a, b}; endfunction \
                function automatic int ct_signed_operands(); byte signed a; shortint b; {a, b} = 24'hff_8001; return a + b; endfunction \
                function automatic int ct_elements(); logic [3:0] m [2]; {m[1], m[0]} = 8'h12; return {m[0], m[1]}; endfunction \
                function automatic int ct_member(); ct_pair_t p; logic [3:0] a; p = 0; {p.hi, a} = 8'h12; return {a, p}; endfunction \
                function automatic int ct_enum(); ct_enum_t e; logic b; {e, b} = 3'b011; return {e, b}; endfunction \
                function automatic int ct_step(); logic [3:0] a, b; int n; a = 0; b = 0; \
                for (n = 0; {a, b} < 3; {a, b} = {a, b} + 1) n++; return n; endfunction \
                function automatic int ct_outside(); logic [3:0] a; logic [3:0] m [2]; m[0] = 1; m[1] = 2; \
                {m[5], a} = 8'h9c; return {m[0], m[1], a}; endfunction",
};

/// The calls of the constant functions of [`CONCAT_TARGETS`].
fn concat_target_cases() -> Vec<Case> {
    [
        "ct_split(13)",
        "ct_split(6)",
        "ct_signed()",
        "ct_unsigned()",
        "ct_carry(4'd9, 4'd8)",
        "ct_carry(4'd3, 4'd4)",
        "ct_nested()",
        "ct_truncated()",
        "ct_result(0)",
        "ct_unknown()",
        "ct_swapped()",
        "ct_wide()",
        "ct_signed_operands()",
        "ct_elements()",
        "ct_member()",
        "ct_enum()",
        "ct_step()",
        "ct_outside()",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect()
}

#[test]
fn concatenation_targets_match_both_references() {
    let needs_both =
        "the run compares constant functions that assign a concatenation with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog || !have_verilator {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "concat-targets");
    let cases = concat_target_cases();
    let source = module(&CONCAT_TARGETS, &cases);
    // Two cases are compared with Icarus Verilog alone. Verilator gives
    // `ct_unknown()` the bits this crate and Icarus Verilog give it,
    // `01xz1x0z`, and prints `0` for `< 0` of them where the comparison is
    // `x` (IEEE 1800-2017 §11.4.4). And it writes the operand `m[5]` of
    // `ct_outside()`, whose index names no element, into `m[1]`, where a
    // write through an invalid index does nothing (§7.4.6):
    // `overlapping_concatenation_targets_differ_between_the_references`
    // holds its value.
    let known: Vec<Case> = concat_target_cases()
        .into_iter()
        .filter(|case| !["ct_unknown()", "ct_outside()"].contains(&case.text.as_str()))
        .collect();
    assert_eq!(known.len() + 2, cases.len());
    let mut mismatches = Vec::new();
    let mut comparisons = 0;
    for (name, compared, output) in [
        ("iverilog", &cases, run_iverilog(&dir, "targets", &source)),
        ("verilator", &known, run_verilator(&dir, "targets", &source)),
    ] {
        let (found, count) = compare(name, &CONCAT_TARGETS, compared, &source, &output, true);
        mismatches.extend(found);
        comparisons += count;
    }
    eprintln!(
        "{comparisons} comparisons of constant functions that assign a concatenation, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the references",
        mismatches.len()
    );
}

/// Constant functions that give a concatenation an assignment operator, a
/// prefix increment or decrement, or an assignment pattern (IEEE 1800-2017
/// §11.4.1, §11.4.2, §10.9; Annex A.6.2). Verilator reads each. Icarus
/// Verilog 13.0 reports `Assignment operators inside a constant function
/// are not currently supported if the LHS is a concatenation` for the
/// operators and the steps, and reads no assignment pattern there.
const CONCAT_TARGET_OPERATORS: Fixture = Fixture {
    language: Language::SystemVerilog,
    declarations: "",
    functions: "function automatic int co_add(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {a, b} += 1; return {a, b}; endfunction \
                function automatic int co_sub(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {a, b} -= 8'h20; return {a, b}; endfunction \
                function automatic int co_shl(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {a, b} <<= 2; return {a, b}; endfunction \
                function automatic int co_shr(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {a, b} >>= 1; return {a, b}; endfunction \
                function automatic int co_xor(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {a, b} ^= 8'hff; return {a, b}; endfunction \
                function automatic int co_mul(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {a, b} *= 2; return {a, b}; endfunction \
                function automatic int co_inc(); logic [3:0] a, b; a = 4'h1; b = 4'hf; ++{a, b}; return {a, b}; endfunction \
                function automatic int co_dec(); logic [3:0] a, b; a = 4'h0; b = 4'h0; --{a, b}; return {a, b}; endfunction \
                function automatic int co_pattern(); logic [3:0] a, b; {a, b} = '{1, 0, 1, 0, 1, 0, 1, 1}; return {a, b}; endfunction \
                function automatic int co_default(); logic [3:0] a, b; {a, b} = '{default: 1}; return {a, b}; endfunction",
};

#[test]
fn concatenation_targets_under_an_operator_match_verilator() {
    if !have_reference(
        "verilator",
        "Icarus Verilog 13.0 reads no assignment operator on a concatenation in a constant function",
    ) {
        return;
    }
    let dir = Scratch::new("iapyx-typing-differential", "concat-operators");
    let cases: Vec<Case> = [
        "co_add()",
        "co_sub()",
        "co_shl()",
        "co_shr()",
        "co_xor()",
        "co_mul()",
        "co_inc()",
        "co_dec()",
        "co_pattern()",
        "co_default()",
    ]
    .iter()
    .enumerate()
    .map(|(id, text)| Case {
        id,
        text: text.to_string(),
    })
    .collect();
    let source = module(&CONCAT_TARGET_OPERATORS, &cases);
    let output = run_verilator(&dir, "operators", &source);
    let (mismatches, comparisons) = compare(
        "verilator",
        &CONCAT_TARGET_OPERATORS,
        &cases,
        &source,
        &output,
        true,
    );
    eprintln!(
        "{comparisons} comparisons of an operator on a concatenation in a constant function, {} mismatches",
        mismatches.len()
    );
    for mismatch in mismatches.iter().take(25) {
        eprintln!("{mismatch}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Verilator",
        mismatches.len()
    );
}

/// Two operands of a concatenation that is assigned can name the next
/// element of a queue (IEEE 1800-2017 §7.10.1): the first write appends it
/// and the second writes the same element. Verilator reads the same function
/// bodies at run time. Icarus Verilog 13.0 aborts on a select of an element
/// of a queue on the left-hand side.
#[test]
fn concatenation_targets_that_append_an_element_match_verilator() {
    let fixture = Fixture {
        language: Language::SystemVerilog,
        declarations: "",
        functions: "function automatic int cq_halves(); bit [7:0] q[$]; q.push_back(1); {q[1][7:4], q[1][3:0]} = 8'hab; return 256 * q.size() + q[1]; endfunction \
                    function automatic int cq_twice(); bit [7:0] q[$]; q.push_back(1); {q[1], q[1]} = 16'habcd; return 256 * q.size() + q[1]; endfunction \
                    function automatic int cq_bound(); bit [7:0] q[$:1]; q.push_back(1); {q[1][7:4], q[1][3:0]} = 8'hab; return 256 * q.size() + q[1]; endfunction \
                    function automatic int cq_next(); bit [7:0] q[$]; q.push_back(1); {q[1], q[2]} = 16'habcd; return 65536 * q.size() + 256 * q[1] + q[2]; endfunction",
    };
    let cases = cases_of(&["cq_halves()", "cq_twice()", "cq_bound()", "cq_next()"]);
    compare_at_runtime(
        &["verilator"],
        "concat-appends",
        "concatenation targets that append an element",
        &fixture,
        &cases,
    );
}

/// Where two operands of a concatenation that is assigned name the same
/// bits, the references give two values: Verilator writes the operands in
/// source order, so the one written later holds the bits, and Icarus
/// Verilog 13.0 writes them from the right, so the one written first does.
/// The standards give one assignment and no order among its operands (IEEE
/// 1364-2005 §9.2; IEEE 1800-2017 §10.4.1). This crate writes in source
/// order, as it reads the operands of every expression, and so gives what
/// Verilator gives.
///
/// An operand whose index names no element is the other way about: a
/// write through an invalid index does nothing (IEEE 1800-2017 §7.4.6), so
/// `{m[5], a} = 8'h9c` leaves the two elements of `m` as they were, here
/// and in Icarus Verilog, which warns of it. Verilator writes the bits of
/// that operand into `m[1]`.
#[test]
fn overlapping_concatenation_targets_differ_between_the_references() {
    let needs_both = "the run pins the order each reference writes the operands of a \
                      concatenation in";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    let functions = "function automatic int twice(); logic [3:0] v; {v, v} = 8'h5c; return v; endfunction \
                     function automatic int overlap(); logic [7:0] v; v = 0; {v[5:2], v[3:0]} = 8'b1111_0000; \
                     return v; endfunction \
                     function automatic int outside(); logic [3:0] a; logic [3:0] m [2]; m[0] = 1; m[1] = 2; \
                     {m[5], a} = 8'h9c; return {m[0], m[1], a}; endfunction";
    let scope = typing_common::scope_of_sv(functions);
    let own = ["twice()", "overlap()", "outside()"]
        .map(|call| typing_common::eval_sv(&scope, call).to_i128());
    assert_eq!(own, [Some(0xc), Some(0b0011_0000), Some(0x12c)]);
    let source = format!(
        "module top; {functions} localparam int T = twice(); localparam int O = overlap(); \
         localparam int U = outside(); \
         initial begin $display(\"%0d %0d %0h\", T, O, U); $finish; end endmodule\n"
    );
    let dir = Scratch::new("iapyx-typing-differential", "concat-overlap");
    if have_verilator {
        let output = run_verilator(&dir, "overlap", &source);
        assert_eq!(output.lines().next(), Some("12 48 19c"), "{output}");
    }
    if have_iverilog {
        let output = run_iverilog(&dir, "overlap", &source);
        assert_eq!(output.lines().next(), Some("5 60 12c"), "{output}");
    }
}

/// What Icarus Verilog says of the module `items` make the body of when it
/// refuses it, and `None` when it reads it.
fn iverilog_refusal(dir: &Scratch, name: &str, items: &str) -> Option<String> {
    let file = dir.path().join(format!("{name}.sv"));
    std::fs::write(&file, format!("module m;\n{items}\nendmodule\n")).unwrap();
    let out = std::process::Command::new("iverilog")
        .args(["-g2012", "-o"])
        .arg(dir.path().join(format!("{name}.vvp")))
        .arg(&file)
        .current_dir(dir.path())
        .output()
        .expect("run iverilog");
    (!out.status.success()).then(|| String::from_utf8_lossy(&out.stderr).into_owned())
}

/// What a concatenation assigns is a variable, a select of one or a
/// concatenation of these (IEEE 1364-2005 and IEEE 1800-2017 Annex A.8.5,
/// `variable_lvalue`), so this crate reports a literal, a select of a
/// concatenation and a parenthesized name among the operands as one error
/// at the operand. Both references refuse the select, and the literal where
/// a constant is needed, Icarus Verilog 13.0 as
/// `Constant values not allowed in l-value expressions` and Verilator as a
/// function it cannot determine a constant for, and both read the
/// parenthesized name, which the grammar does not give. A postfix increment
/// of a concatenation is the other way about: Annex A.6.2 gives
/// `variable_lvalue inc_or_dec_operator`, this crate reads it, and both
/// references refuse it, Verilator as a syntax error and Icarus as an
/// assignment operator it does not evaluate there.
#[test]
fn the_references_part_from_the_grammar_of_a_concatenation_target() {
    let needs_both = "the run pins what each reference makes of an operand of a concatenation \
                      target the grammar does not give";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    let dir = Scratch::new("iapyx-typing-differential", "concat-grammar");
    let function = |body: &str| {
        format!(
            "function automatic int f(); logic [3:0] a, b; a = 4'h1; b = 4'hf; {body} \
             return {{a, b}}; endfunction localparam int P = f();"
        )
    };
    // The statement, the operand this crate reports, and whether each
    // reference reads the module.
    for (name, body, at, iverilog_reads, verilator_reads) in [
        ("literal", "{a, 2'b00} = 8'h12;", "2'b00", false, false),
        (
            "selected",
            "{{a, b}[3:0], a} = 8'hcd;",
            "{a, b}[3:0]",
            false,
            false,
        ),
        ("parenthesized", "{(a), b} = 8'h12;", "(a)", true, true),
    ] {
        let items = function(body);
        let (message, reported) = one_pattern_error(name, &items);
        assert!(
            message.contains("what a concatenation assigns shall be a variable"),
            "{name}: {message}"
        );
        assert_eq!(reported, at, "{name}");
        if have_iverilog {
            let refusal = iverilog_refusal(&dir, &format!("iv_{name}"), &items);
            assert_eq!(refusal.is_none(), iverilog_reads, "{name}: {refusal:?}");
        }
        if have_verilator {
            let refusal = verilator_refusal(&dir, &format!("vl_{name}"), &items);
            assert_eq!(refusal.is_none(), verilator_reads, "{name}: {refusal:?}");
        }
    }
    let items = function("{a, b}++;");
    let scope = typing_common::scope_of_sv(&items);
    assert_eq!(typing_common::eval_sv(&scope, "P").to_i128(), Some(0x20));
    if have_iverilog {
        let refusal = iverilog_refusal(&dir, "iv_postfix", &items).expect("Icarus refuses it");
        assert!(refusal.contains("concatenation"), "{refusal}");
    }
    if have_verilator {
        let refusal = verilator_refusal(&dir, "vl_postfix", &items).expect("Verilator refuses it");
        assert!(refusal.contains("syntax error"), "{refusal}");
    }
}

/// A condition that guards a bound in a concatenation that is assigned does
/// so whatever index stands beside it, and a source of an unpacked type is
/// refused though only a parameter gives the width (IEEE 1800-2017 §6.22,
/// §11.4.12). So are an index of an unpacked type and a call with an argument
/// too many beside an operand that is not read yet. Verilator reads each alike. Icarus Verilog 13.0 parses neither
/// typed pattern.
#[test]
fn a_guarded_bound_beside_an_index_of_a_typed_pattern_is_not_read() {
    let needs_verilator = "the run compares guarded bounds of a concatenation target";
    let have_verilator = have_reference("verilator", needs_verilator);
    let dir = Scratch::new("iapyx-typing-differential", "concat-guarded-bound");
    for (name, statement, refused) in [
        ("index", "if (W > 1) {a[W-2:0], b[idx_t'{1,0}]} = 0;", None),
        (
            "in_index",
            "if (W > 1) {b[b[W-2:0] + idx_t'{1,0}], c} = 42;",
            None,
        ),
        (
            "source",
            "if (W > 1) {b[0+:W], c} = type(r)'{1,2};",
            Some(("is a value of type `int $ [0:1]`", "type(r)'{1,2}")),
        ),
        (
            "unpacked_index",
            "if (W > 1) {b[type(r)'{1,2}], c} = 42;",
            Some(("`int $ [0:1]` is not an integer", "type(r)'{1,2}")),
        ),
        (
            "sibling",
            "if (W > 1) {b[q.size(1)], t'{b, c}} = 0;",
            Some(("takes no arguments, not 1", "q.size(1)")),
        ),
    ] {
        let items = format!(
            "localparam int W = 1; typedef bit [1:0] idx_t; \
             typedef logic [1:0][3:0] t; function automatic int f(); \
             int r[2]; int q[$]; logic [W-1:0] a; logic [3:0] b, c; {statement} return 42; endfunction \
             localparam int P = f();"
        );
        if let Some((expected, place)) = refused {
            let (message, at) = one_pattern_error(name, &items);
            assert!(message.contains(expected), "{name}: {message}");
            assert_eq!(at, place, "{name}");
        } else {
            let scope = typing_common::scope_of_sv(&items);
            assert_eq!(typing_common::eval_sv(&scope, "P").to_i128(), Some(42));
        }
        if have_verilator {
            let refusal = verilator_refusal(&dir, name, &items);
            assert_eq!(refusal.is_some(), refused.is_some(), "{name}: {refusal:?}");
        }
    }
}

/// A part select among the operands of a concatenation that is assigned is
/// as wide as it is written (IEEE 1800-2017 §11.5.1), which decides whether
/// a select of it is one of a single bit. Verilator refuses a second select
/// of `a[0+:1]` in a branch that is not taken and reads one of `a[0+:2]`,
/// also where `a` has one bit, and this crate does the same. Icarus Verilog
/// 13.0 skips the branch, and refuses two selects of a vector of one
/// dimension where the statement runs, whatever the width.
#[test]
fn the_width_of_a_part_select_in_a_concatenation_target_is_the_one_written() {
    let needs_both = "the run pins what each reference makes of a select of a part select in a \
                      concatenation target";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    let dir = Scratch::new("iapyx-typing-differential", "concat-part-width");
    for (name, statement, refused, iverilog_refuses) in [
        ("guarded", "if (0) {a[0+:1][0], b} = 1;", true, false),
        ("executed", "{a[0+:1][0], b} = 1;", true, true),
        ("two_bits", "{a[0+:2][1], b} = '1;", false, true),
    ] {
        let items = format!(
            "function automatic int f(); logic [3:0] a, b; a = 0; b = 0; {statement} \
             return {{a, b}}; endfunction localparam int P = f();"
        );
        if refused {
            let (message, at) = one_pattern_error(name, &items);
            assert_eq!(
                (message.as_str(), at.as_str()),
                (
                    "a bit select reads one bit, which no select writes again",
                    "[0]"
                )
            );
        } else {
            let scope = typing_common::scope_of_sv(&items);
            assert_eq!(typing_common::eval_sv(&scope, "P").to_i128(), Some(0x2f));
        }
        if have_iverilog {
            let refusal = iverilog_refusal(&dir, &format!("iv_{name}"), &items);
            assert_eq!(refusal.is_some(), iverilog_refuses, "{name}: {refusal:?}");
        }
        if have_verilator {
            let refusal = verilator_refusal(&dir, &format!("vl_{name}"), &items);
            assert_eq!(refusal.is_some(), refused, "{name}: {refusal:?}");
        }
    }
    // Verilator evaluates a part select past a vector of one bit at run
    // time and not where a constant is needed.
    let body = "logic [0:0] a; logic [3:0] b; {a[0+:2][0], b} = '1;";
    let scope = typing_common::scope_of_sv(&format!(
        "function automatic int f(); {body} return {{a, b}}; endfunction"
    ));
    assert_eq!(typing_common::eval_sv(&scope, "f()").to_i128(), Some(31));
    if have_verilator {
        let source = format!(
            "module top; initial begin automatic {} $display(\"%0d\", {{a, b}}); $finish; end \
             endmodule\n",
            body.replace("; logic", "; automatic logic")
        );
        let output = run_verilator(&dir, "past_one_bit", &source);
        assert_eq!(output.lines().next(), Some("31"), "{output}");
    }
}

/// A real among the operands of a concatenation that is assigned, and a
/// select of one, are refused in a branch that is not taken by both
/// references (IEEE 1364-2005 §5.1.14, §4.8; IEEE 1800-2017 §11.4.12,
/// §6.12). This crate reports each as one error, whichever the right-hand
/// side is.
#[test]
fn untaken_real_operands_of_a_concatenation_target_are_refused_by_both() {
    let needs_both = "the run pins that each reference refuses a real in a concatenation target \
                      in a branch that is not taken";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    let dir = Scratch::new("iapyx-typing-differential", "concat-untaken-real");
    for (name, operand, expected, at) in [
        (
            "whole",
            "x",
            "an operand of a concatenation that is assigned shall be of an integral type, and \
             `x` has type `real`",
            "x",
        ),
        ("selected", "x[0]", "`real` has no bits to select", "[0]"),
        ("integral", "r", "", ""),
    ] {
        let items = format!(
            "function integer f; input integer a; real x; reg r, b; \
             begin if (a > 100) {{{operand}, b}} = 1; f = 42; end endfunction \
             localparam integer N = f(1);"
        );
        let refused = !expected.is_empty();
        if refused {
            let (message, reported) = one_pattern_error(name, &items);
            assert_eq!((message.as_str(), reported.as_str()), (expected, at));
        } else {
            let scope = typing_common::scope_of_sv(&items);
            assert_eq!(typing_common::eval_sv(&scope, "N").to_i128(), Some(42));
        }
        if have_iverilog {
            let refusal = iverilog_refusal(&dir, &format!("iv_{name}"), &items);
            assert_eq!(refusal.is_some(), refused, "{name}: {refusal:?}");
        }
        if have_verilator {
            let refusal = verilator_refusal(&dir, &format!("vl_{name}"), &items);
            assert_eq!(refusal.is_some(), refused, "{name}: {refusal:?}");
        }
    }
}
