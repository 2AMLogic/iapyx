//! The memory file reader and writer: every rule of the file format and of
//! the addresses, printing, and reading back what was printed. The expected
//! rules are those of IEEE 1364-2005 §17.2.1 and IEEE 1800-2017 §21.4 and
//! §21.5. The text the writer gives is what Icarus Verilog writes, and
//! `memfile_differential.rs` runs the cases through both references.

use iapyx::format::{display, Argument, Context};
use iapyx::memfile::{read, write, Base, Load, Memory, Problem, Severity};
use iapyx_value::{Bit, Sign, Vec4};

/// A range that starts at zero, one written the other way round, and two
/// that do not start at zero.
const RANGES: [(i64, i64); 4] = [(0, 3), (3, 0), (4, 7), (7, 4)];
/// Six and eight addresses in each of the three shapes, for the files with
/// six and eight words.
const SIX: [(i64, i64); 4] = [(0, 5), (5, 0), (4, 9), (9, 4)];
const EIGHT: [(i64, i64); 4] = [(0, 7), (7, 0), (4, 11), (11, 4)];

fn memory(range: (i64, i64), width: u32) -> Memory {
    Memory {
        range,
        width,
        two_state: false,
    }
}

fn hex_load(text: &str, memory: &Memory, start: Option<i64>, finish: Option<i64>) -> Load {
    read(text, memory, Base::Hex, start, finish)
}

fn bin_load(text: &str, memory: &Memory, start: Option<i64>, finish: Option<i64>) -> Load {
    read(text, memory, Base::Binary, start, finish)
}

fn bits(text: &str) -> Vec4 {
    Vec4::parse(text).expect("four-state digits")
}

fn hex(value: &Vec4) -> String {
    let text = display(
        &[Argument::Vector(value.clone(), Sign::Unsigned)],
        &Context {
            base: iapyx::format::Base::Hex,
            ..Context::default()
        },
    );
    String::from_utf8(text.text).expect("digits")
}

