//! The formatted input of `$sscanf` and `$fscanf`: a buffer of bytes and a
//! format into the values the call assigns (IEEE 1364-2005 §17.2.4.3; IEEE
//! 1800-2017 §21.3.3).
//!
//! [`read`] is pure. It takes the input as bytes, the format as bytes, the
//! type of each destination and what `%t` needs from a
//! [`Context`](crate::format::Context), and returns the assignments in order,
//! what the call returns, how many bytes it consumed and one diagnostic per
//! broken rule. Nothing executes a task and no file is read: a file caller
//! passes the bytes it holds and seeks to where `consumed` says, and a
//! literal that did not match stays where the next read finds it.
//! [`Scanned::reached_end`] tells that caller, [`crate::files`], whether
//! more bytes could have changed the result.
//!
//! The scan stops at the first failure. The assignments made before it stay
//! and the call returns their number, or `-1` when the input ended before any
//! of them. A format the references refuse is reported and ends the scan as
//! well, without a fabricated value.
//!
//! Where the standard does not settle a detail, the rule is the one both
//! references follow; where they part, `docs/formatted-input.md` records it.

use std::cell::Cell;

use iapyx_value::{Bit, Sign, Vec4};

use crate::format::{Context, MAX_FIELD_WIDTH};
use crate::typing::literal::digits;
use crate::typing::value::{collapse_unknown, convert_string_bits, unsigned_real};

/// A destination of the call: what the kernel knows about a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// An integral variable of `width` bits, signed or unsigned. One that
    /// holds two states only (`bit`, `byte`, `shortint`, `int` and
    /// `longint`) reads `x` and `z` as 0 (IEEE 1800-2017 §21.4.2).
    Integral {
        width: u32,
        sign: Sign,
        two_state: bool,
    },
    /// A `real` or `shortreal` variable.
    Real,
    /// A `string` variable.
    String,
}

/// The value a conversion assigns.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The bits of an integral destination, at its width.
    Bits(Vec4),
    /// The value of a real destination.
    Real(f64),
    /// The bytes written to a string destination.
    Str(Vec<u8>),
}

/// What a diagnostic reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A conversion that assigns, with no destination left for it. The scan
    /// ends.
    MissingDestination,
    /// A letter that names no input conversion, a capital one included. The
    /// scan ends.
    UnknownConversion,
    /// A flag or a precision, which input conversions do not take, a width
    /// on `%%`, or `*` or a width on `%u` and `%z`. The scan ends.
    Malformed,
    /// A `%` that ends the format string. The scan ends.
    TrailingPercent,
    /// A conversion the display tasks alone write: `%v`, `%l` and `%m` read
    /// nothing (IEEE 1364-2005 §17.1.1). The scan ends.
    Unsupported,
    /// A destination that cannot hold what the conversion reads. The scan
    /// ends.
    Incompatible,
    /// A width past [`MAX_FIELD_WIDTH`], which was applied. The scan goes on.
    TooLarge,
    /// A number with more digits than the destination holds. The high digits
    /// are dropped (IEEE 1364-2005 §2.5.1) and the scan goes on.
    WideValue,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub problem: Problem,
    /// The conversion as the format string writes it.
    pub conversion: Vec<u8>,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let what = match self.problem {
            Problem::MissingDestination => "has no destination",
            Problem::UnknownConversion => "names no input conversion",
            Problem::Malformed => "has a flag, a precision or a width it does not take",
            Problem::TrailingPercent => "ends the format string",
            Problem::Unsupported => "is written by the display tasks alone and reads nothing",
            Problem::Incompatible => "does not write a destination of this type",
            Problem::TooLarge => "asks for a width past the limit, which was applied",
            Problem::WideValue => {
                "reads more digits than the destination holds; the high ones are dropped"
            }
        };
        write!(f, "`{}` {what}", String::from_utf8_lossy(&self.conversion))
    }
}

/// What one call reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Scanned {
    /// Each assignment, in the order the format makes them: the index of the
    /// destination among those given, and its value. A suppressed conversion
    /// and a failed one assign nothing.
    pub assignments: Vec<(usize, Value)>,
    /// What the call returns: the number of assignments, or `None` for the
    /// `-1` of an input that ended before any assignment was made.
    pub count: Option<usize>,
    /// How many bytes of the input the scan consumed. A byte that a literal
    /// did not match is not among them.
    pub consumed: usize,
    /// Whether the scan looked for a byte past the end of the input. When it
    /// did not, a longer input with the same start gives the same result.
    pub reached_end: bool,
    pub diagnostics: Vec<Diagnostic>,
}

