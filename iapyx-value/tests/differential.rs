//! Differential test of every operator against Icarus Verilog and Verilator.
//!
//! A generated expression set is evaluated three ways: by this crate, by
//! Icarus Verilog and by Verilator, and the printed bits must agree. Icarus
//! is four-state, so it checks the whole set including `x` and `z`. Verilator
//! is two-state, so it runs a second set whose operands are all known and
//! whose expected result holds no `x`; that set is also run through Icarus so
//! both references are checked against each other.
//!
//! Either simulator that is not on `PATH` is reported and skipped, so the
//! test still runs where only one or none is installed. The `pinned-oracles`
//! CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a missing simulator fail
//! the test: there the pinned wrappers are on `PATH`, so a skip would hide a
//! broken job, and the version each simulator reports must equal the one
//! `tools/oracle/pins.toml` pins. The simulator versions are printed so a
//! recorded run names them.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use iapyx_value::strength::{resolve, Drive, Driver, Strength};
use iapyx_value::{width, Bit, Sign, Vec4};

/// Operand widths the generated module declares.
const WIDTHS: [u32; 16] = [1, 2, 3, 4, 5, 7, 8, 9, 12, 16, 17, 24, 31, 32, 40, 65];
/// Widest result the module can hold for an assignment-context case.
const RESULT_WIDTH: u32 = 80;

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
}

/// One operand: its declared width, signedness and bits (least significant first).
struct Operand {
    width: u32,
    signed: bool,
    bits: Vec<Bit>,
    /// Position in its case, so two operands of the same width and type get
    /// different variables.
    slot: usize,
}

impl Operand {
    fn random(rng: &mut Rng, two_state: bool) -> Operand {
        let width = WIDTHS[rng.below(WIDTHS.len() as u64) as usize];
        let signed = rng.below(2) == 1;
        let bits = (0..width)
            .map(|_| match (two_state, rng.below(10)) {
                (true, 0..=4) | (false, 0..=4) => Bit::Zero,
                (true, _) | (false, 5..=8) => Bit::One,
                (false, _) if rng.below(2) == 0 => Bit::X,
                (false, _) => Bit::Z,
            })
            .collect();
        Operand {
            width,
            signed,
            bits,
            slot: 0,
        }
    }

    fn variable(&self) -> String {
        format!(
            "{}{}_{}",
            if self.signed { 's' } else { 'u' },
            self.width,
            self.slot
        )
    }

    fn assignment(&self) -> String {
        let digits: String = self.bits.iter().rev().map(|b| b.as_char()).collect();
        format!(
            "{} = {}'{}b{};",
            self.variable(),
            self.width,
            if self.signed { "s" } else { "" },
            digits
        )
    }

    fn sign(&self) -> Sign {
        if self.signed {
            Sign::Signed
        } else {
            Sign::Unsigned
        }
    }

    fn vec4(&self) -> Vec4 {
        Vec4::from_bits(&self.bits.iter().rev().copied().collect::<Vec<Bit>>())
    }
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    And,
    Or,
    Xor,
    Xnor,
    Not,
    Neg,
    ReduceAnd,
    ReduceNand,
    ReduceOr,
    ReduceNor,
    ReduceXor,
    ReduceXnor,
    Shl,
    Shr,
    Sar,
    Eq,
    Ne,
    CaseEq,
    CaseNe,
    Lt,
    Le,
    Gt,
    Ge,
    LogAnd,
    LogOr,
    LogNot,
    Cond,
    Concat,
    Replicate,
    Part,
    IndexedPart,
}

impl Kind {
    const ALL: [Kind; 37] = [
        Kind::Add,
        Kind::Sub,
        Kind::Mul,
        Kind::Div,
        Kind::Rem,
        Kind::Pow,
        Kind::And,
        Kind::Or,
        Kind::Xor,
        Kind::Xnor,
        Kind::Not,
        Kind::Neg,
        Kind::ReduceAnd,
        Kind::ReduceNand,
        Kind::ReduceOr,
        Kind::ReduceNor,
        Kind::ReduceXor,
        Kind::ReduceXnor,
        Kind::Shl,
        Kind::Shr,
        Kind::Sar,
        Kind::Eq,
        Kind::Ne,
        Kind::CaseEq,
        Kind::CaseNe,
        Kind::Lt,
        Kind::Le,
        Kind::Gt,
        Kind::Ge,
        Kind::LogAnd,
        Kind::LogOr,
        Kind::LogNot,
        Kind::Cond,
        Kind::Concat,
        Kind::Replicate,
        Kind::Part,
        Kind::IndexedPart,
    ];

