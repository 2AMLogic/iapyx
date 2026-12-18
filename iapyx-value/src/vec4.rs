//! [`Vec4`], a four-state vector of arbitrary width.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::fmt;
use core::fmt::Write;

use crate::bit::Bit;
use crate::width::Sign;

/// Number of 64-bit lanes needed for `width` bits.
#[must_use]
pub const fn lanes_for(width: u32) -> usize {
    (width as usize).div_ceil(64)
}

/// The bits of the last lane that lie inside a value of `width` bits.
#[must_use]
pub const fn tail_mask(width: u32) -> u64 {
    let rest = width % 64;
    if rest == 0 {
        u64::MAX
    } else {
        (1u64 << rest) - 1
    }
}

/// A four-state vector of arbitrary width, stored as two bit-planes.
///
/// Bit `i` of the vector is the pair of plane bits `i`:
///
/// | 0-or-x plane | 1-or-x plane | value |
/// |:---:|:---:|:---:|
/// | 1 | 0 | `0` |
/// | 0 | 1 | `1` |
/// | 1 | 1 | `x` |
/// | 0 | 0 | `z` |
///
/// Each plane says which way a bit pulls: a `0` pulls low, a `1` pulls high,
/// `x` pulls both ways and `z` pulls not at all. Bitwise operators are then
/// a handful of lane-wide `and`, `or` and `xor` instructions per plane, and
/// the two-state value of a fully known vector is its 1-or-x plane.
///
/// Bits at and above [`Vec4::width`] are always zero in both planes, so two
/// vectors with the same width and bits compare equal whatever their lanes.
///
/// Verilog index 0 is the least significant bit: plane bit `i % 64` of lane
/// `i / 64`.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Vec4 {
    width: u32,
    /// `2 * lanes()` words: `[0..lanes)` is the 0-or-x plane, `[lanes..)` the 1-or-x plane.
    words: Box<[u64]>,
}

/// A string that is not a binary four-state literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "expected a binary literal of 0, 1, x, z or ? digits with optional _ separators",
        )
    }
}

impl Vec4 {
    /// A vector of `width` copies of `bit`.
    #[must_use]
    pub fn filled(width: u32, bit: Bit) -> Vec4 {
        let lanes = lanes_for(width);
        let mut words = alloc::vec![0u64; 2 * lanes].into_boxed_slice();
        let (a, b) = words.split_at_mut(lanes);
        if let Some(last) = a.last_mut() {
            *last = tail_mask(width);
        } else {
            return Vec4 { width, words };
        }
        a[..lanes - 1].fill(u64::MAX);
        match bit {
            Bit::Zero => b.fill(0),
            Bit::One => {
                b.copy_from_slice(a);
                a.fill(0);
            }
            Bit::X => b.copy_from_slice(a),
            Bit::Z => {
                a.fill(0);
                b.fill(0);
            }
        }
        Vec4 { width, words }
    }

    /// All zeros.
    #[must_use]
    pub fn zero(width: u32) -> Vec4 {
        Vec4::filled(width, Bit::Zero)
    }

    /// All ones.
    #[must_use]
    pub fn ones(width: u32) -> Vec4 {
        Vec4::filled(width, Bit::One)
    }

    /// All `x`: the value an uninitialized `reg` holds.
    #[must_use]
    pub fn unknown(width: u32) -> Vec4 {
        Vec4::filled(width, Bit::X)
    }

    /// All `z`.
    #[must_use]
    pub fn high_impedance(width: u32) -> Vec4 {
        Vec4::filled(width, Bit::Z)
    }

    /// Assemble from plane lanes (least significant lane first). Missing lanes
    /// read as zero, extra lanes are dropped and bits beyond `width` are cleared.
    #[must_use]
    pub fn from_planes(width: u32, zero_or_x: &[u64], one_or_x: &[u64]) -> Vec4 {
        let lanes = lanes_for(width);
        let mut words = alloc::vec![0u64; 2 * lanes].into_boxed_slice();
        for (i, &w) in zero_or_x.iter().take(lanes).enumerate() {
            words[i] = w;
        }
        for (i, &w) in one_or_x.iter().take(lanes).enumerate() {
            words[lanes + i] = w;
        }
        let mut v = Vec4 { width, words };
        v.canonicalize();
        v
    }

    /// Build from bits written most significant first, as Verilog writes them.
    #[must_use]
    pub fn from_bits(bits: &[Bit]) -> Vec4 {
        let mut v = Vec4::zero(bits.len() as u32);
        for (k, &bit) in bits.iter().enumerate() {
            v.set_bit(bits.len() as u32 - 1 - k as u32, bit);
        }
        v
    }

