//! The conversions between simulation values and the value formats of VPI
//! (IEEE 1800-2017 §38.15 `vpi_get_value`, §38.34 `vpi_put_value`, Table
//! 38-3), in plain Rust types. The C structures belong to the interface
//! layer, which is not written yet.
//!
//! [`get`] reads an [`Object`] in a [`Format`]. [`put_vector`] and
//! [`put_real`] turn a written [`Put`] into the new value of an integral or a
//! real object. Nothing here schedules or stores: coercing `x` and `z` to `0`
//! for a two-state object is the business of whoever stores the result.
//!
//! `docs/vpi-values.md` records every choice the standard leaves open and
//! every point where Icarus Verilog differs.

use std::fmt;

use iapyx_value::{Bit, Sign, Vec4};

use crate::format::{self, Base};
use crate::typing::value::unsigned_real;

/// A value that can be read.
#[derive(Clone, Copy, Debug)]
pub enum Object<'a> {
    /// An integral value and whether it is signed.
    Vector(&'a Vec4, Sign),
    /// A `real` or `shortreal` value.
    Real(f64),
}

/// The format of a read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// `vpiBinStrVal`
    BinStr,
    /// `vpiOctStrVal`
    OctStr,
    /// `vpiDecStrVal`
    DecStr,
    /// `vpiHexStrVal`
    HexStr,
    /// `vpiIntVal`
    Int,
    /// `vpiRealVal`
    Real,
    /// `vpiStringVal`
    String,
    /// `vpiVectorVal`
    Vector,
}

/// One 32-bit word of `vpiVectorVal`. Each bit's `ab` pair is `00` for `0`,
/// `10` for `1`, `11` for `x` and `01` for `z`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VecVal {
    pub aval: u32,
    pub bval: u32,
}

/// The result of a read.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The text of a string format, without a terminating NUL.
    Str(Vec<u8>),
    Int(i32),
    Real(f64),
    /// Least significant word first.
    Vector(Vec<VecVal>),
}

/// A written value. Octal, decimal and hexadecimal strings cannot be written
/// yet.
#[derive(Clone, Copy, Debug)]
pub enum Put<'a> {
    /// `0`, `1`, `x`, `X`, `z` and `Z`, most significant first.
    BinStr(&'a [u8]),
    Int(i32),
    Real(f64),
    /// The bytes of a string, without the terminating NUL.
    String(&'a [u8]),
    /// Least significant word first.
    Vector(&'a [VecVal]),
}

/// Why a write was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PutError {
    /// A binary string with no digits.
    Empty,
    /// A byte that is no binary digit, at this index of the string.
    BadDigit { at: usize, byte: u8 },
    /// A binary string written to a real exceeds the maximum `Vec4` width.
    TooManyDigits { found: usize },
    /// A vector array that does not have `ceil(width / 32)` words.
    WordCount { expected: usize, found: usize },
    /// A format that a real object does not take.
    NotForReal,
}

impl fmt::Display for PutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            PutError::Empty => f.write_str("the binary string is empty"),
            PutError::BadDigit { at, byte } => write!(
                f,
                "byte {at} of the binary string, '{}', is not 0, 1, x or z",
                byte.escape_ascii()
            ),
            PutError::TooManyDigits { found } => write!(
                f,
                "the binary string has {found} digits, exceeding the maximum width of {}",
                u32::MAX
            ),
            PutError::WordCount { expected, found } => write!(
                f,
                "the vector value has {found} words where the object takes {expected}"
            ),
            PutError::NotForReal => f.write_str("a real object does not take this format"),
        }
    }
}

impl std::error::Error for PutError {}

/// A simulation time as `vpiSimTime` carries it: a 64-bit count of time
/// precision units in two halves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SimTime {
    pub high: u32,
    pub low: u32,
}

impl From<u64> for SimTime {
    fn from(time: u64) -> SimTime {
        SimTime {
            high: (time >> 32) as u32,
            low: time as u32,
        }
    }
}

impl From<SimTime> for u64 {
    fn from(time: SimTime) -> u64 {
        u64::from(time.high) << 32 | u64::from(time.low)
    }
}