/// The writes as `offset=value`, the address counted from the lowest one of
/// the memory and the value in hexadecimal.
fn shown(load: &Load, memory: &Memory) -> String {
    load.writes
        .iter()
        .map(|(address, value)| format!("{}={}", address - memory.low(), hex(value)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Asserts the load made exactly these writes, by address counted from the
/// lowest one, and no diagnostic.
fn loaded(load: &Load, memory: &Memory, words: &[(i64, &str)]) {
    let found = words
        .iter()
        .map(|(offset, value)| format!("{offset}={value}"))
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(shown(load, memory), found, "{load:#?}");
    assert_eq!(load.diagnostics, [], "{load:#?}");
}

/// A line and a column of the file, or `None` for a rule of the call.
type Place = Option<(usize, usize)>;

/// The diagnostics without their messages, which a test reads where a
/// message matters.
fn problems(load: &Load) -> Vec<(Place, Severity, Problem)> {
    load.diagnostics
        .iter()
        .map(|diagnostic| {
            let place = diagnostic.position.map(|p| (p.line, p.column));
            (place, diagnostic.severity, diagnostic.problem)
        })
        .collect()
}

fn at(line: usize, column: usize) -> Place {
    Some((line, column))
}

#[test]
fn white_space_comments_and_digits() {
    let text = "// a line comment\r\n\t 11 /* a\r\nblock */ 22// to the end\r\n33\x0c44 _55_ 66_";
    for range in SIX {
        let mem = memory(range, 8);
        loaded(
            &hex_load(text, &mem, None, None),
            &mem,
            &[
                (0, "11"),
                (1, "22"),
                (2, "33"),
                (3, "44"),
                (4, "55"),
                (5, "66"),
            ],
        );
    }
}

#[test]
fn a_comment_does_not_nest() {
    for range in RANGES {
        let mem = memory(range, 8);
        let load = hex_load("11 /* a /* b */ 22\n", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11 1=22");
        assert_eq!(
            problems(&load),
            vec![(at(2, 1), Severity::Warning, Problem::TooFewWords)]
        );
    }
}

#[test]
fn the_digits_of_each_base() {
    for range in EIGHT {
        let mem = memory(range, 8);
        loaded(
            &hex_load("AB cd eF 0x 1X z2 Z_3 04", &mem, None, None),
            &mem,
            &[
                (0, "ab"),
                (1, "cd"),
                (2, "ef"),
                (3, "0x"),
                (4, "1x"),
                (5, "z2"),
                (6, "z3"),
                (7, "04"),
            ],
        );
        let load = bin_load("0001_0001 1x0X 0000z0z", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11 1=0X 2=0Z");
        // `?` is a digit of no base here.
        let load = bin_load("0001_0001 1x0X 0000z0z?", &mem, None, None);
        assert_eq!(
            problems(&load),
            vec![(at(1, 23), Severity::Error, Problem::NotADigit)]
        );
    }
    // A binary file takes a hexadecimal address, as a hexadecimal one does.
    for range in [(0, 15), (15, 0), (4, 19), (19, 4)] {
        let mem = memory(range, 1);
        let at = 10 - mem.low();
        loaded(
            &bin_load("@a 1 @A 0", &mem, None, None),
            &mem,
            &[(at, "1"), (at, "0")],
        );
    }
}

#[test]
fn an_address_moves_the_next_word() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        let text = format!("@{} 11 @{} 22 @{} 33", low + 1, high, low);
        loaded(
            &hex_load(&text, &mem, None, None),
            &mem,
            &[(1, "11"), (3, "22"), (0, "33")],
        );
        // Digits that follow an address at once are part of it.
        let load = hex_load(&format!("@{low} 11 @{low}11"), &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11");
        assert_eq!(
            problems(&load),
            vec![(at(1, 7), Severity::Error, Problem::AddressOutOfRange)]
        );
        assert_eq!(
            load.diagnostics[0].message,
            format!("the address @{low}11 is outside the range {low} to {high}")
        );
        assert_eq!(
            load.diagnostics[0].to_string(),
            format!("1:7: error: the address @{low}11 is outside the range {low} to {high}")
        );
    }
}

#[test]
fn a_word_takes_the_width_of_the_element() {
    for range in RANGES {
        let mem = memory(range, 8);
        loaded(
            &hex_load("1 f 7f 80", &mem, None, None),
            &mem,
            &[(0, "01"), (1, "0f"), (2, "7f"), (3, "80")],
        );
        loaded(
            &bin_load("1 1010 x1 z", &mem, None, None),
            &mem,
            &[(0, "01"), (1, "0a"), (2, "0X"), (3, "0Z")],
        );
    }
    for (width, five, one) in [
        (1, "1", "1"),
        (8, "05", "01"),
        (33, "000000005", "000000001"),
        (
            128,
            "00000000000000000000000000000005",
            "00000000000000000000000000000001",
        ),
    ] {
        let mem = memory((0, 0), width);
        loaded(&hex_load("5", &mem, None, None), &mem, &[(0, five)]);
        loaded(&bin_load("1", &mem, None, None), &mem, &[(0, one)]);
    }
    // The width ends inside the last digit: its high bits go.
    let mem = memory((0, 2), 6);
    loaded(
        &hex_load("2f 3f 1f", &mem, None, None),
        &mem,
        &[(0, "2f"), (1, "3f"), (2, "1f")],
    );
    let mem = memory((0, 1), 33);
    loaded(
        &hex_load("155555555 fffffffff", &mem, None, None),
        &mem,
        &[(0, "155555555"), (1, "1ffffffff")],
    );
}

#[test]
fn a_wider_word_keeps_its_low_digits_with_a_warning() {
    for range in RANGES {
        let mem = memory(range, 8);
        let load = hex_load("1ff\n  2_33\n0444 0ff 00ff", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=ff 1=33 2=44 3=ff");
        assert_eq!(
            problems(&load),
            vec![
                (at(1, 1), Severity::Warning, Problem::WideWord),
                (at(2, 3), Severity::Warning, Problem::WideWord),
                (at(3, 1), Severity::Warning, Problem::WideWord),
                (at(3, 6), Severity::Warning, Problem::WideWord),
                (at(3, 10), Severity::Warning, Problem::TooManyWords),
            ]
        );
        assert_eq!(
            load.diagnostics[0].message,
            "the word has more digits than the 8 bits of an element; the high digits are dropped"
        );
        assert_eq!(
            load.diagnostics[0].to_string(),
            "1:1: warning: the word has more digits than the 8 bits of an element; the high digits are dropped"
        );
        let load = bin_load("1 111111111", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=01 1=ff");
        assert_eq!(
            problems(&load),
            vec![
                (at(1, 3), Severity::Warning, Problem::WideWord),
                (at(1, 12), Severity::Warning, Problem::TooFewWords),
            ]
        );
    }
    // Nine digits fill 33 bits; a tenth is one too many.
    let mem = memory((0, 0), 33);
    loaded(
        &hex_load("155555555", &mem, None, None),
        &mem,
        &[(0, "155555555")],
    );
    assert_eq!(
        problems(&hex_load("0155555555", &mem, None, None)),
        vec![(at(1, 1), Severity::Warning, Problem::WideWord)]
    );
    // A word as long as the file is bounded by the width.
    let mem = memory((0, 0), 8);
    let load = hex_load(&"f".repeat(100_000), &mem, None, None);
    assert_eq!(shown(&load, &mem), "0=ff");
    assert_eq!(
        problems(&load),
        vec![(at(1, 1), Severity::Warning, Problem::WideWord)]
    );
}

#[test]
fn the_load_starts_at_the_lowest_address() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        loaded(
            &hex_load("11 22 33 44", &mem, None, None),
            &mem,
            &[(0, "11"), (1, "22"), (2, "33"), (3, "44")],
        );
        // Fewer words than addresses: the rest keep their value.
        let load = hex_load("11 22", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11 1=22");
        assert_eq!(
            problems(&load),
            vec![(at(1, 6), Severity::Warning, Problem::TooFewWords)]
        );
        assert_eq!(
            load.diagnostics[0].message,
            format!(
                "the file has 2 words for the 4 addresses of the range {low} to {high}; \
                 the rest keep their value"
            )
        );
    }
    let mem = memory((-2, 1), 8);
    let load = hex_load("11 22", &mem, None, None);
    assert_eq!(shown(&load, &mem), "0=11 1=22");
    assert_eq!(
        load.writes
            .iter()
            .map(|(address, _)| *address)
            .collect::<Vec<_>>(),
        vec![-2, -1]
    );
    assert_eq!(
        problems(&load),
        vec![(at(1, 6), Severity::Warning, Problem::TooFewWords)]
    );
}

#[test]
fn the_call_decides_the_range_and_the_direction() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        // A start address alone: upward to the highest address.
        let load = hex_load("11 22 33 44", &mem, Some(low + 1), None);
        assert_eq!(shown(&load, &mem), "1=11 2=22 3=33");
        assert_eq!(
            problems(&load),
            vec![(at(1, 10), Severity::Warning, Problem::TooManyWords)]
        );
        loaded(
            &hex_load("11 22", &mem, Some(low + 1), Some(low + 2)),
            &mem,
            &[(1, "11"), (2, "22")],
        );
        loaded(
            &hex_load("11 22 33 44", &mem, Some(low), Some(high)),
            &mem,
            &[(0, "11"), (1, "22"), (2, "33"), (3, "44")],
        );
        // A start above the finish: downward.
        loaded(
            &hex_load("11 22 33 44", &mem, Some(high), Some(low)),
            &mem,
            &[(3, "11"), (2, "22"), (1, "33"), (0, "44")],
        );
        let load = hex_load("11 22", &mem, Some(high), Some(low));
        assert_eq!(shown(&load, &mem), "3=11 2=22");
        assert_eq!(
            problems(&load),
            vec![(at(1, 6), Severity::Warning, Problem::TooFewWords)]
        );
        assert_eq!(
            load.diagnostics[0].message,
            format!(
                "the file has 2 words for the 4 addresses of the range {high} to {low}; \
                 the rest keep their value"
            )
        );
        // An address moves the next word and leaves the direction alone.
        loaded(
            &hex_load(
                &format!("11 @{} 22 33", low + 1),
                &mem,
                Some(high),
                Some(low),
            ),
            &mem,
            &[(3, "11"), (1, "22"), (0, "33")],
        );
        loaded(
            &hex_load(
                &format!("@{} 11 @{} 22", low + 2, low + 1),
                &mem,
                Some(high),
                Some(low),
            ),
            &mem,
            &[(2, "11"), (1, "22")],
        );
        loaded(
            &hex_load("11", &mem, Some(low + 2), Some(low + 2)),
            &mem,
            &[(2, "11")],
        );
        assert_eq!(
            problems(&hex_load("11 22", &mem, Some(low + 2), Some(low + 2))),
            vec![(at(1, 4), Severity::Warning, Problem::TooManyWords)]
        );
    }
}

#[test]
fn an_address_outside_the_range_ends_the_load() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        let beyond = high + 1;
        let load = hex_load(&format!("@{beyond} 11"), &mem, None, None);
        assert!(load.writes.is_empty());
        assert_eq!(
            problems(&load),
            vec![(at(1, 1), Severity::Error, Problem::AddressOutOfRange)]
        );
        assert_eq!(
            load.diagnostics[0].message,
            format!("the address @{beyond} is outside the range {low} to {high}")
        );
        // The words before it stay, and the ones after are not loaded.
        let load = hex_load(&format!("11 @{beyond} 22"), &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11");
        assert_eq!(
            problems(&load),
            vec![(at(1, 4), Severity::Error, Problem::AddressOutOfRange)]
        );
        // With addresses in the call, the range is the call's.
        let load = hex_load(&format!("@{low} 11"), &mem, Some(low + 1), Some(low + 2));
        assert!(load.writes.is_empty());
        assert_eq!(
            problems(&load),
            vec![(at(1, 1), Severity::Error, Problem::AddressOutOfRange)]
        );
        assert_eq!(
            load.diagnostics[0].message,
            format!(
                "the address @{low} is outside the range {} to {}",
                low + 1,
                low + 2
            )
        );
        assert_eq!(
            problems(&hex_load(
                &format!("@{high} 11"),
                &mem,
                Some(low + 1),
                Some(low + 2)
            )),
            vec![(at(1, 1), Severity::Error, Problem::AddressOutOfRange)]
        );
        assert_eq!(
            problems(&hex_load(&format!("@{low} 11"), &mem, Some(low + 1), None))[0],
            (at(1, 1), Severity::Error, Problem::AddressOutOfRange)
        );
        loaded(
            &hex_load(
                &format!("@{} 11", low + 2),
                &mem,
                Some(low + 1),
                Some(low + 2),
            ),
            &mem,
            &[(2, "11")],
        );
        // No address of any memory.
        let load = hex_load(&format!("@{} 11", "f".repeat(40)), &mem, None, None);
        assert!(load.writes.is_empty());
        assert_eq!(load.diagnostics.len(), 1);
        assert_eq!(load.diagnostics[0].problem, Problem::AddressOutOfRange);
    }
}

#[test]
fn words_past_the_end_of_the_range_are_not_loaded() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        let load = hex_load("11 22 33 44 55", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11 1=22 2=33 3=44");
        assert_eq!(
            problems(&load),
            vec![(at(1, 13), Severity::Warning, Problem::TooManyWords)]
        );
        assert_eq!(
            load.diagnostics[0].message,
            format!("the range {low} to {high} is full; this word and the rest are not loaded")
        );
        let load = hex_load("11 22 33 44", &mem, Some(low + 1), None);
        assert_eq!(
            problems(&load),
            vec![(at(1, 10), Severity::Warning, Problem::TooManyWords)]
        );
        let load = hex_load(&format!("@{high} 11 22"), &mem, None, None);
        assert_eq!(shown(&load, &mem), "3=11");
        assert_eq!(
            problems(&load),
            vec![(at(1, 7), Severity::Warning, Problem::TooManyWords)]
        );
        let load = hex_load(&format!("@{low} 11 22"), &mem, Some(high), Some(low));
        assert_eq!(shown(&load, &mem), "0=11");
        assert_eq!(
            problems(&load),
            vec![(at(1, 7), Severity::Warning, Problem::TooManyWords)]
        );
        let load = hex_load(
            &format!("@{} 11 22", low + 2),
            &mem,
            Some(low + 1),
            Some(low + 2),
        );
        assert_eq!(shown(&load, &mem), "2=11");
        assert_eq!(
            problems(&load),
            vec![(at(1, 7), Severity::Warning, Problem::TooManyWords)]
        );
    }
}

#[test]
fn a_file_with_an_address_is_not_counted() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        loaded(
            &hex_load(&format!("@{} 11", low + 1), &mem, None, None),
            &mem,
            &[(1, "11")],
        );
        loaded(
            &hex_load(&format!("11 @{} 22", low + 2), &mem, None, None),
            &mem,
            &[(0, "11"), (2, "22")],
        );
        loaded(
            &hex_load(&format!("@{high} 11"), &mem, None, None),
            &mem,
            &[(3, "11")],
        );
        // Nothing in the file is too few words, for the call's range too.
        for (text, end) in [
            ("", (1, 1)),
            ("// nothing\n/* here */\n", (3, 1)),
            (" \t\r\n\x0c", (2, 2)),
        ] {
            let load = hex_load(text, &mem, None, None);
            assert!(load.writes.is_empty());
            assert_eq!(
                problems(&load),
                vec![(at(end.0, end.1), Severity::Warning, Problem::TooFewWords)]
            );
            assert_eq!(
                load.diagnostics[0].message,
                format!(
                    "the file has 0 words for the 4 addresses of the range {low} to {high}; \
                     the rest keep their value"
                )
            );
        }
    }
    let mem = memory((4, 7), 8);
    assert_eq!(
        hex_load("", &mem, None, None).diagnostics[0].to_string(),
        "1:1: warning: the file has 0 words for the 4 addresses of the range 4 to 7; the rest keep their value"
    );
    assert_eq!(
        hex_load("// c\n", &mem, None, None).diagnostics[0].to_string(),
        "2:1: warning: the file has 0 words for the 4 addresses of the range 4 to 7; the rest keep their value"
    );
    assert_eq!(
        hex_load("", &mem, Some(5), None).diagnostics[0].message,
        "the file has 0 words for the 3 addresses of the range 5 to 7; the rest keep their value"
    );
    // An error ends the load, and nothing is counted after it.
    let load = hex_load("11 g4 33", &mem, None, None);
    assert_eq!(shown(&load, &mem), "0=11");
    assert_eq!(
        problems(&load),
        vec![(at(1, 4), Severity::Error, Problem::NotADigit)]
    );
}

