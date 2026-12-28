//! `$test$plusargs` and `$value$plusargs` (IEEE 1800-2017 §21.6): the cases
//! of `iapyx::plusargs`, and their differential test against Icarus Verilog
//! and Verilator.
//!
//! Every case reads one ordered argument list. Its expected result is what
//! iapyx must give, and both references receive the same arguments. Where a
//! reference differs, the case records what that reference gives instead, or
//! that it cannot run the case; a record that equals iapyx's result fails.
//! Verilator holds two states, so without a record its expected bits are
//! iapyx's with `x` and `z` read as 0.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use iapyx::plusargs::{self, Problem};
use iapyx::scan::{Destination, Value};
use iapyx_value::{Sign, Vec4};
use scratch::Scratch;

/// The arguments of every run, in order. The last has no `+`.
const ARGUMENTS: &[&str] = &[
    "+testlong",
    "+num=10",
    "+num=20",
    "+neg=-5",
    "+plus=+7",
    "+sep=1_0",
    "+lead=_10",
    "+oct=17",
    "+bin=101",
    "+hex=aF",
    "+unk=x1z",
    "+lone=z",
    "+quest=?",
    "+mixed=1q",
    "+real=2.5",
    "+minus=-2.5",
    "+exp=25e-1",
    "+inf=inf",
    "+nan=nan",
    "+part=1.5abc",
    "+grouped=1_000.5",
    "+space= 12",
    "+str=two words",
    "+wide=123",
    "+big=123456789012345678901234567890",
    "+sign=-",
    "+empty=",
    "+empty=49",
    "+emptystr=",
    "+pc%=4",
    "bare=1",
];

#[derive(Clone, Copy)]
enum Kind {
    /// `reg [n-1:0]`.
    Bits(u32),
    /// `int`, which holds two states.
    Int,
    Real,
    Str,
}

