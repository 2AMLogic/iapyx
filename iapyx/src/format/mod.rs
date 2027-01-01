//! The text of the `$display` family: a format string and a list of typed
//! values in, bytes and diagnostics out (IEEE 1364-2005 §17.1.1; IEEE
//! 1800-2017 §21.2.1).
//!
//! The functions here are pure. Nothing is executed or scheduled, no state is
//! held between calls, and what a conversion needs beyond its argument (the
//! scope for `%m`, the library binding for `%l`, the `$timeformat` state and
//! the time unit and precision for `%t`) is given in a [`Context`].
//!
//! Where the standard does not settle a detail, the text is the one Icarus
//! Verilog 13.0 writes. `docs/display-formatting.md` lists every conversion
//! with its status, and every point where the references part.
//!
//! The result is bytes, not a `str`: `%s` and `%c` write any byte, and `%u`
//! and `%z` write binary data.

mod integer;
mod pattern;
mod real;
mod time;

pub(crate) use integer::decimal;

/// The bytes of `bits` as a string: unknown bits read as 0, leading zero
/// bytes dropped and every other zero byte a space, as `%0s` writes it.
pub(crate) fn text(bits: &Vec4) -> Vec<u8> {
    let spec = Spec {
        width: Some(0),
        ..Spec::default()
    };
    integer::string(spec, bits)
}

/// A real in decimal with at most 16 significant digits, as `%.16g`.
pub(crate) fn real_string(value: f64) -> String {
    real::general(value, 16, false)
}

use std::borrow::Cow;

use iapyx_value::{Bit, Sign, Strength, Vec4};

use crate::typing::value::{bytes_of, convert_string_bits};
use crate::typing::{DataType, EnumType, Value};

/// The widest field a conversion pads to. A wider one is reported and held
/// to this, so that a format string cannot ask for an allocation of its own
/// choosing.
pub const MAX_FIELD_WIDTH: usize = 1 << 16;

/// The length of a text past which widths stop padding, so that many wide
/// fields in one call are bounded too.
pub const MAX_PADDED_LENGTH: usize = 1 << 24;

/// The largest precision of `%e`, `%f`, `%g` and `$timeformat`. A larger one
/// is reported and held to this.
pub const MAX_PRECISION: usize = 1024;

/// One argument of a display task.
#[derive(Clone, Debug, PartialEq)]
pub enum Argument {
    /// A string literal, its escapes already decoded (see
    /// [`iapyx_syntax::string::unescape`]). Where no conversion consumes it,
    /// it is a format string; a conversion reads it as the unsigned vector of
    /// its bytes (IEEE 1800-2017 §5.9).
    Literal(Vec<u8>),
    /// An integral value and whether it is signed.
    Vector(Vec4, Sign),
    /// An enumeration retains its names for `%p` and its bits for numeric conversions.
    Enum(Vec4, EnumType),
    /// An unpacked value with the member names and element types used by `%p`.
    Aggregate(Value, DataType),
    /// A `real` or `shortreal` value.
    Real(f64),
    /// The value of a string expression that is not a literal. It is written
    /// as it is and never read as a format string.
    Str(Vec<u8>),
    /// The result of `$time` or `$stime`, in the time unit of the caller.
    Time(u64),
    /// The result of `$realtime`, in the time unit of the caller.
    Realtime(f64),
    /// One bit of a net with the strength of each side, for `%v`. The two
    /// levels are equal unless the strength is ambiguous.
    Net {
        value: Bit,
        strength0: Strength,
        strength1: Strength,
    },
    /// An argument left empty, as in `$display(a,,b)`.
    Empty,
}

/// The base a value without a conversion is written in: that of `$display`,
/// `$displayb`, `$displayo` and `$displayh` (IEEE 1364-2005 §17.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Base {
    #[default]
    Decimal,
    Binary,
    Octal,
    Hex,
}

/// What `$timeformat` sets (IEEE 1364-2005 §17.3.2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimeFormat {
    /// The power of ten of the unit times are written in: `-9` for ns.
    pub units: i8,
    /// The number of digits after the decimal point.
    pub precision: u32,
    pub suffix: Vec<u8>,
    /// The width `%t` pads to when the conversion gives none.
    pub min_width: u32,
}