#[test]
fn a_call_address_outside_the_memory_loads_nothing() {
    for range in RANGES {
        let mem = memory(range, 8);
        let (low, high) = (mem.low(), mem.high());
        for (address, problem, which) in [
            (high + 1, Problem::StartOutOfRange, "start"),
            (low - 1, Problem::StartOutOfRange, "start"),
        ] {
            let load = hex_load("11 22", &mem, Some(address), None);
            assert!(load.writes.is_empty());
            assert_eq!(problems(&load), vec![(None, Severity::Error, problem)]);
            assert_eq!(
                load.diagnostics[0].to_string(),
                format!(
                    "error: the {which} address {address} is not one of the memory's, {low} to {high}"
                )
            );
        }
        for finish in [high + 1, low - 1] {
            let load = hex_load("11 22", &mem, Some(low), Some(finish));
            assert!(load.writes.is_empty());
            assert_eq!(
                problems(&load),
                vec![(None, Severity::Error, Problem::FinishOutOfRange)]
            );
        }
    }
}

#[test]
fn a_character_that_is_not_a_digit_ends_the_load() {
    for range in RANGES {
        let mem = memory(range, 8);
        for (base, text, line, column, c) in [
            (Base::Hex, "11 g4 33", 1, 4, 'g'),
            (Base::Hex, "11 ?2", 1, 4, '?'),
            (Base::Hex, "11 # 22", 1, 4, '#'),
            (Base::Hex, "11/1 22", 1, 3, '/'),
            (Base::Hex, "11 */ 22", 1, 4, '*'),
            (Base::Hex, "11\u{b}22", 1, 3, '\u{b}'),
            (Base::Hex, "11\u{0}22", 1, 3, '\u{0}'),
            (Base::Hex, "11 \u{e9}", 1, 4, '\u{e9}'),
            (Base::Binary, "1011\n2001", 2, 1, '2'),
            (Base::Binary, "11 a", 1, 4, 'a'),
            (Base::Binary, "#", 1, 1, '#'),
        ] {
            let load = read(text, &mem, base, None, None);
            // The words before the character stay.
            let before = match (base, text.as_bytes()[0], text == "#") {
                (_, b'#', _) => "",
                (Base::Hex, _, _) => "0=11",
                (Base::Binary, b'1', _) if text.starts_with("1011") => "0=0b",
                (Base::Binary, _, _) => "0=03",
            };
            assert_eq!(shown(&load, &mem), before, "{text:?}");
            assert_eq!(
                problems(&load),
                vec![(at(line, column), Severity::Error, Problem::NotADigit)],
                "{text:?}"
            );
            let name = match base {
                Base::Hex => "hexadecimal",
                Base::Binary => "binary",
            };
            assert_eq!(
                load.diagnostics[0].to_string(),
                format!("{line}:{column}: error: `{c}` is not a {name} digit, white space, a comment or `@`"),
                "{text:?}"
            );
        }
    }
}

