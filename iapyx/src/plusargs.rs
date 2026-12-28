//! `$test$plusargs` and `$value$plusargs` over an ordered list of command-line
//! arguments (IEEE 1800-2017 §21.6).
//!
//! [`test()`] and [`value`] are pure. Each takes the arguments as bytes, in the
//! order the command line gave them; only those that start with `+` take part,
//! and the `+` is not part of what is matched. Nothing executes a task and no
//! command line is read.
//!
//! Where the standard does not settle a detail, or where the references depart
//! from it, `docs/formatted-input.md` records the choice. Unlike
//! [`scan`](crate::scan), which reads a field out of a longer input, a
//! conversion here takes the whole remainder of the argument: one character
//! that the conversion does not allow makes the value `'bx`.

use iapyx_value::{Bit, Sign, Vec4};

use crate::scan::{Destination, Value};
use crate::typing::literal::digits;
use crate::typing::value::{collapse_unknown, convert_string_bits, unsigned_real};

/// Why a [`value`] call did not do what its format string asks, or did it
/// only in part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// No `%` with one of the conversions of §21.6 after its leading zeros.
    /// The call returns 0 and assigns nothing.
    BadFormat,
    /// Characters after the conversion, which are ignored.
    TrailingText,
    /// The remainder has a character the conversion does not allow, and `'bx`
    /// was assigned.
    IllegalCharacters,
    /// A conversion that cannot write a destination of this type. The call
    /// matched, so it returns nonzero, and assigns nothing.
    Incompatible,
}

/// What a [`value`] call does.
#[derive(Clone, Debug, PartialEq)]
pub struct Valued {
    /// Whether the call returns a nonzero integer.
    pub found: bool,
    /// What it assigns; `None` leaves the destination as it was.
    pub value: Option<Value>,
    pub problem: Option<Problem>,
}

/// `$test$plusargs(string)`: whether an argument starts with `+` followed by
/// `string`, case included. Leading NUL bytes of `string`, the padding of an
/// integral variable, are not part of it (§21.6).
#[must_use]
pub fn test<A: AsRef<[u8]>>(arguments: &[A], string: &[u8]) -> bool {
    remainder(arguments, without_leading_nuls(string)).is_some()
}

/// `$value$plusargs(user_string, variable)`: the remainder of the first
/// argument that matches the text of `user_string` before its conversion,
/// converted for `destination` (§21.6). `%%` in that text is one `%`.
#[must_use]
pub fn value<A: AsRef<[u8]>>(
    arguments: &[A],
    user_string: &[u8],
    destination: Destination,
) -> Valued {
    let mut out = Valued {
        found: false,
        value: None,
        problem: None,
    };
    let Some((prefix, conversion, trailing)) = split(without_leading_nuls(user_string)) else {
        out.problem = Some(Problem::BadFormat);
        return out;
    };
    let Some(text) = remainder(arguments, &prefix) else {
        return out;
    };
    out.found = true;
    if trailing {
        out.problem = Some(Problem::TrailingText);
    }
    match convert(text, conversion, destination) {
        Ok((value, legal)) => {
            out.value = Some(value);
            if !legal {
                out.problem = Some(Problem::IllegalCharacters);
            }
        }
        Err(problem) => out.problem = Some(problem),
    }
    out
}

fn without_leading_nuls(string: &[u8]) -> &[u8] {
    let start = string.iter().position(|&byte| byte != 0);
    &string[start.unwrap_or(string.len())..]
}

/// What follows `prefix` in the first plusarg that starts with it.
fn remainder<'a, A: AsRef<[u8]>>(arguments: &'a [A], prefix: &[u8]) -> Option<&'a [u8]> {
    arguments
        .iter()
        .find_map(|argument| argument.as_ref().strip_prefix(b"+")?.strip_prefix(prefix))
}

/// The literal prefix of a user string, the letter of its conversion in lower
/// case, and whether anything follows it.
fn split(user_string: &[u8]) -> Option<(Vec<u8>, u8, bool)> {
    let mut prefix = Vec::new();
    let mut at = 0;
    while let Some(&byte) = user_string.get(at) {
        at += 1;
        if byte == b'%' {
            if user_string.get(at) != Some(&b'%') {
                let zeros = user_string[at..].iter().take_while(|&&b| b == b'0').count();
                let letter = user_string.get(at + zeros)?.to_ascii_lowercase();
                let trailing = user_string.len() > at + zeros + 1;
                return b"dohxbefgs"
                    .contains(&letter)
                    .then_some((prefix, letter, trailing));
            }
            at += 1;
        }
        prefix.push(byte);
    }
    None
}