/// The value of `object` in `format`.
#[must_use]
pub fn get(object: Object<'_>, format: Format) -> Value {
    match object {
        Object::Vector(bits, sign) => get_vector(bits, sign, format),
        Object::Real(real) => match format {
            Format::Real => Value::Real(real),
            Format::String => Value::Str(format::real_string(real).into_bytes()),
            // Every other format reads the rounded integer (§38.15, §6.12.2).
            _ => {
                let sign = if real < 0.0 {
                    Sign::Signed
                } else {
                    Sign::Unsigned
                };
                get_vector(&real_bits(real), sign, format)
            }
        },
    }
}

/// The integer nearest to `real`, as the bits a read takes it in: as few as
/// hold a positive one, and at least 64 in two's complement for a negative
/// one. A NaN or an infinity is 64 bits of `x`.
fn real_bits(real: f64) -> Vec4 {
    if !real.is_finite() {
        return Vec4::unknown(64);
    }
    let magnitude = real.abs().round();
    if magnitude == 0.0 {
        return Vec4::zero(1);
    }
    // A magnitude of at least 1 has a biased exponent of at least 1023.
    let bits = magnitude.to_bits();
    let length = (bits >> 52) as u32 - 1022;
    let width = if real < 0.0 {
        // -2^n fits in n+1 signed bits. Other magnitudes with that exponent
        // need one more bit, and have a nonzero binary64 fraction field.
        let fraction = bits & ((1u64 << 52) - 1);
        (length + u32::from(fraction != 0)).max(64)
    } else {
        length
    };
    Vec4::from_real(width, real, false)
}

fn get_vector(bits: &Vec4, sign: Sign, format: Format) -> Value {
    let negative =
        || sign.is_signed() && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One;
    match format {
        Format::BinStr => Value::Str(format::digits(Base::Binary, bits).into_bytes()),
        Format::OctStr => Value::Str(format::digits(Base::Octal, bits).into_bytes()),
        Format::HexStr => Value::Str(format::digits(Base::Hex, bits).into_bytes()),
        Format::DecStr => Value::Str(format::decimal(bits, sign).into_bytes()),
        Format::Int => {
            // The low 32 bits, `x` and `z` as 0, after sign extension.
            let mut word = bits
                .zero_plane()
                .first()
                .zip(bits.one_plane().first())
                .map_or(0, |(zero, one)| (one & !zero) as u32);
            if bits.width() < 32 && negative() {
                word |= u32::MAX << bits.width();
            }
            Value::Int(word as i32)
        }
        Format::Real => {
            let known = known(bits);
            // The sign is that of the value once `x` and `z` are 0 (§6.12.2).
            Value::Real(
                if sign.is_signed() && known.width() > 0 && known.bit(known.width() - 1) == Bit::One
                {
                    -unsigned_real(&known.neg(known.width(), Sign::Unsigned))
                } else {
                    unsigned_real(&known)
                },
            )
        }
        Format::String => Value::Str(format::text(bits)),
        Format::Vector => Value::Vector(words(bits)),
    }
}

/// `bits` with every `x` and `z` made 0.
fn known(bits: &Vec4) -> Vec4 {
    let ones: Vec<u64> = bits
        .zero_plane()
        .iter()
        .zip(bits.one_plane())
        .map(|(zero, one)| one & !zero)
        .collect();
    Vec4::from_value(bits.width(), &ones)
}

fn words(bits: &Vec4) -> Vec<VecVal> {
    let (zeros, ones) = (bits.zero_plane(), bits.one_plane());
    (0..bits.width().div_ceil(32))
        .map(|word| {
            let (lane, shift) = (word as usize / 2, word % 2 * 32);
            let zero = (zeros[lane] >> shift) as u32;
            let one = (ones[lane] >> shift) as u32;
            let left = bits.width() - word * 32;
            let mask = if left >= 32 {
                u32::MAX
            } else {
                (1 << left) - 1
            };
            VecVal {
                aval: one & mask,
                bval: !(zero ^ one) & mask,
            }
        })
        .collect()
}