/// What a call returns and the destination holds after it. `Kept` is the
/// preload: `5a` repeated, 1.25 or `keep`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    Kept,
    Num(u128),
    Bin(&'static str),
    Real(f64),
    Nan,
    Str(&'static str),
}

#[derive(Clone, Copy)]
enum Reference {
    Same,
    Gives(bool, Held),
    /// The reference aborts or refuses the call, for this reason.
    Cannot(&'static str),
}

struct Case {
    user_string: &'static str,
    kind: Kind,
    found: bool,
    held: Held,
    problem: Option<Problem>,
    icarus: Reference,
    verilator: Reference,
}

fn case(user_string: &'static str, kind: Kind, held: Held) -> Case {
    Case {
        user_string,
        kind,
        found: true,
        held,
        problem: None,
        icarus: Reference::Same,
        verilator: Reference::Same,
    }
}

/// A call that returns 0 and leaves its destination (§21.6).
fn miss(user_string: &'static str, kind: Kind) -> Case {
    Case {
        found: false,
        ..case(user_string, kind, Held::Kept)
    }
}

impl Case {
    fn problem(mut self, problem: Problem) -> Case {
        self.problem = Some(problem);
        self
    }

    fn icarus(mut self, found: bool, held: Held) -> Case {
        self.icarus = Reference::Gives(found, held);
        self
    }

    fn verilator(mut self, found: bool, held: Held) -> Case {
        self.verilator = Reference::Gives(found, held);
        self
    }

    fn icarus_cannot(mut self, why: &'static str) -> Case {
        self.icarus = Reference::Cannot(why);
        self
    }
}

fn cases() -> Vec<Case> {
    use Held::{Bin, Kept, Nan, Num, Real, Str};
    use Kind::{Bits, Int};
    use Problem::{BadFormat, IllegalCharacters, Incompatible, TrailingText};
    let kind_real = Kind::Real;
    let kind_str = Kind::Str;
    vec![
        // §21.6: the first match in the order given; a miss changes nothing.
        case("num=%d", Int, Num(10)),
        miss("absent=%d", Int),
        miss("Num=%d", Int),
        miss("bare=%d", Int),
        // §21.6: every conversion, uppercase and leading-zero forms included.
        case("num=%D", Int, Num(10)),
        case("num=%0d", Int, Num(10)),
        case("num=%00d", Int, Num(10)).icarus_cannot("aborts on two zeros"),
        case("oct=%o", Bits(8), Num(0o17)),
        case("oct=%0O", Bits(8), Num(0o17)),
        case("hex=%h", Bits(8), Num(0xaf)),
        case("hex=%H", Bits(8), Num(0xaf)),
        case("hex=%0H", Bits(8), Num(0xaf)),
        case("hex=%x", Bits(8), Num(0xaf)),
        case("hex=%X", Bits(8), Num(0xaf)),
        case("bin=%b", Bits(8), Num(5)),
        case("bin=%0B", Bits(8), Num(5)),
        case("real=%e", kind_real, Real(2.5)),
        case("real=%f", kind_real, Real(2.5)),
        case("real=%g", kind_real, Real(2.5)),
        case("exp=%E", kind_real, Real(2.5)),
        case("exp=%0F", kind_real, Real(2.5)),
        case("exp=%G", kind_real, Real(2.5)),
        case("inf=%e", kind_real, Real(f64::INFINITY)),
        case("nan=%g", kind_real, Nan),
        case("str=%s", kind_str, Str("two words")),
        case("str=%0S", kind_str, Str("two words")),
        // Right-justified, the leftmost bytes dropped (§5.9).
        case("str=%s", Bits(32), Num(0x6f72_6473)),
        // §6.12.1: conversions between real and integral destinations.
        case("num=%d", kind_real, Real(10.0)).verilator(true, Real(4.9e-323)),
        case("neg=%d", kind_real, Real(-5.0))
            .verilator(true, Real(f64::from_bits(0xffff_ffff_ffff_fffb))),
        case("minus=%f", Int, Num(0xffff_fffd)).verilator(true, Num(0)),
        case("real=%g", Int, Num(3)).verilator(true, Num(0)),
        case("unk=%h", Int, Num(0x10)).icarus(true, Bin("xxxxxxxxxxxxxxxxxxxxxxxx0001zzzz")),
        // Incompatible conversions leave the preloaded destination alone.
        case("num=%d", kind_str, Kept)
            .problem(Incompatible)
            .icarus_cannot("aborts on numeric conversion into a string")
            .verilator(true, Str("10")),
        case("real=%f", kind_str, Kept)
            .problem(Incompatible)
            .icarus_cannot("aborts on numeric conversion into a string")
            .verilator(true, Str("2.5")),
        case("str=%s", kind_real, Kept)
            .problem(Incompatible)
            .icarus_cannot("aborts on string conversion into a real")
            .verilator(true, Real(f64::from_bits(u64::from_be_bytes(*b"wo words")))),
        // §21.6: a negative value is wider than any variable.
        case("neg=%d", Bits(16), Num(0xfffb)),
        case("neg=%h", Bits(16), Num(0xfffb)).verilator(true, Num(5)),
        case("plus=%d", Bits(8), Num(7)).icarus(true, Bin("xxxxxxxx")),
        case("sep=%d", Bits(8), Num(10)),
        case("sep=%h", Bits(8), Num(0x10)),
        // §5.7.1: `_` does not start a number.
        case("lead=%d", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .verilator(true, Num(10)),
        // §21.6: truncation to the variable.
        case("wide=%h", Bits(8), Num(0x23)),
        case("big=%d", Bits(64), Num(0xc373_e0ee_4e3f_0ad2))
            .verilator(true, Num(0x7fff_ffff_ffff_ffff)),
        case("big=%h", Bits(64), Num(0x5678_9012_3456_7890)),
        // §5.7.1: `x`, `z` and `?` digits in a four-state destination.
        case("unk=%h", Bits(16), Bin("xxxxxxxx0001zzzz")),
        case("lone=%d", Bits(8), Bin("zzzzzzzz")),
        case("lone=%h", Bits(8), Bin("zzzzzzzz")),
        case("quest=%d", Bits(8), Bin("zzzzzzzz")).icarus(true, Bin("xxxxxxxx")),
        // §21.6: an illegal character makes the whole value 'bx.
        case("mixed=%h", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .verilator(true, Bin("00000001")),
        case("mixed=%d", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .verilator(true, Num(1)),
        case("mixed=%o", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .verilator(true, Num(1)),
        case("mixed=%b", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .verilator(true, Num(1)),
        case("mixed=%h", Int, Num(0))
            .problem(IllegalCharacters)
            .icarus(true, Bin("xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"))
            .verilator(true, Num(1)),
        case("part=%f", kind_real, Real(0.0))
            .problem(IllegalCharacters)
            .icarus(true, Real(1.5))
            .verilator(true, Real(1.5)),
        case("grouped=%f", kind_real, Real(0.0))
            .problem(IllegalCharacters)
            .icarus(true, Real(1.0))
            .verilator(true, Real(1.0)),
        case("space=%d", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .verilator(true, Num(12)),
        case("space=%f", kind_real, Real(12.0)),
        case("sign=%d", Bits(8), Bin("xxxxxxxx"))
            .problem(IllegalCharacters)
            .icarus(true, Num(0)),
        // §21.6: nothing remaining is zero or the empty string.
        case("empty=%d", Int, Num(0)),
        case("empty=%h", Bits(8), Num(0)).icarus(true, Bin("xxxxxxxx")),
        case("empty=%f", kind_real, Real(0.0)),
        case("emptystr=%s", kind_str, Str("")),
        // The format string.
        case("num=%d tail", Int, Num(10)).problem(TrailingText),
        case("pc%%=%d", Int, Num(4)).icarus_cannot("aborts on `%%`"),
        miss("num=%5d", Int)
            .problem(BadFormat)
            .icarus_cannot("aborts on a width"),
        miss("num=", Int)
            .problem(BadFormat)
            .icarus_cannot("aborts without a conversion"),
        miss("num=%c", Int)
            .problem(BadFormat)
            .icarus_cannot("aborts on `%c`"),
    ]
}

/// `$test$plusargs` strings and what each returns (§21.6).
const TESTS: &[(&str, bool)] = &[
    ("tes", true),
    ("testlong", true),
    ("testlonger", false),
    ("Test", false),
    ("num=", true),
    ("+num", false),
    ("bare", false),
    ("", true),
];

impl Kind {
    fn destination(self) -> Destination {
        match self {
            Kind::Bits(width) => Destination::Integral {
                width,
                sign: Sign::Unsigned,
                two_state: false,
            },
            Kind::Int => Destination::Integral {
                width: 32,
                sign: Sign::Signed,
                two_state: true,
            },
            Kind::Real => Destination::Real,
            Kind::Str => Destination::String,
        }
    }
}

/// The text a testbench prints for a destination of `kind` holding `held`.
fn printed(kind: Kind, held: Held) -> String {
    let width = match kind {
        Kind::Bits(width) => width,
        Kind::Int => 32,
        Kind::Real => {
            let value = match held {
                Held::Real(value) => value,
                Held::Nan => return "NaN".to_owned(),
                Held::Kept => 1.25,
                other => panic!("{other:?} in a real"),
            };
            return format!("{:016x}", value.to_bits());
        }
        Kind::Str => {
            return match held {
                Held::Str(text) => format!("[{text}]"),
                Held::Kept => "[keep]".to_owned(),
                other => panic!("{other:?} in a string"),
            };
        }
    };
    match held {
        Held::Kept => (0..width)
            .rev()
            .map(|bit| if 0x5a >> (bit % 8) & 1 == 1 { '1' } else { '0' })
            .collect(),
        Held::Num(value) => format!("{:0w$b}", value, w = width as usize),
        Held::Bin(bits) => bits.to_owned(),
        other => panic!("{other:?} in an integral"),
    }
}

/// A parsed NaN can have any payload. Other reals compare as raw bits.
fn matches_printed(got: &str, expected: &str) -> bool {
    got == expected
        || (expected == "NaN"
            && u64::from_str_radix(got, 16).is_ok_and(|bits| f64::from_bits(bits).is_nan()))
}

fn arguments() -> Vec<Vec<u8>> {
    ARGUMENTS.iter().map(|a| a.as_bytes().to_vec()).collect()
}

/// §21.6: the value and the return of each case, in a destination preloaded
/// as the testbench preloads it.
#[test]
fn each_case_returns_and_assigns_what_the_clause_says() {
    let arguments = arguments();
    for case in cases() {
        let out = plusargs::value(
            &arguments,
            case.user_string.as_bytes(),
            case.kind.destination(),
        );
        let name = case.user_string;
        assert_eq!(out.found, case.found, "{name}");
        assert_eq!(out.problem, case.problem, "{name}");
        if matches!(case.held, Held::Kept) {
            assert_eq!(out.value, None, "{name}");
            continue;
        }
        let expected = printed(case.kind, case.held);
        let value = out
            .value
            .unwrap_or_else(|| panic!("{name}: expected an assignment"));
        let got = match value {
            Value::Bits(bits) => {
                assert_eq!(bits, Vec4::parse(&expected).expect("digits"), "{name}");
                continue;
            }
            Value::Real(value) => format!("{:016x}", value.to_bits()),
            Value::Str(text) => format!("[{}]", String::from_utf8_lossy(&text)),
        };
        assert!(
            matches_printed(&got, &expected),
            "{name}: expected {expected}, got {got}"
        );
    }
}

/// §21.6: a prefix of an argument that starts with `+`, case included.
#[test]
fn test_plusargs_matches_a_prefix() {
    let arguments = arguments();
    for &(string, found) in TESTS {
        assert_eq!(
            plusargs::test(&arguments, string.as_bytes()),
            found,
            "{string:?}"
        );
    }
}

/// §21.6: the leading NULs of an integral variable are not part of a string.
#[test]
fn leading_nuls_and_malformed_formats() {
    let arguments = arguments();
    assert!(plusargs::test(&arguments, b"\0\0tes"));
    let padded = plusargs::value(&arguments, b"\0num=%d", Kind::Int.destination());
    assert_eq!(padded.value, Some(Value::Bits(Vec4::from_u64(32, 10))));
    for user_string in ["", "%", "num=%", "num=%0", "num=%0%", "num=%t"] {
        let out = plusargs::value(&arguments, user_string.as_bytes(), Destination::Real);
        assert!(!out.found, "{user_string}");
        assert_eq!(out.problem, Some(Problem::BadFormat), "{user_string}");
    }
    let none: [&[u8]; 0] = [];
    assert!(!plusargs::test(&none, b""));
}

/// The testbench that runs the cases `indices` of `table`, and the
/// `$test$plusargs` strings.
fn module(table: &[Case], indices: &[usize]) -> String {
    let mut declarations = String::new();
    let mut body = String::new();
    for &i in indices {
        let case = &table[i];
        let (declaration, preload, format, shown) = match case.kind {
            Kind::Bits(width) => (
                format!("reg [{}:0] v{i};", width - 1),
                format!("v{i} = {{{}{{8'h5a}}}};", width.div_ceil(8)),
                "%b",
                format!("v{i}"),
            ),
            Kind::Int => (
                format!("int v{i};"),
                format!("v{i} = {{4{{8'h5a}}}};"),
                "%b",
                format!("v{i}"),
            ),
            Kind::Real => (
                format!("real v{i};"),
                format!("v{i} = 1.25;"),
                "%h",
                format!("$realtobits(v{i})"),
            ),
            Kind::Str => (
                format!("string v{i};"),
                format!("v{i} = \"keep\";"),
                "[%s]",
                format!("v{i}"),
            ),
        };
        declarations.push_str(&format!("  {declaration}\n"));
        // `%` is doubled only for `$display`; the call takes the string as is.
        body.push_str(&format!(
            "    {preload}\n    r = $value$plusargs(\"{}\", v{i});\n    \
             $display(\"R {i} %0d {format}\", r != 0, {shown});\n",
            case.user_string
        ));
    }
    for (i, (string, _)) in TESTS.iter().enumerate() {
        body.push_str(&format!(
            "    $display(\"T {i} %0d\", $test$plusargs(\"{string}\") != 0);\n"
        ));
    }
    format!(
        "module top;\n  integer r;\n{declarations}  initial begin\n{body}    $finish;\n  end\nendmodule\n"
    )
}

/// Builds `source` with `simulator` and runs it with [`ARGUMENTS`].
fn run(simulator: &str, dir: &Path, source: &str) -> String {
    let file = dir.join(format!("{simulator}.sv"));
    fs::write(&file, source).expect("the source");
    let succeed = |command: &mut Command| {
        let out = command.current_dir(dir).output().expect("run a reference");
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{simulator} failed:\n{text}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    if simulator == "iverilog" {
        let program = dir.join("icarus.vvp");
        succeed(
            Command::new("iverilog")
                .args(["-g2012", "-o"])
                .arg(&program)
                .arg(&file),
        );
        succeed(Command::new("vvp").arg("-n").arg(&program).args(ARGUMENTS))
    } else {
        let objects = dir.join("obj");
        succeed(
            Command::new("verilator")
                .args(["--binary", "-j", "2", "-Wno-fatal", "-Wno-lint"])
                .args(["-Wno-style", "--Mdir"])
                .arg(&objects)
                .args(["-o", "model"])
                .arg(&file),
        );
        succeed(Command::new(objects.join("model")).args(ARGUMENTS))
    }
}

#[test]
fn the_references_agree_except_where_recorded() {
    let table = cases();
    let work = Scratch::new("iapyx-plusargs", "differential");
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let icarus = simulator == "iverilog";
        let record = |case: &Case| if icarus { case.icarus } else { case.verilator };
        let runs: Vec<usize> = (0..table.len())
            .filter(|&i| match record(&table[i]) {
                Reference::Cannot(why) => {
                    eprintln!("{simulator} leaves out `{}`: {why}", table[i].user_string);
                    false
                }
                _ => true,
            })
            .collect();
        let stdout = run(simulator, work.path(), &module(&table, &runs));
        let lines: BTreeMap<(&str, usize), &str> = stdout
            .lines()
            .filter_map(|line| {
                let (tag, rest) = line.split_once(' ')?;
                let (index, rest) = rest.split_once(' ')?;
                Some(((tag, index.parse().ok()?), rest))
            })
            .collect();
        for &i in &runs {
            let case = &table[i];
            let iapyx = printed(case.kind, case.held);
            // Two states read `x` and `z` as 0.
            let two_state = match case.kind {
                Kind::Bits(_) if !icarus => iapyx.replace(['x', 'z'], "0"),
                _ => iapyx,
            };
            let (found, expected) = match record(case) {
                Reference::Gives(found, held) => {
                    let text = printed(case.kind, held);
                    if found == case.found && matches_printed(&text, &two_state) {
                        failures.push(format!(
                            "{simulator} `{}`: the record excuses nothing",
                            case.user_string
                        ));
                    }
                    (found, text)
                }
                _ => (case.found, two_state),
            };
            let expected_return = if found { "1" } else { "0" };
            let got = lines.get(&("R", i)).copied().unwrap_or("nothing");
            if !got.split_once(' ').is_some_and(|(returned, held)| {
                returned == expected_return && matches_printed(held, &expected)
            }) {
                failures.push(format!(
                    "{simulator} `{}`: expected {expected_return} {expected}, printed {got}",
                    case.user_string
                ));
            }
        }
        for (i, &(string, found)) in TESTS.iter().enumerate() {
            let expected = if found { "1" } else { "0" };
            let got = lines.get(&("T", i)).copied().unwrap_or("nothing");
            if got != expected {
                failures.push(format!(
                    "{simulator} $test$plusargs({string:?}): expected {expected}, printed {got}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
