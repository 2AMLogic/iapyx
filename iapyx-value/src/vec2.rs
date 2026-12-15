//! [`Vec2`], the two-state fast path.
//!
//! A `Vec2` is one plane of bits: every bit is `0` or `1`, so the whole
//! four-state plane algebra collapses to ordinary integer operations. When a
//! [`Vec4`] is known to hold no `x` or `z` its operators already run these
//! kernels on its 1-or-x plane; the kernel can also keep values in this type
//! from the start for designs that never produce unknowns, and convert at the
//! boundary with [`Vec2::to_vec4`] and [`Vec2::from_vec4`].

use alloc::boxed::Box;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::fmt::Write;

use crate::bit::Bit;
use crate::limbs;
use crate::vec4::Vec4;
use crate::vec4::{lanes_for, tail_mask};
use crate::width::Sign;

/// A two-state vector of arbitrary width: one little-endian plane of 64-bit lanes.
///
/// Bits at and above [`Vec2::width`] are always zero. Verilog index 0 is the
/// least significant bit.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Vec2 {
    width: u32,
    words: Box<[u64]>,
}

impl Vec2 {
    /// All zeros.
    #[must_use]
    pub fn zero(width: u32) -> Vec2 {
        Vec2 {
            width,
            words: alloc::vec![0u64; lanes_for(width)].into_boxed_slice(),
        }
    }

    /// All ones.
    #[must_use]
    pub fn ones(width: u32) -> Vec2 {
        let mut v = Vec2::filled_raw(width, u64::MAX);
        v.canonicalize();
        v
    }

    fn filled_raw(width: u32, word: u64) -> Vec2 {
        Vec2 {
            width,
            words: alloc::vec![word; lanes_for(width)].into_boxed_slice(),
        }
    }

    /// The low `width` bits of `value`.
    #[must_use]
    pub fn from_u64(width: u32, value: u64) -> Vec2 {
        Vec2::from_planes(width, &[value])
    }

    /// The low `width` bits of `value`.
    #[must_use]
    pub fn from_u128(width: u32, value: u128) -> Vec2 {
        Vec2::from_planes(width, &[value as u64, (value >> 64) as u64])
    }

    /// Assemble from lanes, least significant first; missing lanes read as zero.
    #[must_use]
    pub fn from_planes(width: u32, words: &[u64]) -> Vec2 {
        let lanes = lanes_for(width);
        let mut v = Vec2 {
            width,
            words: alloc::vec![0u64; lanes].into_boxed_slice(),
        };
        for (dst, src) in v.words.iter_mut().zip(words) {
            *dst = *src;
        }
        v.canonicalize();
        v
    }

    /// The vector when it holds no `x` or `z`, otherwise `None`.
    #[must_use]
    pub fn from_vec4(v: &Vec4) -> Option<Vec2> {
        if !v.is_two_state() {
            return None;
        }
        Some(Vec2::from_planes(v.width(), v.one_plane()))
    }

    /// The same value as a four-state vector.
    #[must_use]
    pub fn to_vec4(&self) -> Vec4 {
        Vec4::from_planes(
            self.width,
            &self.words.iter().map(|w| !w).collect::<Vec<_>>(),
            &self.words,
        )
    }

    /// Number of bits.
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Number of 64-bit lanes.
    #[must_use]
    pub fn lanes(&self) -> usize {
        self.words.len()
    }

    /// The bits, least significant lane first.
    #[must_use]
    pub fn plane(&self) -> &[u64] {
        &self.words
    }

    /// The bit at Verilog index `i`, `false` at or above the width.
    #[must_use]
    pub fn bit(&self, i: u32) -> bool {
        i < self.width && self.words[(i / 64) as usize] >> (i % 64) & 1 == 1
    }

    /// Sets the bit at Verilog index `i`; an index at or above the width is ignored.
    pub fn set_bit(&mut self, i: u32, value: bool) {
        if i >= self.width {
            return;
        }
        let mask = 1u64 << (i % 64);
        let lane = (i / 64) as usize;
        self.words[lane] = if value {
            self.words[lane] | mask
        } else {
            self.words[lane] & !mask
        };
    }

    /// The value as a `u64` when it fits and is known.
    #[must_use]
    pub fn to_u64(&self) -> Option<u64> {
        if self.width > 64 {
            return None;
        }
        Some(self.words.first().copied().unwrap_or(0))
    }

    /// The value as a `u128` when it fits and is known.
    #[must_use]
    pub fn to_u128(&self) -> Option<u128> {
        if self.width > 128 {
            return None;
        }
        let lo = self.words.first().copied().unwrap_or(0) as u128;
        let hi = self.words.get(1).copied().unwrap_or(0) as u128;
        Some(lo | hi << 64)
    }