/// What a call knows beyond its arguments.
#[derive(Clone, Copy, Debug, Default)]
pub struct Context<'a> {
    /// The base of the task variant.
    pub base: Base,
    /// The hierarchical name `%m` writes.
    pub scope: Option<&'a str>,
    /// The `library.cell` binding `%l` writes.
    pub library: Option<&'a str>,
    /// The power of ten of the caller's time unit.
    pub time_unit: i8,
    /// The power of ten of the simulation's time precision.
    pub time_precision: i8,
    /// The state `$timeformat` left, or `None` before any call of it: the
    /// time precision as the unit, no decimals, no suffix and width 20.
    pub time_format: Option<&'a TimeFormat>,
}

/// Settings shared by every conversion. Constant evaluation can supply the
/// declaring scope's time scale on demand.
#[derive(Clone, Copy)]
struct RenderContext<'a> {
    fields: &'a Context<'a>,
    time_scale: Option<&'a dyn Fn() -> (i8, i8)>,
}

impl<'a> RenderContext<'a> {
    fn time(self) -> Context<'a> {
        let mut fields = *self.fields;
        if let Some(scale) = self.time_scale {
            (fields.time_unit, fields.time_precision) = scale();
        }
        fields
    }
}

impl Context<'_> {
    fn render(&self) -> RenderContext<'_> {
        RenderContext {
            fields: self,
            time_scale: None,
        }
    }
}

/// What a diagnostic reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// A conversion with no argument left for it.
    MissingArgument,
    /// A letter that names no conversion.
    UnknownConversion,
    /// Flags, a width or a precision the conversion does not take.
    Malformed,
    /// A `%` that ends the format string.
    TrailingPercent,
    /// A conversion that is not rendered yet, or lacks what [`Context`]
    /// or [`Argument`] would have to give it.
    Unsupported,
    /// An argument of a type the conversion does not write.
    Incompatible,
    /// A width or precision past [`MAX_FIELD_WIDTH`] or [`MAX_PRECISION`].
    TooLarge,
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
            Problem::MissingArgument => "has no argument",
            Problem::UnknownConversion => "names no conversion",
            Problem::Malformed => "has flags, a width or a precision it does not take",
            Problem::TrailingPercent => "ends the format string and is written as `%`",
            Problem::Unsupported => "is not supported here",
            Problem::Incompatible => "does not write an argument of this type",
            Problem::TooLarge => "asks for a field past the limit, which was applied",
        };
        write!(f, "`{}` {what}", String::from_utf8_lossy(&self.conversion))
    }
}

/// The text of a call. A conversion that could not be rendered stands in it
/// as `<%d>`, as Icarus Verilog writes one, and has a diagnostic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Formatted {
    pub text: Vec<u8>,
    pub diagnostics: Vec<Diagnostic>,
}

/// The text `$display` writes for its argument list, without the newline.
/// Arguments that no conversion consumes are written in order, in
/// [`Context::base`] (IEEE 1364-2005 §17.1.1).
#[must_use]
pub fn display(arguments: &[Argument], context: &Context<'_>) -> Formatted {
    let mut out = Formatted::default();
    list(&mut arguments.iter(), context.render(), &mut out);
    out
}

/// The text of one format string and the arguments after it, as
/// `$sformatf` takes them. Arguments that are left over are written after it,
/// as [`display`] writes them.
#[must_use]
pub fn format(format: &[u8], arguments: &[Argument], context: &Context<'_>) -> Formatted {
    let mut out = Formatted::default();
    let mut rest = arguments.iter();
    let context = context.render();
    expand(format, &mut rest, context, &mut out);
    list(&mut rest, context, &mut out);
    out
}

