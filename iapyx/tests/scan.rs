//! What `iapyx::scan` does without a reference simulator: the refusals, the
//! cursors, the four-state digits, the widths and input of any shape, and
//! the round trip through `iapyx::format`. What the references read is
//! checked by `scan_differential.rs`.

use iapyx::format::{format, Argument, Context};
use iapyx::scan::{read, Destination, Problem, Scanned, Value};
use iapyx_value::{Sign, Vec4};

const INT: Destination = Destination::Integral {
    width: 32,
    sign: Sign::Signed,
    two_state: false,
};

fn run(input: &str, fmt: &str, destinations: &[Destination]) -> Scanned {
    read(
        input.as_bytes(),
        fmt.as_bytes(),
        destinations,
        &Context::default(),
    )
}

fn bits(text: &str) -> Vec4 {
    Vec4::parse(text).expect("four-state digits")
}

/// A value of `width` bits with the digits of `text` at its low end.
fn at(width: usize, text: &str) -> Vec4 {
    assert!(text.len() <= width);
    bits(&format!("{}{text}", "0".repeat(width - text.len())))
}

fn assigned(out: &Scanned) -> Vec<Vec4> {
    out.assignments
        .iter()
        .map(|(_, value)| match value {
            Value::Bits(bits) => bits.clone(),
            _ => panic!("an integral destination"),
        })
        .collect()
}

/// The example of the issue: a width and a suppression.
#[test]
fn a_width_and_a_suppression() {
    let out = run("abc=1234-5%", "abc=%2d%*2d%d%%", &[INT, INT]);
    assert_eq!(out.count, Some(2));
    assert_eq!(out.consumed, 11);
    assert_eq!(
        assigned(&out),
        [at(32, "1100"), bits("11111111111111111111111111111011")]
    );
    assert_eq!(out.assignments[1].0, 1);
    assert!(out.diagnostics.is_empty());
}

/// A mismatch before any conversion is 0; the end of the input before any
/// conversion is -1; the end after a conversion keeps its count. A literal
/// that does not match stays for the next read.
#[test]
fn what_the_call_returns() {
    let out = run("abc", "%d", &[INT]);
    assert_eq!(
        (out.count, out.consumed, out.assignments.len()),
        (Some(0), 0, 0)
    );
    let out = run("", "%d", &[INT]);
    assert_eq!((out.count, out.assignments.len()), (None, 0));
    let out = run("12", "%d%d", &[INT, INT]);
    assert_eq!(out.count, Some(1));
    assert_eq!(assigned(&out), [at(32, "1100")]);
    let out = run("17,25", "%d; %d", &[INT, INT]);
    assert_eq!((out.count, out.consumed), (Some(1), 2));
    let out = run("a b5", "ab%d", &[INT]);
    assert_eq!((out.count, out.consumed), (Some(0), 1));
    // White space in the format matches any amount of it; a literal does
    // not skip it; `%c` reads it and `%s` skips it.
    let out = run("a\t12b", "a %db", &[INT]);
    assert_eq!((out.count, out.consumed), (Some(1), 5));
    let out = run(" x", "%c", &[INT]);
    assert_eq!(assigned(&out), [bits("00000000000000000000000000100000")]);
    let out = run(" x y", "%s%s", &[INT, INT]);
    assert_eq!(out.count, Some(2));
    assert_eq!(assigned(&out), [at(32, "01111000"), at(32, "01111001")]);
    // The end before any assignment, after the literals, is -1 too.
    let out = run("ab", "ab%d", &[INT]);
    assert_eq!(out.count, None);
    let out = run("ab", "abc%d", &[INT]);
    assert_eq!(out.count, None);
    let out = run("  ", " %d", &[INT]);
    assert_eq!(out.count, None);
    let out = run("", "", &[INT]);
    assert_eq!(out.count, Some(0));
}

/// The two reads of a file over `17,25`: the cursor after each is where the
/// next begins, and the comma the first read did not match is read by the
/// second.
#[test]
fn a_file_cursor_moves_to_where_the_next_read_begins() {
    let first = run("17,25", "%d", &[INT]);
    assert_eq!((first.count, first.consumed), (Some(1), 2));
    let second = run(",25", ",%d", &[INT]);
    assert_eq!((second.count, second.consumed), (Some(1), 3));
    assert_eq!(assigned(&second), [at(32, "11001")]);
    let mismatch = run("17;25", "%d,%d", &[INT, INT]);
    assert_eq!((mismatch.count, mismatch.consumed), (Some(1), 2));
    let again = run(";25", ";%d", &[INT]);
    assert_eq!((again.count, again.consumed), (Some(1), 3));
}