    /// The value as a `u128` when its high lanes are zero, whatever the width.
    fn known_value(&self) -> Option<u128> {
        if self.words.iter().skip(2).any(|&w| w != 0) {
            return None;
        }
        let lo = self.words.first().copied().unwrap_or(0) as u128;
        let hi = self.words.get(1).copied().unwrap_or(0) as u128;
        Some(lo | hi << 64)
    }

    #[must_use]
    pub fn is_zero(&self) -> bool {
        limbs::is_zero(&self.words)
    }

    fn canonicalize(&mut self) {
        let lanes = self.lanes();
        if lanes > 0 {
            self.words[lanes - 1] &= tail_mask(self.width);
        }
    }

    /// Build from lanes, masking the tail.
    fn from_words(width: u32, words: Vec<u64>) -> Vec2 {
        let mut v = Vec2 {
            width,
            words: words.into_boxed_slice(),
        };
        v.canonicalize();
        v
    }

    /// Extend or truncate to `width` bits, replicating the sign bit when `sign` is signed.
    #[must_use]
    pub fn resized(&self, width: u32, sign: Sign) -> Vec2 {
        if width == self.width {
            return self.clone();
        }
        let lanes = lanes_for(width);
        let mut words = vec![0u64; lanes];
        let n = self.lanes().min(lanes);
        words[..n].copy_from_slice(&self.words[..n]);
        if width > self.width && sign == Sign::Signed && self.width > 0 && self.bit(self.width - 1)
        {
            if !self.width.is_multiple_of(64) {
                words[n - 1] |= !tail_mask(self.width);
            }
            words[n..].fill(u64::MAX);
        }
        Vec2::from_words(width, words)
    }

    fn zip(a: &Vec2, b: &Vec2, width: u32, f: impl Fn(u64, u64) -> u64) -> Vec2 {
        let lanes = lanes_for(width);
        let words = (0..lanes).map(|i| f(a.words[i], b.words[i])).collect();
        Vec2::from_words(width, words)
    }