#[test]
fn an_at_without_an_address_ends_the_load() {
    for range in RANGES {
        let mem = memory(range, 8);
        for (text, line, column, before) in [
            ("@ 2 11", 1, 1, 0),
            ("@\t2 11", 1, 1, 0),
            ("@x 11", 1, 1, 0),
            ("@_2 11", 1, 1, 0),
            ("@/*a*/2 11", 1, 1, 0),
            ("@//c\n2", 1, 1, 0),
            ("@", 1, 1, 0),
            ("11 @1_ 22", 1, 4, 1),
            ("11 22 @", 1, 7, 2),
        ] {
            let load = hex_load(text, &mem, None, None);
            assert_eq!(load.writes.len(), before, "{text:?}");
            assert_eq!(
                problems(&load),
                vec![(at(line, column), Severity::Error, Problem::NoAddress)],
                "{text:?}"
            );
            assert_eq!(
                load.diagnostics[0].to_string(),
                format!(
                    "{line}:{column}: error: `@` is not followed at once by a hexadecimal address"
                ),
                "{text:?}"
            );
        }
    }
}

#[test]
fn a_comment_the_file_does_not_close_ends_with_the_file() {
    for range in RANGES {
        let mem = memory(range, 8);
        let load = hex_load("11 22 /* never closed\n33 44\n", &mem, None, None);
        assert_eq!(shown(&load, &mem), "0=11 1=22");
        assert_eq!(
            problems(&load),
            vec![
                (at(1, 7), Severity::Warning, Problem::OpenComment),
                (at(3, 1), Severity::Warning, Problem::TooFewWords),
            ]
        );
        assert_eq!(
            load.diagnostics[0].to_string(),
            "1:7: warning: the comment is not closed, so it ends with the file"
        );
        let load = hex_load("11 22 /* never closed 33 44", &mem, None, None);
        assert_eq!(
            problems(&load),
            vec![
                (at(1, 7), Severity::Warning, Problem::OpenComment),
                (at(1, 28), Severity::Warning, Problem::TooFewWords),
            ]
        );
        let load = hex_load("11 /*", &mem, None, None);
        assert_eq!(
            problems(&load),
            vec![
                (at(1, 4), Severity::Warning, Problem::OpenComment),
                (at(1, 6), Severity::Warning, Problem::TooFewWords),
            ]
        );
    }
}