    /// The low `width` bits of `value`, zero extended.
    #[must_use]
    pub fn from_u64(width: u32, value: u64) -> Vec4 {
        Vec4::from_value(width, &[value])
    }

    /// The low `width` bits of `value`, zero extended.
    #[must_use]
    pub fn from_u128(width: u32, value: u128) -> Vec4 {
        Vec4::from_value(width, &[value as u64, (value >> 64) as u64])
    }

    /// A known value given as little-endian limbs; missing limbs are zero.
    #[must_use]
    pub fn from_value(width: u32, value: &[u64]) -> Vec4 {
        let lanes = lanes_for(width);
        let mut words = alloc::vec![0u64; 2 * lanes].into_boxed_slice();
        for i in 0..lanes {
            let v = value.get(i).copied().unwrap_or(0);
            words[i] = !v;
            words[lanes + i] = v;
        }
        let mut out = Vec4 { width, words };
        out.canonicalize();
        out
    }

    /// A real converted to an integral value `width` bits wide: rounded to
    /// the nearest integer, away from zero at a half (IEEE 1364-2005
    /// §4.8.2), then written in two's complement, which extends a negative
    /// value with ones and keeps the low `width` bits (§5.4.1). The integer
    /// is taken from the real's own bits, so it is exact at every width and
    /// is never cut off at 128 bits; the reference simulators convert a
    /// real without that limit too. A NaN or an infinity is no integer:
    /// every bit is `x`, or `0` when `two_state` is true, as a two-state
    /// type holds no `x` (IEEE 1800-2017 §6.11.2).
    #[must_use]
    pub fn from_real(width: u32, real: f64, two_state: bool) -> Vec4 {
        if !real.is_finite() {
            return if two_state {
                Vec4::zero(width)
            } else {
                Vec4::unknown(width)
            };
        }
        // The nearest integer to the magnitude, as a 53-bit significand
        // times a power of two. A magnitude of 2^53 or more is an integer
        // already, its significand times `2^(biased - 1075)`. Below that the
        // low `1075 - biased` bits of the significand are a fraction: they
        // are dropped, and a half of them or more rounds the rest away from
        // zero; more than 53 of them is a magnitude below a half, which is 0.
        let bits = real.to_bits();
        let biased = (bits >> 52) & 0x7ff;
        let (significand, shift) = if biased >= 1075 {
            (
                (1u64 << 52) | (bits & ((1u64 << 52) - 1)),
                usize::try_from(biased - 1075).expect("at most 972"),
            )
        } else {
            match usize::try_from(1075 - biased).expect("at most 1074") {
                dropped @ 1..=53 => {
                    let fraction = (1u64 << 52) | (bits & ((1u64 << 52) - 1));
                    let half = 1u64 << (dropped - 1);
                    (
                        (fraction >> dropped) + u64::from(fraction & (half * 2 - 1) >= half),
                        0,
                    )
                }
                _ => (0, 0),
            }
        };
        let mut limbs = alloc::vec![0u64; lanes_for(width)];
        let (whole, part) = (shift / 64, shift % 64);
        if let Some(limb) = limbs.get_mut(whole) {
            *limb = significand << part;
        }
        if part != 0 {
            if let Some(limb) = limbs.get_mut(whole + 1) {
                *limb = significand >> (64 - part);
            }
        }
        let bits = Vec4::from_value(width, &limbs);
        if real < 0.0 {
            bits.neg(width, Sign::Unsigned)
        } else {
            bits
        }
    }

    /// Parse a binary literal such as `1010_1x0Z`; digits are most significant
    /// first, `_` is ignored and `?` means `z`. The width is the digit count.
    pub fn parse(text: &str) -> Result<Vec4, ParseError> {
        let mut bits = Vec::with_capacity(text.len());
        for c in text.chars() {
            if c == '_' {
                continue;
            }
            bits.push(Bit::from_char(c).ok_or(ParseError)?);
        }
        Ok(Vec4::from_bits(&bits))
    }

    /// Number of bits.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Number of 64-bit lanes per plane.
    #[must_use]
    pub fn lanes(&self) -> usize {
        self.words.len() / 2
    }

    /// The 0-or-x plane, least significant lane first.
    #[must_use]
    pub fn zero_plane(&self) -> &[u64] {
        &self.words[..self.lanes()]
    }

    /// The 1-or-x plane, least significant lane first.
    #[must_use]
    pub fn one_plane(&self) -> &[u64] {
        &self.words[self.lanes()..]
    }

