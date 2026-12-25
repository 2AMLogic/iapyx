//! The case table: each call as Verilog writes it and as the formatter takes
//! it. The unit test reads nothing from it; the differential test runs it
//! through both references.

use iapyx::format::{Argument, Base, TimeFormat};
use iapyx_value::{Bit, Sign, Strength, Vec4};

/// The widths the value matrix runs at.
pub const WIDTHS: [u32; 9] = [1, 3, 4, 32, 33, 64, 65, 128, 8];

/// One argument, as source text and as a value.
#[derive(Clone)]
pub struct Operand {
    pub source: String,
    pub value: Argument,
}

#[derive(Clone)]
pub struct Call {
    pub base: Base,
    pub operands: Vec<Operand>,
    /// The `$timeformat` state in force.
    pub time_format: Option<TimeFormat>,
}

impl Call {
    pub fn task(&self) -> &'static str {
        match self.base {
            Base::Decimal => "$display",
            Base::Binary => "$displayb",
            Base::Octal => "$displayo",
            Base::Hex => "$displayh",
        }
    }

    pub fn source(&self) -> String {
        let operands: Vec<&str> = self.operands.iter().map(|o| o.source.as_str()).collect();
        format!("{}({});", self.task(), operands.join(","))
    }
}

/// A string literal, `text` being what stands between the quotes.
pub fn lit(text: &str) -> Operand {
    Operand {
        source: format!("\"{text}\""),
        value: Argument::Literal(iapyx_syntax::string::unescape(&format!("\"{text}\"")).bytes),
    }
}

/// A sized binary constant; `bits` is most significant first.
pub fn bin(bits: &str, sign: Sign) -> Operand {
    let mark = if sign == Sign::Signed { "s" } else { "" };
    Operand {
        source: format!("{}'{mark}b{bits}", bits.len()),
        value: Argument::Vector(Vec4::parse(bits).expect("binary digits"), sign),
    }
}

fn byte(value: u8) -> Operand {
    bin(&format!("{value:08b}"), Sign::Unsigned)
}

fn signed(width: usize, value: i64) -> Operand {
    let bits = format!("{:064b}", value as u64);
    bin(&bits[64 - width..], Sign::Signed)
}

fn real(source: &str) -> Operand {
    Operand {
        source: source.to_owned(),
        value: Argument::Real(source.parse().expect("a real")),
    }
}

fn operand(source: &str, value: Argument) -> Operand {
    Operand {
        source: source.to_owned(),
        value,
    }
}

fn empty() -> Operand {
    operand("", Argument::Empty)
}

/// The two-state, partly unknown, all-`x` and all-`z` values of a width.
pub fn values(width: u32) -> Vec<String> {
    let width = width as usize;
    let pattern = |alphabet: &str, start: usize| -> String {
        alphabet.chars().cycle().skip(start).take(width).collect()
    };
    let mut all = vec![
        // Two-state, with the top bit set and clear.
        pattern("1101001110001011", 0),
        pattern("0010110001110100", 0),
        "1".repeat(width),
        "0".repeat(width),
        // Partly unknown: x among knowns, z among knowns, both.
        pattern("x10", 0),
        pattern("z01", 0),
        pattern("zx1", 0),
        pattern("0000xxxxzzzz1111", 0),
        "x".repeat(width),
        "z".repeat(width),
    ];
    all.sort();
    all.dedup();
    all
}

/// One call of one format over one operand, for every width, value and
/// signedness.
fn matrix(calls: &mut Vec<Call>) {
    for width in WIDTHS {
        for bits in values(width) {
            for sign in [Sign::Unsigned, Sign::Signed] {
                let value = bin(&bits, sign);
                for conversions in [
                    ["%d", "%0d"],
                    ["%h", "%0h"],
                    ["%o", "%0o"],
                    ["%b", "%0b"],
                    ["%s", "%0s"],
                    ["%c", "%t"],
                    ["%e", "%g"],
                    ["%f", "%0t"],
                ] {
                    let format = format!("[{}][{}]", conversions[0], conversions[1]);
                    calls.push(call(vec![lit(&format), value.clone(), value.clone()]));
                }
                // The default format of the four tasks.
                for base in [Base::Decimal, Base::Binary, Base::Octal, Base::Hex] {
                    let mut plain = call(vec![value.clone()]);
                    plain.base = base;
                    calls.push(plain);
                }
                if width == 1 {
                    calls.push(call(vec![lit("[%v][%5v]"), value.clone(), value.clone()]));
                }
                calls.push(call(vec![lit("[%u]"), value.clone()]));
                calls.push(call(vec![lit("[%z]"), value]));
            }
        }
    }
}