/// The text of `$sformat` and `$sformatf`: `arguments` begins with the
/// format argument, the second of `$sformat` and the first of `$sformatf`,
/// which is read as a format string whether it is a literal or not. No other
/// argument is one (IEEE 1800-2017 §21.3.3): a literal left over is written
/// as it is. `$swrite` and its variants take a `$display` list instead, so
/// [`display`] gives their text.
///
/// An integral format is read as the string it holds, its zero bytes dropped.
/// A real, a net or an empty format argument gives no text and a diagnostic.
#[must_use]
pub fn sformat(arguments: &[Argument], context: &Context<'_>) -> Formatted {
    sformat_with_time_scale(arguments, context, None)
}

/// Constant evaluation may lack the declaring scope's time scale. Request
/// its time context only for a conversion or argument that renders time.
pub(crate) fn sformat_with_time_scale(
    arguments: &[Argument],
    context: &Context<'_>,
    time_scale: Option<&dyn Fn() -> (i8, i8)>,
) -> Formatted {
    let context = RenderContext {
        fields: context,
        time_scale,
    };
    let mut out = Formatted::default();
    let mut rest = arguments.iter();
    let format = match rest.next() {
        Some(Argument::Literal(bytes) | Argument::Str(bytes)) => Cow::Borrowed(&bytes[..]),
        Some(Argument::Vector(bits, _) | Argument::Enum(bits, _)) => Cow::Owned(bytes_of(bits)),
        Some(_) => {
            report(&mut out, Problem::Incompatible, b"format");
            return out;
        }
        None => {
            report(&mut out, Problem::MissingArgument, b"format");
            return out;
        }
    };
    expand(&format, &mut rest, context, &mut out);
    for argument in rest {
        unformatted(argument, context, &mut out);
    }
    out
}

/// The value a `string` destination takes from the text of a call: the text
/// without its zero bytes, which a string does not hold (IEEE 1800-2017
/// §6.16).
#[must_use]
pub fn string_value(text: &[u8]) -> Vec<u8> {
    text.iter().copied().filter(|&byte| byte != 0).collect()
}

/// The value a packed destination `width` bits wide takes from the text of a
/// call, as from a string literal: eight bits a byte, the last byte the least
/// significant, extended with zeros on the left when the text is short and
/// cut on the left when it is long (IEEE 1364-2005 §3.6, §5.2.3; IEEE
/// 1800-2017 §5.9, §21.3.3). A zero byte is kept as eight zero bits.
#[must_use]
pub fn packed_value(text: &[u8], width: u32) -> Vec4 {
    convert_string_bits(text, width)
}

/// An argument list, from where `arguments` stands.
fn list(
    arguments: &mut std::slice::Iter<'_, Argument>,
    context: RenderContext<'_>,
    out: &mut Formatted,
) {
    while let Some(argument) = arguments.next() {
        match argument {
            Argument::Literal(format) => expand(format, arguments, context, out),
            other => unformatted(other, context, out),
        }
    }
}

/// The flags, width and precision of one conversion.
#[derive(Clone, Copy, Debug, Default)]
struct Spec {
    left: bool,
    /// A `0` before the width, or alone.
    zero: bool,
    width: Option<usize>,
    precision: Option<usize>,
}

impl Spec {
    /// Append `body` to `out`, padded to `width` bytes.
    fn pad(self, out: &mut Vec<u8>, body: &[u8], width: usize, fill: u8) {
        let padding = width.saturating_sub(body.len());
        if self.left {
            out.extend_from_slice(body);
            out.resize(out.len() + padding, b' ');
        } else {
            out.resize(out.len() + padding, fill);
            out.extend_from_slice(body);
        }
    }

    /// `0` when the zero flag asks for it and the text is right-justified.
    fn fill(self) -> u8 {
        if self.zero && !self.left {
            b'0'
        } else {
            b' '
        }
    }
}

