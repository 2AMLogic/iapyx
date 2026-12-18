//! The one reader of a string literal's escape sequences, which the typing
//! layer, expression elaboration, the plan's constant evaluation and the
//! preprocessor's `` `elsif `` expression all use (IEEE 1364-2005 §2.6.1;
//! IEEE 1800-2017 §5.9). A string is a vector of eight bits a character, so
//! every escape reads exactly one byte, or none for a line continuation.

use iapyx_syntax::string::{unescape, Undefined, Unescaped};

/// The bytes of `literal`, which reports nothing and holds no null escape.
fn bytes(literal: &str) -> Vec<u8> {
    let read = unescape(literal);
    assert_eq!(
        read,
        Unescaped {
            bytes: read.bytes.clone(),
            undefined: Vec::new(),
            null: false,
        },
        "{literal}"
    );
    read.bytes
}

#[test]
fn a_character_is_itself_and_the_quotes_are_dropped() {
    assert_eq!(bytes("\"ab\""), b"ab");
    assert_eq!(bytes("\"\""), b"");
    assert_eq!(bytes("\"a b~\""), b"a b~");
    // A body without its quotes reads the same.
    assert_eq!(bytes("ab"), b"ab");
}

#[test]
fn the_special_characters_of_verilog_2005() {
    // IEEE 1364-2005 §2.6.1, Table 2-2.
    assert_eq!(bytes("\"\\n\""), b"\n");
    assert_eq!(bytes("\"\\t\""), b"\t");
    assert_eq!(bytes("\"\\\\\""), b"\\");
    assert_eq!(bytes("\"\\\"\""), b"\"");
    assert_eq!(bytes("\"a\\nb\\tc\\\\d\""), b"a\nb\tc\\d");
}

#[test]
fn the_control_and_hexadecimal_escapes_of_ieee_1800() {
    // IEEE 1800-2017 §5.9.2, Table 5-4: `\v`, `\f`, `\a`, and `\xhh`, one
    // or two hexadecimal digits and no more.
    assert_eq!(bytes("\"\\v\\f\\a\""), b"\x0b\x0c\x07");
    assert_eq!(bytes("\"\\x41\""), b"A");
    assert_eq!(bytes("\"\\x4\""), b"\x04");
    assert_eq!(bytes("\"\\xff\""), b"\xff");
    assert_eq!(bytes("\"\\xFF\""), b"\xff");
    assert_eq!(bytes("\"\\x4142\""), b"A42");
    assert_eq!(bytes("\"\\101\\x42\""), b"AB");
}

#[test]
fn an_octal_escape_takes_at_most_three_digits_and_keeps_eight_bits() {
    // IEEE 1364-2005 §2.6.1: one to three octal digits, and implementations
    // may issue an error above 255. Icarus Verilog 13.0 and Verilator 5.054
    // keep the low eight bits and report nothing, so `"\400"` is `0` and
    // `"\777"` is `255`, each one byte.
    assert_eq!(bytes("\"\\101\""), b"A");
    assert_eq!(bytes("\"\\1\""), b"\x01");
    assert_eq!(bytes("\"\\7\""), b"\x07");
    assert_eq!(bytes("\"\\377\""), b"\xff");
    assert_eq!(bytes("\"\\400\""), b"\x00");
    assert_eq!(bytes("\"\\777\""), b"\xff");
    // A fourth octal digit is a character.
    assert_eq!(bytes("\"\\1011\""), b"A1");
}

#[test]
fn a_backslash_and_a_line_break_continue_the_string() {
    // Both references read `"a\<newline>b"` as `ab`, with a bare line feed
    // and with a carriage return before it.
    assert_eq!(bytes("\"a\\\nb\""), b"ab");
    assert_eq!(bytes("\"a\\\r\nb\""), b"ab");
    assert_eq!(bytes("\"\\\nab\""), b"ab");
    assert_eq!(bytes("\"a\\\n\\nb\""), b"a\nb");
}

#[test]
fn an_escape_the_standard_does_not_define_is_handed_back_with_its_backslash() {
    // `\d`, `\q`, `\r` and `\x` with no digit are in neither table; the
    // literal holds the character after the backslash, as Icarus Verilog
    // 13.0 holds `\d`, `\q` and `\r`, and each is handed back at its
    // backslash for the caller to report.
    let read = unescape("\"\\q\"");
    assert_eq!(read.bytes, b"q");
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 1,
            character: 'q'
        }]
    );
    assert_eq!(read.undefined[0].message(), "unknown escape sequence `\\q`");

    let read = unescape("\"a\\db\"");
    assert_eq!(read.bytes, b"adb");
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 2,
            character: 'd'
        }]
    );

    let read = unescape("\"\\x\"");
    assert_eq!(read.bytes, b"x");
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 1,
            character: 'x'
        }]
    );

    // `\x` followed by a character that is not a hexadecimal digit.
    let read = unescape("\"\\xg\"");
    assert_eq!(read.bytes, b"xg");
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 1,
            character: 'x'
        }]
    );

    let read = unescape("\"\\r\"");
    assert_eq!(read.bytes, b"r");
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 1,
            character: 'r'
        }]
    );

    // Each occurrence is its own, in source order, wherever it stands.
    let read = unescape("\"a\\q\\qb\"");
    assert_eq!(read.bytes, b"aqqb");
    assert_eq!(
        read.undefined,
        [
            Undefined {
                offset: 2,
                character: 'q'
            },
            Undefined {
                offset: 4,
                character: 'q'
            },
        ]
    );

    // Without its quotes the offsets start at the body.
    let read = unescape("\\q");
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 0,
            character: 'q'
        }]
    );

    // A character outside ASCII is one character, and its bytes follow it.
    let read = unescape("\"\\éb\"");
    assert_eq!(read.bytes, "éb".as_bytes());
    assert_eq!(
        read.undefined,
        [Undefined {
            offset: 1,
            character: 'é'
        }]
    );

    // A defined escape is handed back as nothing to report.
    assert!(unescape("\"\\n\\t\\\\\\\"\\v\\f\\a\\x41\\101\\\"")
        .undefined
        .is_empty());
}

#[test]
fn a_null_octal_escape_is_noted_and_a_null_hexadecimal_escape_is_not() {
    assert!(unescape("\"\\0\"").null);
    assert!(unescape("\"\\00\"").null);
    assert!(unescape("\"\\000\"").null);
    assert!(unescape("\"a\\0b\"").null);
    assert_eq!(unescape("\"a\\000b\"").bytes, b"a\x00b");
    assert!(!unescape("\"\\x00\"").null);
    assert_eq!(unescape("\"\\x00\"").bytes, [0]);
    assert!(!unescape("\"\\1\"").null);
    assert!(!unescape("\"ab\"").null);
    // A fourth octal digit ends the escape before it.
    assert_eq!(unescape("\"\\08\"").bytes, b"\x008");
}

#[test]
fn a_lone_backslash_at_the_end_is_itself() {
    assert_eq!(bytes("a\\"), b"a\\");
}