/// Reads `format` over `input` into destinations of the given types, as
/// `$sscanf` reads a string and `$fscanf` a file from its cursor.
#[must_use]
pub fn read(
    input: &[u8],
    format: &[u8],
    destinations: &[Destination],
    context: &Context<'_>,
) -> Scanned {
    let mut out = Scanned {
        assignments: Vec::new(),
        count: Some(0),
        consumed: 0,
        reached_end: false,
        diagnostics: Vec::new(),
    };
    let mut reader = Reader {
        input,
        at: 0,
        reached_end: Cell::new(false),
    };
    // Whether the input ended before the item a directive asked for.
    let mut ended = false;
    let mut next = 0;
    let mut f = 0;
    while let Some(&byte) = format.get(f) {
        if is_space(byte) {
            reader.skip_space();
            f += 1;
            continue;
        }
        if byte != b'%' {
            match reader.peek() {
                Some(got) if got == byte => {
                    reader.take();
                    f += 1;
                }
                Some(_) => break,
                None => {
                    ended = true;
                    break;
                }
            }
            continue;
        }
        let start = f;
        f += 1;
        let suppressed = format.get(f) == Some(&b'*');
        f += usize::from(suppressed);
        let mut too_large = false;
        let width = field_width(format, &mut f).map(|width| {
            too_large = width > MAX_FIELD_WIDTH;
            width.min(MAX_FIELD_WIDTH)
        });
        let Some(&letter) = format.get(f) else {
            report(&mut out, Problem::TrailingPercent, &format[start..]);
            break;
        };
        f += 1;
        let written = &format[start..f];
        if too_large {
            report(&mut out, Problem::TooLarge, written);
        }
        if letter == b'%' {
            if suppressed || width.is_some() {
                report(&mut out, Problem::Malformed, written);
                break;
            }
            match reader.peek() {
                Some(b'%') => {
                    reader.take();
                    continue;
                }
                Some(_) => break,
                None => {
                    ended = true;
                    break;
                }
            }
        }
        // The input conversions are named in lower case alone (IEEE
        // 1364-2005 §17.2.4.3); the `or %D` of §17.1.1.2 is for output.
        if letter.is_ascii_uppercase() {
            report(&mut out, Problem::UnknownConversion, written);
            break;
        }
        if !letter.is_ascii_lowercase() {
            report(&mut out, Problem::Malformed, written);
            break;
        }
        if let Some(problem) = match letter {
            b'b' | b'o' | b'd' | b'h' | b'x' | b'c' | b's' | b'f' | b'e' | b'g' | b't' | b'u'
            | b'z' => None,
            b'v' | b'l' | b'm' => Some(Problem::Unsupported),
            _ => Some(Problem::UnknownConversion),
        } {
            report(&mut out, problem, written);
            break;
        }
        let destination = if suppressed {
            if matches!(letter, b'u' | b'z') {
                report(&mut out, Problem::Malformed, written);
                break;
            }
            None
        } else {
            match destinations.get(next) {
                Some(&destination) => {
                    next += 1;
                    Some(destination)
                }
                None => {
                    report(&mut out, Problem::MissingDestination, written);
                    break;
                }
            }
        };
        if matches!(letter, b'u' | b'z') && width.is_some() {
            report(&mut out, Problem::Malformed, written);
            break;
        }
        if let Some(problem) = destination.and_then(|d| incompatible(letter, d)) {
            report(&mut out, problem, written);
            break;
        }
        let read = match letter {
            b'c' => character(&mut reader),
            b's' => string(&mut reader, width),
            b'u' | b'z' => unformatted(
                &mut reader,
                letter == b'z',
                destination.expect("a destination"),
            ),
            b'f' | b'e' | b'g' | b't' => real(&mut reader, width, letter, context),
            _ => number(&mut reader, letter, width),
        };
        match read {
            Read::Assigned(item) => {
                let Some(destination) = destination else {
                    continue;
                };
                let index = next - 1;
                match assign(item, destination) {
                    Ok((value, wide)) => {
                        if wide {
                            report(&mut out, Problem::WideValue, written);
                        }
                        out.assignments.push((index, value));
                    }
                    Err(problem) => {
                        report(&mut out, problem, written);
                        break;
                    }
                }
            }
            Read::NoMatch => break,
            Read::Ended => {
                ended = true;
                break;
            }
        }
    }
    out.count = if ended && out.assignments.is_empty() {
        None
    } else {
        Some(out.assignments.len())
    };
    out.consumed = reader.at;
    out.reached_end = reader.reached_end.get();
    out
}