/// An argument no conversion consumes.
fn unformatted(argument: &Argument, context: RenderContext<'_>, out: &mut Formatted) {
    let base = context.fields.base;
    let spec = Spec::default();
    match argument {
        Argument::Empty => out.text.push(b' '),
        Argument::Str(bytes) | Argument::Literal(bytes) => out.text.extend_from_slice(bytes),
        // Icarus Verilog writes `%#g`, and `$realtime` with the digits the
        // time precision gives.
        Argument::Real(value) => {
            out.text
                .extend_from_slice(real::general(*value, 6, true).as_bytes());
        }
        Argument::Realtime(value) => {
            let context = context.time();
            let digits = i16::from(context.time_unit) - i16::from(context.time_precision);
            let digits = usize::try_from(digits).unwrap_or(0);
            out.text
                .extend_from_slice(real::fixed(*value, digits).as_bytes());
        }
        Argument::Enum(bits, ty) => based(spec, base, bits, ty.sign(), &mut out.text),
        Argument::Aggregate(..) => {
            if let Err(problem) = convert(b'p', spec, argument, context, &mut out.text) {
                refuse(out, problem, b"%p");
            }
        }
        Argument::Vector(bits, sign) => based(spec, base, bits, *sign, &mut out.text),
        Argument::Time(time) => {
            let bits = Vec4::from_u64(64, *time);
            based(spec, base, &bits, Sign::Unsigned, &mut out.text);
        }
        Argument::Net { value, .. } => {
            let bits = Vec4::filled(1, *value);
            based(spec, base, &bits, Sign::Unsigned, &mut out.text);
        }
    }
}

fn based(spec: Spec, base: Base, bits: &Vec4, sign: Sign, out: &mut Vec<u8>) {
    match base {
        Base::Decimal => integer::write_decimal(spec, bits, sign, out),
        Base::Binary => integer::write_radix(spec, 1, bits, out),
        Base::Octal => integer::write_radix(spec, 3, bits, out),
        Base::Hex => integer::write_radix(spec, 4, bits, out),
    }
}

/// The digits of `bits` in `base` at the size of the value, as `%h` or `%b`
/// write them without a width: what [`crate::memfile`] puts in a memory
/// file. `base` is binary or hexadecimal.
pub(crate) fn digits(base: Base, bits: &Vec4) -> String {
    let mut out = Vec::new();
    based(Spec::default(), base, bits, Sign::Unsigned, &mut out);
    String::from_utf8(out).expect("digits")
}

/// Read a format string, consuming from `arguments`.
fn expand(
    format: &[u8],
    arguments: &mut std::slice::Iter<'_, Argument>,
    context: RenderContext<'_>,
    out: &mut Formatted,
) {
    let mut at = 0;
    while let Some(&byte) = format.get(at) {
        if byte != b'%' {
            out.text.push(byte);
            at += 1;
            continue;
        }
        let start = at;
        at += 1;
        let mut spec = Spec::default();
        let mut too_large = false;
        if format.get(at) == Some(&b'-') {
            spec.left = true;
            at += 1;
        }
        if format.get(at) == Some(&b'0') {
            spec.zero = true;
            spec.width = Some(0);
            at += 1;
        }
        if let Some(width) = number(format, &mut at) {
            let limit = width_limit(out.text.len());
            too_large |= width > limit;
            spec.width = Some(width.min(limit));
        }
        if format.get(at) == Some(&b'.') {
            at += 1;
            let precision = number(format, &mut at).unwrap_or(0);
            too_large |= precision > MAX_PRECISION;
            spec.precision = Some(precision.min(MAX_PRECISION));
        }
        let Some(&letter) = format.get(at) else {
            out.text.push(b'%');
            report(out, Problem::TrailingPercent, &format[start..]);
            return;
        };
        at += 1;
        let written = &format[start..at];
        if too_large {
            report(out, Problem::TooLarge, written);
        }
        // `%E` and `%G` write in capitals, as in C.
        let capital = matches!(letter, b'E' | b'G');
        let letter = letter.to_ascii_lowercase();
        if letter == b'%' {
            out.text.push(b'%');
            if written.len() > 2 {
                report(out, Problem::Malformed, written);
            }
            continue;
        }
        if !b"bodhxcstefgvmluzp".contains(&letter) {
            refuse(out, Problem::UnknownConversion, written);
            continue;
        }
        let takes_argument = !matches!(letter, b'm' | b'l');
        let argument = if takes_argument {
            match arguments.next() {
                Some(argument) => Some(argument),
                None => {
                    refuse(out, Problem::MissingArgument, written);
                    continue;
                }
            }
        } else {
            None
        };
        if spec.precision.is_some() && !matches!(letter, b'e'..=b'g') {
            refuse(out, Problem::Malformed, written);
            continue;
        }
        let mark = out.text.len();
        let rendered = match argument {
            Some(argument) => convert(letter, spec, argument, context, &mut out.text),
            None => {
                let name = if letter == b'm' {
                    context.fields.scope
                } else {
                    context.fields.library
                };
                match name {
                    Some(name) => {
                        let width = spec.width.unwrap_or(0);
                        spec.pad(&mut out.text, name.as_bytes(), width, b' ');
                        Ok(())
                    }
                    None => Err(Problem::Unsupported),
                }
            }
        };
        match rendered {
            Ok(()) if capital => out.text[mark..].make_ascii_uppercase(),
            Ok(()) => {}
            Err(problem) => refuse(out, problem, written),
        }
    }
}