#[test]
fn a_two_state_element_reads_x_and_z_as_zero() {
    let mem = Memory {
        two_state: true,
        ..memory((0, 3), 8)
    };
    loaded(
        &hex_load("x1 z2 1x zz", &mem, None, None),
        &mem,
        &[(0, "01"), (1, "02"), (2, "10"), (3, "00")],
    );
    let narrow = Memory {
        two_state: true,
        ..memory((0, 3), 4)
    };
    loaded(
        &bin_load("x1z0 1_0 zzzz x", &narrow, None, None),
        &narrow,
        &[(0, "4"), (1, "2"), (2, "0"), (3, "0")],
    );
}

#[test]
fn the_extreme_addresses_are_bounded() {
    let mem = memory((i64::MAX - 1, i64::MAX), 8);
    let load = hex_load("11 22 33", &mem, None, None);
    assert_eq!(
        load.writes
            .iter()
            .map(|(address, _)| *address)
            .collect::<Vec<_>>(),
        vec![i64::MAX - 1, i64::MAX]
    );
    assert_eq!(
        problems(&load),
        vec![(at(1, 7), Severity::Warning, Problem::TooManyWords)]
    );
    let mem = memory((i64::MIN, i64::MIN + 1), 8);
    let load = hex_load("11 22 33", &mem, None, None);
    assert_eq!(
        load.writes
            .iter()
            .map(|(address, _)| *address)
            .collect::<Vec<_>>(),
        vec![i64::MIN, i64::MIN + 1]
    );
    assert_eq!(
        problems(&load),
        vec![(at(1, 7), Severity::Warning, Problem::TooManyWords)]
    );
    let mem = memory((i64::MIN, i64::MAX), 8);
    let load = hex_load("11 22 33", &mem, None, None);
    assert_eq!(
        problems(&load),
        vec![(at(1, 9), Severity::Warning, Problem::TooFewWords)]
    );
    assert_eq!(
        load.diagnostics[0].message,
        "the file has 3 words for the 18446744073709551616 addresses of the range \
         -9223372036854775808 to 9223372036854775807; the rest keep their value"
    );
    assert_eq!(
        load.writes
            .iter()
            .map(|(address, _)| *address)
            .collect::<Vec<_>>(),
        vec![i64::MIN, i64::MIN + 1, i64::MIN + 2]
    );
    for mem in [
        memory((i64::MAX - 1, i64::MAX), 8),
        memory((i64::MIN, i64::MAX), 8),
        memory((0, 3), 8),
    ] {
        // An address above every address a memory can have is outside it.
        for text in [
            "@FFFFFFFFFFFFFFFE 11",
            "@FFFFFFFFFFFFFFFF 11",
            "@10000000000000000 11",
        ] {
            let load = hex_load(text, &mem, None, None);
            assert!(load.writes.is_empty(), "{text}");
            assert_eq!(
                problems(&load),
                vec![(at(1, 1), Severity::Error, Problem::AddressOutOfRange)],
                "{text}"
            );
        }
    }
    let pair = words(&["10101010", "10101010"]);
    assert_eq!(
        write(
            &pair,
            i64::MAX - 1,
            Base::Hex,
            Some(i64::MAX),
            Some(i64::MAX - 1)
        )
        .0,
        "aa\naa\n"
    );
    assert_eq!(
        write(
            &pair,
            i64::MIN,
            Base::Hex,
            Some(i64::MIN),
            Some(i64::MIN + 1)
        )
        .0,
        "aa\naa\n"
    );
}