fn report(out: &mut Scanned, problem: Problem, conversion: &[u8]) {
    out.diagnostics.push(Diagnostic {
        problem,
        conversion: conversion.to_vec(),
    });
}

/// The cursor over the input.
struct Reader<'a> {
    input: &'a [u8],
    at: usize,
    /// Set once a byte past the end of the input is asked for.
    reached_end: Cell<bool>,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        let byte = self.input.get(self.at).copied();
        if byte.is_none() {
            self.reached_end.set(true);
        }
        byte
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek();
        self.at += usize::from(byte.is_some());
        byte
    }

    /// Where a field of `width` characters at most ends, whether or not the
    /// input reaches that far.
    fn limit(&self, width: Option<usize>) -> usize {
        width.map_or(usize::MAX, |width| self.at.saturating_add(width))
    }

    /// Whether the input has a byte at `at` for a field that ends at
    /// `limit`.
    fn has(&self, at: usize, limit: usize) -> bool {
        if at >= limit {
            return false;
        }
        if at >= self.input.len() {
            self.reached_end.set(true);
            return false;
        }
        true
    }

    /// Passes over white space: a white space character of the format matches
    /// any amount of it in the input (IEEE 1364-2005 §17.2.4.3).
    fn skip_space(&mut self) {
        while self.peek().is_some_and(is_space) {
            self.at += 1;
        }
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// The field width at `at`, saturating, when a digit stands there.
fn field_width(format: &[u8], at: &mut usize) -> Option<usize> {
    let mut value: Option<usize> = None;
    while let Some(digit) = format.get(*at).filter(|byte| byte.is_ascii_digit()) {
        let digit = usize::from(digit - b'0');
        value = Some(value.unwrap_or(0).saturating_mul(10).saturating_add(digit));
        *at += 1;
    }
    value
}

/// What came of reading one item.
enum Read {
    /// The item was read.
    Assigned(Item),
    /// The input at the cursor is not an item of the conversion, and the
    /// cursor stayed before it.
    NoMatch,
    /// The input ended before the item was complete.
    Ended,
}

/// One item read from the input, before it is fitted to a destination.
enum Item {
    Number(Field),
    /// The bytes of `%c` and `%s`.
    Text(Vec<u8>),
    /// A real under `%f`, `%e`, `%g` and `%t`.
    Real(f64),
    /// The words of `%u` and `%z`, at the width of the destination.
    Words(Vec4),
}

enum Field {
    /// The digits of a based number, most significant first, an unknown
    /// letter filling the bits of its digit.
    Based(Vec<Bit>),
    /// The decimal digits of `%d`, without `_`, and whether `-` stood before
    /// them.
    Decimal(String, bool),
    /// A lone `x` or `z` under `%d`: the whole value, as a decimal literal
    /// reads it (IEEE 1364-2005 §2.5.1).
    Unknown(Bit),
}

/// A conversion that cannot write a destination of this type.
fn incompatible(letter: u8, destination: Destination) -> Option<Problem> {
    let fits = match letter {
        b'c' | b's' => matches!(
            destination,
            Destination::Integral { .. } | Destination::String
        ),
        b'u' | b'z' => matches!(destination, Destination::Integral { .. }),
        _ => matches!(
            destination,
            Destination::Integral { .. } | Destination::Real
        ),
    };
    (!fits).then_some(Problem::Incompatible)
}

/// The assigned value and whether numeric digits were dropped.
fn assign(item: Item, destination: Destination) -> Result<(Value, bool), Problem> {
    match (item, destination) {
        (
            item,
            Destination::Integral {
                width, two_state, ..
            },
        ) => {
            let (mut bits, wide) = match item {
                Item::Number(field) => field_at(field, width),
                Item::Text(bytes) => (convert_string_bits(&bytes, width), false),
                Item::Real(value) => (Vec4::from_real(width, value, two_state), false),
                Item::Words(bits) => (bits, false),
            };
            if two_state && !bits.is_two_state() {
                bits = collapse_unknown(&bits);
            }
            Ok((Value::Bits(bits), wide))
        }
        (Item::Number(field), Destination::Real) => {
            let value = field_real(field).ok_or(Problem::Incompatible)?;
            Ok((Value::Real(value), false))
        }
        (Item::Text(bytes), Destination::String) => Ok((Value::Str(bytes), false)),
        (Item::Real(value), Destination::Real) => Ok((Value::Real(value), false)),
        _ => Err(Problem::Incompatible),
    }
}

/// The bits an unknown letter of a number stands for.
fn unknown(byte: u8) -> Option<Bit> {
    match byte {
        b'x' | b'X' => Some(Bit::X),
        // `?` is a synonym of `z` in a number (IEEE 1364-2005 §2.5.1).
        b'z' | b'Z' | b'?' => Some(Bit::Z),
        _ => None,
    }
}

/// `%b`, `%o`, `%d`, `%h` and `%x`: a number of the base, with an optional
/// sign under `%d` alone. The field ends at the first character that is not
/// a digit, an unknown letter or, after a digit, an `_`.
fn number(reader: &mut Reader<'_>, letter: u8, width: Option<usize>) -> Read {
    reader.skip_space();
    if reader.peek().is_none() {
        return Read::Ended;
    }
    let limit = reader.limit(width);
    let decimal = letter == b'd';
    let (radix, per_digit) = match letter {
        b'b' => (2, 1),
        b'o' => (8, 3),
        b'd' => (10, 0),
        _ => (16, 4),
    };
    let mut at = reader.at;
    let mut negative = false;
    if decimal && reader.has(at, limit) && matches!(reader.input[at], b'+' | b'-') {
        negative = reader.input[at] == b'-';
        at += 1;
    }
    if decimal && reader.has(at, limit) {
        if let Some(bit) = unknown(reader.input[at]) {
            reader.at = at + 1;
            return Read::Assigned(Item::Number(Field::Unknown(bit)));
        }
    }
    let mut bits = Vec::new();
    let mut text = String::new();
    let mut any = false;
    while reader.has(at, limit) {
        let byte = reader.input[at];
        if byte == b'_' {
            if !any {
                break;
            }
            at += 1;
            continue;
        }
        if let Some(bit) = unknown(byte).filter(|_| !decimal) {
            bits.extend(std::iter::repeat_n(bit, per_digit));
        } else if let Some(digit) = char::from(byte).to_digit(radix) {
            if decimal {
                text.push(char::from(byte));
            } else {
                bits.extend(
                    (0..per_digit)
                        .rev()
                        .map(|shift| Bit::from_bool(digit >> shift & 1 == 1)),
                );
            }
        } else {
            break;
        }
        any = true;
        at += 1;
    }
    if !any {
        return Read::NoMatch;
    }
    reader.at = at;
    Read::Assigned(Item::Number(if decimal {
        Field::Decimal(text, negative)
    } else {
        Field::Based(bits)
    }))
}

/// The digits of a field at the width of a destination: the low bits, and
/// zeros or the leading `x` or `z` digit above them (IEEE 1364-2005 §2.5.1);
/// a negative decimal in two's complement. The second element says whether
/// digits were dropped.
fn field_at(field: Field, width: u32) -> (Vec4, bool) {
    let (bits, negative) = match field {
        Field::Based(bits) => (bits, false),
        Field::Decimal(text, negative) => {
            let bits = digits::decimal(&text, width).expect("scanned decimal digits");
            // Zero fits even in a zero-width destination.
            if bits == [Bit::Zero] {
                return (Vec4::zero(width), false);
            }
            (bits, negative)
        }
        Field::Unknown(bit) => return (Vec4::filled(width, bit), false),
    };
    let mut value = digits::fit(&bits, width);
    if negative {
        value = value.neg(width, Sign::Unsigned);
    }
    (value, bits.len() > width as usize)
}

/// A number as a real. A field with an unknown digit has no real value.
fn field_real(field: Field) -> Option<f64> {
    match field {
        Field::Based(bits) => {
            let magnitude = Vec4::from_bits(&bits);
            magnitude.is_two_state().then(|| unsigned_real(&magnitude))
        }
        Field::Decimal(text, negative) => {
            let value = text.parse::<f64>().ok()?;
            Some(if negative { -value } else { value })
        }
        Field::Unknown(_) => None,
    }
}

/// `%c`: one byte, white space included. A width is ignored, as both
/// references ignore it.
fn character(reader: &mut Reader<'_>) -> Read {
    match reader.take() {
        Some(byte) => Read::Assigned(Item::Text(vec![byte])),
        None => Read::Ended,
    }
}

/// `%s`: white space skipped, then every byte up to the next white space or
/// the width.
fn string(reader: &mut Reader<'_>, width: Option<usize>) -> Read {
    reader.skip_space();
    if reader.peek().is_none() {
        return Read::Ended;
    }
    let start = reader.at;
    let limit = reader.limit(width);
    while reader.has(reader.at, limit) && !is_space(reader.input[reader.at]) {
        reader.at += 1;
    }
    if reader.at == start {
        return Read::NoMatch;
    }
    Read::Assigned(Item::Text(reader.input[start..reader.at].to_vec()))
}

/// `%u` and `%z`: the unformatted words `%u` and `%z` write, 32 bits a word
/// and least significant first, `%z` with the word that marks the unknown
/// bits after each (IEEE 1364-2005 §17.1.1.2). The input ends before the
/// item when fewer bytes are left.
fn unformatted(reader: &mut Reader<'_>, four_state: bool, destination: Destination) -> Read {
    let Destination::Integral { width, .. } = destination else {
        return Read::NoMatch;
    };
    let words = width.div_ceil(32) as usize;
    let stride = if four_state { 8 } else { 4 };
    let needed = words * stride;
    if reader.input.len() - reader.at < needed {
        reader.reached_end.set(true);
        return Read::Ended;
    }
    let mut bits = Vec::with_capacity(words * 32);
    for word in (0..words).rev() {
        let at = reader.at + word * stride;
        let aval = u32::from_le_bytes(reader.input[at..at + 4].try_into().expect("four bytes"));
        let bval = if four_state {
            u32::from_le_bytes(reader.input[at + 4..at + 8].try_into().expect("four bytes"))
        } else {
            0
        };
        // 0, 1, z and x are (0, 0), (1, 0), (0, 1) and (1, 1).
        for bit in (0..32).rev() {
            bits.push(match (aval >> bit & 1 == 1, bval >> bit & 1 == 1) {
                (false, false) => Bit::Zero,
                (false, true) => Bit::Z,
                (true, false) => Bit::One,
                (true, true) => Bit::X,
            });
        }
    }
    reader.at += needed;
    Read::Assigned(Item::Words(digits::fit(&bits, width)))
}

/// `%f`, `%e`, `%g` and `%t`: a real number, the longest run of the
/// characters of its grammar within the width, which ends before an exponent
/// that has no digits. `%t` reads a time in the unit of `$timeformat`, or of
/// the precision before any call of it, and moves it to the unit of the
/// caller (IEEE 1364-2005 §17.3.2).
fn real(reader: &mut Reader<'_>, width: Option<usize>, letter: u8, context: &Context<'_>) -> Read {
    reader.skip_space();
    if reader.peek().is_none() {
        return Read::Ended;
    }
    let limit = reader.limit(width);
    let digit = |at: usize| reader.has(at, limit) && reader.input[at].is_ascii_digit();
    let mut at = reader.at;
    if reader.has(at, limit) && matches!(reader.input[at], b'+' | b'-') {
        at += 1;
    }
    let start_digits = at;
    while digit(at) {
        at += 1;
    }
    let mut any = at > start_digits;
    if reader.has(at, limit) && reader.input[at] == b'.' {
        at += 1;
        any |= digit(at);
        while digit(at) {
            at += 1;
        }
    }
    if !any {
        return Read::NoMatch;
    }
    if reader.has(at, limit) && matches!(reader.input[at], b'e' | b'E') {
        let mut exponent = at + 1;
        if reader.has(exponent, limit) && matches!(reader.input[exponent], b'+' | b'-') {
            exponent += 1;
        }
        if digit(exponent) {
            at = exponent;
            while digit(at) {
                at += 1;
            }
        }
    }
    let text = std::str::from_utf8(&reader.input[reader.at..at]).expect("ASCII digits");
    let Some(mut value) = text.parse::<f64>().ok() else {
        return Read::NoMatch;
    };
    if letter == b't' {
        let units = context
            .time_format
            .map_or(context.time_precision, |f| f.units);
        value *= 10f64.powi(i32::from(units) - i32::from(context.time_unit));
    }
    reader.at = at;
    Read::Assigned(Item::Real(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_width_and_suppression_example_of_the_issue() {
        let destinations = [
            Destination::Integral {
                width: 32,
                sign: Sign::Signed,
                two_state: false,
            },
            Destination::Integral {
                width: 32,
                sign: Sign::Signed,
                two_state: false,
            },
        ];
        let out = read(
            b"abc=1234-5%",
            b"abc=%2d%*2d%d%%",
            &destinations,
            &Context::default(),
        );
        assert_eq!(out.count, Some(2));
        assert_eq!(out.consumed, 11);
        assert_eq!(out.assignments[0], (0, Value::Bits(Vec4::from_u64(32, 12))));
        assert_eq!(
            out.assignments[1],
            (1, Value::Bits(Vec4::from_u64(32, -5i64 as u64)))
        );
        assert!(out.diagnostics.is_empty());
    }
}
