//! What `iapyx::format` does without a reference simulator: the refusals,
//! the arguments that are missing or left over, the limits and input of any
//! shape. The text of each conversion is checked against the references by
//! `display_differential.rs`.

use iapyx::format::{
    display, format, Argument, Base, Context, Formatted, Problem, TimeFormat, MAX_FIELD_WIDTH,
    MAX_PADDED_LENGTH,
};
use iapyx_value::{Bit, Sign, Strength, Vec4};

fn vector(bits: &str) -> Argument {
    Argument::Vector(Vec4::parse(bits).expect("binary digits"), Sign::Unsigned)
}

fn literal(text: &str) -> Argument {
    Argument::Literal(text.into())
}

fn run(text: &str, arguments: &[Argument]) -> Formatted {
    format(text.as_bytes(), arguments, &Context::default())
}

fn check(out: &Formatted, text: &str, problems: &[Problem]) {
    assert_eq!(String::from_utf8_lossy(&out.text), text);
    let found: Vec<Problem> = out.diagnostics.iter().map(|d| d.problem).collect();
    assert_eq!(found, problems, "{text}");
}

/// Icarus Verilog 13.0 writes `<%d>` for a conversion without an argument and
/// warns; Verilator 5.054 refuses the program.
#[test]
fn a_conversion_without_an_argument_is_marked() {
    check(
        &run("[%d %5h]", &[vector("0001")]),
        "[ 1 <%5h>]",
        &[Problem::MissingArgument],
    );
    assert_eq!(
        run("%d", &[]).diagnostics[0].to_string(),
        "`%d` has no argument"
    );
}

/// The display tasks write their arguments in the order they stand (IEEE
/// 1364-2005 §17.1), so one that no conversion consumes is written by itself.
#[test]
fn arguments_left_over_are_written_in_order() {
    let arguments = [vector("0001"), vector("0010"), literal(";%d"), vector("11")];
    check(&run("%0d|", &arguments), "1| 2;3", &[]);
    let mut listed = vec![literal("%0d|")];
    listed.extend(arguments);
    check(&display(&listed, &Context::default()), "1| 2;3", &[]);
}

/// Icarus Verilog 13.0 writes `<%q>`, consumes no argument and warns;
/// Verilator 5.054 refuses the program.
#[test]
fn an_unknown_letter_is_marked_and_consumes_nothing() {
    check(
        &run("%q %0d", &[vector("101")]),
        "<%q> 5",
        &[Problem::UnknownConversion],
    );
}

#[test]
fn what_cannot_be_written_is_refused() {
    let five = vector("101");
    let cases: [(&str, Argument, Problem); 13] = [
        ("%p", five.clone(), Problem::Unsupported),
        ("%.3d", five.clone(), Problem::Malformed),
        ("%.2s", five.clone(), Problem::Malformed),
        ("%5u", five.clone(), Problem::Malformed),
        ("%v", five.clone(), Problem::Incompatible),
        ("%d", Argument::Str(b"a".to_vec()), Problem::Incompatible),
        ("%h", Argument::Empty, Problem::Incompatible),
        ("%s", Argument::Real(1.0), Problem::Incompatible),
        ("%c", Argument::Real(1.0), Problem::Incompatible),
        ("%u", Argument::Real(1.0), Problem::Incompatible),
        ("%d", Argument::Real(f64::NAN), Problem::Incompatible),
        ("%h", Argument::Real(1e30), Problem::Unsupported),
        ("%t", Argument::Str(b"a".to_vec()), Problem::Incompatible),
    ];
    for (conversion, argument, problem) in cases {
        // The argument is consumed: nothing but the mark is written.
        check(
            &run(conversion, &[argument]),
            &format!("<{conversion}>"),
            &[problem],
        );
    }
    check(
        &run("%m %l", &[]),
        "<%m> <%l>",
        &[Problem::Unsupported, Problem::Unsupported],
    );
}

/// Icarus Verilog 13.0 writes a `%` that ends the string, with a warning, and
/// one `%` for `%5%`.
#[test]
fn percent_signs() {
    check(&run("100%", &[]), "100%", &[Problem::TrailingPercent]);
    check(&run("%% %5%", &[]), "% %", &[Problem::Malformed]);
}