    fn arity(self) -> usize {
        match self {
            Kind::Not
            | Kind::Neg
            | Kind::ReduceAnd
            | Kind::ReduceNand
            | Kind::ReduceOr
            | Kind::ReduceNor
            | Kind::ReduceXor
            | Kind::ReduceXnor
            | Kind::LogNot
            | Kind::Replicate
            | Kind::Part => 1,
            Kind::Cond | Kind::Concat | Kind::IndexedPart => 3,
            _ => 2,
        }
    }
}

struct Case {
    id: usize,
    kind: Kind,
    operands: Vec<Operand>,
    /// Assignment-context width, or `None` for a self-determined expression.
    context: Option<u32>,
    /// A small constant the structural operators need (replication count, select bounds, index).
    extra: u32,
}

impl Case {
    /// The expression text and, when the width is not the default one, the
    /// assignment that fixes the context width.
    fn verilog(&self) -> String {
        let v: Vec<String> = self.operands.iter().map(|o| o.variable()).collect();
        let (a, b) = (v[0].as_str(), v.get(1).map_or("", String::as_str));
        let c = v.get(2).map_or("", String::as_str);
        let expr = match self.kind {
            Kind::Add => format!("({a} + {b})"),
            Kind::Sub => format!("({a} - {b})"),
            Kind::Mul => format!("({a} * {b})"),
            Kind::Div => format!("({a} / {b})"),
            Kind::Rem => format!("({a} % {b})"),
            Kind::Pow => format!("({a} ** {b})"),
            Kind::And => format!("({a} & {b})"),
            Kind::Or => format!("({a} | {b})"),
            Kind::Xor => format!("({a} ^ {b})"),
            Kind::Xnor => format!("({a} ~^ {b})"),
            Kind::Not => format!("(~{a})"),
            Kind::Neg => format!("(-{a})"),
            Kind::ReduceAnd => format!("(&{a})"),
            Kind::ReduceNand => format!("(~&{a})"),
            Kind::ReduceOr => format!("(|{a})"),
            Kind::ReduceNor => format!("(~|{a})"),
            Kind::ReduceXor => format!("(^{a})"),
            Kind::ReduceXnor => format!("(~^{a})"),
            Kind::Shl => format!("({a} << {b})"),
            Kind::Shr => format!("({a} >> {b})"),
            Kind::Sar => format!("({a} >>> {b})"),
            Kind::Eq => format!("({a} == {b})"),
            Kind::Ne => format!("({a} != {b})"),
            Kind::CaseEq => format!("({a} === {b})"),
            Kind::CaseNe => format!("({a} !== {b})"),
            Kind::Lt => format!("({a} < {b})"),
            Kind::Le => format!("({a} <= {b})"),
            Kind::Gt => format!("({a} > {b})"),
            Kind::Ge => format!("({a} >= {b})"),
            Kind::LogAnd => format!("({a} && {b})"),
            Kind::LogOr => format!("({a} || {b})"),
            Kind::LogNot => format!("(!{a})"),
            Kind::Cond => format!("({c} ? {a} : {b})"),
            Kind::Concat => format!("({{{a}, {b}, {c}}})"),
            Kind::Replicate => format!("({{{}{{{a}}}}})", self.extra % 4 + 1),
            Kind::Part => {
                let lsb = self.extra % self.operands[0].width;
                let msb = lsb + self.extra % (self.operands[0].width - lsb);
                format!("({a}[{msb}:{lsb}])")
            }
            Kind::IndexedPart => {
                let len = self.extra % 5 + 1;
                if self.extra & 1 == 0 {
                    format!("({a}[{b}+:{len}])")
                } else {
                    format!("({a}[{b}-:{len}])")
                }
            }
        };
        match self.context {
            Some(w) => format!(
                "r[{}:0] = {expr}; $display(\"%0d %b\", {}, r[{}:0]);",
                w - 1,
                self.id,
                w - 1
            ),
            None => format!("$display(\"%0d %b\", {}, {expr});", self.id),
        }
    }