    pub(crate) fn planes(&self) -> (&[u64], &[u64]) {
        self.words.split_at(self.lanes())
    }

    pub(crate) fn from_parts(width: u32, words: Box<[u64]>) -> Vec4 {
        Vec4 { width, words }
    }

    /// Drop bits beyond the width so the representation is canonical.
    pub(crate) fn canonicalize(&mut self) {
        let mask = tail_mask(self.width);
        let lanes = self.lanes();
        if lanes > 0 && mask != u64::MAX {
            let last = lanes - 1;
            self.words[last] &= mask;
            self.words[lanes + last] &= mask;
        }
    }

    /// The bit at Verilog index `i`; an index at or above the width reads `z`.
    #[must_use]
    pub fn bit(&self, i: u32) -> Bit {
        if i >= self.width {
            return Bit::Z;
        }
        let lane = (i / 64) as usize;
        let bit = 1u64 << (i % 64);
        Bit::from_planes(
            self.words[lane] & bit != 0,
            self.words[self.lanes() + lane] & bit != 0,
        )
    }

    /// Sets the bit at Verilog index `i`. An index at or above the width is ignored.
    pub fn set_bit(&mut self, i: u32, bit: Bit) {
        if i >= self.width {
            return;
        }
        let lane = (i / 64) as usize;
        let bit_mask = 1u64 << (i % 64);
        let (a, b) = bit.planes();
        let lanes = self.lanes();
        self.words[lane] = if a {
            self.words[lane] | bit_mask
        } else {
            self.words[lane] & !bit_mask
        };
        self.words[lanes + lane] = if b {
            self.words[lanes + lane] | bit_mask
        } else {
            self.words[lanes + lane] & !bit_mask
        };
    }

    /// The bits, most significant first.
    #[must_use]
    pub fn to_bits(&self) -> Vec<Bit> {
        (0..self.width).rev().map(|i| self.bit(i)).collect()
    }

    /// The value as a `u64` when it fits in 64 bits and every bit is known.
    #[must_use]
    pub fn to_u64(&self) -> Option<u64> {
        if self.width > 64 || !self.is_two_state() {
            return None;
        }
        Some(self.one_plane().first().copied().unwrap_or(0))
    }

    /// The value as a `u128` when it fits in 128 bits and every bit is known.
    #[must_use]
    pub fn to_u128(&self) -> Option<u128> {
        if self.width > 128 || !self.is_two_state() {
            return None;
        }
        let lo = self.one_plane().first().copied().unwrap_or(0) as u128;
        let hi = self.one_plane().get(1).copied().unwrap_or(0) as u128;
        Some(lo | (hi << 64))
    }

    /// `true` when no bit is `x` or `z`.
    #[must_use]
    pub fn is_two_state(&self) -> bool {
        let (a, b) = self.planes();
        a.iter().zip(b).enumerate().all(|(i, (x, y))| {
            let full = if i + 1 == self.lanes() {
                tail_mask(self.width)
            } else {
                u64::MAX
            };
            x ^ y == full
        })
    }

    /// `true` when every bit is a known `0`.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.is_two_state() && self.one_plane().iter().all(|w| *w == 0)
    }
}

impl fmt::Display for Vec4 {
    /// The bits most significant first as `0`, `1`, `x`, `z`: what `%b` prints.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for i in (0..self.width).rev() {
            f.write_char(self.bit(i).as_char())?;
        }
        Ok(())
    }
}

impl fmt::Debug for Vec4 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}'b{}", self.width, self)
    }
}

impl From<&[Bit]> for Vec4 {
    fn from(bits: &[Bit]) -> Vec4 {
        Vec4::from_bits(bits)
    }
}

impl core::str::FromStr for Vec4 {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Vec4, ParseError> {
        Vec4::parse(text)
    }
}

/// The bits of `text` as a [`Vec4`]; see [`Vec4::parse`].
///
/// ```
/// use iapyx_value::vec4::parse_vec4;
/// assert_eq!(parse_vec4("1x0_z").unwrap().to_string(), "1x0z");
/// ```
pub fn parse_vec4(text: &str) -> Result<Vec4, ParseError> {
    Vec4::parse(text)
}

/// The bits of `value`, most significant first, as a [`String`] of `0`, `1`, `x`, `z`.
#[must_use]
pub fn to_binary_string(value: &Vec4) -> String {
    value.to_string()
}

#[cfg(test)]
mod tests {
    use super::{lanes_for, tail_mask, ParseError, Vec4};
    use crate::bit::Bit;
    use crate::width::Sign;
    use alloc::format;
    use alloc::string::ToString;