/// Neither reference writes `%l` as the other does: Icarus Verilog 13.0 has
/// none, and Verilator 5.054 writes `library.cell` (IEEE 1800-2017
/// §21.2.1.2; IEEE 1364-2005 §17.1.1.2).
#[test]
fn the_scope_and_the_library_binding_come_from_the_context() {
    let context = Context {
        scope: Some("top.u"),
        library: Some("work.t"),
        ..Context::default()
    };
    check(&format(b"[%m][%L]", &[], &context), "[top.u][work.t]", &[]);
}

#[test]
fn strengths_and_the_base_of_a_task() {
    // A range of strengths is written as its two levels (IEEE 1364-2005
    // §17.1.1.5).
    let range = Argument::Net {
        value: Bit::X,
        strength0: Strength::Strong,
        strength1: Strength::Pull,
    };
    check(&run("%v %v", &[range, vector("z")]), "65X HiZ", &[]);
    let hex = Context {
        base: Base::Hex,
        ..Context::default()
    };
    check(&display(&[vector("00001010")], &hex), "0a", &[]);
}

#[test]
fn a_huge_width_is_reported_and_bounded() {
    for conversion in [
        "%999999999d",
        "%-999999999h",
        "%0999999999s",
        "%999999999999999999999999999t",
        "%.999999999f",
    ] {
        let argument = if conversion.ends_with('f') {
            Argument::Real(1.5)
        } else {
            vector("101")
        };
        let out = run(conversion, &[argument]);
        assert!(out.text.len() <= MAX_FIELD_WIDTH, "{conversion}");
        assert_eq!(
            out.diagnostics[0].problem,
            Problem::TooLarge,
            "{conversion}"
        );
    }
    // Many wide fields together are bounded as well.
    let many = "%999999999m".repeat(1000);
    let context = Context {
        scope: Some("t"),
        ..Context::default()
    };
    let out = format(many.as_bytes(), &[], &context);
    assert!(out.text.len() <= MAX_PADDED_LENGTH + 1000);
    let wide = TimeFormat {
        units: -9,
        precision: u32::MAX,
        suffix: Vec::new(),
        min_width: u32::MAX,
    };
    let context = Context {
        time_format: Some(&wide),
        ..Context::default()
    };
    let out = format(b"%t", &[Argument::Time(1)], &context);
    assert_eq!(out.text.len(), MAX_FIELD_WIDTH);
}

/// Format strings built from the pieces a conversion is made of, over every
/// type of argument. A failure here is a panic.
#[test]
fn any_format_string_is_handled() {
    const PIECES: &[u8] = b"%%%%-0123459.bodhxcstefgvmluzpBHTEq \\\xff\0";
    let arguments = [
        vector("x"),
        vector("1z01xzx0101"),
        Argument::Vector(Vec4::ones(129), Sign::Signed),
        Argument::Vector(Vec4::zero(0), Sign::Signed),
        literal(""),
        literal("%d%"),
        Argument::Real(f64::NEG_INFINITY),
        Argument::Real(f64::MIN_POSITIVE),
        Argument::Real(-f64::MAX),
        Argument::Str(vec![0, 255]),
        Argument::Time(u64::MAX),
        Argument::Realtime(f64::NAN),
        Argument::Empty,
    ];
    let time = TimeFormat {
        units: i8::MIN,
        precision: 3,
        suffix: b"s".to_vec(),
        min_width: 4,
    };
    // A fixed pseudo-random sequence, so that a failure repeats.
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as usize
    };
    for round in 0..20_000 {
        let text: Vec<u8> = (0..next(14)).map(|_| PIECES[next(PIECES.len())]).collect();
        let chosen: Vec<Argument> = (0..next(4))
            .map(|_| arguments[next(arguments.len())].clone())
            .collect();
        let context = Context {
            base: [Base::Decimal, Base::Binary, Base::Octal, Base::Hex][round % 4],
            time_unit: if round % 3 == 0 { i8::MAX } else { -9 },
            time_precision: -12,
            time_format: (round % 2 == 0).then_some(&time),
            ..Context::default()
        };
        let _ = format(&text, &chosen, &context);
    }
}