    /// Evaluate with this crate at the width the language gives the expression.
    fn expected(&self) -> String {
        let ops: Vec<Vec4> = self.operands.iter().map(Operand::vec4).collect();
        // Self-determined operands take no part in the signedness: a shift's
        // amount, a power's exponent and a conditional's condition.
        let signs: Vec<Sign> = self
            .operands
            .iter()
            .enumerate()
            .filter(|(i, _)| match self.kind {
                Kind::Shl | Kind::Shr | Kind::Sar | Kind::Pow => *i == 0,
                Kind::Cond => *i < 2,
                _ => true,
            })
            .map(|(_, o)| o.sign())
            .collect();
        let sign = width::expression_sign(signs.iter().copied());
        let w = |default: u32| self.context.unwrap_or(default);
        let bit = |b: Bit| b.to_string();
        let a = &ops[0];
        let b = ops.get(1).unwrap_or(&ops[0]);
        let c = ops.get(2).unwrap_or(&ops[0]);
        let unary = |default: u32| self.context.unwrap_or(default);
        match self.kind {
            Kind::Add => a
                .add(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Sub => a
                .sub(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Mul => a
                .mul(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Div => a
                .div(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Rem => a
                .rem(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Pow => a
                .pow(b, w(width::power(a.width())), sign, self.operands[1].sign())
                .to_string(),
            Kind::And => a
                .and(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Or => a
                .or(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Xor => a
                .xor(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Xnor => a
                .xnor(b, w(width::binary(a.width(), b.width())), sign)
                .to_string(),
            Kind::Not => a.not(unary(a.width()), sign).to_string(),
            Kind::Neg => a.neg(unary(a.width()), sign).to_string(),
            Kind::ReduceAnd => bit(a.reduce_and()),
            Kind::ReduceNand => bit(a.reduce_nand()),
            Kind::ReduceOr => bit(a.reduce_or()),
            Kind::ReduceNor => bit(a.reduce_nor()),
            Kind::ReduceXor => bit(a.reduce_xor()),
            Kind::ReduceXnor => bit(a.reduce_xnor()),
            Kind::Shl => a.shl(b, w(width::shift(a.width())), sign).to_string(),
            Kind::Shr => a.shr(b, w(width::shift(a.width())), sign).to_string(),
            Kind::Sar => a
                .shr_arithmetic(b, w(width::shift(a.width())), sign)
                .to_string(),
            Kind::Eq => bit(a.eq(b, sign)),
            Kind::Ne => bit(a.ne(b, sign)),
            Kind::CaseEq => bit(a.case_eq(b, sign)),
            Kind::CaseNe => bit(a.case_ne(b, sign)),
            Kind::Lt => bit(a.lt(b, sign)),
            Kind::Le => bit(a.le(b, sign)),
            Kind::Gt => bit(a.gt(b, sign)),
            Kind::Ge => bit(a.ge(b, sign)),
            Kind::LogAnd => bit(a.logical_and(b)),
            Kind::LogOr => bit(a.logical_or(b)),
            Kind::LogNot => bit(a.logical_not()),
            Kind::Cond => {
                Vec4::select(c, a, b, w(width::conditional(a.width(), b.width())), sign).to_string()
            }
            Kind::Concat => Vec4::concat(&[a, b, c]).to_string(),
            Kind::Replicate => a.replicate(self.extra % 4 + 1).to_string(),
            Kind::Part => {
                let lsb = self.extra % a.width();
                let msb = lsb + self.extra % (a.width() - lsb);
                a.part_select(msb, lsb)
                    .map_or(String::new(), |v| v.to_string())
            }
            Kind::IndexedPart => {
                let len = self.extra % 5 + 1;
                a.part_select_indexed(b, self.operands[1].sign(), len, self.extra & 1 == 0)
                    .to_string()
            }
        }
    }
}

fn generate(count: usize, two_state: bool, seed: u64) -> Vec<Case> {
    let mut rng = Rng(seed);
    let mut cases = Vec::new();
    while cases.len() < count {
        let kind = Kind::ALL[rng.below(Kind::ALL.len() as u64) as usize];
        let operands: Vec<Operand> = (0..kind.arity())
            .scan(0usize, |slot, _| {
                let mut operand = Operand::random(&mut rng, two_state);
                operand.slot = *slot;
                *slot += 1;
                Some(operand)
            })
            .collect();
        let extra = rng.below(1_000) as u32;
        // Only context-determined operators take an assignment width; a shift
        // keeps its left operand's width, so a wider context is the same case
        // with the operand extended first, which the narrow and wide operands
        // already cover.
        let context = match kind {
            Kind::Add
            | Kind::Sub
            | Kind::Mul
            | Kind::Div
            | Kind::Rem
            | Kind::Pow
            | Kind::And
            | Kind::Or
            | Kind::Xor
            | Kind::Xnor
            | Kind::Not
            | Kind::Neg
            | Kind::Cond
                if rng.below(2) == 0 =>
            {
                Some(1 + rng.below(RESULT_WIDTH as u64 - 1) as u32)
            }
            _ => None,
        };
        cases.push(Case {
            id: 0,
            kind,
            operands,
            context,
            extra,
        });
    }
    for (id, case) in cases.iter_mut().enumerate() {
        case.id = id;
    }
    cases
}

fn module(cases: &[Case]) -> String {
    let mut decls = String::new();
    for w in WIDTHS {
        for slot in 0..3 {
            decls.push_str(&format!(
                "  reg [{}:0] u{w}_{slot};\n  reg signed [{}:0] s{w}_{slot};\n",
                w - 1,
                w - 1
            ));
        }
    }
    decls.push_str(&format!("  reg [{}:0] r;\n", RESULT_WIDTH - 1));
    let mut body = String::new();
    for case in cases {
        for operand in &case.operands {
            body.push_str(&format!("    {}\n", operand.assignment()));
        }
        body.push_str(&format!("    {}\n", case.verilog()));
    }
    body.push_str("    $finish;\n");
    format!("module top;\n{decls}  initial begin\n{body}  end\nendmodule\n")
}

fn parse_output(text: &str) -> BTreeMap<usize, String> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let id = parts.next()?.parse::<usize>().ok()?;
            Some((id, parts.next()?.to_string()))
        })
        .collect()
}

fn find_tool(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|p| p.is_file())
}

/// `true` when the reference simulator `name` is on `PATH`; otherwise the
/// comparisons against it are dropped. With `IAPYX_REQUIRE_ORACLES` set the
/// test panics instead, since that is where the simulators are guaranteed,
/// and the one found must report the pinned version.
fn have_reference(name: &str, needs: &str) -> bool {
    match find_tool(name) {
        Some(_) => {
            require_pin(name);
            true
        }
        None if env::var_os("IAPYX_REQUIRE_ORACLES").is_some() => {
            panic!("{name} is not on PATH and IAPYX_REQUIRE_ORACLES is set; {needs}")
        }
        None => {
            eprintln!("SKIP: {name} is not on PATH; {needs}");
            false
        }
    }
}

fn version(binary: &PathBuf, arg: &str) -> String {
    Command::new(binary).arg(arg).output().ok().map_or_else(
        || "unknown".to_string(),
        |out| {
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("unknown")
                .trim()
                .to_string()
        },
    )
}

/// The version `tools/oracle/pins.toml` pins for a simulator: the quoted
/// `version` of its section, read as `tools/oracle/oracle` reads the file.
fn pinned_version(name: &str) -> String {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../tools/oracle/pins.toml");
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let mut section = "";
    for line in text.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            section = header.trim_end_matches(']');
        } else if section == name {
            if let Some((key, value)) = line.split_once('=') {
                if key.trim() == "version" {
                    let value = value.trim();
                    return value
                        .strip_prefix('"')
                        .and_then(|quoted| quoted.split('"').next())
                        .unwrap_or(value)
                        .to_owned();
                }
            }
        }
    }
    panic!("{path} pins no version for {name}")
}

/// With `IAPYX_REQUIRE_ORACLES` set, fail unless the simulator on `PATH`
/// reports the version `pins.toml` pins: the same token `tools/oracle/oracle`
/// compares, so a required run never measures another build. Without the
/// variable any version runs and its banner is only printed.
fn require_pin(name: &str) {
    if env::var_os("IAPYX_REQUIRE_ORACLES").is_none() {
        return;
    }
    let flag = if name == "iverilog" {
        "-V"
    } else {
        "--version"
    };
    let label = if name == "iverilog" {
        "Icarus Verilog version "
    } else {
        "Verilator "
    };
    let stdout = Command::new(name)
        .arg(flag)
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let Some(reported) = stdout
        .find(label)
        .and_then(|at| stdout[at + label.len()..].split_whitespace().next())
    else {
        panic!("{name} {flag} prints no version banner: {stdout:?}")
    };
    let pinned = pinned_version(name);
    assert_eq!(
        reported, pinned,
        "{name} on PATH reports {reported}; tools/oracle/pins.toml pins {pinned}. \
         Put the pinned wrappers first on PATH (tools/oracle/README.md)"
    );
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = env::temp_dir().join(format!(
            "iapyx-value-differential-{}-{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create scratch directory");
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // Set IAPYX_DIFF_KEEP=1 to leave the generated sources behind for inspection.
        if env::var_os("IAPYX_DIFF_KEEP").is_none() {
            let _ = fs::remove_dir_all(&self.0);
        } else {
            eprintln!("keeping {}", self.0.display());
        }
    }
}

fn run_iverilog(dir: &Scratch, source: &str) -> String {
    let sv = dir.0.join("top.v");
    fs::write(&sv, source).unwrap();
    let out = Command::new("iverilog")
        .args(["-g2012", "-o"])
        .arg(dir.0.join("top.vvp"))
        .arg(&sv)
        .output()
        .expect("run iverilog");
    assert!(
        out.status.success(),
        "iverilog failed:\n{}\nsource:\n{}",
        String::from_utf8_lossy(&out.stderr),
        source.lines().take(60).collect::<Vec<_>>().join("\n")
    );
    let out = Command::new("vvp")
        .arg("-n")
        .arg(dir.0.join("top.vvp"))
        .output()
        .expect("run vvp");
    assert!(
        out.status.success(),
        "vvp failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn run_verilator(dir: &Scratch, source: &str) -> String {
    let sv = dir.0.join("top.v");
    fs::write(&sv, source).unwrap();
    let exe = dir.0.join("top");
    let out = Command::new("verilator")
        .args([
            "--binary",
            "-Wno-fatal",
            "-Wno-lint",
            "-Wno-style",
            "--Mdir",
        ])
        .arg(dir.0.join("obj_dir"))
        .arg("-o")
        .arg(&exe)
        .arg(&sv)
        .current_dir(&dir.0)
        .output()
        .expect("run verilator");
    assert!(
        out.status.success(),
        "verilator failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(&exe).output().expect("run verilator model");
    assert!(
        out.status.success(),
        "verilator model failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Compare a simulator's output with this crate, returning the mismatches.
fn compare(name: &str, cases: &[Case], output: &str) -> Vec<String> {
    let seen = parse_output(output);
    let mut mismatches = Vec::new();
    for case in cases {
        let expected = case.expected();
        let actual = seen.get(&case.id);
        if actual != Some(&expected) {
            mismatches.push(format!("{name}: case {} {:?} operands {:?} context {:?} extra {}: expected {expected}, got {actual:?}", case.id, case.kind, case.operands.iter().map(|o| (o.width, o.signed, o.bits.iter().rev().map(|b| b.as_char()).collect::<String>())).collect::<Vec<_>>(), case.context, case.extra));
        }
    }
    mismatches
}

#[test]
fn expressions_match_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "the four-state differential run needs Icarus Verilog",
    ) {
        return;
    }
    let cases = generate(1500, false, 0x5eed_0001);
    let dir = Scratch::new("iverilog");
    let output = run_iverilog(&dir, &module(&cases));
    let mismatches = compare("iverilog", &cases, &output);
    let vvp_version = Command::new("vvp")
        .arg("-V")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("")
                .to_string()
        })
        .unwrap_or_default();
    eprintln!("iverilog: {}", version(&PathBuf::from("iverilog"), "-V"));
    eprintln!("vvp: {vvp_version}");
    eprintln!(
        "{} cases checked against Icarus Verilog, {} mismatches",
        cases.len(),
        mismatches.len()
    );
    for m in mismatches.iter().take(20) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against Icarus Verilog",
        mismatches.len()
    );
}

#[test]
fn two_state_expressions_match_both_references() {
    let needs_both = "the two-state differential run compares each case with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog && !have_verilator {
        return;
    }
    // Keep only cases whose expected result is free of x, since a two-state
    // simulator cannot print them.
    let all = generate(1500, true, 0x5eed_0002);
    let cases: Vec<Case> = all
        .into_iter()
        .filter(|c| !c.expected().contains(['x', 'z']))
        .collect();
    let source = module(&cases);
    let mut mismatches = Vec::new();
    let dir = Scratch::new("two-state");
    let mut icarus: Option<BTreeMap<usize, String>> = None;
    if have_iverilog {
        let output = run_iverilog(&dir, &source);
        mismatches.extend(compare("iverilog", &cases, &output));
        icarus = Some(parse_output(&output));
        eprintln!("iverilog: {}", version(&PathBuf::from("iverilog"), "-V"));
    }
    if have_verilator {
        let output = run_verilator(&dir, &source);
        mismatches.extend(compare("verilator", &cases, &output));
        eprintln!(
            "verilator: {}",
            version(&PathBuf::from("verilator"), "--version")
        );
        if let Some(icarus) = &icarus {
            let seen = parse_output(&output);
            let disagreements: Vec<String> = cases
                .iter()
                .filter_map(|c| {
                    let (i, v) = (icarus.get(&c.id)?, seen.get(&c.id)?);
                    (i != v)
                        .then(|| format!("case {} {:?}: iverilog {i}, verilator {v}", c.id, c.kind))
                })
                .collect();
            eprintln!(
                "{} cases checked against both references, {} reference disagreements",
                cases.len(),
                disagreements.len()
            );
            for d in disagreements.iter().take(10) {
                eprintln!("{d}");
            }
        }
    }
    eprintln!(
        "{} two-state cases, {} mismatches",
        cases.len(),
        mismatches.len()
    );
    for m in mismatches.iter().take(20) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} mismatches against the two-state references",
        mismatches.len()
    );
}