    #[test]
    fn lanes_and_masks() {
        assert_eq!(lanes_for(0), 0);
        assert_eq!(lanes_for(1), 1);
        assert_eq!(lanes_for(64), 1);
        assert_eq!(lanes_for(65), 2);
        assert_eq!(tail_mask(64), u64::MAX);
        assert_eq!(tail_mask(3), 7);
    }

    #[test]
    fn construct_and_read() {
        let v = Vec4::parse("1x0_z").unwrap();
        assert_eq!(v.width(), 4);
        assert_eq!(v.bit(0), Bit::Z);
        assert_eq!(v.bit(1), Bit::Zero);
        assert_eq!(v.bit(2), Bit::X);
        assert_eq!(v.bit(3), Bit::One);
        assert_eq!(v.bit(4), Bit::Z);
        assert_eq!(v.to_string(), "1x0z");
        assert_eq!(format!("{v:?}"), "4'b1x0z");
        assert!(!v.is_two_state());
        assert_eq!(Vec4::parse("2"), Err(ParseError));
        assert_eq!(Vec4::from_bits(&[Bit::One, Bit::Zero]).to_string(), "10");
    }

    #[test]
    fn canonical_planes() {
        let wide = Vec4::from_planes(3, &[!0u64], &[!0u64]);
        assert_eq!(wide, Vec4::unknown(3));
        let mut v = Vec4::unknown(70);
        v.set_bit(69, Bit::Zero);
        v.set_bit(70, Bit::One);
        assert_eq!(v.bit(69), Bit::Zero);
        assert_eq!(v.bit(70), Bit::Z);
        assert!(!v.is_two_state());
        let z = Vec4::from_u64(100, u64::MAX);
        let mut expected = "0".repeat(36);
        expected.push_str(&"1".repeat(64));
        assert_eq!(z.to_string(), expected);
    }

    #[test]
    fn numeric_conversions() {
        let v = Vec4::from_u128(100, u128::MAX);
        assert_eq!(v.to_u128(), Some(u128::MAX >> 28));
        assert_eq!(Vec4::from_u64(12, 0xABC).to_u64(), Some(0xABC));
        assert_eq!(Vec4::unknown(4).to_u64(), None);
        assert!(Vec4::zero(9).is_zero());
        assert!(!Vec4::ones(9).is_zero());
        assert!(Vec4::ones(9).is_two_state());
    }

    #[test]
    fn reals_round_and_take_two_s_complement_at_every_width() {
        // Expected values are checked against Icarus Verilog 13.0 and
        // Verilator 5.054 (`%h` for a parameter of the same width).
        assert_eq!(Vec4::from_real(8, -2.5, false).to_string(), "11111101");
        assert_eq!(Vec4::from_real(16, 2.5, false).to_u64(), Some(3));
        assert_eq!(Vec4::from_real(16, -0.5, false).to_u64(), Some(0xFFFF));
        assert_eq!(Vec4::from_real(8, -0.0, false), Vec4::zero(8));
        // -2.5 is -3, extended with ones above bit 127 as below it.
        assert_eq!(
            Vec4::from_real(200, -2.5, false).to_string(),
            format!("{}01", "1".repeat(198))
        );
        // 2^128 keeps its bit in 200 bits and loses it in 128.
        assert_eq!(
            Vec4::from_real(200, 2f64.powi(128), false).to_string(),
            format!("{}1{}", "0".repeat(71), "0".repeat(128))
        );
        assert_eq!(Vec4::from_real(128, 2f64.powi(128), false), Vec4::zero(128));
        // An odd integer from 2^52 up is itself: a half added to it does not
        // fit the double, and would round it up to the next even integer.
        assert_eq!(
            Vec4::from_real(64, 4_503_599_627_370_497.0, false).to_u64(),
            Some(1 << 52 | 1)
        );
        assert_eq!(
            Vec4::from_real(64, 9_007_199_254_740_991.0, false).to_u64(),
            Some((1 << 53) - 1)
        );
        // A negative real is the negation of its magnitude in the width.
        let large = Vec4::from_real(200, 1e40, false);
        assert_eq!(
            Vec4::from_real(200, -1e40, false),
            large.neg(200, Sign::Unsigned)
        );
        // A NaN or an infinity is no integer.
        for real in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(Vec4::from_real(200, real, false), Vec4::unknown(200));
            assert_eq!(Vec4::from_real(200, real, true), Vec4::zero(200));
        }
        assert_eq!(Vec4::from_real(0, -2.5, false).width(), 0);
    }
}