/// The value assigned and whether every character of `text` was legal.
fn convert(text: &[u8], letter: u8, destination: Destination) -> Result<(Value, bool), Problem> {
    let real = matches!(letter, b'e' | b'f' | b'g');
    match destination {
        Destination::String if letter == b's' => Ok((Value::Str(text.to_vec()), true)),
        Destination::String => Err(Problem::Incompatible),
        Destination::Real if letter == b's' => Err(Problem::Incompatible),
        Destination::Real => {
            let number = if real {
                real_number(text)
            } else {
                integer(text, letter, None).map(|(bits, negative)| {
                    // An unknown bit converts to 0 (IEEE 1800-2017 §6.12.1).
                    let magnitude = unsigned_real(&collapse_unknown(&Vec4::from_bits(&bits)));
                    if negative {
                        -magnitude
                    } else {
                        magnitude
                    }
                })
            };
            // `'bx` in a real variable is 0.0 (§6.12.1).
            Ok((Value::Real(number.unwrap_or(0.0)), number.is_some()))
        }
        Destination::Integral {
            width, two_state, ..
        } => {
            let (mut bits, legal) = if letter == b's' {
                (convert_string_bits(text, width), true)
            } else if real {
                match real_number(text) {
                    Some(number) => (Vec4::from_real(width, number, two_state), true),
                    None => (Vec4::unknown(width), false),
                }
            } else {
                match integer(text, letter, Some(width)) {
                    Some((bits, negative)) => {
                        let value = digits::fit(&bits, width);
                        if negative {
                            (value.neg(width, Sign::Unsigned), true)
                        } else {
                            (value, true)
                        }
                    }
                    None => (Vec4::unknown(width), false),
                }
            };
            if two_state {
                bits = collapse_unknown(&bits);
            }
            Ok((Value::Bits(bits), legal))
        }
    }
}

/// `%e`, `%f` and `%g`: a decimal real, `inf` or `nan`, which white space may
/// precede as both references allow. No remainder is zero (§21.6).
fn real_number(text: &[u8]) -> Option<f64> {
    if text.is_empty() {
        return Some(0.0);
    }
    std::str::from_utf8(text)
        .ok()?
        .trim_ascii_start()
        .parse()
        .ok()
}

/// `%b`, `%o`, `%d`, `%h` and `%x`: the bits of the magnitude, most
/// significant first, and whether a `-` stood before it. `_` may follow a
/// digit; `x`, `z` and `?` are digits of the based conversions and, alone,
/// the whole value of `%d` (IEEE 1800-2017 §5.7.1). `None` for a character
/// that is not allowed. No remainder is zero (§21.6).
///
/// `width` bounds the bits of a decimal number; without one, all are kept.
fn integer(text: &[u8], letter: u8, width: Option<u32>) -> Option<(Vec<Bit>, bool)> {
    if text.is_empty() {
        return Some((vec![Bit::Zero], false));
    }
    let (negative, number) = match text {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, text),
    };
    let (&first, rest) = number.split_first()?;
    if first == b'_' {
        return None;
    }
    let (radix, per_digit) = match letter {
        b'b' => (2, 1),
        b'o' => (8, 3),
        b'd' => (10, 0),
        _ => (16, 4),
    };
    if letter == b'd' {
        if let Some(bit) = unknown(first) {
            let alone = rest.iter().all(|&byte| byte == b'_');
            return (alone && number.len() == text.len()).then(|| (vec![bit], false));
        }
        if !number
            .iter()
            .all(|byte| byte.is_ascii_digit() || *byte == b'_')
        {
            return None;
        }
        let number = std::str::from_utf8(number).ok()?;
        // A decimal digit is less than four bits.
        let width = width
            .unwrap_or_else(|| u32::try_from(number.len().saturating_mul(4)).unwrap_or(u32::MAX));
        let bits = digits::decimal(number, width).ok()?;
        return Some((bits, negative));
    }
    let mut bits = Vec::new();
    for &byte in number {
        if byte == b'_' {
            continue;
        }
        if let Some(bit) = unknown(byte) {
            bits.extend(std::iter::repeat_n(bit, per_digit));
        } else {
            let digit = char::from(byte).to_digit(radix)?;
            bits.extend(
                (0..per_digit)
                    .rev()
                    .map(|shift| Bit::from_bool(digit >> shift & 1 == 1)),
            );
        }
    }
    Some((bits, negative))
}

fn unknown(byte: u8) -> Option<Bit> {
    match byte {
        b'x' | b'X' => Some(Bit::X),
        b'z' | b'Z' | b'?' => Some(Bit::Z),
        _ => None,
    }
}