/// One net driven by two continuous assignments with explicit strengths.
struct StrengthCase {
    drive_a: Drive,
    drive_b: Drive,
    /// Most significant first, as Verilog writes them.
    bits_a: Vec<Bit>,
    bits_b: Vec<Bit>,
}

/// Every pair of continuous-assignment drivers Verilog can write: each is one
/// of the 24 `(strength1, strength0)` pairs over highz, weak, pull, strong and
/// supply, less the pair that drives nothing, driving one of `0`, `1`, `x`, `z`.
/// The charge strengths belong to `trireg` nets and are not legal here. The 16
/// value pairs of a strength pair share two 8-bit wires.
fn all_strength_cases() -> Vec<StrengthCase> {
    const LEVELS: [Strength; 5] = [
        Strength::HighZ,
        Strength::Weak,
        Strength::Pull,
        Strength::Strong,
        Strength::Supply,
    ];
    const VALUES: [Bit; 4] = [Bit::Zero, Bit::One, Bit::X, Bit::Z];
    let drives: Vec<Drive> = LEVELS
        .iter()
        .flat_map(|s1| LEVELS.iter().map(move |s0| Drive::new(*s0, *s1)))
        .filter(|d| *d != Drive::new(Strength::HighZ, Strength::HighZ))
        .collect();
    let mut cases = Vec::new();
    for drive_a in &drives {
        for drive_b in &drives {
            for half in 0..2 {
                let bits_a: Vec<Bit> = (0..8).map(|k| VALUES[(8 * half + k) / 4]).collect();
                let bits_b: Vec<Bit> = (0..8).map(|k| VALUES[(8 * half + k) % 4]).collect();
                cases.push(StrengthCase {
                    drive_a: *drive_a,
                    drive_b: *drive_b,
                    bits_a,
                    bits_b,
                });
            }
        }
    }
    cases
}