/// `x`, `z`, `?` and `_` where the conversions permit them, and the exact
/// bits after narrowing, extension and conversion into signed and unsigned
/// destinations, a value wider than 64 bits included.
#[test]
fn four_state_digits_and_the_bits_they_give() {
    let byte = Destination::Integral {
        width: 8,
        sign: Sign::Unsigned,
        two_state: false,
    };
    let wide = Destination::Integral {
        width: 96,
        sign: Sign::Unsigned,
        two_state: false,
    };
    let out = run("x1?0z_1", "%b", &[wide]);
    assert_eq!(out.diagnostics, []);
    assert_eq!(assigned(&out), [bits(&format!("{}x1z0z1", "x".repeat(90)))]);
    let out = run("1x", "%h", &[byte]);
    assert_eq!(assigned(&out), [bits("0001xxxx")]);
    let out = run("x1", "%h", &[byte]);
    assert_eq!(assigned(&out), [bits("xxxx0001")]);
    // A leading x or z extends the value, as in a literal.
    let out = run("x", "%h", &[wide]);
    assert_eq!(assigned(&out), [bits(&"x".repeat(96))]);
    let out = run("?", "%h", &[wide]);
    assert_eq!(assigned(&out), [bits(&"z".repeat(96))]);
    // A decimal literal reads a lone x or z as the whole value.
    let out = run("x", "%d", &[INT]);
    assert_eq!(assigned(&out), [bits(&"x".repeat(32))]);
    // Excess digits keep their low bits, with a diagnostic.
    let out = run("fffffffff", "%h", &[INT]);
    assert_eq!(assigned(&out), [bits(&"1".repeat(32))]);
    assert_eq!(out.diagnostics[0].problem, Problem::WideValue);
    // Signed decimal, and the same digits into a signed and an unsigned
    // destination.
    let out = run("-5", "%d", &[INT]);
    assert_eq!(assigned(&out), [bits("11111111111111111111111111111011")]);
    let signed_byte = Destination::Integral {
        width: 8,
        sign: Sign::Signed,
        two_state: false,
    };
    let out = run("129", "%d", &[signed_byte, byte]);
    assert_eq!(out.count, Some(1));
    assert_eq!(assigned(&out), [bits("10000001")]);
    // Wider than 64 bits.
    let out = run("1_0000_0000_0000_0000", "%h", &[wide]);
    assert_eq!(assigned(&out), [at(96, &format!("1{}", "0".repeat(64)))]);
    let out = run("18446744073709551616", "%d", &[wide]);
    assert_eq!(assigned(&out), [at(96, &format!("1{}", "0".repeat(64)))]);
    // A two-state destination reads x and z as 0.
    let two = Destination::Integral {
        width: 8,
        sign: Sign::Unsigned,
        two_state: true,
    };
    let out = run("1x", "%h", &[two]);
    assert_eq!(assigned(&out), [bits("00010000")]);
    // An underscore before the first digit ends the field.
    let out = run("_1", "%d", &[INT]);
    assert_eq!(out.count, Some(0));
}

#[test]
fn a_decimal_width_warning_uses_the_magnitude_before_truncation() {
    for (width, digits, low, wide) in [
        (0, "0", 0, false),
        (0, "1", 0, true),
        (7, "127", 127, false),
        (7, "-18446744073709551617", 127, true),
    ] {
        let dest = Destination::Integral {
            width,
            sign: Sign::Unsigned,
            two_state: false,
        };
        let out = run(digits, "%d", &[dest]);
        assert_eq!(assigned(&out), [Vec4::from_u64(width, low)]);
        let problems: Vec<_> = out.diagnostics.iter().map(|d| d.problem).collect();
        assert_eq!(problems, wide.then_some(Problem::WideValue).as_slice());
    }
}

#[test]
fn a_wide_integer_rounds_once_into_a_real() {
    // One above the midpoint between two binary64 values.
    for (digits, fmt) in [("27670116110564329473", "%d"), ("18000000000000801", "%h")] {
        let out = run(digits, fmt, &[Destination::Real]);
        assert_eq!(
            out.assignments,
            [(0, Value::Real(f64::from_bits(0x43f8_0000_0000_0001)))]
        );
    }
}

