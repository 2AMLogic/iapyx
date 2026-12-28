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
//!
//! The scan stops at the first failure. The assignments made before it stay
//! and the call returns their number, or `-1` when the input ended before any
//! of them. A format the references refuse is reported and ends the scan as
//! well, without a fabricated value.
//!
//! Where the standard does not settle a detail, the rule is the one both
//! references follow; where they part, `docs/formatted-input.md` records it.

use iapyx_value::{Bit, Sign, Vec4};

use crate::format::{Context, MAX_FIELD_WIDTH};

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
        diagnostics: Vec::new(),
    };
    let mut reader = Reader { input, at: 0 };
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
                let wide = item_is_wide(&item, destination);
                match assign(item, destination) {
                    Ok(value) => {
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
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.input.get(self.at).copied()
    }

    fn take(&mut self) -> Option<u8> {
        let byte = self.peek();
        self.at += usize::from(byte.is_some());
        byte
    }

    /// Where a field of `width` characters at most ends.
    fn limit(&self, width: Option<usize>) -> usize {
        width.map_or(self.input.len(), |width| {
            self.at.saturating_add(width).min(self.input.len())
        })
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
    Decimal(Vec<u8>, bool),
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

/// The bits of `item` at `destination`, or the rule that keeps it from
/// being written there.
fn assign(item: Item, destination: Destination) -> Result<Value, Problem> {
    match (item, destination) {
        (
            Item::Number(field),
            Destination::Integral {
                width, two_state, ..
            },
        ) => Ok(Value::Bits(field_at(&field, width, two_state).0)),
        (Item::Number(field), Destination::Real) => {
            let limbs = known_limbs(&field).ok_or(Problem::Incompatible)?;
            let mut value = limbs_to_f64(&limbs);
            if matches!(field, Field::Decimal(_, true)) {
                value = -value;
            }
            Ok(Value::Real(value))
        }
        (Item::Text(bytes), Destination::Integral { width, .. }) => {
            Ok(Value::Bits(bytes_at(&bytes, width)))
        }
        (Item::Text(bytes), Destination::String) => Ok(Value::Str(bytes)),
        (Item::Real(value), Destination::Real) => Ok(Value::Real(value)),
        (
            Item::Real(value),
            Destination::Integral {
                width, two_state, ..
            },
        ) => Ok(Value::Bits(Vec4::from_real(width, value, two_state))),
        (Item::Words(bits), Destination::Integral { .. }) => Ok(Value::Bits(bits)),
        _ => Err(Problem::Incompatible),
    }
}

/// Whether the item read more than the destination holds.
fn item_is_wide(item: &Item, destination: Destination) -> bool {
    let Destination::Integral { width, .. } = destination else {
        return false;
    };
    match item {
        Item::Number(Field::Based(bits)) => bits.len() > width as usize,
        Item::Number(Field::Decimal(text, _)) => {
            bits_of(&decimal_limbs(text)).len() > width as usize
        }
        // The leftmost bytes of a string are dropped, as both references
        // drop them, and nothing else is wider than its destination.
        _ => false,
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
    if decimal && at < limit && matches!(reader.input.get(at), Some(b'+' | b'-')) {
        negative = reader.input[at] == b'-';
        at += 1;
    }
    if decimal && at < limit {
        if let Some(bit) = unknown(reader.input[at]) {
            reader.at = at + 1;
            return Read::Assigned(Item::Number(Field::Unknown(bit)));
        }
    }
    let mut bits = Vec::new();
    let mut text = Vec::new();
    let mut any = false;
    while at < limit {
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
                text.push(byte);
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
/// a negative decimal in two's complement. A two-state destination reads
/// `x` and `z` as 0. The second element says whether digits were dropped.
fn field_at(field: &Field, width: u32, two_state: bool) -> (Vec4, bool) {
    let (bits, negative) = match field {
        Field::Based(bits) => (bits.clone(), false),
        Field::Decimal(text, negative) => (bits_of(&decimal_limbs(text)), *negative),
        Field::Unknown(bit) => {
            let bit = if two_state { Bit::Zero } else { *bit };
            return (Vec4::filled(width, bit), false);
        }
    };
    let fill = match bits.first() {
        Some(bit @ (Bit::X | Bit::Z)) if !two_state => *bit,
        _ => Bit::Zero,
    };
    let mut value = Vec4::filled(width, fill);
    for (index, &bit) in bits.iter().rev().take(width as usize).enumerate() {
        value.set_bit(
            index as u32,
            if two_state && matches!(bit, Bit::X | Bit::Z) {
                Bit::Zero
            } else {
                bit
            },
        );
    }
    if negative {
        value = value.neg(width, Sign::Unsigned);
    }
    (value, bits.len() > width as usize)
}

/// The bits of bytes, eight a byte and the first the most significant, in
/// the low bits of a value of `width` bits. Bytes the width cannot hold are
/// dropped from the left, as both references drop them.
fn bytes_at(bytes: &[u8], width: u32) -> Vec4 {
    let mut value = Vec4::zero(width);
    for (index, &byte) in bytes.iter().rev().take(width as usize / 8).enumerate() {
        for bit in 0..8 {
            value.set_bit(index as u32 * 8 + bit, Bit::from_bool(byte >> bit & 1 == 1));
        }
    }
    value
}

/// The value of known digits as limbs, least significant first; `None` for
/// an unknown digit, which no real holds.
fn known_limbs(field: &Field) -> Option<Vec<u64>> {
    match field {
        Field::Based(bits) => {
            if bits.iter().all(|bit| matches!(bit, Bit::Zero | Bit::One)) {
                Some(limbs_of(bits))
            } else {
                None
            }
        }
        Field::Decimal(text, _) => Some(decimal_limbs(text)),
        Field::Unknown(_) => None,
    }
}

/// The limbs of bits written most significant first.
fn limbs_of(bits: &[Bit]) -> Vec<u64> {
    let mut limbs = vec![0u64; bits.len().div_ceil(64)];
    for (index, &bit) in bits.iter().rev().enumerate() {
        limbs[index / 64] |= u64::from(bit == Bit::One) << (index % 64);
    }
    limbs
}

/// The value of decimal digits, least significant limb first.
fn decimal_limbs(text: &[u8]) -> Vec<u64> {
    let mut limbs: Vec<u64> = Vec::new();
    for &digit in text {
        let mut carry = u64::from(digit - b'0');
        for limb in &mut limbs {
            let product = 10 * u128::from(*limb) + u128::from(carry);
            *limb = product as u64;
            carry = (product >> 64) as u64;
        }
        if carry != 0 {
            limbs.push(carry);
        }
    }
    if limbs.is_empty() {
        limbs.push(0);
    }
    limbs
}

/// The bits of a value, most significant first and without leading zeros;
/// none for zero.
fn bits_of(limbs: &[u64]) -> Vec<Bit> {
    let mut bits = Vec::new();
    for &limb in limbs.iter().rev() {
        for shift in (0..64).rev() {
            let bit = Bit::from_bool(limb >> shift & 1 == 1);
            if !bits.is_empty() || bit == Bit::One {
                bits.push(bit);
            }
        }
    }
    bits
}

/// The value of limbs as a real.
fn limbs_to_f64(limbs: &[u64]) -> f64 {
    limbs
        .iter()
        .rev()
        .fold(0f64, |value, &limb| value * 2f64.powi(64) + limb as f64)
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
    while reader.at < limit && reader.peek().is_some_and(|byte| !is_space(byte)) {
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
    let Destination::Integral {
        width, two_state, ..
    } = destination
    else {
        return Read::NoMatch;
    };
    let words = width.div_ceil(32) as usize;
    let stride = if four_state { 8 } else { 4 };
    let needed = words * stride;
    if reader.input.len() - reader.at < needed {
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
    Read::Assigned(Item::Words(low_bits(&bits, width, two_state)))
}

/// The low `width` bits of `bits`, most significant first, in a value; a
/// two-state one reads `x` and `z` as 0.
fn low_bits(bits: &[Bit], width: u32, two_state: bool) -> Vec4 {
    let mut value = Vec4::zero(width);
    for (index, &bit) in bits.iter().rev().enumerate() {
        let bit = if two_state && matches!(bit, Bit::X | Bit::Z) {
            Bit::Zero
        } else {
            bit
        };
        value.set_bit(index as u32, bit);
    }
    value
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
    let digits = |at: usize| reader.input.get(at).is_some_and(u8::is_ascii_digit);
    let mut at = reader.at;
    if at < limit && matches!(reader.input[at], b'+' | b'-') {
        at += 1;
    }
    let start_digits = at;
    while at < limit && digits(at) {
        at += 1;
    }
    let mut any = at > start_digits;
    if at < limit && reader.input[at] == b'.' {
        at += 1;
        any |= digits(at);
        while at < limit && digits(at) {
            at += 1;
        }
    }
    if !any {
        return Read::NoMatch;
    }
    if at < limit && matches!(reader.input[at], b'e' | b'E') {
        let mut exponent = at + 1;
        if exponent < limit && matches!(reader.input[exponent], b'+' | b'-') {
            exponent += 1;
        }
        if digits(exponent) && exponent < limit {
            at = exponent;
            while at < limit && digits(at) {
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