/// Whether a driver drives nothing for a bit: its value is `z`, or falls on a
/// highz side.
fn drives_nothing(bit: Bit, drive: Drive) -> bool {
    let (s0, s1) = drive.sides(bit);
    s0 == Strength::HighZ && s1 == Strength::HighZ
}

/// Whether a driver's bit is an ambiguous strength (IEEE 1364-2005 §7.10.4):
/// `x` under two different side strengths.
fn ambiguous_driver(bit: Bit, drive: Drive) -> bool {
    bit == Bit::X && drive.strength0 != drive.strength1
}

fn strength_module(cases: &[StrengthCase]) -> String {
    let mut decls = String::new();
    let mut setup = String::new();
    let mut body = String::new();
    for (id, case) in cases.iter().enumerate() {
        let width = case.bits_a.len();
        let digits = |bits: &[Bit]| -> String { bits.iter().map(|b| b.as_char()).collect() };
        decls.push_str(&format!(
            "  wire [{}:0] w{id};\n  reg [{}:0] a{id}, b{id};\n  assign ({}1, {}0) w{id} = a{id};\n  assign ({}1, {}0) w{id} = b{id};\n",
            width - 1,
            width - 1,
            case.drive_a.strength1.as_str(),
            case.drive_a.strength0.as_str(),
            case.drive_b.strength1.as_str(),
            case.drive_b.strength0.as_str()
        ));
        setup.push_str(&format!(
            "    a{id} = {width}'b{}; b{id} = {width}'b{};\n",
            digits(&case.bits_a),
            digits(&case.bits_b)
        ));
        body.push_str(&format!("    $display(\"%0d %b\", {id}, w{id});\n"));
    }
    format!("module top;\n{decls}  initial begin\n{setup}    #1;\n{body}    $finish;\n  end\nendmodule\n")
}