    fn known_binary(
        &self,
        other: &Vec2,
        width: u32,
        sign: Sign,
        f: impl FnOnce(&[u64], &[u64], &mut [u64]),
    ) -> Vec2 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        let mut out = vec![0u64; a.lanes()];
        f(&a.words, &b.words, &mut out);
        Vec2::from_words(width, out)
    }

    /// Bitwise `and` at `width`.
    #[must_use]
    pub fn and(&self, other: &Vec2, width: u32, sign: Sign) -> Vec2 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        Vec2::zip(&a, &b, width, |x, y| x & y)
    }

    /// Bitwise `or` at `width`.
    #[must_use]
    pub fn or(&self, other: &Vec2, width: u32, sign: Sign) -> Vec2 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        Vec2::zip(&a, &b, width, |x, y| x | y)
    }

    /// Bitwise `xor` at `width`.
    #[must_use]
    pub fn xor(&self, other: &Vec2, width: u32, sign: Sign) -> Vec2 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        Vec2::zip(&a, &b, width, |x, y| x ^ y)
    }

    /// Bitwise `not` at `width`.
    #[must_use]
    pub fn not(&self, width: u32, sign: Sign) -> Vec2 {
        let a = self.resized(width, sign);
        let lanes = lanes_for(width);
        Vec2::from_words(width, (0..lanes).map(|i| !a.words[i]).collect())
    }

    /// Reduction `and`: `false` if any bit is zero.
    #[must_use]
    pub fn reduce_and(&self) -> bool {
        self.width == 0 || self == &Vec2::ones(self.width)
    }

    /// Reduction `or`: `true` if any bit is one.
    #[must_use]
    pub fn reduce_or(&self) -> bool {
        !self.is_zero()
    }

    /// Reduction `xor`: the parity of the ones.
    #[must_use]
    pub fn reduce_xor(&self) -> bool {
        self.words.iter().map(|w| w.count_ones()).sum::<u32>() & 1 == 1
    }

    /// Unary minus at `width`.
    #[must_use]
    pub fn neg(&self, width: u32, sign: Sign) -> Vec2 {
        let a = self.resized(width, sign);
        let mut out = vec![0u64; a.lanes()];
        limbs::neg(&a.words, &mut out);
        Vec2::from_words(width, out)
    }

    /// Addition at `width`, modulo `2^width`.
    #[must_use]
    pub fn add(&self, other: &Vec2, width: u32, sign: Sign) -> Vec2 {
        self.known_binary(other, width, sign, limbs::add)
    }

    /// Subtraction at `width`, modulo `2^width`.
    #[must_use]
    pub fn sub(&self, other: &Vec2, width: u32, sign: Sign) -> Vec2 {
        self.known_binary(other, width, sign, limbs::sub)
    }

    /// Multiplication at `width`, modulo `2^width`.
    #[must_use]
    pub fn mul(&self, other: &Vec2, width: u32, sign: Sign) -> Vec2 {
        self.known_binary(other, width, sign, limbs::mul)
    }

    fn divide(&self, other: &Vec2, width: u32, sign: Sign, want_remainder: bool) -> Option<Vec2> {
        let a = self.resized(width, sign);
        let b = other.resized(width, sign);
        let mut va = a.words.clone().into_vec();
        let mut vb = b.words.clone().into_vec();
        let neg_a = sign == Sign::Signed && limbs::is_negative(&va, width);
        let neg_b = sign == Sign::Signed && limbs::is_negative(&vb, width);
        if neg_a {
            va = limbs::negated_at(&va, width);
        }
        if neg_b {
            vb = limbs::negated_at(&vb, width);
        }
        let (q, r) = limbs::divmod(&va, &vb)?;
        let mut result = if want_remainder { r } else { q };
        let flip = if want_remainder {
            neg_a
        } else {
            neg_a != neg_b
        };
        if flip {
            let mut t = vec![0u64; result.len()];
            limbs::neg(&result, &mut t);
            result = t;
        }
        Some(Vec2::from_words(width, result))
    }

    /// Division at `width`; `None` when the divisor is zero.
    #[must_use]
    pub fn div(&self, other: &Vec2, width: u32, sign: Sign) -> Option<Vec2> {
        self.divide(other, width, sign, false)
    }

    /// Modulus at `width`; `None` when the divisor is zero.
    #[must_use]
    pub fn rem(&self, other: &Vec2, width: u32, sign: Sign) -> Option<Vec2> {
        self.divide(other, width, sign, true)
    }

    /// The power operator at `width`; `None` when a negative exponent meets a
    /// zero base. The exponent is read with its own `exp_sign`.
    #[must_use]
    pub fn pow(&self, exp: &Vec2, width: u32, sign: Sign, exp_sign: Sign) -> Option<Vec2> {
        let base = self.resized(width, sign);
        let e = exp.clone();
        let lanes = base.lanes();
        let one = Vec2::from_u64(width, 1);
        if exp_sign == Sign::Signed && limbs::is_negative(&e.words, e.width()) {
            if base.is_zero() {
                return None;
            }
            let minus_one = one.neg(width, Sign::Unsigned);
            if base == one || (sign == Sign::Signed && base == minus_one) {
                return Some(if e.bit(0) { base } else { one });
            }
            return Some(Vec2::zero(width));
        }
        let mut result = one;
        // The exponent keeps its own width: every one of its bits takes part.
        for i in (0..e.width()).rev() {
            let mut t = vec![0u64; lanes];
            limbs::mul(&result.words, &result.words, &mut t);
            result = Vec2::from_words(width, t);
            if e.bit(i) {
                let mut t = vec![0u64; lanes];
                limbs::mul(&result.words, &base.words, &mut t);
                result = Vec2::from_words(width, t);
            }
        }
        Some(result)
    }

    fn shift_amount(amount: &Vec2) -> usize {
        let n = match amount.to_u128() {
            Some(n) => n,
            None if amount.lanes() > 2 && amount.words[2..].iter().any(|w| *w != 0) => 1 << 40,
            None => amount.words[0] as u128 | (amount.words[1] as u128) << 64,
        };
        n.min(1 << 40) as usize
    }

    /// Shift left by `amount` bits at `width`. An amount too large to hold gives zero.
    #[must_use]
    pub fn shl(&self, amount: &Vec2, width: u32) -> Vec2 {
        let a = self.resized(width, Sign::Unsigned);
        let n = Vec2::shift_amount(amount);
        let lanes = a.lanes();
        let mut out = vec![0u64; lanes];
        crate::ops::shift_left(&a.words, &mut out, n);
        Vec2::from_words(width, out)
    }

    /// Logical shift right by `amount` bits at `width`.
    #[must_use]
    pub fn shr(&self, amount: &Vec2, width: u32) -> Vec2 {
        self.shift_right_fill(amount, width, Sign::Unsigned, false)
    }

    /// Arithmetic shift right at `width`; the fill is the sign bit when `sign` is signed.
    #[must_use]
    pub fn shr_arithmetic(&self, amount: &Vec2, width: u32, sign: Sign) -> Vec2 {
        self.shift_right_fill(amount, width, sign, true)
    }

    fn shift_right_fill(&self, amount: &Vec2, width: u32, sign: Sign, arithmetic: bool) -> Vec2 {
        let a = self.resized(width, sign);
        let n = Vec2::shift_amount(amount);
        let fill = if arithmetic && sign == Sign::Signed && width > 0 && a.bit(width - 1) {
            u64::MAX
        } else {
            0
        };
        let lanes = a.lanes();
        let mut out = vec![0u64; lanes];
        crate::ops::shift_right(&a.words, &mut out, n);
        for (lane, o) in out.iter_mut().enumerate() {
            *o |= crate::ops::vacated_high(width, n, lane) & fill;
        }
        Vec2::from_words(width, out)
    }

    /// Numeric order of two known values; both are extended to the wider width first.
    #[must_use]
    pub fn cmp(&self, other: &Vec2, sign: Sign) -> core::cmp::Ordering {
        let width = self.width.max(other.width);
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        if sign == Sign::Unsigned {
            return limbs::cmp(&a.words, &b.words);
        }
        let neg_a = limbs::is_negative(&a.words, width);
        let neg_b = limbs::is_negative(&b.words, width);
        if neg_a != neg_b {
            return if neg_a {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Greater
            };
        }
        limbs::cmp(&a.words, &b.words)
    }

    /// Equality after extension to the wider width.
    #[must_use]
    pub fn equals(&self, other: &Vec2) -> bool {
        self.cmp(other, Sign::Unsigned) == core::cmp::Ordering::Equal
    }

    /// Less than.
    #[must_use]
    pub fn lt(&self, other: &Vec2, sign: Sign) -> bool {
        self.cmp(other, sign).is_lt()
    }

    /// Less than or equal.
    #[must_use]
    pub fn le(&self, other: &Vec2, sign: Sign) -> bool {
        self.cmp(other, sign).is_le()
    }

    /// Greater than.
    #[must_use]
    pub fn gt(&self, other: &Vec2, sign: Sign) -> bool {
        self.cmp(other, sign).is_gt()
    }

    /// Greater than or equal.
    #[must_use]
    pub fn ge(&self, other: &Vec2, sign: Sign) -> bool {
        self.cmp(other, sign).is_ge()
    }

    /// Concatenation: the first part is the most significant.
    #[must_use]
    pub fn concat(parts: &[&Vec2]) -> Vec2 {
        let width = crate::width::concat(&parts.iter().map(|p| p.width()).collect::<Vec<_>>())
            .expect("concatenation width overflows");
        let lanes = lanes_for(width);
        let mut words = vec![0u64; lanes];
        let mut offset = 0usize;
        for part in parts.iter().rev() {
            for (i, &w) in part.words.iter().enumerate() {
                let pos = offset + 64 * i;
                let dl = pos / 64;
                let sh = pos % 64;
                if dl < lanes {
                    words[dl] |= w << sh;
                }
                if sh > 0 && dl + 1 < lanes {
                    words[dl + 1] |= w >> (64 - sh);
                }
            }
            offset += part.width() as usize;
        }
        Vec2::from_words(width, words)
    }

    /// Replication: `count` copies.
    #[must_use]
    pub fn replicate(&self, count: u32) -> Vec2 {
        Vec2::concat(&vec![self; count as usize])
    }

    /// Part select `[msb:lsb]`; positions outside the vector read `0`. `None` when `msb < lsb`.
    #[must_use]
    pub fn part_select(&self, msb: u32, lsb: u32) -> Option<Vec2> {
        if msb < lsb {
            return None;
        }
        let len = msb - lsb + 1;
        let mut out = vec![0u64; lanes_for(len)];
        let src = &self.words;
        for (j, word) in out.iter_mut().enumerate() {
            let o = lsb as usize + 64 * j;
            let k = o / 64;
            let sh = o % 64;
            if k < src.len() {
                *word = src[k] >> sh;
                if sh > 0 {
                    *word |= src.get(k + 1).copied().unwrap_or(0) << (64 - sh);
                }
            }
        }
        Some(Vec2::from_words(len, out))
    }

    /// Indexed part select with the base read as a `sign`-ed integer;
    /// positions outside the vector read `0`, also for a negative base.
    #[must_use]
    pub fn part_select_indexed(&self, base: &Vec2, sign: Sign, len: u32, ascending: bool) -> Vec2 {
        if sign == Sign::Signed && base.width() > 0 && base.bit(base.width() - 1) {
            let k = base.neg(base.width(), Sign::Unsigned).known_value();
            return match k {
                Some(k) if ascending && k < len as u128 => {
                    let k = k as u32;
                    let kept = self.part_select(len - k - 1, 0).expect("msb >= lsb");
                    Vec2::concat(&[&kept, &Vec2::zero(k)])
                }
                _ => Vec2::zero(len),
            };
        }
        let Some(b) = base.known_value() else {
            return Vec2::zero(len);
        };
        if !ascending && b + 1 < len as u128 {
            // Reaches below bit 0: those positions read `0`, the rest is selected.
            let below = len - (b as u32 + 1);
            let kept = self.part_select(b as u32, 0).expect("msb >= lsb");
            return Vec2::concat(&[&kept, &Vec2::zero(below)]);
        }
        let lsb = if ascending { b } else { b + 1 - len as u128 };
        if lsb > u32::MAX as u128 {
            return Vec2::zero(len);
        }
        self.part_select(
            ((lsb + len as u128 - 1).min(u32::MAX as u128)) as u32,
            lsb as u32,
        )
        .unwrap_or_else(|| Vec2::zero(len))
    }
}