#[test]
fn malformed_files_never_panic() {
    let texts = [
        "", "@", "@@", "/**/", "/*", "//", "1/", "@/", "@/*", "@*", "_", "__", "@_", "@ x", "@0x",
        "@-1", "x", "?", "1@2", "@1@", "/*/", "/***/", "1/*", "@1/*", "\r", "\n\r\n", "\u{0}",
        "@\u{0}", "11\u{0}",
    ];
    for range in RANGES {
        let mem = memory(range, 8);
        for text in texts {
            for base in [Base::Binary, Base::Hex] {
                for (start, finish) in [
                    (None, None),
                    (Some(mem.low()), None),
                    (Some(mem.high()), Some(mem.low())),
                ] {
                    let load = read(text, &mem, base, start, finish);
                    assert!(
                        load.writes
                            .iter()
                            .all(|(address, _)| mem.low() <= *address && *address <= mem.high()),
                        "{text:?} {range:?}"
                    );
                }
            }
        }
    }
}

fn words(pattern: &[&str]) -> Vec<Vec4> {
    pattern.iter().map(|text| bits(text)).collect()
}

#[test]
fn the_writer_writes_one_word_a_line() {
    let mem = words(&["00010001", "00100010", "00110011", "01000100"]);
    assert_eq!(
        write(&mem, 0, Base::Hex, None, None),
        ("11\n22\n33\n44\n".to_owned(), vec![])
    );
    assert_eq!(
        write(&mem, 0, Base::Binary, None, None),
        (
            "00010001\n00100010\n00110011\n01000100\n".to_owned(),
            vec![]
        )
    );
    // The lowest address first, whichever way the range was declared.
    assert_eq!(write(&mem, 4, Base::Hex, None, None).0, "11\n22\n33\n44\n");
    assert_eq!(write(&mem, 0, Base::Hex, Some(1), None).0, "22\n33\n44\n");
    assert_eq!(write(&mem, 0, Base::Hex, Some(1), Some(2)).0, "22\n33\n");
    assert_eq!(
        write(&mem, 0, Base::Hex, Some(3), Some(0)).0,
        "44\n33\n22\n11\n"
    );
    assert_eq!(
        write(&mem, 0, Base::Hex, Some(3), Some(1)).0,
        "44\n33\n22\n"
    );
    assert_eq!(write(&mem, 4, Base::Hex, Some(5), Some(6)).0, "22\n33\n");
    assert_eq!(
        write(&mem, 4, Base::Hex, Some(7), Some(4)).0,
        "44\n33\n22\n11\n"
    );
    assert_eq!(write(&mem, 0, Base::Hex, Some(2), Some(2)).0, "33\n");
    assert_eq!(
        write(&[], 0, Base::Hex, None, None),
        (String::new(), vec![])
    );
}