fn strength_expected(case: &StrengthCase) -> String {
    let (a, b) = (Vec4::from_bits(&case.bits_a), Vec4::from_bits(&case.bits_b));
    resolve(&[
        Driver {
            drive: case.drive_a,
            value: &a,
        },
        Driver {
            drive: case.drive_b,
            value: &b,
        },
    ])
    .value
    .to_string()
}

fn strength_mismatches(name: &str, cases: &[StrengthCase], output: &str) -> Vec<String> {
    let seen = parse_output(output);
    cases
        .iter()
        .enumerate()
        .filter_map(|(id, case)| {
            let want = strength_expected(case);
            let got = seen.get(&id);
            (got != Some(&want)).then(|| {
                format!(
                    "{name}: ({}, {}) {} and ({}, {}) {}: expected {want}, got {got:?}",
                    case.drive_a.strength1.as_str(),
                    case.drive_a.strength0.as_str(),
                    case.bits_a.iter().map(|b| b.as_char()).collect::<String>(),
                    case.drive_b.strength1.as_str(),
                    case.drive_b.strength0.as_str(),
                    case.bits_b.iter().map(|b| b.as_char()).collect::<String>()
                )
            })
        })
        .collect()
}

/// Net resolution with strengths, checked against Icarus: every pair of
/// continuous-assignment drivers, 9216 bits in all, including the ambiguous
/// strengths of IEEE 1364-2005 §7.10.4, a driver whose `x` has two different
/// side strengths. Two drivers only: Icarus resolves three or more drivers
/// with ambiguous strengths in source order (see the "Differential record"
/// section of `iapyx-value/README.md`), so it is no oracle for those.
#[test]
fn strength_resolution_matches_icarus_verilog() {
    if !have_reference(
        "iverilog",
        "the strength differential run needs Icarus Verilog",
    ) {
        return;
    }
    let cases = all_strength_cases();
    let (mut bits, mut ambiguous, mut undriven) = (0, 0, 0);
    for case in &cases {
        for (a, b) in case.bits_a.iter().zip(&case.bits_b) {
            bits += 1;
            ambiguous += usize::from(
                ambiguous_driver(*a, case.drive_a) || ambiguous_driver(*b, case.drive_b),
            );
            undriven +=
                usize::from(drives_nothing(*a, case.drive_a) || drives_nothing(*b, case.drive_b));
        }
    }
    let dir = Scratch::new("strength");
    let output = run_iverilog(&dir, &strength_module(&cases));
    let mismatches = strength_mismatches("iverilog", &cases, &output);
    eprintln!("iverilog: {}", version(&PathBuf::from("iverilog"), "-V"));
    eprintln!(
        "{bits} strength bits on {} wires checked against Icarus Verilog, {ambiguous} with an ambiguous-strength driver, {undriven} with a driver that drives nothing: {} mismatches",
        cases.len(),
        mismatches.len()
    );
    for m in mismatches.iter().take(10) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} strength mismatches against Icarus Verilog",
        mismatches.len()
    );
}