/// A real with an exponent, a character and a string.
#[test]
fn reals_characters_and_strings() {
    let out = run("-1.5e-2", "%e", &[Destination::Real]);
    assert_eq!(out.assignments[0].1, Value::Real(-0.015));
    let out = run("1.5e3 7", "%g%d", &[Destination::Real, INT]);
    assert_eq!(out.count, Some(2));
    assert_eq!(out.assignments[1].1, Value::Bits(at(32, "111")));
    // An exponent without digits ends the field before it.
    let out = run("1.5e", "%g%d", &[Destination::Real, INT]);
    assert_eq!(out.count, Some(1));
    assert_eq!(out.assignments[0].1, Value::Real(1.5));
    // A real into an integral destination is rounded away from zero at a half.
    let out = run("2.5", "%f", &[INT]);
    assert_eq!(assigned(&out), [at(32, "11")]);
    let out = run("12.5", "%3f", &[Destination::Real]);
    assert_eq!(out.assignments[0].1, Value::Real(12.0));
    let out = run("hello", "%s", &[Destination::String]);
    assert_eq!(out.assignments[0].1, Value::Str(b"hello".to_vec()));
    let out = run(
        "hello",
        "%s",
        &[Destination::Integral {
            width: 24,
            sign: Sign::Unsigned,
            two_state: false,
        }],
    );
    assert_eq!(assigned(&out), [bits("011011000110110001101111")]);
    assert!(out.diagnostics.is_empty());
    let out = run("A", "%c", &[Destination::String]);
    assert_eq!(out.assignments[0].1, Value::Str(b"A".to_vec()));
}

/// What the references refuse: a diagnostic and no value.
#[test]
fn what_is_refused() {
    let cases: [(&str, &str, Problem); 11] = [
        ("%d%d", "12", Problem::MissingDestination),
        ("%B", "1", Problem::UnknownConversion),
        ("%q", "1", Problem::UnknownConversion),
        ("%-1d", "1", Problem::Malformed),
        ("%.1d", "1", Problem::Malformed),
        ("%", "1", Problem::TrailingPercent),
        ("%*1", "1", Problem::TrailingPercent),
        ("%v", "1", Problem::Unsupported),
        ("%m", "1", Problem::Unsupported),
        ("%l", "1", Problem::Unsupported),
        ("%*u", "abcd", Problem::Malformed),
    ];
    for (fmt, input, problem) in cases {
        let out = run(input, fmt, &[INT]);
        if problem != Problem::MissingDestination {
            assert!(out.assignments.is_empty(), "{fmt}");
        }
        assert_eq!(out.diagnostics[0].problem, problem, "{fmt}");
    }
    // A destination that cannot hold what the conversion reads.
    let out = run("x", "%s", &[Destination::Real]);
    assert_eq!(out.diagnostics[0].problem, Problem::Incompatible);
    let out = run("1", "%s", &[Destination::Real]);
    assert_eq!(out.diagnostics[0].problem, Problem::Incompatible);
    let out = run("abcd", "%u", &[Destination::Real]);
    assert_eq!(out.diagnostics[0].problem, Problem::Incompatible);
    let out = run("1.5", "%f", &[Destination::String]);
    assert_eq!(out.diagnostics[0].problem, Problem::Incompatible);
    // A number with unknown digits has no real to give.
    let out = run("x", "%d", &[Destination::Real]);
    assert_eq!(out.diagnostics[0].problem, Problem::Incompatible);
    assert_eq!(
        out.diagnostics[0].to_string(),
        "`%d` does not write a destination of this type"
    );
    let out = run("1z", "%h", &[Destination::Real]);
    assert!(out.assignments.is_empty());
    assert_eq!(out.diagnostics[0].problem, Problem::Incompatible);
    // A width past the limit is reported and applied.
    let out = run("123", "%99999999999d", &[INT]);
    assert_eq!(out.diagnostics[0].problem, Problem::TooLarge);
    assert_eq!(out.count, Some(1));
}

