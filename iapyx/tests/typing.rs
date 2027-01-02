//! The rules of expression typing and constant evaluation, one test per
//! rule of the standard: the bit lengths of IEEE 1364-2005 §5.4.1 (Table
//! 5-22) and IEEE 1800-2017 §11.6.1 (Table 11-21), the signedness of §5.5.1
//! and §11.6.3, the literal forms, and what a constant expression may
//! contain. The rows of `docs/typing-coverage.md` name these tests.

#[path = "typing_common/mod.rs"]
mod common;

use common::{
    bin, dec, declared_in, eval, eval_in, eval_sv, eval_sv_diags, expr, hex, scope_of, scope_of_sv,
    typed, typed_diags, typed_sv, with_scope,
};
use iapyx::typing::{
    ArrayDimension, ArrayType, DataType, Diagnostics, Evaluator, MapScope, Options, Range, Sign,
    Value,
};
use iapyx_syntax::Language;
use iapyx_value::Vec4;

/// `a + b` is evaluated at the width of its widest operand and then
/// truncated to the target (§5.4.1, example 1).
#[test]
fn arithmetic_takes_the_widest_operand_and_the_assignment_truncates() {
    let scope = scope_of("localparam [3:0] a = 4'd9, b = 4'd3;");
    assert_eq!(typed(&scope, "a + b"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(
        eval_in(&scope, "a + b", "reg [1:0] c"),
        Value::int(0, 2, Sign::Unsigned)
    );
}

/// A wider target widens the whole context-determined expression (§5.4.1,
/// example 2).
#[test]
fn a_wider_target_widens_the_expression_before_it_is_evaluated() {
    let scope = scope_of("localparam [3:0] a = 4'd15, b = 4'd3;");
    assert_eq!(
        eval_in(&scope, "a + b", "reg [5:0] c"),
        Value::int(18, 6, Sign::Unsigned)
    );
}

/// A shift's amount is self-determined, and its left operand takes the
/// context: `(a + b) >> 1` is summed at eight bits because `c` is eight
/// bits wide (§5.4.1, examples 3 and 4).
#[test]
fn a_shift_amount_is_self_determined_and_its_left_operand_takes_the_context() {
    let scope = scope_of("localparam [3:0] a = 4'd15; localparam [5:0] b = 6'd20;");
    assert_eq!(
        bin(&eval_in(&scope, "(a + b) >> 1", "reg [7:0] c")),
        "8'b00010001"
    );
    assert_eq!(
        bin(&eval_in(&scope, "a + (b >> 1)", "reg [7:0] c")),
        "8'b00011001"
    );
    assert_eq!(typed(&scope, "a << b"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed(&scope, "a ** b"), DataType::vector(4, Sign::Unsigned));
}

/// An expression is signed only when every context-determined operand is
/// signed (§5.5.1).
#[test]
fn an_expression_is_signed_only_when_every_context_determined_operand_is_signed() {
    let scope = scope_of("localparam signed [3:0] s = 4'sb1111; localparam [3:0] u = 4'b0011; localparam signed [3:0] t = 4'sb0011;");
    assert_eq!(typed(&scope, "s + t"), DataType::vector(4, Sign::Signed));
    assert_eq!(typed(&scope, "s + u"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed(&scope, "s & t"), DataType::vector(4, Sign::Signed));
    assert_eq!(typed(&scope, "-s"), DataType::vector(4, Sign::Signed));
    assert_eq!(
        typed(&scope, "s ? t : t"),
        DataType::vector(4, Sign::Signed)
    );
    assert_eq!(
        typed(&scope, "s ? t : u"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(
        typed(&scope, "u ? s : t"),
        DataType::vector(4, Sign::Signed)
    );
    for operator in ["==", "!=", "===", "<", "<=", ">", ">=", "&&", "||"] {
        assert_eq!(
            typed(&scope, &format!("s {operator} t")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
    for operator in ["&", "~&", "|", "~|", "^", "~^"] {
        assert_eq!(
            typed(&scope, &format!("{operator}s")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
}

/// The signedness of an assignment target takes no part in the expression:
/// the value is extended by the sign of the right-hand side alone (§5.5.1,
/// §11.6.2 step 3 propagates the type to the operands of the expression).
#[test]
fn a_target_signedness_does_not_change_the_expression() {
    let scope = scope_of("localparam signed [7:0] s = -8'd1;");
    assert_eq!(hex(&eval_in(&scope, "s", "reg [15:0] u16")), "16'hffff");
    assert_eq!(hex(&eval_in(&scope, "s + 0", "reg [15:0] u16")), "16'hffff");
    assert_eq!(
        hex(&eval_in(&scope, "s + 8'd0", "reg [15:0] u16")),
        "16'h00ff"
    );
    assert_eq!(
        hex(&eval_in(&scope, "s >>> 2", "reg [15:0] u16")),
        "16'hffff"
    );
    assert_eq!(
        hex(&eval_in(&scope, "$unsigned(s)", "reg [15:0] u16")),
        "16'h00ff"
    );
}

/// A signed operand in an unsigned expression is converted to the unsigned
/// type of the expression, so it is zero extended (§5.5.1, §11.6.3).
#[test]
fn a_signed_operand_of_an_unsigned_expression_is_zero_extended() {
    let scope = scope_of("localparam integer i = -1;");
    assert_eq!(
        hex(&eval_in(&scope, "i + 1'b0", "reg [31:0] u32")),
        "32'hffffffff"
    );
    assert_eq!(eval(&scope, "i + 1'b0 < 0"), Value::bit(false));
    assert_eq!(eval(&scope, "i + 0 < 0"), Value::bit(true));
    assert_eq!(eval(&scope, "-1 < 1'b0"), Value::bit(false));
    assert_eq!(eval(&scope, "-1 < 0"), Value::bit(true));
}

/// A constant function is evaluated by running its body on constant
/// arguments (§10.3.5).
#[test]
fn a_constant_function_runs_its_body_on_constant_arguments() {
    let scope = scope_of(
        "function [7:0] myfunc; input [3:0] x; input y; integer i; reg [7:0] acc; \
         begin acc = 8'h00; for (i = 0; i < 4; i = i + 1) begin \
         if (x[i]) acc = acc | (y << i); end myfunc = acc; end endfunction",
    );
    assert_eq!(
        typed(&scope, "myfunc(4'd0, 1'b1)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "myfunc(4'b1010, 1'b1)"),
        Value::int(10, 8, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "myfunc(4'hF, 1'b1)"),
        Value::int(15, 8, Sign::Unsigned)
    );
}

/// Non-ANSI function inputs use the Verilog-2005 port syntax tree.
#[test]
fn non_ansi_input_declarations_complete_the_verilog_function_port() {
    let scope = scope_of(
        "function automatic integer f; input [7:0] n; reg [7:0] n; begin f = n; end endfunction \
         function automatic integer g; input signed n; reg n; begin g = n; end endfunction",
    );
    assert_eq!(eval(&scope, "f(7)").to_i128(), Some(7));
    assert_eq!(eval(&scope, "g(1)").to_i128(), Some(-1));
}

// ---- literals (IEEE 1364-2005 §2.5, §2.6; Table 5-22) -----------------------

/// A decimal literal is 32 bits and signed, whatever its value: a value too
/// large keeps its low 32 bits (§2.5.1).
#[test]
fn decimal_literals_are_32_bits_and_signed() {
    let scope = scope_of("");
    assert_eq!(typed(&scope, "5"), DataType::vector(32, Sign::Signed));
    assert_eq!(typed(&scope, "1_000"), DataType::vector(32, Sign::Signed));
    assert_eq!(eval(&scope, "1_000"), Value::int(1000, 32, Sign::Signed));
    assert_eq!(eval(&scope, "5000000000").to_u128(), Some(705_032_704));
    assert_eq!(eval(&scope, "5000000000").to_i128(), Some(705_032_704));
    assert_eq!(typed(&scope, "-5"), DataType::vector(32, Sign::Signed));
    assert_eq!(eval(&scope, "-5").to_i128(), Some(-5));
    assert_eq!(typed(&scope, "4'd9"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed(&scope, "4'sd9"), DataType::vector(4, Sign::Signed));
}

/// An unsized based literal is unsigned, and at least 32 bits or as wide as
/// its digits need (§2.5.1; §5.4.1).
#[test]
fn unsized_based_literals_are_unsigned_and_at_least_32_bits() {
    let scope = scope_of("");
    assert_eq!(typed(&scope, "'h1F"), DataType::vector(32, Sign::Unsigned));
    assert_eq!(eval(&scope, "'h1F"), Value::int(31, 32, Sign::Unsigned));
    assert_eq!(
        typed(&scope, "'hFFFFFFFFFF"),
        DataType::vector(40, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "'hFFFFFFFFFF").to_string(),
        "40'b1111111111111111111111111111111111111111"
    );
    assert_eq!(typed(&scope, "'b1"), DataType::vector(32, Sign::Unsigned));
    assert_eq!(typed(&scope, "'o7"), DataType::vector(32, Sign::Unsigned));
    assert_eq!(typed(&scope, "'d5"), DataType::vector(32, Sign::Unsigned));
    assert_eq!(typed(&scope, "'sd5"), DataType::vector(32, Sign::Signed));
    assert_eq!(eval(&scope, "'h1_0000_0000").to_i128(), Some(1 << 32));
    // IEEE 1800-2017 §5.7.1 specifies a minimum of 32 bits for an
    // unsized based number. Both pinned references keep these magnitudes.
    for (literal, width, value) in [
        ("'d4294967295", 32, 4_294_967_295),
        ("'d4294967296", 33, 4_294_967_296),
        ("'d4_294_967_297", 33, 4_294_967_297),
        ("'d8589934593", 34, 8_589_934_593),
        ("'d18446744073709551615", 64, i128::from(u64::MAX)),
    ] {
        assert_eq!(
            typed(&scope, literal),
            DataType::vector(width, Sign::Unsigned),
            "{literal}"
        );
        assert_eq!(
            eval(&scope, literal),
            Value::int(value, width, Sign::Unsigned),
            "{literal}"
        );
    }
    assert_eq!(
        typed(&scope, "'sd4294967296"),
        DataType::vector(33, Sign::Signed)
    );
    assert_eq!(
        eval(&scope, "'sd4294967296"),
        Value::int(-4_294_967_296, 33, Sign::Signed)
    );
}

/// A sized based literal is padded on the left, with zeros or with the `x`
/// or `z` of its leftmost digit, and truncated on the left when it has more
/// digits than the size holds; `?` is `z` and `_` is nothing (§2.5.1).
#[test]
fn sized_based_literals_pad_and_truncate() {
    let scope = scope_of("");
    assert_eq!(eval(&scope, "8'hFF"), Value::int(255, 8, Sign::Unsigned));
    assert_eq!(eval(&scope, "8'shFF").to_i128(), Some(-1));
    assert_eq!(eval(&scope, "4'b1x0?").to_string(), "4'b1x0z");
    assert_eq!(eval(&scope, "8'hx").to_string(), "8'bxxxxxxxx");
    assert_eq!(eval(&scope, "8'bz").to_string(), "8'bzzzzzzzz");
    assert_eq!(eval(&scope, "16'hF").to_string(), "16'b0000000000001111");
    assert_eq!(eval(&scope, "8'h1FF").to_u128(), Some(255));
    assert_eq!(
        eval(&scope, "8'b0000_1000"),
        Value::int(8, 8, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "12'o777").to_string(), "12'b000111111111");
    assert_eq!(eval(&scope, "4'dx").to_string(), "4'bxxxx");
    assert_eq!(
        eval(&scope, "32'dz").to_string(),
        "32'bzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
    );
    assert_eq!(eval(&scope, "8'd300").to_u128(), Some(44));
    assert_eq!(
        eval(&scope, "32'd4294967296"),
        Value::int(0, 32, Sign::Unsigned)
    );
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_diags(&scope, "0'd1", &mut diagnostics),
        DataType::Error
    );
    assert!(diagnostics.messages()[0].contains("zero bits"));
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_diags(&scope, "8'd1x", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(
        typed(&scope, "128'hFFFFFFFF_FFFFFFFF_FFFFFFFF_FFFFFFFF"),
        DataType::vector(128, Sign::Unsigned)
    );
}

/// A real literal is a real, in every form §2.5.3 writes one.
#[test]
fn real_literals() {
    let scope = scope_of("");
    for (text, real) in [
        ("1.5", 1.5),
        ("2e10", 2e10),
        ("3.5E-3", 0.0035),
        ("1_0.25", 10.25),
        ("0.5", 0.5),
    ] {
        assert_eq!(typed(&scope, text), DataType::real(), "{text}");
        assert_eq!(eval(&scope, text), Value::Real(real), "{text}");
    }
}

/// A string literal is an unsigned constant of eight bits a character, and
/// a string where a string is wanted (§2.6.1).
#[test]
fn string_literals_are_eight_bits_a_character() {
    let scope = scope_of("");
    assert_eq!(
        typed(&scope, "\"abc\""),
        DataType::vector(24, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "\"A\""),
        Value::Int(Vec4::from_u64(8, 65), Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "\"abc\" == \"abc\""), Value::bit(true));
    assert_eq!(eval(&scope, "\"abc\" > \"abb\""), Value::bit(true));
    assert_eq!(
        bin(&eval_in(&scope, "\"ab\"", "reg [15:0] s")),
        "16'b0110000101100010"
    );
    assert_eq!(
        eval(&scope, "{\"a\", \"b\"}").to_string(),
        "16'b0110000101100010"
    );
    assert_eq!(eval(&scope, "{\"\\n\"} >> 0").to_u128(), Some(10));
    assert_eq!(
        eval(&scope, "\"\\101\\x42\"").to_string(),
        "16'b0100000101000010"
    );
}

/// A string literal of zero characters is the one NUL character: an
/// unsigned constant of eight bits of zero, alone, in parentheses and in a
/// concatenation, so `$bits` gives 8 and `$clog2` 0, as both references do
/// (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9).
#[test]
fn an_empty_string_literal_is_one_nul_character() {
    let scope = scope_of("");
    assert_eq!(typed(&scope, "\"\""), DataType::vector(8, Sign::Unsigned));
    assert_eq!(eval(&scope, "\"\""), Value::int(0, 8, Sign::Unsigned));
    assert_eq!(eval(&scope, "\"\" == 8'd0"), Value::bit(true));
    assert_eq!(eval(&scope, "\"\" + 8'h01").to_string(), "8'b00000001");
    assert_eq!(
        eval_in(&scope, "\"\"", "reg [15:0] s"),
        Value::int(0, 16, Sign::Unsigned)
    );
    assert_eq!(
        eval_in(&scope, "\"\"", "reg [3:0] n"),
        Value::int(0, 4, Sign::Unsigned)
    );
    let scope = scope_of_sv("");
    let mut diagnostics = Diagnostics::new();
    for (text, expected) in [
        (r#"$bits("")"#, 8),
        (r#"$bits((""))"#, 8),
        (r#"$bits({""})"#, 8),
        (r#"$clog2("")"#, 0),
        (r#"$bits(("A"))"#, 8),
    ] {
        assert_eq!(
            eval_sv_diags(&scope, text, &mut diagnostics).and_then(|value| value.to_i128()),
            Some(expected),
            "`{text}`"
        );
    }
    assert!(
        diagnostics.is_empty(),
        "{}",
        diagnostics.messages().join("; ")
    );
}

// ---- declarations (IEEE 1364-2005 §3.2, §3.3) --------------------------------

/// A net keeps the range and the signing its declaration writes, as a
/// register does, through `type_of_declaration` and in its binding. The
/// net type, a strength and `vectored` are no part of the type; the `reg`
/// of a port, which the parser wraps in the same node, keeps its range.
#[test]
fn a_net_keeps_its_range_and_signing() {
    let scope = scope_of(
        "wire signed [3:0] w; wire [7:0] u; wire vectored [3:0] v; \
         wire (strong0, weak1) [3:0] s; wire plain; reg [3:0] r;",
    );
    let bound = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    for (text, name, expected) in [
        (
            "wire signed [3:0] w",
            "w",
            DataType::vector(4, Sign::Signed),
        ),
        ("wire [7:0] u", "u", DataType::vector(8, Sign::Unsigned)),
        (
            "wire vectored [3:0] v",
            "v",
            DataType::vector(4, Sign::Unsigned),
        ),
        (
            "wire (strong0, weak1) [3:0] s",
            "s",
            DataType::vector(4, Sign::Unsigned),
        ),
        ("wire plain", "plain", DataType::logic()),
        ("reg [3:0] r", "r", DataType::vector(4, Sign::Unsigned)),
    ] {
        assert_eq!(
            declared_in(&scope, Language::Verilog2005, text),
            expected,
            "the type of `{text}`"
        );
        assert_eq!(bound(name), expected, "the binding of `{name}`");
    }
    assert_eq!(typed(&scope, "w + 1"), DataType::vector(32, Sign::Signed));
    assert_eq!(typed(&scope, "u + 1"), DataType::vector(32, Sign::Unsigned));
    assert_eq!(
        declared_in(&scope, Language::Verilog2005, "output reg signed [3:0] po"),
        DataType::vector(4, Sign::Signed)
    );
    let scope = scope_of(
        "function [3:0] f; input reg signed [3:0] a; f = a >>> 1; endfunction \
         localparam [3:0] R = f(4'b1000);",
    );
    assert_eq!(eval(&scope, "R").to_string(), "4'b1100");
}

// ---- arrays (IEEE 1364-2005 §3.10) ------------------------------------------

/// A memory keeps the range before its name as its element's and the ranges
/// after it as unpacked ones: `reg [7:0] mem [0:3]` is four elements of
/// eight bits, as `logic [7:0] mem [0:3]` is in IEEE 1800, so the array
/// queries answer for the array first and for its element next (IEEE
/// 1800-2017 §20.7, §20.6.2). The bounds may be constant expressions. The
/// array query functions are of IEEE 1800 alone, so they read these
/// declarations as IEEE 1800; in Verilog-2005 each is an error.
#[test]
fn a_memory_keeps_its_element_type_and_unpacked_range() {
    let declarations = "reg [7:0] mem [0:3]; reg [3:0] grid [1:0][0:2]; integer ages [4:7]; \
         wire [7:0] bus [3:0]; localparam integer W = 4; reg [W-1:0] word [0:W];";
    let scope = scope_of(declarations);
    let queries = scope_of_sv(declarations);
    for expression in ["$size(mem)", "$left(mem)", "$dimensions(grid)"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression} in Verilog-2005"
        );
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains("requires SystemVerilog")),
            "{expression}: {:?}",
            diagnostics.messages()
        );
    }
    let bound = |name: &str| scope.get(name).unwrap().ty().unwrap().clone();
    let fixed = |left: i128, right: i128| ArrayDimension::Fixed(Range::new(left, right));
    assert_eq!(
        bound("mem"),
        DataType::Array(ArrayType {
            element: Box::new(DataType::vector(8, Sign::Unsigned)),
            dims: vec![fixed(0, 3)],
        })
    );
    for (name, expected) in [
        ("mem", "logic [7:0] $ [0:3]"),
        ("grid", "logic [3:0] $ [1:0] [0:2]"),
        ("ages", "integer $ [4:7]"),
        ("bus", "logic [7:0] $ [3:0]"),
        ("word", "logic [3:0] $ [0:4]"),
    ] {
        assert_eq!(bound(name).to_string(), expected, "the binding of `{name}`");
    }
    assert_eq!(
        declared_in(&scope, Language::Verilog2005, "reg [7:0] mem [0:3]"),
        DataType::vector(8, Sign::Unsigned),
        "the declaration's type has no unpacked range"
    );
    assert_eq!(typed(&scope, "mem"), bound("mem"));
    assert!(!bound("mem").is_integral());
    for (expression, expected, ty) in [
        ("$size(mem)", 4, DataType::integer()),
        ("$bits(mem)", 32, DataType::int()),
        ("$dimensions(mem)", 2, DataType::int()),
        ("$unpacked_dimensions(mem)", 1, DataType::int()),
        ("$left(mem)", 0, DataType::integer()),
        ("$right(mem)", 3, DataType::integer()),
        ("$low(mem)", 0, DataType::integer()),
        ("$high(mem)", 3, DataType::integer()),
        ("$increment(mem)", -1, DataType::integer()),
        ("$left(mem, 2)", 7, DataType::integer()),
        ("$right(mem, 2)", 0, DataType::integer()),
        ("$size(mem, 2)", 8, DataType::integer()),
        ("$bits(mem[0])", 8, DataType::int()),
        ("$size(grid)", 2, DataType::integer()),
        ("$size(grid, 2)", 3, DataType::integer()),
        ("$size(grid, 3)", 4, DataType::integer()),
        ("$dimensions(grid)", 3, DataType::int()),
        ("$bits(grid)", 24, DataType::int()),
        ("$left(ages)", 4, DataType::integer()),
        ("$right(ages)", 7, DataType::integer()),
        ("$size(ages)", 4, DataType::integer()),
        ("$bits(ages)", 128, DataType::int()),
        ("$left(bus)", 3, DataType::integer()),
        ("$right(bus)", 0, DataType::integer()),
        ("$increment(bus)", 1, DataType::integer()),
        ("$size(word)", 5, DataType::integer()),
        ("$bits(word)", 20, DataType::int()),
    ] {
        assert_eq!(
            eval_sv(&queries, expression).to_i128(),
            Some(expected),
            "{expression}"
        );
        assert_eq!(
            typed_sv(&queries, expression),
            ty,
            "the type of `{expression}`"
        );
    }
}

#[test]
fn a_memory_declaration_rejects_indexed_part_selects() {
    for range in ["[0+:3]", "[3-:2]"] {
        let source = format!("module m; reg [7:0] mem {range}; endmodule");
        let parse = Language::Verilog2005.parse(&source);
        let mut scope = MapScope::new();
        let mut diagnostics = Diagnostics::new();
        for item in common::module_items(&parse) {
            scope.add_item(&item, &mut diagnostics);
        }
        assert_eq!(
            diagnostics.messages(),
            ["a range is `[msb:lsb]`"],
            "{range}"
        );
        assert_eq!(typed(&scope, "mem"), DataType::Error, "{range}");
    }
}

// ---- the width rules (IEEE 1364-2005 §5.4.1, Table 5-22) --------------------

/// `i op j` for `+ - * / % & | ^ ~^ ^~` is as wide as the wider operand.
#[test]
fn arithmetic_and_bitwise_operators_are_as_wide_as_their_widest_operand() {
    let scope = scope_of("localparam [3:0] a = 1; localparam [9:0] b = 2; localparam signed [3:0] s = 3; localparam integer i = 4;");
    for operator in ["+", "-", "*", "/", "%", "&", "|", "^", "~^", "^~"] {
        assert_eq!(
            typed(&scope, &format!("a {operator} b")),
            DataType::vector(10, Sign::Unsigned),
            "{operator}"
        );
        assert_eq!(
            typed(&scope, &format!("s {operator} i")),
            DataType::vector(32, Sign::Signed),
            "{operator}"
        );
    }
    assert_eq!(
        typed(&scope, "a * a * a * a"),
        DataType::vector(4, Sign::Unsigned)
    );
}

/// `op i` for `+ - ~` is as wide as `i`.
#[test]
fn unary_plus_minus_and_not_are_as_wide_as_their_operand() {
    let scope = scope_of("localparam [11:0] a = 1; localparam signed [11:0] s = 3;");
    for operator in ["+", "-", "~"] {
        assert_eq!(
            typed(&scope, &format!("{operator}a")),
            DataType::vector(12, Sign::Unsigned),
            "{operator}"
        );
        assert_eq!(
            typed(&scope, &format!("{operator}s")),
            DataType::vector(12, Sign::Signed),
            "{operator}"
        );
    }
}

/// `i ** j` is as wide as `i`; the exponent is self-determined.
#[test]
fn a_power_is_as_wide_as_its_base() {
    let scope = scope_of("localparam [3:0] a = 2; localparam [15:0] b = 10; localparam signed [3:0] s = 2; localparam integer i = 3;");
    assert_eq!(typed(&scope, "a ** b"), DataType::vector(4, Sign::Unsigned));
    assert_eq!(typed(&scope, "s ** i"), DataType::vector(4, Sign::Signed));
    assert_eq!(eval(&scope, "a ** b"), Value::int(0, 4, Sign::Unsigned));
    assert_eq!(
        eval_in(&scope, "a ** b", "reg [15:0] r"),
        Value::int(1024, 16, Sign::Unsigned)
    );
    assert_eq!(
        eval_in(&scope, "a ** 4'd15", "reg [31:0] r"),
        Value::int(1 << 15, 32, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "2 ** -1"), Value::int(0, 32, Sign::Signed));
    assert!(eval(&scope, "0 ** -1").is_unknown());
    assert_eq!(eval(&scope, "2 ** 0"), Value::int(1, 32, Sign::Signed));
    assert_eq!(eval(&scope, "(-2) ** 3").to_i128(), Some(-8));
    assert_eq!(eval(&scope, "(-8'sd2) ** 4'sd3").to_string(), "8'b11111000");
}

/// `i << j`, `i >> j`, `i <<< j` and `i >>> j` are as wide as `i`; the amount
/// is self-determined.
#[test]
fn a_shift_is_as_wide_as_its_left_operand() {
    let scope = scope_of(
        "localparam [3:0] a = 1; localparam [15:0] b = 1; localparam signed [7:0] s = -8'sd8;",
    );
    for operator in ["<<", ">>", "<<<", ">>>"] {
        assert_eq!(
            typed(&scope, &format!("a {operator} b")),
            DataType::vector(4, Sign::Unsigned),
            "{operator}"
        );
        assert_eq!(
            typed(&scope, &format!("s {operator} b")),
            DataType::vector(8, Sign::Signed),
            "{operator}"
        );
    }
    assert_eq!(eval(&scope, "s >>> 1").to_i128(), Some(-4));
    assert_eq!(eval(&scope, "s >> 1").to_u128(), Some(124));
    assert_eq!(eval(&scope, "-8 >>> 1").to_i128(), Some(-4));
    assert_eq!(eval(&scope, "8'sh80 >>> 1").to_string(), "8'b11000000");
    assert_eq!(eval(&scope, "a << 2"), Value::int(4, 4, Sign::Unsigned));
    assert_eq!(eval(&scope, "a << 4"), Value::int(0, 4, Sign::Unsigned));
    assert_eq!(eval(&scope, "a >> 40"), Value::int(0, 4, Sign::Unsigned));
    assert!(eval(&scope, "a << 4'hx").is_unknown());
    assert_eq!(eval(&scope, "(-8) >>> 200").to_i128(), Some(-1));
}

/// `i op j` for `=== !== == != > >= < <=` is one bit, and its operands are
/// evaluated at the width of the wider one whatever the context.
#[test]
fn comparisons_are_one_bit_outside_the_context() {
    let scope = scope_of("localparam [15:0] a = 16'h0005; localparam [7:0] b = 8'h05; localparam signed [7:0] s = -8'sd1;");
    for operator in ["===", "!==", "==", "!=", ">", ">=", "<", "<="] {
        assert_eq!(
            typed(&scope, &format!("a {operator} b")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
    assert_eq!(eval(&scope, "a == b"), Value::bit(true));
    assert_eq!(eval(&scope, "a == 8'h05"), Value::bit(true));
    assert_eq!(eval(&scope, "a != b"), Value::bit(false));
    assert_eq!(
        bin(&eval_in(&scope, "a == b", "reg [31:0] r")),
        "32'b00000000000000000000000000000001"
    );
    assert_eq!(eval(&scope, "s < 0"), Value::bit(true));
    assert_eq!(eval(&scope, "-1 < 1'b0"), Value::bit(false));
    assert_eq!(eval(&scope, "8'hFF == 8'shFF"), Value::bit(true));
    assert_eq!(eval(&scope, "8'shFF < 8'sd1"), Value::bit(true));
    assert_eq!(eval(&scope, "8'shFF < 8'd1"), Value::bit(false));
    assert_eq!(eval(&scope, "8'hFF < 8'd1"), Value::bit(false));
    assert!(eval(&scope, "4'b1x00 == 4'b1x00").is_unknown());
    assert_eq!(eval(&scope, "4'b1x00 === 4'b1x00"), Value::bit(true));
    assert_eq!(eval(&scope, "4'b1x00 !== 4'b1x00"), Value::bit(false));
    assert_eq!(eval(&scope, "4'b1z00 === 4'b1z00"), Value::bit(true));
    assert_eq!(eval(&scope, "4'b1z00 === 4'b1x00"), Value::bit(false));
    assert!(eval(&scope, "4'b1000 == 4'b1x00").is_unknown());
    assert_eq!(eval(&scope, "4'b0000 == 4'b1x00"), Value::bit(false));
}

/// `op i` for `& ~& | ~| ^ ~^ ^~` is one bit.
#[test]
fn reductions_are_one_bit() {
    let scope = scope_of("localparam [7:0] a = 8'b1011_0001; localparam [7:0] z = 8'b1010_0001; localparam [3:0] u = 4'b1x01;");
    for operator in ["&", "~&", "|", "~|", "^", "~^", "^~"] {
        assert_eq!(
            typed(&scope, &format!("{operator}a")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
    assert_eq!(eval(&scope, "&a"), Value::bit(false));
    assert_eq!(eval(&scope, "~&a"), Value::bit(true));
    assert_eq!(eval(&scope, "|a"), Value::bit(true));
    assert_eq!(eval(&scope, "~|a"), Value::bit(false));
    assert_eq!(eval(&scope, "^a"), Value::bit(false));
    assert_eq!(eval(&scope, "~^a"), Value::bit(true));
    assert_eq!(eval(&scope, "^~a"), Value::bit(true));
    assert_eq!(eval(&scope, "&z"), Value::bit(false));
    assert_eq!(eval(&scope, "|z"), Value::bit(true));
    assert_eq!(eval(&scope, "&u"), Value::bit(false));
    assert_eq!(eval(&scope, "|u"), Value::bit(true));
    assert!(eval(&scope, "^u").is_unknown());
    assert!(eval(&scope, "&4'bxxxx").is_unknown());
}

/// `i op j` for `&& ||` is one bit, and so is `!i`.
#[test]
fn logical_operators_are_one_bit() {
    let scope = scope_of(
        "localparam [7:0] a = 8'h00; localparam [7:0] b = 8'h01; localparam [3:0] u = 4'b00x1;",
    );
    for operator in ["&&", "||"] {
        assert_eq!(
            typed(&scope, &format!("a {operator} b")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
    assert_eq!(typed(&scope, "!a"), DataType::vector(1, Sign::Unsigned));
    assert_eq!(eval(&scope, "a && b"), Value::bit(false));
    assert_eq!(eval(&scope, "a || b"), Value::bit(true));
    assert_eq!(eval(&scope, "!a"), Value::bit(true));
    assert_eq!(eval(&scope, "!b"), Value::bit(false));
    assert_eq!(eval(&scope, "u && 1"), Value::bit(true));
    assert_eq!(eval(&scope, "u && 0"), Value::bit(false));
    assert_eq!(eval(&scope, "u && b"), Value::bit(true));
    assert_eq!(eval(&scope, "!u"), Value::bit(false));
}

/// `i ? j : k` is as wide as the wider branch; the condition is
/// self-determined.
#[test]
fn a_conditional_is_as_wide_as_its_wider_branch() {
    let scope = scope_of("localparam [3:0] a = 1; localparam [9:0] b = 2; localparam signed [9:0] s = 3; localparam w = 1;");
    assert_eq!(
        typed(&scope, "w ? a : b"),
        DataType::vector(10, Sign::Unsigned)
    );
    assert_eq!(
        typed(&scope, "w ? s : s"),
        DataType::vector(10, Sign::Signed)
    );
    assert_eq!(
        typed(&scope, "w ? s : a"),
        DataType::vector(10, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "1 ? a : b"), Value::int(1, 10, Sign::Unsigned));
    assert_eq!(eval(&scope, "0 ? a : b"), Value::int(2, 10, Sign::Unsigned));
    assert!(eval(&scope, "1'bx ? a : b").is_unknown());
    assert_eq!(
        eval(&scope, "1'bx ? a : a"),
        Value::int(1, 4, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "w ? 16'h0005 : 16'h00F0").to_string(),
        "16'b0000000000000101"
    );
}

/// `{i, ..., j}` is as wide as the sum of its operands, and unsigned; its
/// operands are self-determined and shall be sized.
#[test]
fn a_concatenation_sums_its_operands() {
    let scope = scope_of("localparam [3:0] a = 4'hF; localparam [7:0] b = 8'h12; localparam signed [7:0] s = -8'sd1; localparam integer i = -1;");
    assert_eq!(
        typed(&scope, "{a, b}"),
        DataType::vector(12, Sign::Unsigned)
    );
    assert_eq!(
        typed(&scope, "{s, s}"),
        DataType::vector(16, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "{a, b}"),
        Value::int(0xF12, 12, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "{s, s}"),
        Value::int(0xFFFF, 16, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "{a[1:0], b[3:0]}"),
        Value::int(0b11_0010, 6, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "{i[7:0], 4'h0}").to_u128(), Some(0xFF0));
    for operand in ["5", "'h1", "((5))", "('h1)"] {
        let mut diagnostics = Diagnostics::new();
        let unknown = typed_diags(&scope, &format!("{{a, {operand}}}"), &mut diagnostics);
        assert_eq!(unknown, DataType::Error, "`{{{operand}}}`");
        assert!(
            diagnostics.messages()[0].contains("shall be sized"),
            "`{}`: {:?}",
            operand,
            diagnostics.messages()
        );
    }
}

/// `{i {j, ..., k}}` is as wide as `i` times its concatenation; the count
/// is self-determined and shall be a positive constant.
#[test]
fn a_replication_multiplies_its_concatenation() {
    let scope = scope_of("localparam [3:0] a = 4'hF; localparam integer n = 3; localparam integer z = 0; localparam [3:0] x = 4'bxxxx;");
    assert_eq!(typed(&scope, "{2{a}}"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(
        typed(&scope, "{n{a, 1'b0}}"),
        DataType::vector(15, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "{2{a}}"), Value::int(0xFF, 8, Sign::Unsigned));
    assert_eq!(
        eval(&scope, "{3{a, 1'b0}}").to_string(),
        "15'b111101111011110"
    );
    assert!(eval(&scope, "{4{x}}").is_unknown());
    let mut diagnostics = Diagnostics::new();
    typed_diags(&scope, "{0{a}}", &mut diagnostics);
    assert!(
        diagnostics.messages()[0].contains("positive"),
        "{:?}",
        diagnostics.messages()
    );
    let mut diagnostics = Diagnostics::new();
    typed_diags(&scope, "{z{a}}", &mut diagnostics);
    assert!(
        diagnostics.messages()[0].contains("positive"),
        "{:?}",
        diagnostics.messages()
    );
    let mut diagnostics = Diagnostics::new();
    typed_diags(&scope, "{-1{a}}", &mut diagnostics);
    assert!(
        diagnostics.messages()[0].contains("negative"),
        "{:?}",
        diagnostics.messages()
    );
}

// ---- values (§5.1) -----------------------------------------------------------

/// A bit select of a constant is one bit, `x` outside the vector; a part
/// select is as wide as its range, with `x` outside (§5.2.1).
#[test]
fn bit_selects_and_part_selects_of_a_constant() {
    let scope = scope_of(
        "localparam [15:0] p = 16'hABCD; localparam integer i = 3; localparam [3:0] u = 4'b1x00;",
    );
    assert_eq!(typed(&scope, "p[i]"), DataType::vector(1, Sign::Unsigned));
    assert_eq!(eval(&scope, "p[3]"), Value::bit(true));
    assert_eq!(eval(&scope, "p[15]"), Value::bit(true));
    assert!(eval(&scope, "p[16]").is_unknown());
    assert!(eval(&scope, "p[-1]").is_unknown());
    assert!(eval(&scope, "p[4'hx]").is_unknown());
    assert!(eval(&scope, "u[2]").is_unknown());
    assert_eq!(eval(&scope, "u[1]"), Value::bit(false));
    assert_eq!(
        typed(&scope, "p[11:8]"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "p[11:8]"), Value::int(0xB, 4, Sign::Unsigned));
    assert_eq!(eval(&scope, "p[15:12]"), Value::int(0xA, 4, Sign::Unsigned));
    assert_eq!(eval(&scope, "p[7:4]").to_string(), "4'b1100");
    assert_eq!(eval(&scope, "p[19:12]").to_string(), "8'bxxxx1010");
    assert_eq!(
        typed(&scope, "p[9+:6]"),
        DataType::vector(6, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "p[9+:6]").to_string(), "6'b010101");
    assert_eq!(eval(&scope, "p[9-:6]").to_string(), "6'b111100");
    assert_eq!(
        typed(&scope, "p[11-:4]"),
        DataType::vector(4, Sign::Unsigned)
    );
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_diags(&scope, "p[3:7]", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("left bound"),
        "{:?}",
        diagnostics.messages()
    );
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_diags(&scope, "p[8+:0]", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("positive"),
        "{:?}",
        diagnostics.messages()
    );
}

/// An unknown bit in an operand of an arithmetic, relational or shift
/// operator makes the whole result `x`; the bitwise operators work bit by
/// bit; `z` reads as `x` (§5.1).
#[test]
fn unknown_bits_propagate() {
    let scope = scope_of("localparam [7:0] a = 8'h0F; localparam [7:0] u = 8'b0000_1x00; localparam [3:0] z = 4'b1z00;");
    for expression in [
        "u + 1", "u - a", "a * u", "u / 2", "u % 3", "u << 1", "u >> 1", "u ** 2", "-u", "u < a",
        "u > a",
    ] {
        assert!(eval(&scope, expression).is_unknown(), "{expression}");
    }
    assert_eq!(eval(&scope, "a & u").to_string(), "8'b00001x00");
    assert_eq!(eval(&scope, "a | u").to_string(), "8'b00001111");
    assert_eq!(eval(&scope, "a ^ u").to_string(), "8'b00000x11");
    assert_eq!(eval(&scope, "u & u").to_string(), "8'b00001x00");
    assert_eq!(
        eval(&scope, "~u").to_string(),
        "8'b11110x11",
        "~ of an x bit is x"
    );
    assert!(eval(&scope, "z + 1").is_unknown());
    assert_eq!(eval(&scope, "z | 4'b0000").to_string(), "4'b1x00");
}

/// Division by zero and modulus by zero give `x`; the quotient of a signed
/// division truncates toward zero and the remainder takes the sign of the
/// dividend (§5.1.1, Table 5-3).
#[test]
fn division_by_zero_is_x_and_signed_division_rounds_toward_zero() {
    let scope = scope_of("localparam integer i = -7; localparam integer j = 2; localparam integer k = -2; localparam integer z = 0;");
    assert!(eval(&scope, "1 / 0").is_unknown());
    assert!(eval(&scope, "1 % 0").is_unknown());
    assert!(eval(&scope, "i / z").is_unknown());
    assert_eq!(eval(&scope, "i / j").to_i128(), Some(-3));
    assert_eq!(eval(&scope, "i % j").to_i128(), Some(-1));
    assert_eq!(eval(&scope, "(-7) % (-2)").to_i128(), Some(-1));
    assert_eq!(eval(&scope, "7 % (-2)").to_i128(), Some(1));
    assert_eq!(eval(&scope, "7 / 2").to_i128(), Some(3));
    assert_eq!(eval(&scope, "8'hFF / 2").to_u128(), Some(127));
}

/// The conditional operator merges the branches bit by bit when the
/// condition is unknown: a bit that differs becomes `x` (§5.1.8).
#[test]
fn an_unknown_condition_merges_the_branches() {
    let scope = scope_of("localparam [7:0] a = 8'hF0; localparam [7:0] b = 8'h0F; localparam [7:0] c = 8'hFF; localparam [3:0] u = 4'bxx01;");
    assert_eq!(eval(&scope, "1'bx ? a : b").to_string(), "8'bxxxxxxxx");
    assert_eq!(eval(&scope, "1'bx ? a : a").to_string(), "8'b11110000");
    assert_eq!(eval(&scope, "1'bx ? a : c").to_string(), "8'b1111xxxx");
    assert_eq!(eval(&scope, "u ? a : b").to_string(), "8'b11110000");
    assert_eq!(eval(&scope, "4'bxx00 ? a : b").to_string(), "8'bxxxxxxxx");
}

/// `min:typ:max` gives the typical value and its width (§11.11).
#[test]
fn min_typ_max_gives_the_typical_value() {
    let scope = scope_of("localparam [3:0] a = 4'd3; localparam [7:0] b = 8'd7;");
    assert_eq!(
        typed(&scope, "(a:b:a)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(
        typed(&scope, "(b:a:b)"),
        DataType::vector(4, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, "(a : b : 4'd1)"),
        Value::int(7, 8, Sign::Unsigned)
    );
}

// ---- reals (§3.9, §5.4.1, §5.1.1) --------------------------------------------

/// A real operand makes the result real; a real assigned to an integer
/// rounds half away from zero; an integer assigned to a real is converted
/// by its sign. An `x` or a `z` bit of an integral operand reads 0 where
/// it becomes a real (IEEE 1364-2005 §4.8.2), as Icarus Verilog 13.0 and
/// Verilator 5.054 read `'x` as 0 and `1.0 + 'x` as 1.
#[test]
fn real_operands_make_a_real_result() {
    let scope = scope_of("localparam real r = 1.5; localparam integer i = -7; localparam [7:0] u = 8'hFF; localparam signed [7:0] s = -8'sd1;");
    for operator in ["+", "-", "*", "/", "%"] {
        assert_eq!(
            typed(&scope, &format!("r {operator} i")),
            DataType::real(),
            "{operator}"
        );
        assert_eq!(
            typed(&scope, &format!("i {operator} r")),
            DataType::real(),
            "{operator}"
        );
    }
    for operator in ["<", "<=", ">", ">=", "==", "!="] {
        assert_eq!(
            typed(&scope, &format!("r {operator} i")),
            DataType::vector(1, Sign::Unsigned),
            "{operator}"
        );
    }
    assert_eq!(eval(&scope, "r + 1"), Value::Real(2.5));
    assert_eq!(eval(&scope, "7 / 2"), Value::int(3, 32, Sign::Signed));
    assert_eq!(eval(&scope, "7 / 2.0"), Value::Real(3.5));
    assert_eq!(eval(&scope, "5.5 % 2.0"), Value::Real(1.5));
    assert_eq!(eval(&scope, "r > 1"), Value::bit(true));
    assert_eq!(eval(&scope, "r == 1.5"), Value::bit(true));
    assert_eq!(eval(&scope, "i == -7.0"), Value::bit(true));
    for (real, expected) in [
        (2.5, 3),
        (-2.5, -3),
        (3.7, 4),
        (-3.5, -4),
        (1.5, 2),
        (0.5, 1),
        (-0.5, -1),
        (1.9, 2),
    ] {
        assert_eq!(
            eval_in(&scope, &format!("{real}"), "integer i").to_i128(),
            Some(expected),
            "{real}"
        );
    }
    assert_eq!(
        eval_in(&scope, "3.5e9", "integer i").to_i128(),
        Some(-794_967_296)
    );
    assert_eq!(eval_in(&scope, "u", "real r"), Value::Real(255.0));
    assert_eq!(eval_in(&scope, "s", "real r"), Value::Real(-1.0));
    assert_eq!(eval_in(&scope, "i", "real r"), Value::Real(-7.0));
    assert_eq!(eval_in(&scope, "1", "real r"), Value::Real(1.0));
    assert_eq!(eval_in(&scope, "1.9", "reg [31:0] u32").to_u128(), Some(2));
    assert_eq!(
        eval_in(&scope, "-1.9", "reg [31:0] u32").to_u128(),
        Some(4294967294)
    );
    assert_eq!(
        eval_in(&scope, "-1.9", "reg signed [31:0] s32").to_i128(),
        Some(-2)
    );
    assert_eq!(eval_in(&scope, "'x", "real r"), Value::Real(0.0));
    assert_eq!(eval(&scope, "1.0 + 'x"), Value::Real(1.0));
}

/// Where bits are needed, a real operand is an error (§5.1.5, §5.1.6,
/// §5.1.7, §5.1.8, §5.1.9).
#[test]
fn a_real_is_an_error_where_bits_are_needed() {
    let scope = scope_of("localparam real r = 1.5;");
    for expression in [
        "r & 1",
        "1 | r",
        "r ^ 1",
        "~r",
        "&r",
        "|r",
        "^r",
        "r << 1",
        "1 >> r",
        "r >>> 1",
        "{r, 1'b0}",
        "r === 1.0",
        "r !== 1.0",
        "r[0]",
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(!diagnostics.messages().is_empty(), "{expression}");
    }
    assert_eq!(typed(&scope, "!r"), DataType::vector(1, Sign::Unsigned));
    assert_eq!(typed(&scope, "r && 1"), DataType::vector(1, Sign::Unsigned));
    assert_eq!(
        typed(&scope, "r ? 1 : 2"),
        DataType::vector(32, Sign::Signed)
    );
    assert_eq!(typed(&scope, "r ? r : 1"), DataType::real());
}

// ---- the signed system functions (§5.5.2) -------------------------------------

/// `$signed` and `$unsigned` keep the bits and change the signedness.
#[test]
fn signed_and_unsigned_keep_the_bits_and_change_the_sign() {
    let scope = scope_of("localparam [7:0] u = 8'hFF; localparam signed [7:0] s = -8'sd1; localparam integer i = -1;");
    assert_eq!(
        typed(&scope, "$signed(u)"),
        DataType::vector(8, Sign::Signed)
    );
    assert_eq!(
        typed(&scope, "$unsigned(s)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "$signed(u)").to_i128(), Some(-1));
    assert_eq!(eval(&scope, "$unsigned(u)").to_u128(), Some(255));
    assert_eq!(
        eval_in(&scope, "$signed(u)", "reg [15:0] r"),
        Value::int(0xFFFF, 16, Sign::Unsigned)
    );
    assert_eq!(
        eval_in(&scope, "$unsigned(u)", "reg [15:0] r"),
        Value::int(0x00FF, 16, Sign::Unsigned)
    );
    assert_eq!(eval(&scope, "$signed(u) < 0"), Value::bit(true));
    assert_eq!(eval(&scope, "$unsigned(s) < 0"), Value::bit(false));
    assert_eq!(eval(&scope, "$signed(u) >>> 4").to_string(), "8'b11111111");
    assert_eq!(eval(&scope, "i + $unsigned(8'd0) < 0"), Value::bit(false));
    assert_eq!(eval(&scope, "i + $signed(8'd0) < 0"), Value::bit(true));
    assert_eq!(typed(&scope, "$bits($signed(u))"), DataType::int());
    assert_eq!(eval(&scope, "$bits($signed(u))").to_i128(), Some(8));
}

// ---- constant system functions (§17) -------------------------------------------

/// `$clog2` is the ceiling of the base-two logarithm, and 0 for 0 and 1.
#[test]
fn clog2() {
    let scope = scope_of("localparam [31:0] n = 33; localparam [3:0] u = 4'b1x01;");
    assert_eq!(typed(&scope, "$clog2(n)"), DataType::int());
    for (n, expected) in [
        (0, 0),
        (1, 0),
        (2, 1),
        (3, 2),
        (4, 2),
        (5, 3),
        (8, 3),
        (9, 4),
        (33, 6),
        (1024, 10),
        (1025, 11),
    ] {
        assert_eq!(
            eval(&scope, &format!("$clog2({n})")).to_i128(),
            Some(expected),
            "$clog2({n})"
        );
    }
    assert_eq!(eval(&scope, "$clog2(n)").to_i128(), Some(6));
    assert!(eval(&scope, "$clog2(u)").is_unknown());
}

/// The mathematical functions give a real from real or integral
/// arguments. An `x` or a `z` bit of an integral argument reads 0, as
/// Icarus Verilog 13.0 and Verilator 5.054 read it (IEEE 1364-2005
/// §4.8.2, §17.11).
#[test]
fn mathematical_functions() {
    let scope = scope_of(
        "localparam real r = 2.0; localparam integer i = 9; localparam [3:0] u = 4'b1x00;",
    );
    let close = |expression: &str, expected: f64| {
        let value = eval(&scope, expression);
        let Value::Real(real) = value else {
            panic!("{expression}: {value:?}")
        };
        assert!(
            (real - expected).abs() < 1e-9,
            "{expression}: {real} != {expected}"
        );
    };
    for name in [
        "ln", "log10", "exp", "sqrt", "floor", "ceil", "sin", "cos", "tan", "asin", "acos", "atan",
        "sinh", "cosh", "tanh", "asinh", "atanh",
    ] {
        assert_eq!(
            typed(&scope, &format!("${name}(r)")),
            DataType::real(),
            "{name}"
        );
    }
    assert_eq!(typed(&scope, "$pow(r, r)"), DataType::real());
    close("$ln(2.0)", 2f64.ln());
    close("$log10(100.0)", 2.0);
    close("$exp(1.0)", std::f64::consts::E);
    close("$sqrt(i)", 3.0);
    close("$floor(2.7)", 2.0);
    close("$ceil(2.1)", 3.0);
    close("$pow(2, 10)", 1024.0);
    close("$pow(r, r)", 4.0);
    close("$atan2(1.0, 1.0)", std::f64::consts::FRAC_PI_4);
    close("$hypot(3.0, 4.0)", 5.0);
    close("$acosh(1.0)", 0.0);
    assert!(eval(&scope, "$sqrt(-1.0)").as_real().unwrap().is_nan());
    // `4'b1x00` reads 8.
    close("$ln(u)", 8f64.ln());
}

/// `$itor` makes a real from an integer, `$rtoi` truncates a real toward
/// zero, and the bit conversions reinterpret.
#[test]
fn conversion_functions() {
    let scope = scope_of("localparam integer i = -7; localparam real r = -3.7; localparam [63:0] b = 64'd1024; localparam real pi = 3.5;");
    assert_eq!(typed(&scope, "$itor(i)"), DataType::real());
    assert_eq!(eval(&scope, "$itor(i)"), Value::Real(-7.0));
    assert_eq!(typed(&scope, "$rtoi(r)"), DataType::integer());
    assert_eq!(eval(&scope, "$rtoi(r)").to_i128(), Some(-3));
    assert_eq!(eval(&scope, "$rtoi(3.9)").to_i128(), Some(3));
    assert_eq!(eval(&scope, "$rtoi(-0.5)").to_i128(), Some(0));
    // Beyond the range of an `integer`, the low 32 bits, as Icarus Verilog
    // 13.0 reads it.
    assert_eq!(eval(&scope, "$rtoi(1.5e18)").to_i128(), Some(2065039360));
    assert_eq!(eval(&scope, "$rtoi(1e30)").to_i128(), Some(0));
    assert_eq!(
        eval(&scope, "$rtoi(64'h0020000000000001)").to_i128(),
        Some(1)
    );
    assert_eq!(eval(&scope, "$rtoi(8'hff)").to_i128(), Some(255));
    assert_eq!(eval(&scope, "$rtoi(8'shff)").to_i128(), Some(-1));
    assert_eq!(eval(&scope, "$rtoi(8'hx1)").to_i128(), Some(1));
    assert_eq!(eval(&scope, "$itor(3) / 2"), Value::Real(1.5));
    assert_eq!(typed(&scope, "$bitstoreal(b)"), DataType::real());
    assert_eq!(
        eval(&scope, "$bitstoreal(b)"),
        Value::Real(f64::from_bits(1024))
    );
    assert_eq!(typed(&scope, "$realtobits(pi)"), DataType::time());
    assert_eq!(
        eval(&scope, "$realtobits(pi)").to_u128(),
        Some(3.5f64.to_bits() as u128)
    );
    assert_eq!(
        eval(&scope, "$bitstoreal($realtobits(pi))"),
        Value::Real(3.5)
    );
}

/// A system function that is not a constant one is an error where a constant
/// is required, and has its type where only the type is wanted. One this
/// crate does not know is reported, and so is `$bits` with no argument.
#[test]
fn a_non_constant_system_function_is_an_error() {
    let scope = scope_of("");
    for expression in ["$display(1)", "$finish(1)", "$bits()"] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_diags(&scope, expression, &mut diagnostics),
            DataType::Error,
            "{expression}"
        );
        assert!(!diagnostics.messages().is_empty(), "{expression}");
    }
    for (expression, ty) in [
        ("$time", DataType::time()),
        ("$random", DataType::int()),
        ("$value$plusargs(1)", DataType::int()),
    ] {
        let mut diagnostics = Diagnostics::new();
        assert_eq!(
            typed_diags(&scope, expression, &mut diagnostics),
            ty,
            "{expression}"
        );
        assert!(diagnostics.messages().is_empty(), "{expression}");
    }
    let mut diagnostics = Diagnostics::new();
    assert!(eval_sv_diags(&scope, "$time", &mut diagnostics).is_none());
    assert!(
        diagnostics.messages()[0].contains("not a constant system function"),
        "{:?}",
        diagnostics.messages()
    );
    let mut diagnostics = Diagnostics::new();
    typed_diags(&scope, "$clog2(1, 2)", &mut diagnostics);
    assert!(
        diagnostics.messages()[0].contains("one argument"),
        "{:?}",
        diagnostics.messages()
    );
}

// ---- what a constant expression may hold (§10.3.5) --------------------------

/// A variable is not a constant, and using one where a constant is needed
/// is reported at the variable.
#[test]
fn a_variable_is_not_a_constant() {
    let scope = scope_of("parameter P = 4'd1; reg [7:0] v; integer count;");
    assert_eq!(typed(&scope, "v + 1"), DataType::vector(32, Sign::Unsigned));
    assert_eq!(
        typed(&scope, "v + 1'b1"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(typed(&scope, "count"), DataType::integer());
    let mut diagnostics = Diagnostics::new();
    let node = expr("v + P");
    let value = with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&node, None)
    });
    assert_eq!(value, None);
    assert_eq!(diagnostics.messages().len(), 1);
    assert!(
        diagnostics.messages()[0].contains("`v` is a variable"),
        "{:?}",
        diagnostics.messages()
    );
}

/// A name the scope does not know is reported where it is written.
#[test]
fn an_unknown_name_is_reported() {
    let scope = scope_of("");
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_diags(&scope, "1 + nobody + 3", &mut diagnostics),
        DataType::Error
    );
    assert_eq!(
        diagnostics.messages(),
        ["`nobody` is not a name this scope knows"]
    );
    let mut diagnostics = Diagnostics::new();
    assert_eq!(
        typed_diags(&scope, "nobody(1)", &mut diagnostics),
        DataType::Error
    );
    assert!(
        diagnostics.messages()[0].contains("not a function this scope knows"),
        "{:?}",
        diagnostics.messages()
    );
}

/// A constant function may not assign a nonblocking value, wait, fork,
/// disable, read or assign a hierarchical name, or assign anything but its
/// own variables (IEEE 1364-2005 §10.3.5).
#[test]
fn a_constant_function_reports_what_it_may_not_contain() {
    let cases: [(&str, &str); 7] = [
        (
            "function [7:0] f; input [7:0] a; begin r <= a; f = a; end endfunction",
            "nonblocking",
        ),
        (
            "function [7:0] f; input [7:0] a; reg r; begin #1 r = a; f = a; end endfunction",
            "timing control",
        ),
        (
            "function [7:0] f; input [7:0] a; reg r; begin fork r = a; join f = a; end endfunction",
            "parallel block",
        ),
        (
            "function [7:0] f; input [7:0] a; begin disable f; f = a; end endfunction",
            "disable",
        ),
        (
            "function [7:0] f; input [7:0] a; reg r; begin r = top.r; f = a; end endfunction",
            "shall not read a hierarchical name",
        ),
        (
            "function [7:0] f; input [7:0] a; reg r; begin top.r = a; f = a; end endfunction",
            "hierarchical name",
        ),
        (
            "function [7:0] f; input [7:0] a; reg r; begin r = a; P = a; f = a; end endfunction",
            "shall only assign",
        ),
    ];
    for (function, expected) in cases {
        let scope = scope_of(&format!("parameter P = 1; {function}"));
        let node = expr("f(1)");
        let mut diagnostics = Diagnostics::new();
        let value = with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{function}");
        assert!(
            diagnostics
                .messages()
                .iter()
                .any(|message| message.contains(expected)),
            "{function}: {:?}",
            diagnostics.messages()
        );
    }
}

/// The name of a block is declared for the whole of the scope the block
/// stands in, before the block as after it (IEEE 1364-2005 §4.1; IEEE
/// 1800-2017 §3.13 f), §23.9). In a constant function a read of the name
/// before the block is an error at the read, where a parameter of the module
/// of the same name was read: in the body of the function, in a `begin ...
/// end` without a name, in an arm that is not taken and in the index of a
/// select. Icarus Verilog 13.0 and Verilator 5.054 refuse each program.
#[test]
fn a_block_name_is_declared_for_the_whole_of_its_scope_in_a_constant_function() {
    for (statements, site) in [
        (
            "r = W; begin begin : W r = r + 1; end end",
            "W; begin begin",
        ),
        ("r = W; begin : W r = r + 1; end", "W; begin : W"),
        (
            "if (n == 0) r = W; begin : W r = r + 1; end",
            "W; begin : W",
        ),
        ("r = n[W]; begin : W r = 1; end", "W]; begin"),
    ] {
        let function = format!(
            "function automatic integer f(input integer n); integer r; \
             begin {statements} f = r; end endfunction"
        );
        let scope = scope_of(&format!("parameter W = 9; {function}"));
        let node = expr("f(3)");
        let mut diagnostics = Diagnostics::new();
        let value = with_scope(&scope, &mut diagnostics, |evaluator| {
            evaluator.evaluate(&node, None)
        });
        assert_eq!(value, None, "{statements}");
        let [error] = diagnostics.errors() else {
            panic!("{statements}: {:?}", diagnostics.messages())
        };
        assert_eq!(
            error.message, "`W` names a block, not a value",
            "{statements}"
        );
        let source = format!("module m;\nparameter W = 9; {function}\nendmodule\n");
        let at = source.find(site).expect("the site");
        assert_eq!(error.range.as_usize(), (at, at + 1), "{statements}");
    }
    // A block of an inner scope keeps the parameter of the module.
    let scope = scope_of(
        "parameter W = 9; function automatic integer f(input integer n); integer r; \
         begin r = W; begin : a begin : W r = r + 1; end end f = r; end endfunction",
    );
    assert_eq!(eval(&scope, "f(3)").to_i128(), Some(10));
}

#[test]
fn an_unclassified_statement_stops_constant_function_evaluation() {
    let source = "module m; function f; input a; begin f = a; (* k *) +; end endfunction endmodule";
    let parse = iapyx_syntax::parse(source);
    assert!(!parse.is_ok());
    let mut scope = iapyx::typing::MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in common::module_items(&parse) {
        scope.add_item(&item, &mut diagnostics);
    }
    let call = expr("f(1)");
    let result = with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&call, None)
    });
    assert_eq!(result, None);
    let [diagnostic] = diagnostics.unsupported_constructs() else {
        panic!("unexpected diagnostics: {:?}", diagnostics.messages());
    };
    assert!(diagnostic.message.contains("unrecognized statement"));
    let (start, end) = diagnostic.range.as_usize();
    assert_eq!(source[start..end].trim(), "(* k *) +;");
}

/// Every statement a constant function runs, and every pass of a loop,
/// costs a step of a budget; past it the call is reported, not waited for.
#[test]
fn a_constant_function_that_does_not_end_is_reported() {
    let scope = scope_of("function [7:0] f; input [7:0] a; integer i; begin i = 0; while (1) i = i + 1; f = a; end endfunction");
    let node = expr("f(8'd1)");
    let mut diagnostics = Diagnostics::new();
    let options = Options {
        max_steps: 50,
        ..Options::default()
    };
    let value = {
        let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
        evaluator.evaluate(&node, None)
    };
    assert_eq!(value, None);
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("did not finish within 50 statements")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A constant function may call another, to a bounded depth.
#[test]
fn constant_functions_call_one_another_to_a_bounded_depth() {
    let scope = scope_of(
        "function integer fact; input n; integer n; begin if (n <= 1) fact = 1; else fact = n * fact(n - 1); end endfunction \
         function integer endless; input n; integer n; begin endless = endless(n + 1); end endfunction",
    );
    assert_eq!(eval(&scope, "fact(5)").to_i128(), Some(120));
    assert_eq!(typed(&scope, "fact(5)"), DataType::integer());
    let node = expr("endless(0)");
    let mut diagnostics = Diagnostics::new();
    let value = {
        let mut evaluator = Evaluator::with_options(
            &scope,
            &mut diagnostics,
            Options {
                max_call_depth: 8,
                ..Options::default()
            },
        );
        evaluator.evaluate(&node, None)
    };
    assert_eq!(value, None);
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("deeper than 8 levels")),
        "{:?}",
        diagnostics.messages()
    );
}

/// A local of a constant function declared as a memory is an array of whole
/// elements, as the same declaration is when it is read as IEEE 1800
/// (IEEE 1364-2005 §3.10, §10.3.5): a select names an element, of the
/// declaration's type, `$bits` and `$size` count the array, and an element
/// assigned in the function is read the same way in either notation. The
/// declarations are read as IEEE 1800, since `$size` is of IEEE 1800 alone.
#[test]
fn a_constant_function_local_keeps_its_unpacked_range() {
    let scope = scope_of_sv(
        "function integer bits_of; integer L[0:2]; begin bits_of = $bits(L); end endfunction \
         function integer size_of; integer L[0:2]; begin size_of = $size(L); end endfunction \
         function integer element; input integer i; integer L[0:2]; \
         begin element = $bits(L[i]); end endfunction \
         function [7:0] word; input integer i; reg [7:0] L[0:2][0:1]; \
         begin word = L[i][1]; end endfunction \
         function integer row; input integer i; reg [7:0] L[0:2][0:1]; begin row = $size(L[i]); end endfunction \
         localparam integer B = bits_of(); localparam integer S = size_of(); \
         localparam integer E = element(0); localparam [7:0] D = word(1); localparam integer R = row(0);",
    );
    for (name, expected) in [("B", 96), ("S", 3), ("E", 32), ("R", 2)] {
        assert_eq!(eval_sv(&scope, name).to_i128(), Some(expected), "{name}");
    }
    assert_eq!(
        typed_sv(&scope, "word(1)"),
        DataType::vector(8, Sign::Unsigned)
    );
    assert_eq!(eval_sv(&scope, "D").to_string(), "8'bxxxxxxxx");
    let function = "function integer f; input integer i; integer L[0:2]; \
                    begin L[0] = 7; L[1] = 8; L[2] = 9; f = L[i]; end endfunction";
    let call = |language: Language, scope: &MapScope| {
        let node = common::expr_in(language, "f(0)");
        with_scope(scope, &mut Diagnostics::new(), |evaluator| {
            evaluator.evaluate(&node, None)
        })
    };
    let verilog_value = call(Language::Verilog2005, &scope_of(function));
    assert_eq!(verilog_value.as_ref().and_then(Value::to_i128), Some(7));
    assert_eq!(
        verilog_value,
        call(Language::SystemVerilog, &scope_of_sv(function)),
        "`f(0)` in the notation of Verilog-2005 and of IEEE 1800"
    );
}

/// A part-select needs the actual bound even for a long sum (§11.5.1).
/// The last operand widens the first addition to four bits (§11.6.1).
#[test]
fn a_long_select_bound_takes_the_width_of_the_whole_sum() {
    let scope = scope_of("localparam [7:0] V = 8'hff;");
    let sum = format!("2'd3 + 2'd1{} + 4'd1", "+2'd0".repeat(256));
    assert_eq!(
        eval(&scope, &format!("V[{sum}:0]")),
        Value::int(63, 6, Sign::Unsigned)
    );
    assert_eq!(
        eval(&scope, &format!("V[1 +: {sum}]")),
        Value::int(31, 5, Sign::Unsigned)
    );
    // The final unsigned operand makes the first two operands unsigned.
    // A real operand instead leaves the integral sum at its own width.
    for (bound, bits) in [
        ("2'sb11 + 2'sb01 + 4'd0", 4),
        ("$rtoi(2'd3 + 2'd1 + 2.25)", 2),
        ("7 - 2 - 3", 2),
    ] {
        let ty = typed(&scope, &format!("V[0 +: {bound}]"));
        assert_eq!(ty.bit_width(), Some(bits), "{bound}");
    }
}

#[test]
fn a_failed_read_in_a_select_bound_does_not_hide_later_operands() {
    let scope = scope_of("reg [7:0] V; integer a, b;");
    let mut diagnostics = Diagnostics::new();
    typed_diags(&scope, "V[0 +: a + 1 + b]", &mut diagnostics);
    let [first, last] = diagnostics.errors() else {
        panic!("{diagnostics:?}");
    };
    assert!(first.message.starts_with("`a` is a variable"));
    assert!(last.message.starts_with("`b` is a variable"));
}

/// A long chain of operators builds a tree as deep as it is long, past
/// what the parser's own nesting limit sees; the evaluator reports it rather
/// than overflowing the stack.
#[test]
fn a_deep_expression_is_reported() {
    let scope = scope_of("");
    let chain = (0..300)
        .map(|_| "1 + ")
        .chain(std::iter::once("1"))
        .collect::<String>();
    let node = expr(&chain);
    let mut diagnostics = Diagnostics::new();
    let ty = with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.type_of(&node)
    });
    assert_eq!(ty, DataType::Error);
    assert_eq!(
        diagnostics.messages().len(),
        1,
        "{:?}",
        diagnostics.messages()
    );
    assert!(
        diagnostics.messages()[0].contains("nests deeper than 200 levels"),
        "{:?}",
        diagnostics.messages()
    );
    let chain = (0..150)
        .map(|_| "1 + ")
        .chain(std::iter::once("1"))
        .collect::<String>();
    let node = expr(&chain);
    let value = with_scope(&scope, &mut Diagnostics::new(), |evaluator| {
        evaluator.evaluate(&node, None)
    });
    assert_eq!(value, Some(Value::int(151, 32, Sign::Signed)));
    let mut diagnostics = Diagnostics::new();
    let value = {
        let options = Options {
            max_depth: 16,
            ..Options::default()
        };
        let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
        evaluator.evaluate(&expr("1 + (2 + (3 + (4 + (5 + 6))))"), None)
    };
    assert_eq!(value, Some(Value::int(21, 32, Sign::Signed)));
    let value = {
        let options = Options {
            max_depth: 6,
            ..Options::default()
        };
        let mut evaluator = Evaluator::with_options(&scope, &mut diagnostics, options);
        evaluator.evaluate(&expr("1 + (2 + (3 + (4 + (5 + 6))))"), None)
    };
    assert_eq!(value, None);
    assert!(
        diagnostics
            .messages()
            .iter()
            .any(|message| message.contains("nests deeper than 6 levels")),
        "{:?}",
        diagnostics.messages()
    );
}

#[test]
fn the_helpers_report_what_an_expression_is() {
    let scope = scope_of("parameter P = 8'hFF; parameter integer N = 5;");
    assert_eq!(typed(&scope, "P"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(typed(&scope, "N"), DataType::integer());
    assert_eq!(typed(&scope, "5"), DataType::vector(32, Sign::Signed));
    assert_eq!(typed(&scope, "1.5"), DataType::real());
    assert_eq!(eval(&scope, "P[3:0]"), Value::int(15, 4, Sign::Unsigned));
    let mut diagnostics = Diagnostics::new();
    let unknown = typed_diags(&scope, "Q", &mut diagnostics);
    assert_eq!(unknown, DataType::Error);
    assert!(diagnostics.has_errors());
    let node = expr("N + 1");
    let mut diagnostics = Diagnostics::new();
    let value = with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&node, Some(&DataType::integer()))
    });
    assert_eq!(value, Some(Value::int(6, 32, Sign::Signed)));
    assert_eq!(dec(&eval(&scope, "P")), "255");
    assert_eq!(dec(&eval(&scope, "1.5 + 1")), "2.5");
}

/// A parameter declared `signed` with no type has the type of its value,
/// signed (§3.11). A specparam takes its declared range, or the type of
/// its initializer when the declaration omits the range (§3.12).
#[test]
fn signed_parameters_and_specparams() {
    let scope = scope_of(
        "localparam signed s4 = -4'sd3, s8 = -8'sd100; parameter U = 8'd7; \
         specparam t_rise = 1.5, t_fall = 3; specparam [7:0] A = 257, B = A - 2;",
    );
    assert_eq!(typed(&scope, "s4"), DataType::vector(4, Sign::Signed));
    assert_eq!(typed(&scope, "s8"), DataType::vector(8, Sign::Signed));
    assert_eq!(typed(&scope, "U"), DataType::vector(8, Sign::Unsigned));
    assert_eq!(eval(&scope, "s4").to_i128(), Some(-3));
    assert_eq!(eval(&scope, "{1{s4}}").to_string(), "4'b1101");
    assert_eq!(eval(&scope, "s8[5:1]").to_string(), "5'b01110");
    assert_eq!(eval(&scope, "s8 < 0"), Value::bit(true));
    assert_eq!(typed(&scope, "t_rise"), DataType::real());
    assert_eq!(eval(&scope, "t_rise"), Value::Real(1.5));
    assert_eq!(typed(&scope, "t_fall"), DataType::vector(32, Sign::Signed));
    assert_eq!(eval(&scope, "t_rise * 2"), Value::Real(3.0));
    for (name, expected) in [("A", 1), ("B", 255)] {
        assert_eq!(typed(&scope, name), DataType::vector(8, Sign::Unsigned));
        assert_eq!(eval(&scope, name), Value::int(expected, 8, Sign::Unsigned));
    }
    // A `PATHPULSE$` specparam is not read yet, and says so where it is.
    use iapyx_syntax::ast::AstNode;
    let tree = iapyx_syntax::parse("module m; specparam PATHPULSE$ = (1, 2); endmodule");
    let mut scope = iapyx::typing::MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in iapyx_syntax::ast::ModuleDecl::cast(
        tree.syntax()
            .child_node(iapyx_syntax::SyntaxKind::MODULE_DECL)
            .unwrap(),
    )
    .unwrap()
    .items()
    {
        scope.add_item(&item, &mut diagnostics);
    }
    assert_eq!(
        diagnostics.unsupported_constructs()[0].message,
        "a `PATHPULSE$` specparam is not supported yet"
    );
}

/// A concatenation on the left-hand side of an assignment in a constant
/// function gives the value out among its operands (IEEE 1364-2005 §9.2,
/// Annex A.8.5). The operands are one unsigned vector as wide as the sum of
/// their widths: the right-hand side is read in that width, extended by its
/// own sign or truncated (§5.4.1, §5.5.1), the first operand takes the most
/// significant bits and the last the least. An operand is a variable of the
/// function, its name, a bit select or a part select of one, or a
/// concatenation of these. Icarus Verilog 13.0 and Verilator give each
/// of these values (`concatenation_targets_match_both_references`).
#[test]
fn a_constant_function_assigns_a_concatenation() {
    let scope = scope_of(
        "function integer split; input integer a; reg [1:0] r, q; \
         begin {r, q} = a; split = {r, 2'b00, q}; end endfunction \
         function integer signed_source; input integer a; reg [3:0] hi, lo; \
         begin {hi, lo} = 4'sb1010; signed_source = {hi, lo}; end endfunction \
         function integer unsigned_source; input integer a; reg [3:0] hi, lo; \
         begin {hi, lo} = 4'b1010; unsigned_source = {hi, lo}; end endfunction \
         function integer carry; input [3:0] a, b; reg c; reg [3:0] s; \
         begin {c, s} = a + b; carry = {c, s}; end endfunction \
         function integer nested; input integer a; reg [7:0] v; reg [3:0] n; reg b; \
         begin v = 8'h00; {v[5:2], {n, b}} = 9'b1_0110_1101; nested = {v, n, b}; end endfunction \
         function integer truncated; input integer a; reg [3:0] hi, lo; \
         begin {hi, lo} = 12'hABC; truncated = {hi, lo}; end endfunction \
         function [7:0] result; input integer a; reg [3:0] hi; \
         begin {hi, result} = 12'hABC; result = result + hi; end endfunction \
         function [7:0] unknown; input integer a; reg [3:0] hi, lo; \
         begin {hi, lo} = 8'b1x0z_01xz; unknown = {lo, hi}; end endfunction \
         function integer swapped; input integer a; reg [3:0] hi, lo; \
         begin hi = 4'h3; lo = 4'h9; {hi, lo} = {lo, hi}; swapped = {hi, lo}; end endfunction \
         function integer wide; input integer a; integer x; reg [31:0] y; \
         begin {x, y} = 64'h0000_0007_0000_0009; wide = x * 16 + y; end endfunction \
         function integer stepped; input integer a; reg [3:0] hi, lo; integer n; \
         begin n = 0; for ({hi, lo} = 8'h00; {hi, lo} < 8'h30; {hi, lo} = {hi, lo} + 8'h10) \
         n = n + 1; stepped = n; end endfunction",
    );
    for (call, expected) in [
        // 13 is 4'b1101: `r` takes 2'b11 and `q` 2'b01.
        ("split(13)", 0b11_00_01),
        // A signed right-hand side is extended by its sign to the eight
        // bits of the target, and an unsigned one by zeros.
        ("signed_source(0)", 0b1111_1010),
        ("unsigned_source(0)", 0b0000_1010),
        // The sum is read in the five bits of the target, so its carry is
        // kept where four bits would lose it.
        ("carry(4'd9, 4'd8)", 17),
        // `v[5:2]` takes 4'b1011, `n` 4'b0110 and `b` the last bit.
        ("nested(0)", (0b0010_1100 << 5) | (0b0110 << 1) | 1),
        // The twelve bits lose their four most significant.
        ("truncated(0)", 0xBC),
        // The operands are read before any of them is written.
        ("swapped(0)", 0x93),
        ("wide(0)", 7 * 16 + 9),
        // A concatenation is assigned by the clauses of a `for` as well.
        ("stepped(0)", 3),
    ] {
        assert_eq!(eval(&scope, call).to_i128(), Some(expected), "{call}");
    }
    // The name of the function is an operand as any of its variables is.
    assert_eq!(
        eval(&scope, "result(0)"),
        Value::int(0xBC + 0xA, 8, Sign::Unsigned)
    );
    // Each bit is given out as it is, an `x` and a `z` among them.
    assert_eq!(bin(&eval(&scope, "unknown(0)")), "8'b01xz1x0z");
}

/// Where two operands of a concatenation that is assigned name the same
/// bits, the operand written later in the source holds them: the operands
/// are written in source order. The standard gives one assignment and no
/// order (IEEE 1364-2005 §9.2), and the references differ: Verilator
/// writes in this order and Icarus Verilog 13.0 from the right
/// (`overlapping_concatenation_targets_differ_between_the_references`).
#[test]
fn a_concatenation_target_writes_its_operands_in_source_order() {
    let scope = scope_of(
        "function integer twice; input integer a; reg [3:0] v; \
         begin {v, v} = 8'h5c; twice = v; end endfunction \
         function integer overlap; input integer a; reg [7:0] v; \
         begin v = 0; {v[5:2], v[3:0]} = 8'b1111_0000; overlap = v; end endfunction",
    );
    assert_eq!(eval(&scope, "twice(0)").to_i128(), Some(0xc));
    assert_eq!(eval(&scope, "overlap(0)").to_i128(), Some(0b0011_0000));
}

/// What a concatenation assigns shall be a variable the function may
/// assign, a select of one or a concatenation of these (IEEE 1364-2005
/// Annex A.8.5). Each other operand is one error at the operand, in a
/// statement that runs and in one that does not, as a name the function may
/// not assign is. An operand of a type that is not integral has no bits to
/// take (§5.1.14), and a real has none to select (§4.8).
#[test]
fn a_concatenation_target_reports_what_it_may_not_name() {
    let no_variable = "what a concatenation assigns shall be a variable, a select of one or a \
                       concatenation of these";
    // The statement, the operand the error stands at and what the error
    // says.
    let cases = [
        // A parameter of the scope is not the function's to assign.
        ("{r, P} = a;", "P", "shall only assign its own variables"),
        (
            "{r, top.q} = a;",
            "top.q",
            "shall not assign a hierarchical name",
        ),
        // A literal, a parenthesized name, an operator and a replication
        // name no variable, in a nested concatenation as in the outer one.
        ("{r, 2'b00} = a;", "2'b00", no_variable),
        ("{(r), q} = a;", "(r)", no_variable),
        ("{r + 1, q} = a;", "r + 1", no_variable),
        ("{r, {2{q}}} = a;", "{2{q}}", no_variable),
        ("{r, {q, 1'b1}} = a;", "1'b1", no_variable),
        (
            "{r, x} = a;",
            "x",
            "an operand of a concatenation that is assigned shall be of an integral type, and \
             `x` has type `real`",
        ),
        ("{x[0], r} = a;", "[0]", "`real` has no bits to select"),
        ("{r, x[1:0]} = a;", "[1:0]", "`real` has no bits to select"),
        // A bit has no bit of its own (§5.2.1), and no index is read.
        ("{r[a][0], q} = a;", "[0]", "a bit select reads one bit"),
    ];
    for (statement, at, expected) in cases {
        for (guard, call) in [("", "f(1)"), ("if (a > 100) ", "f(1)"), ("", "0 && f(1)")] {
            let source = format!(
                "parameter P = 1; function [7:0] f; input [7:0] a; reg [1:0] r, q; real x; \
                 begin r = 0; q = 0; {guard}{statement} f = {{r, q}}; end endfunction"
            );
            let scope = scope_of(&source);
            let node = expr(call);
            let mut diagnostics = Diagnostics::new();
            let value = with_scope(&scope, &mut diagnostics, |evaluator| {
                evaluator.evaluate(&node, None)
            });
            assert_eq!(value, None, "{call} {guard}{statement}");
            let [error] = diagnostics.errors() else {
                panic!("{call} {guard}{statement}: {:?}", diagnostics.messages());
            };
            assert!(diagnostics.unsupported_constructs().is_empty());
            assert!(
                error.message.contains(expected),
                "{call} {guard}{statement}: {}",
                error.message
            );
            // The error stands at the operand: it is as long as the operand
            // is written.
            assert_eq!(
                error.range.end.as_usize() - error.range.start.as_usize(),
                at.len(),
                "{call} {guard}{statement}: reported at {:?}",
                error.range
            );
        }
    }
    // A replication where the concatenation would stand names no variable.
    let scope = scope_of(
        "function [7:0] f; input [7:0] a; reg [1:0] r; begin {2{r}} = a; f = r; end endfunction",
    );
    let node = expr("f(1)");
    let mut diagnostics = Diagnostics::new();
    let value = with_scope(&scope, &mut diagnostics, |evaluator| {
        evaluator.evaluate(&node, None)
    });
    assert_eq!(value, None);
    assert_eq!(diagnostics.messages(), [no_variable]);
}