/// Verilator is two-state and models strength only partly. 5.054 accepts a
/// drive strength whose two sides are equal and resolves known values by
/// strength; it also accepts an unequal pair such as `(strong1, weak0)` when
/// the values are decided, but rejects it when a driver's value is `x`,
/// rejects every `highz` strength, and gives `1` where the standard gives `x`
/// on a tie. This case set is kept to decided pairs with equal sides, and the
/// ambiguous strengths are checked against Icarus alone.
///
/// 5.054 is the version `tools/oracle/pins.toml` pins. A run under
/// `IAPYX_REQUIRE_ORACLES` fails unless the Verilator on `PATH` reports it;
/// without the variable the run takes whatever Verilator is there and only
/// prints its version, so only a required run measures the build described
/// here.
#[test]
fn strength_resolution_matches_verilator() {
    if !have_reference(
        "verilator",
        "the decided strength cases are compared with Verilator",
    ) {
        return;
    }
    const LEVELS: [Strength; 4] = [
        Strength::Weak,
        Strength::Pull,
        Strength::Strong,
        Strength::Supply,
    ];
    let mut cases = Vec::new();
    for s1 in LEVELS {
        for s2 in LEVELS {
            for va in [Bit::Zero, Bit::One] {
                for vb in [Bit::Zero, Bit::One] {
                    let case = StrengthCase {
                        drive_a: Drive::new(s1, s1),
                        drive_b: Drive::new(s2, s2),
                        bits_a: vec![va],
                        bits_b: vec![vb],
                    };
                    if !strength_expected(&case).contains(['x', 'z']) {
                        cases.push(case);
                    }
                }
            }
        }
    }
    let dir = Scratch::new("strength-verilator");
    let output = run_verilator(&dir, &strength_module(&cases));
    let mismatches = strength_mismatches("verilator", &cases, &output);
    eprintln!(
        "verilator: {}",
        version(&PathBuf::from("verilator"), "--version")
    );
    eprintln!(
        "{} decided strength cases checked against Verilator, {} mismatches",
        cases.len(),
        mismatches.len()
    );
    for m in mismatches.iter().take(10) {
        eprintln!("{m}");
    }
    assert!(
        mismatches.is_empty(),
        "{} strength mismatches against Verilator",
        mismatches.len()
    );
}