/// The widest field that can follow `length` bytes of text.
fn width_limit(length: usize) -> usize {
    MAX_FIELD_WIDTH.min(MAX_PADDED_LENGTH.saturating_sub(length))
}

/// The decimal number at `at`, saturating, when a digit stands there.
pub(crate) fn number(format: &[u8], at: &mut usize) -> Option<usize> {
    let mut value: Option<usize> = None;
    while let Some(digit) = format.get(*at).filter(|byte| byte.is_ascii_digit()) {
        let digit = usize::from(digit - b'0');
        value = Some(value.unwrap_or(0).saturating_mul(10).saturating_add(digit));
        *at += 1;
    }
    value
}

fn report(out: &mut Formatted, problem: Problem, conversion: &[u8]) {
    out.diagnostics.push(Diagnostic {
        problem,
        conversion: conversion.to_vec(),
    });
}

/// Report a conversion and leave it in the text, marked.
fn refuse(out: &mut Formatted, problem: Problem, conversion: &[u8]) {
    out.text.push(b'<');
    out.text.extend_from_slice(conversion);
    out.text.push(b'>');
    report(out, problem, conversion);
}

/// The bits of a string literal: eight a byte, the first byte the most
/// significant (IEEE 1364-2005 §3.6; IEEE 1800-2017 §5.9), and eight zero
/// bits for the empty string (IEEE 1364-2005 §5.2.3.3; IEEE 1800-2017
/// §11.10.3).
fn literal_bits(bytes: &[u8]) -> Vec4 {
    let bytes = if bytes.is_empty() { &[0][..] } else { bytes };
    let width = u32::try_from(bytes.len().saturating_mul(8)).unwrap_or(u32::MAX);
    let mut lanes = vec![0u64; bytes.len().div_ceil(8)];
    for (index, &byte) in bytes.iter().rev().enumerate() {
        lanes[index / 8] |= u64::from(byte) << (index % 8 * 8);
    }
    Vec4::from_value(width, &lanes)
}