impl fmt::Display for Vec2 {
    /// The bits most significant first as `0` and `1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for i in (0..self.width).rev() {
            f.write_char(if self.bit(i) { '1' } else { '0' })?;
        }
        Ok(())
    }
}

impl fmt::Debug for Vec2 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}'b{}", self.width, self)
    }
}

/// The bits of `value` as a [`String`] of `0` and `1`.
#[must_use]
pub fn to_binary_string(value: &Vec2) -> String {
    value.to_string()
}

impl From<&Vec4> for Option<Vec2> {
    fn from(v: &Vec4) -> Option<Vec2> {
        Vec2::from_vec4(v)
    }
}

impl From<&Vec2> for Vec4 {
    fn from(v: &Vec2) -> Vec4 {
        v.to_vec4()
    }
}

impl Vec2 {
    /// Parse a binary literal of `0` and `1` with optional `_` separators.
    pub fn parse(text: &str) -> Result<Vec2, crate::vec4::ParseError> {
        text.parse()
    }
}

impl core::str::FromStr for Vec2 {
    type Err = crate::vec4::ParseError;

    fn from_str(text: &str) -> Result<Vec2, crate::vec4::ParseError> {
        let v = Vec4::parse(text)?;
        if v.is_two_state() {
            return Ok(Vec2::from_planes(v.width(), v.one_plane()));
        }
        Err(crate::vec4::ParseError)
    }
}