/// An operand holding `value` (two-state) at `width` bits.
fn operand(width: u32, signed: bool, value: u128, slot: usize) -> Operand {
    let bits = (0..width)
        .map(|i| {
            if (value >> i) & 1 == 1 {
                Bit::One
            } else {
                Bit::Zero
            }
        })
        .collect();
    Operand {
        width,
        signed,
        bits,
        slot,
    }
}

/// Directed corners the random generator reaches too rarely: an exponent
/// wider than the base with a set bit above the base width (an even base is
/// the only kind that shows it), and a descending indexed select that
/// crosses bit 0.
fn directed_cases() -> Vec<Case> {
    let mut cases = Vec::new();
    let mut push = |kind: Kind, operands: Vec<Operand>, context: Option<u32>, extra: u32| {
        cases.push(Case {
            id: cases.len(),
            kind,
            operands,
            context,
            extra,
        });
    };
    for (base, exp_width, exp) in [
        (2u128, 32, 256u128),
        (6, 32, 1024),
        (2, 65, 512),
        (4, 17, 1 << 16),
        (2, 40, 1 << 39),
        (3, 32, 256),
        (2, 3, 7),
    ] {
        for context in [None, Some(8)] {
            push(
                Kind::Pow,
                vec![
                    operand(8, false, base, 0),
                    operand(exp_width, false, exp, 1),
                ],
                context,
                0,
            );
        }
    }
    // v = 8'b1010_1100; `extra` odd selects `-:`, and `% 5 + 1` is the length.
    for (b, extra) in [(2u128, 9u32), (2, 7), (0, 9), (1, 3), (4, 9), (3, 9)] {
        push(
            Kind::IndexedPart,
            vec![
                operand(8, false, 0b1010_1100, 0),
                operand(3, false, b, 1),
                operand(1, false, 0, 2),
            ],
            None,
            extra,
        );
    }
    // A negative signed base: positions below bit 0 read `x`, the rest is selected
    // (IEEE 1364-2005 §5.2.1). Bases `-1 ..= -(len-1)`, `-len` and beyond, `+:` and `-:`.
    for (base, extra) in [
        (0b1111u128, 8u32), // [-1 +: 4]
        (0b1101, 8),        // [-3 +: 4]
        (0b1100, 8),        // [-4 +: 4]: wholly below bit 0
        (0b1111, 4),        // [-1 +: 5]
        (0b1011, 4),        // [-5 +: 5]
        (0b1000, 4),        // [-8 +: 5]
        (0b1111, 9),        // [-1 -: 2]: wholly below bit 0
    ] {
        push(
            Kind::IndexedPart,
            vec![
                operand(8, false, 0b1010_1100, 0),
                operand(4, true, base, 1),
                operand(1, false, 0, 2),
            ],
            None,
            extra,
        );
    }
    cases
}

#[test]
fn directed_corners_match_both_references() {
    let needs_both = "the directed corners are compared with both references";
    let have_iverilog = have_reference("iverilog", needs_both);
    let have_verilator = have_reference("verilator", needs_both);
    if !have_iverilog && !have_verilator {
        return;
    }
    let cases = directed_cases();
    let dir = Scratch::new("directed");
    let mut mismatches = Vec::new();
    if have_iverilog {
        let output = run_iverilog(&dir, &module(&cases));
        mismatches.extend(compare("iverilog", &cases, &output));
    }
    if have_verilator {
        // A two-state simulator cannot print x, so only the cases whose result has none.
        let known: Vec<Case> = directed_cases()
            .into_iter()
            .filter(|c| !c.expected().contains(['x', 'z']))
            .collect();
        let output = run_verilator(&dir, &module(&known));
        mismatches.extend(compare("verilator", &known, &output));
    }
    for m in &mismatches {
        eprintln!("{m}");
    }
    assert!(mismatches.is_empty(), "{} mismatches", mismatches.len());
}