#[test]
fn the_writer_writes_every_digit_of_the_width() {
    let wide = words(&[
        &format!("1{}", "0".repeat(32)),
        &format!("1{}", "01".repeat(16)),
        &format!("0{}", "1".repeat(32)),
        &"1".repeat(128),
    ]);
    assert_eq!(
        write(&wide, 0, Base::Hex, None, None).0,
        "100000000\n155555555\n0ffffffff\nffffffffffffffffffffffffffffffff\n"
    );
    let ones = words(&["1", "0", "x", "z"]);
    assert_eq!(write(&ones, 0, Base::Hex, None, None).0, "1\n0\nx\nz\n");
    assert_eq!(write(&ones, 0, Base::Binary, None, None).0, "1\n0\nx\nz\n");
}

#[test]
fn the_writer_writes_a_partly_unknown_digit_as_display_does() {
    // The text Icarus Verilog 13.0 writes for these words.
    let mem = words(&[
        "xxx10000", "zz010001", "xz100001", "0101xxxx", "xxxxzzzz", "1z0x1000",
    ]);
    assert_eq!(
        write(&mem, 0, Base::Hex, None, None).0,
        "X0\nZ1\nX1\n5x\nxz\nX8\n"
    );
    assert_eq!(
        write(&mem, 0, Base::Binary, None, None).0,
        "xxx10000\nzz010001\nxz100001\n0101xxxx\nxxxxzzzz\n1z0x1000\n"
    );
    // Read back, each digit stands alone: `X` is four unknown bits, so the
    // known bit the writer had beside three unknown ones is not kept.
    let mem = memory((0, 5), 8);
    let load = hex_load("X0 Z1 1x", &mem, None, None);
    assert_eq!(shown(&load, &mem), "0=x0 1=z1 2=1x");
}