/// Unformatted data: the words `%u` and `%z` write read back.
#[test]
fn unformatted_words() {
    let long = Destination::Integral {
        width: 64,
        sign: Sign::Unsigned,
        two_state: false,
    };
    let out = run("abcdefgh", "%u", &[long]);
    assert_eq!(
        assigned(&out),
        [bits(
            "0110100001100111011001100110010101100100011000110110001001100001"
        )]
    );
    let out = run("abcdefg", "%u", &[long]);
    assert_eq!(
        (out.count, out.consumed, out.assignments.len()),
        (None, 0, 0)
    );
    let out = run(
        "abcd",
        "%u",
        &[Destination::Integral {
            width: 8,
            sign: Sign::Unsigned,
            two_state: false,
        }],
    );
    assert_eq!(assigned(&out), [bits("01100001")]);
}

/// Format strings built from the pieces a conversion is made of, over inputs
/// of any bytes. A failure here is a panic.
#[test]
fn any_format_and_input_is_handled() {
    const PIECES: &[u8] = b"%%%%**-0123456789.bodhxcstefgvmluzqBHV \\\xff\0\n";
    const BYTES: &[u8] = b"0123456789abcdefxzXZ?_ +-eE.\xff\0\n\t";
    let destinations = [
        INT,
        Destination::Integral {
            width: 7,
            sign: Sign::Signed,
            two_state: true,
        },
        Destination::Integral {
            width: 100,
            sign: Sign::Unsigned,
            two_state: false,
        },
        Destination::Integral {
            width: 0,
            sign: Sign::Unsigned,
            two_state: false,
        },
        Destination::Real,
        Destination::String,
    ];
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as usize
    };
    for _ in 0..40_000 {
        let fmt: Vec<u8> = (0..next(12)).map(|_| PIECES[next(PIECES.len())]).collect();
        let input: Vec<u8> = (0..next(16)).map(|_| BYTES[next(BYTES.len())]).collect();
        let chosen: Vec<Destination> = (0..next(5))
            .map(|_| destinations[next(destinations.len())])
            .collect();
        let _ = read(&input, &fmt, &chosen, &Context::default());
    }
}

/// The output of the formatter reads back into the value it wrote.
#[test]
fn the_output_of_the_formatter_reads_back() {
    let values = ["1x0_z", "xxxx", "zzzz", "01xz10", "0000xxxxzzzz1111", "zx1"];
    for text in values {
        let value = bits(text);
        let out = format(
            b"%b",
            &[Argument::Vector(value.clone(), Sign::Unsigned)],
            &Context::default(),
        );
        assert!(out.diagnostics.is_empty());
        let back = run(
            std::str::from_utf8(&out.text).expect("ASCII"),
            "%b",
            &[Destination::Integral {
                width: value.width(),
                sign: Sign::Unsigned,
                two_state: false,
            }],
        );
        assert_eq!(assigned(&back), [value], "{text}");
    }
    // `%h` with the groups the formatter represents exactly.
    for text in ["0123456789abcdef", "xxxx0000ffff", "zzzz1111aaaa"] {
        let value = bits(
            &text
                .chars()
                .map(|c| match c {
                    'x' => "xxxx".to_owned(),
                    'z' => "zzzz".to_owned(),
                    _ => format!("{:04b}", c.to_digit(16).expect("hex")),
                })
                .collect::<String>(),
        );
        let out = format(
            b"%h",
            &[Argument::Vector(value.clone(), Sign::Unsigned)],
            &Context::default(),
        );
        let back = run(
            std::str::from_utf8(&out.text).expect("ASCII"),
            "%h",
            &[Destination::Integral {
                width: value.width(),
                sign: Sign::Unsigned,
                two_state: false,
            }],
        );
        assert_eq!(assigned(&back), [value], "{text}");
    }
    // `%0d` of known signed and unsigned values, in the base of a task too.
    for (width, sign, digits) in [
        (32, Sign::Signed, "11111111111111111111111111110111"),
        (32, Sign::Unsigned, "11111111111111111111111111110111"),
        (16, Sign::Signed, "0000000000001001"),
        (96, Sign::Unsigned, "1"),
    ] {
        let value = bits(digits);
        let out = format(
            b"%0d",
            &[Argument::Vector(value.clone(), sign)],
            &Context::default(),
        );
        let back = run(
            std::str::from_utf8(&out.text).expect("ASCII"),
            "%d",
            &[Destination::Integral {
                width,
                sign,
                two_state: false,
            }],
        );
        assert_eq!(assigned(&back), [value.resized(width, sign)]);
    }
}