fn call(operands: Vec<Operand>) -> Call {
    Call {
        base: Base::Decimal,
        operands,
        time_format: None,
    }
}

/// Every call, in the order the module runs them.
pub fn calls() -> Vec<Call> {
    let mut calls = Vec::new();
    matrix(&mut calls);
    let mut one = |operands: Vec<Operand>| calls.push(call(operands));

    // Widths and justification.
    for value in [
        byte(5),
        byte(0),
        bin("0000000000000101", Sign::Unsigned),
        bin("xxxxxxxx", Sign::Unsigned),
        bin("zzzzzzzz", Sign::Unsigned),
        bin("00000xz1", Sign::Unsigned),
        bin("0000zzzz", Sign::Unsigned),
        signed(8, -5),
        signed(8, 5),
    ] {
        for letter in ["d", "h", "o", "b"] {
            for flags in ["1", "2", "5", "12", "01", "02", "05", "012"] {
                let format = format!("[%{flags}{letter}]");
                one(vec![lit(&format), value.clone()]);
            }
            // Left justification: one a call, as Verilator builds none of
            // some of them.
            for flags in ["-", "-5", "-12", "-0", "-05"] {
                let format = format!("[%{flags}{letter}]");
                one(vec![lit(&format), value.clone()]);
            }
        }
        for letter in ["H", "X", "D", "O", "B"] {
            let format = format!("[%{letter}][%0{letter}]");
            one(vec![lit(&format), value.clone(), value.clone()]);
        }
    }
    one(vec![
        lit("[%h][%H][%X]"),
        byte(0xab),
        byte(0xab),
        byte(0xab),
    ]);

    // Strings and characters.
    for source in ["", "a", "ab", "abcd"] {
        one(vec![
            lit("[%s][%0s][%2s][%6s][%06s][%-6s][%-s][%-0s]"),
            lit(source),
            lit(source),
            lit(source),
            lit(source),
            lit(source),
            lit(source),
            lit(source),
            lit(source),
        ]);
        one(vec![
            lit("[%d][%h][%S]"),
            lit(source),
            lit(source),
            lit(source),
        ]);
    }
    let zeros = bin("00000000010000010000000001000010", Sign::Unsigned);
    let trailing = bin("00000000000000000100000100000000", Sign::Unsigned);
    for value in [zeros, trailing] {
        one(vec![
            lit("[%s][%0s][%5s]"),
            value.clone(),
            value.clone(),
            value,
        ]);
    }
    one(vec![
        lit("[%c][%3c][%-3c][%03c][%0c][%C]"),
        byte(b'A'),
        byte(b'A'),
        byte(b'A'),
        byte(b'A'),
        byte(b'A'),
        byte(b'A'),
    ]);

    // String variables are written as they are.
    let variable = |name: &str, text: &str| operand(name, Argument::Str(text.into()));
    one(vec![
        lit("[%s][%5s][%-5s][%0s]"),
        variable("sv_percent", "x%d"),
        variable("sv_percent", "x%d"),
        variable("sv_percent", "x%d"),
        variable("sv_percent", "x%d"),
    ]);
    one(vec![
        lit("["),
        variable("sv_percent", "x%d"),
        lit("]"),
        byte(5),
    ]);

    // Reals.
    let reals = [
        "0.0",
        "1.0",
        "2.5",
        "3.14159265",
        "100000.0",
        "1000000.0",
        "0.0001",
        "0.00001",
        "1.0e10",
        "1.0e-10",
        "1.0e20",
        "123456789.125",
    ];
    for source in reals {
        // Icarus Verilog computes `-0.0` as `0.0`, so zero is not negated.
        let negative = (source != "0.0").then(|| negated(source));
        for value in [Some(real(source)), negative].into_iter().flatten() {
            one(vec![
                lit("[%e][%f][%g][%E][%G][%F]"),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
            ]);
            one(vec![
                lit("[%.2f][%8.3f][%-8.3f][%08.3f][%0.3e][%12.4g][%0f][%.0g]"),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
                value.clone(),
            ]);
            one(vec![
                lit("[%d][%0d][%5d]"),
                value.clone(),
                value.clone(),
                value.clone(),
            ]);
            one(vec![lit("[%t][%0t]"), value.clone(), value.clone()]);
            one(vec![value]);
        }
    }
    for source in ["0.4", "2.5", "3.5", "1000.0"] {
        for value in [real(source), negated(source)] {
            one(vec![lit("[%h]"), value.clone()]);
            one(vec![lit("[%o][%b]"), value.clone(), value]);
        }
    }

    // Arguments without a format string, empty ones, later format strings,
    // too many arguments.
    one(vec![
        byte(5),
        signed(8, -5),
        lit("|"),
        bin("1", Sign::Unsigned),
    ]);
    one(vec![lit("a"), empty(), lit("b")]);
    one(vec![lit("a"), empty(), empty(), lit("b")]);
    one(vec![empty(), byte(5), empty()]);
    one(vec![
        lit("[%d]"),
        byte(1),
        byte(2),
        lit(" %d;%h"),
        byte(3),
        byte(4),
        byte(5),
    ]);
    one(vec![lit("100%%")]);
    one(vec![lit(
        "tab\\there \\\\ \\\" \\101 \\x41 \\v \\f \\a end",
    )]);
    one(vec![lit("two\\nlines")]);
    one(vec![
        operand("$time", Argument::Time(1)),
        lit(" "),
        operand("$realtime", Argument::Realtime(1.0)),
    ]);
    one(vec![
        lit("[%d][%0d][%h][%t][%0t]"),
        operand("$time", Argument::Time(1)),
        operand("$time", Argument::Time(1)),
        operand("$time", Argument::Time(1)),
        operand("$time", Argument::Time(1)),
        operand("$time", Argument::Time(1)),
    ]);

    // The scope.
    one(vec![lit("[%m][%M][%0m]")]);
    one(vec![lit("[%10m][%-10m]")]);

    // Strengths.
    let net = |name: &str, value, strength0, strength1| {
        operand(
            name,
            Argument::Net {
                value,
                strength0,
                strength1,
            },
        )
    };
    use Strength::{HighZ, Pull, Strong, Supply, Weak};
    for value in [
        net("v_pull", Bit::One, Pull, Pull),
        net("v_weak", Bit::Zero, Weak, Weak),
        net("v_open", Bit::Z, HighZ, HighZ),
        net("v_x", Bit::X, Strong, Strong),
        net("v_range", Bit::X, Strong, Pull),
        net("v_supply", Bit::One, Supply, Supply),
    ] {
        one(vec![
            lit("[%v][%6v][%-6v][%0v]"),
            value.clone(),
            value.clone(),
            value.clone(),
            value,
        ]);
    }

    time_calls(&mut calls);
    calls
}