#[test]
fn the_writer_refuses_an_address_outside_the_words() {
    let mem = words(&["00010001", "00100010", "00110011", "01000100"]);
    for (start, finish, problem, message) in [
        (
            Some(2),
            Some(9),
            Problem::FinishOutOfRange,
            "error: the finish address 9 is not one of the memory's, 0 to 3",
        ),
        (
            Some(9),
            None,
            Problem::StartOutOfRange,
            "error: the start address 9 is not one of the memory's, 0 to 3",
        ),
        (
            None,
            Some(4),
            Problem::FinishOutOfRange,
            "error: the finish address 4 is not one of the memory's, 0 to 3",
        ),
        (
            Some(-1),
            None,
            Problem::StartOutOfRange,
            "error: the start address -1 is not one of the memory's, 0 to 3",
        ),
    ] {
        let (text, diagnostics) = write(&mem, 0, Base::Hex, start, finish);
        assert_eq!(text, "");
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(
            (diagnostics[0].problem, diagnostics[0].severity),
            (problem, Severity::Error)
        );
        assert_eq!(diagnostics[0].to_string(), message);
    }
    assert_eq!(write(&[], 0, Base::Hex, Some(0), None).1.len(), 1);
}

/// The units a pattern is made of: four bits each for a hexadecimal file,
/// where an unknown digit is whole, and one bit each for a binary file.
const PATTERN: [&str; 6] = ["0000", "1111", "0101", "1010", "xxxx", "zzzz"];

/// The words of a memory of `count` elements at `width`, made of the four
/// states and turning over the pattern from one word to the next.
fn pattern(count: usize, width: u32, base: Base) -> Vec<Vec4> {
    let per = match base {
        Base::Binary => 1,
        Base::Hex => 4,
    };
    (0..count)
        .map(|index| {
            let mut text = String::new();
            let mut unit = 0;
            while text.len() < width as usize {
                text.push_str(&PATTERN[(index * 5 + unit * 2 + 1) % PATTERN.len()][..per]);
                unit += 1;
            }
            bits(&text[text.len() - width as usize..])
        })
        .collect()
}

#[test]
fn reading_what_the_writer_wrote_gives_the_same_memory() {
    for width in [1u32, 8, 33, 128] {
        for range in [(0, 3), (3, 0), (4, 7), (-2, 1)] {
            let mem = memory(range, width);
            let (low, high) = (mem.low(), mem.high());
            let count = (high - low + 1) as usize;
            for base in [Base::Binary, Base::Hex] {
                let original = pattern(count, width, base);
                let flat: Vec<Bit> = original.iter().flat_map(Vec4::to_bits).collect();
                for bit in Bit::ALL {
                    assert!(flat.contains(&bit), "{base:?} {width}");
                }
                let (text, diagnostics) = write(&original, low, base, None, None);
                assert_eq!(diagnostics, []);
                let load = read(&text, &mem, base, None, None);
                assert_eq!(load.diagnostics, [], "{text}");
                let mut found = vec![Vec4::unknown(width); count];
                for (address, value) in &load.writes {
                    found[(address - low) as usize] = value.clone();
                }
                assert_eq!(found, original, "{base:?} {width} {range:?}");
                // A descending call, and a start address alone.
                let (text, _) = write(&original, low, base, Some(high), Some(low));
                let load = read(&text, &mem, base, Some(high), Some(low));
                assert_eq!(load.diagnostics, [], "{text}");
                let mut found = vec![Vec4::unknown(width); count];
                for (address, value) in &load.writes {
                    found[(address - low) as usize] = value.clone();
                }
                assert_eq!(found, original, "{base:?} {width} {range:?}");
                let (text, _) = write(&original, low, base, Some(low + 1), None);
                let load = read(&text, &mem, base, Some(low + 1), None);
                assert_eq!(load.diagnostics, [], "{text}");
                assert_eq!(load.writes.len(), count - 1);
                assert_eq!(
                    load.writes
                        .iter()
                        .map(|(_, value)| value.clone())
                        .collect::<Vec<_>>(),
                    original[1..]
                );
            }
        }
    }
}