/// The bit of a boolean, for symmetry with [`Bit`].
#[must_use]
pub fn bit_of(value: bool) -> Bit {
    Bit::from_bool(value)
}

#[cfg(test)]
mod tests {
    use super::Vec2;
    use crate::Sign;
    use alloc::string::ToString;

    #[test]
    fn basics() {
        let v = Vec2::from_u128(70, (1u128 << 69) | 5);
        assert_eq!(v.to_string(), "1".to_string() + &"0".repeat(66) + "101");
        let a = Vec2::from_u64(8, 200);
        let b = Vec2::from_u64(8, 7);
        assert_eq!(a.add(&b, 8, Sign::Unsigned).to_string(), "11001111");
        assert_eq!(a.div(&b, 8, Sign::Unsigned).unwrap().to_u64(), Some(28));
        assert_eq!(a.rem(&b, 8, Sign::Unsigned).unwrap().to_u64(), Some(4));
        assert!(Vec2::from_u64(4, 3)
            .div(&Vec2::zero(4), 4, Sign::Unsigned)
            .is_none());
        assert_eq!(
            Vec2::from_u64(4, 3)
                .pow(&Vec2::from_u64(4, 10), 8, Sign::Unsigned, Sign::Unsigned)
                .unwrap()
                .to_u64(),
            Some(169)
        );
        let s = Vec2::from_u64(4, 0b1011);
        assert_eq!(s.resized(8, Sign::Signed).to_string(), "11111011");
        assert_eq!(s.resized(8, Sign::Unsigned).to_string(), "00001011");
        assert!(s.lt(&Vec2::from_u64(4, 3), Sign::Signed));
        assert!(!s.lt(&Vec2::from_u64(4, 3), Sign::Unsigned));
        assert_eq!(Vec2::concat(&[&a, &b]).width(), 16);
        assert_eq!(Vec2::parse("101_1").unwrap().to_u64(), Some(11));
    }
}
