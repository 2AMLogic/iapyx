//! The escape sequences of a string literal, read one way by every stage
//! (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9). A string literal is a
//! vector of eight bits a character, so every escape sequence reads exactly
//! one byte, and a backslash and a line break read none. The typing layer,
//! expression elaboration, the plan's constant evaluation and the
//! preprocessor's `` `elsif `` expression all read a literal through
//! [`unescape`], so no two of them disagree on what a literal holds.
//!
//! An escape sequence neither standard defines is not decided here. The
//! literal holds the character after the backslash, and the sequence is
//! handed back in [`Unescaped::undefined`], at its backslash, for the stage
//! to report.
//!
//! ```
//! let read = iapyx_syntax::string::unescape("\"a\\x41\\101\"");
//! assert_eq!(read.bytes, b"aAA");
//! assert!(read.undefined.is_empty());
//! let read = iapyx_syntax::string::unescape("\"\\d\"");
//! assert_eq!(read.bytes, b"d");
//! assert_eq!(read.undefined[0].message(), "unknown escape sequence `\\d`");
//! ```

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// A string literal read: its bytes and what the standard leaves to the
/// reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unescaped {
    /// The literal's bytes: one a character and one an escape sequence.
    pub bytes: Vec<u8>,
    /// Each escape sequence neither standard defines, in source order.
    pub undefined: Vec<Undefined>,
    /// Whether an octal escape reads the null character, as `\0` and
    /// `\000` do (IEEE 1364-2005 §2.6.1). `\x00` reads the same byte
    /// without it.
    pub null: bool,
}

/// An escape sequence neither standard defines: a backslash and the
/// character after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Undefined {
    /// Where the backslash stands, in bytes from the start of the literal
    /// as [`unescape`] read it.
    pub offset: u32,
    /// The character after the backslash.
    pub character: char,
}

impl Undefined {
    /// The diagnostic: `unknown escape sequence `\d``.
    pub fn message(&self) -> String {
        format!("unknown escape sequence `\\{}`", self.character)
    }
}

/// Reads the escape sequences of a string literal: `literal` is its token,
/// quotes included, or its body without them. The offsets of what it hands
/// back count from the start of `literal`.
pub fn unescape(literal: &str) -> Unescaped {
    let (body, quote) = match literal
        .strip_prefix('"')
        .and_then(|body| body.strip_suffix('"'))
    {
        Some(body) => (body, 1),
        None => (literal, 0),
    };
    let bytes = body.as_bytes();
    let mut out = Unescaped {
        bytes: Vec::with_capacity(bytes.len()),
        undefined: Vec::new(),
        null: false,
    };
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        index += 1;
        if byte != b'\\' {
            out.bytes.push(byte);
            continue;
        }
        // A backslash and a line break continue the string on the next line
        // (IEEE 1800-2017 §5.9), with a bare line feed or a carriage return
        // before one.
        match bytes.get(index) {
            Some(b'\n') => {
                index += 1;
                continue;
            }
            Some(b'\r') if bytes.get(index + 1) == Some(&b'\n') => {
                index += 2;
                continue;
            }
            _ => {}
        }
        // A backslash that ends the literal is a character.
        let Some(&next) = bytes.get(index) else {
            out.bytes.push(b'\\');
            break;
        };
        index += 1;
        match next {
            // IEEE 1364-2005 §2.6.1.
            b'n' => out.bytes.push(b'\n'),
            b't' => out.bytes.push(b'\t'),
            b'\\' => out.bytes.push(b'\\'),
            b'"' => out.bytes.push(b'"'),
            // IEEE 1800-2017 §5.9.2.
            b'v' => out.bytes.push(0x0b),
            b'f' => out.bytes.push(0x0c),
            b'a' => out.bytes.push(0x07),
            // One to three octal digits, kept to the eight bits a character
            // holds (IEEE 1364-2005 §2.6.1).
            b'0'..=b'7' => {
                let mut value = u32::from(next - b'0');
                let mut digits = 1;
                while digits < 3 {
                    let Some(digit @ b'0'..=b'7') = bytes.get(index).copied() else {
                        break;
                    };
                    value = value * 8 + u32::from(digit - b'0');
                    index += 1;
                    digits += 1;
                }
                out.null |= value == 0;
                out.bytes.push(value as u8);
            }
            // One or two hexadecimal digits (IEEE 1800-2017 §5.9.2); with
            // none, `\x` is an escape the standard does not define.
            b'x' => {
                let mut value = 0u8;
                let mut digits = 0;
                while digits < 2 {
                    let Some(digit) = bytes
                        .get(index)
                        .copied()
                        .filter(|byte| byte.is_ascii_hexdigit())
                    else {
                        break;
                    };
                    value = value * 16 + (digit as char).to_digit(16).unwrap_or(0) as u8;
                    index += 1;
                    digits += 1;
                }
                if digits == 0 {
                    index = undefined(&mut out, body, quote, index - 1);
                } else {
                    out.bytes.push(value);
                }
            }
            _ => index = undefined(&mut out, body, quote, index - 1),
        }
    }
    out
}

/// Records the undefined escape whose character starts at `at` in `body`,
/// one past the backslash, and tells where the next character starts.
fn undefined(out: &mut Unescaped, body: &str, quote: u32, at: usize) -> usize {
    let character = body[at..]
        .chars()
        .next()
        .expect("a character after the backslash");
    out.undefined.push(Undefined {
        offset: quote + at as u32 - 1,
        character,
    });
    let mut encoded = [0u8; 4];
    out.bytes
        .extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
    at + character.len_utf8()
}