fn negated(source: &str) -> Operand {
    let value: f64 = source.parse().expect("a real");
    operand(&format!("(-{source})"), Argument::Real(-value))
}

/// `%t` under `$timeformat` states.
fn time_calls(calls: &mut Vec<Call>) {
    let formats: [(i8, u32, &str, u32); 8] = [
        (-9, 2, "ns", 10),
        (-9, 1, "", 0),
        (-6, 2, "", 0),
        (-6, 1, " us", 0),
        (-12, 0, " ps", 0),
        (-12, 3, "", 0),
        (-15, 0, "fs", 3),
        (0, 3, " s", 0),
    ];
    let time = |value: u64| {
        let bits = format!("{value:064b}");
        bin(&bits, Sign::Unsigned)
    };
    for (units, precision, suffix, min_width) in formats {
        let state = TimeFormat {
            units,
            precision,
            suffix: suffix.into(),
            min_width,
        };
        for value in [
            time(0),
            time(1),
            time(5),
            time(1550),
            time(999_999),
            time(1_234_567_890),
            real("1.2345"),
            real("2.5"),
            real("1.2345678"),
            negated("1.25"),
            operand("$time", Argument::Time(1)),
        ] {
            // `%5t` and `%012t` stand alone: Verilator carries the `-` of
            // `%-12t` on to the next conversion, and parts on `%012t`.
            for format in ["[%t][%0t][%12t][%-12t]", "[%5t]", "[%012t]"] {
                let mut operands = vec![lit(format)];
                operands.resize(1 + format.matches('%').count(), value.clone());
                calls.push(Call {
                    base: Base::Decimal,
                    operands,
                    time_format: Some(state.clone()),
                });
            }
        }
        for value in [
            bin("xxxxxxxx", Sign::Unsigned),
            bin("0000001x", Sign::Unsigned),
            bin("zzzzzzzz", Sign::Unsigned),
            signed(8, -1),
            signed(64, -15),
        ] {
            calls.push(Call {
                base: Base::Decimal,
                operands: vec![lit("[%t]"), value],
                time_format: Some(state.clone()),
            });
        }
    }
}