/// The new value of an integral object `width` bits wide.
///
/// - A binary string that is shorter than the object is extended with `0`, or
///   with its first digit where that is `x` or `z`; a longer one keeps its
///   low bits.
/// - An integer is sign extended or truncated.
/// - A real is rounded and written in two's complement (§6.12.2); a NaN or an
///   infinity makes every bit `x`.
/// - A string is one byte for every eight bits, its last byte lowest, filled
///   with zeros above or cut off there.
/// - A vector has exactly `ceil(width / 32)` words; bits above the width are
///   ignored.
pub fn put_vector(width: u32, put: Put<'_>) -> Result<Vec4, PutError> {
    Ok(match put {
        Put::BinStr(text) => binary_vector(text, width)?,
        Put::Int(value) => {
            let extension = if value < 0 { u64::MAX } else { 0 };
            let mut limbs = vec![extension; iapyx_value::vec4::lanes_for(width)];
            if let Some(low) = limbs.first_mut() {
                *low = i64::from(value) as u64;
            }
            Vec4::from_value(width, &limbs)
        }
        Put::Real(real) => Vec4::from_real(width, real, false),
        Put::String(text) => {
            let mut bits = Vec4::zero(width);
            let ascending = text
                .iter()
                .rev()
                .flat_map(|&byte| (0..8).map(move |i| byte >> i & 1 != 0));
            for (i, one) in (0..width).zip(ascending) {
                if one {
                    bits.set_bit(i, Bit::One);
                }
            }
            bits
        }
        Put::Vector(words) => {
            let expected = width.div_ceil(32) as usize;
            if words.len() != expected {
                return Err(PutError::WordCount {
                    expected,
                    found: words.len(),
                });
            }
            let mut zeros = vec![0u64; iapyx_value::vec4::lanes_for(width)];
            let mut ones = zeros.clone();
            for (i, word) in words.iter().enumerate() {
                let (lane, shift) = (i / 2, i % 2 * 32);
                // The planes of `Vec4`: 0 is (1,0), 1 (0,1), x (1,1), z (0,0).
                zeros[lane] |= u64::from(!(word.aval ^ word.bval)) << shift;
                ones[lane] |= u64::from(word.aval) << shift;
            }
            Vec4::from_planes(width, &zeros, &ones)
        }
    })
}

/// The new value of a real object. A binary string is read as an unsigned
/// number with `x` and `z` as 0. Its digit count must fit the `u32` width
/// of a `Vec4`. A string is illegal (§38.34), and a vector has no width to
/// be read in.
pub fn put_real(put: Put<'_>) -> Result<f64, PutError> {
    match put {
        Put::Real(real) => Ok(real),
        Put::Int(value) => Ok(f64::from(value)),
        Put::BinStr(text) => {
            let width = real_binary_width(text.len())?;
            let bits = binary_vector(text, width)?;
            Ok(unsigned_real(&known(&bits)))
        }
        Put::String(_) | Put::Vector(_) => Err(PutError::NotForReal),
    }
}

fn real_binary_width(digits: usize) -> Result<u32, PutError> {
    u32::try_from(digits).map_err(|_| PutError::TooManyDigits { found: digits })
}

fn binary_vector(text: &[u8], width: u32) -> Result<Vec4, PutError> {
    let fill = match text.first() {
        None => return Err(PutError::Empty),
        Some(b'x' | b'X') => Bit::X,
        Some(b'z' | b'Z') => Bit::Z,
        _ => Bit::Zero,
    };
    let mut bits = Vec4::filled(width, fill);
    for (at, &byte) in text.iter().enumerate() {
        let digit = match byte {
            b'0' => Bit::Zero,
            b'1' => Bit::One,
            b'x' | b'X' => Bit::X,
            b'z' | b'Z' => Bit::Z,
            _ => return Err(PutError::BadDigit { at, byte }),
        };
        let index = text.len() - 1 - at;
        if index < width as usize {
            bits.set_bit(index as u32, digit);
        }
    }
    Ok(bits)
}

#[cfg(all(test, target_pointer_width = "64"))]
mod tests {
    use super::*;

    #[test]
    fn real_binary_width_limit() {
        let max = u32::MAX as usize;
        assert_eq!(real_binary_width(max), Ok(u32::MAX));
        assert_eq!(
            real_binary_width(max + 1),
            Err(PutError::TooManyDigits { found: max + 1 })
        );
    }
}