/// One conversion of one argument. Nothing is written on an error.
fn convert(
    letter: u8,
    spec: Spec,
    argument: &Argument,
    context: RenderContext<'_>,
    out: &mut Vec<u8>,
) -> Result<(), Problem> {
    let literal;
    let timed;
    let (bits, sign) = match argument {
        Argument::Vector(bits, sign) => (Some(bits), *sign),
        Argument::Enum(bits, ty) => (Some(bits), ty.sign()),
        Argument::Literal(bytes) => {
            literal = literal_bits(bytes);
            (Some(&literal), Sign::Unsigned)
        }
        Argument::Time(time) => {
            timed = Vec4::from_u64(64, *time);
            (Some(&timed), Sign::Unsigned)
        }
        Argument::Net { value, .. } => {
            timed = Vec4::filled(1, *value);
            (Some(&timed), Sign::Unsigned)
        }
        Argument::Real(_)
        | Argument::Realtime(_)
        | Argument::Str(_)
        | Argument::Aggregate(..)
        | Argument::Empty => (None, Sign::Unsigned),
    };
    let real_argument = match argument {
        Argument::Real(value) | Argument::Realtime(value) => Some(*value),
        _ => None,
    };
    match letter {
        b'd' => match (bits, real_argument) {
            (Some(bits), _) => integer::write_decimal(spec, bits, sign, out),
            (None, Some(value)) => integer::write_real_decimal(spec, value, out)?,
            (None, None) => return Err(Problem::Incompatible),
        },
        b'b' | b'o' | b'h' | b'x' => {
            let shift = match letter {
                b'b' => 1,
                b'o' => 3,
                _ => 4,
            };
            match (bits, real_argument) {
                (Some(bits), _) => integer::write_radix(spec, shift, bits, out),
                (None, Some(value)) => integer::write_real_radix(spec, shift, value, out)?,
                (None, None) => return Err(Problem::Incompatible),
            }
        }
        b'c' => {
            let bits = bits.ok_or(Problem::Incompatible)?;
            // A narrower signed value is extended with its sign.
            let low = bits.resized(8, sign);
            let byte = integer::known_bytes(&low).first().copied().unwrap_or(0);
            spec.pad(out, &[byte], spec.width.unwrap_or(0), spec.fill());
        }
        b's' => {
            let text = match (argument, bits) {
                (Argument::Str(bytes), _) => bytes.clone(),
                (_, Some(bits)) => integer::string(spec, bits),
                _ => return Err(Problem::Incompatible),
            };
            spec.pad(out, &text, spec.width.unwrap_or(0), b' ');
        }
        b'e'..=b'g' => {
            let value = match (argument, bits) {
                (_, Some(bits)) => crate::typing::Value::Int(bits.clone(), sign)
                    .as_real()
                    .ok_or(Problem::Incompatible)?,
                _ => real_argument.ok_or(Problem::Incompatible)?,
            };
            real::write(spec, letter, value, out);
        }
        b't' => time::write(
            spec,
            argument,
            bits.map(|bits| (bits, sign)),
            &context.time(),
            out,
        )?,
        b'v' => strength(spec, argument, bits, out)?,
        b'u' | b'z' => {
            let bits = bits.ok_or(Problem::Incompatible)?;
            if spec.width.is_some() || spec.left {
                return Err(Problem::Malformed);
            }
            integer::write_unformatted(letter == b'z', bits, out);
        }
        b'p' => {
            if spec.left || spec.width.is_some_and(|width| width != 0) {
                return Err(Problem::Malformed);
            }
            let text = pattern::render(argument, bits, sign, spec.zero)?;
            out.extend_from_slice(text.as_bytes());
        }
        _ => return Err(Problem::Unsupported),
    }
    Ok(())
}

/// `%v` (IEEE 1364-2005 §17.1.1.5): three characters for one bit. A plain
/// value of one bit drives with the strong strength. The `L` and `H` forms
/// have no [`Bit`] and are not written.
fn strength(
    spec: Spec,
    argument: &Argument,
    bits: Option<&Vec4>,
    out: &mut Vec<u8>,
) -> Result<(), Problem> {
    let (value, strength0, strength1) = match (argument, bits) {
        (
            Argument::Net {
                value,
                strength0,
                strength1,
            },
            _,
        ) => (*value, *strength0, *strength1),
        (_, Some(bits)) if bits.width() == 1 => (bits.bit(0), Strength::Strong, Strength::Strong),
        _ => return Err(Problem::Incompatible),
    };
    let level = if value == Bit::One {
        strength1
    } else {
        strength0
    };
    let mnemonic = |level: Strength| match level {
        Strength::HighZ => "Hi",
        Strength::Small => "Sm",
        Strength::Medium => "Me",
        Strength::Weak => "We",
        Strength::Large => "La",
        Strength::Pull => "Pu",
        Strength::Strong => "St",
        Strength::Supply => "Su",
    };
    let text = if value == Bit::Z {
        "HiZ".to_owned()
    } else if value == Bit::X && strength0 != strength1 {
        format!("{}{}X", strength0.level(), strength1.level())
    } else {
        format!(
            "{}{}",
            mnemonic(level),
            value.as_char().to_ascii_uppercase()
        )
    };
    spec.pad(out, text.as_bytes(), spec.width.unwrap_or(0), b' ');
    Ok(())
}
