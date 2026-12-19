//! Bit-at-a-time reference model.
//!
//! Every operator here is written the slowest possible way, one bit at a time
//! with lookup tables and schoolbook loops, straight from the tables and rules
//! of IEEE 1364-2005 clause 5. It exists to be checked against, not to be fast:
//! the property tests compare the bit-parallel [`Vec4`](crate::Vec4) and
//! [`Vec2`](crate::Vec2) operators against these functions.
//!
//! Rules the model encodes:
//!
//! * Expressions treat `z` as `x`. Only case equality (`===`, `!==`) tells them
//!   apart (IEEE 1364-2005 §5.1.4, §5.1.6, §5.1.7).
//! * Any `x` or `z` bit in an operand of an arithmetic operator, a relational
//!   operator, a shift amount or a reduction `^` makes the whole result `x`
//!   (IEEE 1364-2005 §5.1.1, §5.1.3, §5.1.7, §5.1.8).
//! * Division or modulus by zero gives `x` (IEEE 1364-2005 §5.1.1).
//! * A conditional whose condition is unknown merges its two branches bit by
//!   bit: equal bits keep their value, differing bits become `x`
//!   (IEEE 1364-2005 §5.1.9).
//! * Operands are extended to the context width before the operator runs,
//!   with sign extension when the expression is signed (IEEE 1364-2005 §5.4).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use core::fmt::Write;

use crate::bit::Bit;
use crate::width::Sign;

/// A four-state vector stored as one [`Bit`] per position.
///
/// `bits[0]` is the least significant bit, the Verilog bit index 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    bits: Vec<Bit>,
}

#[must_use]
fn as_x(bit: Bit) -> Bit {
    if bit == Bit::Z {
        Bit::X
    } else {
        bit
    }
}

#[must_use]
fn bit_and(x: Bit, y: Bit) -> Bit {
    match (as_x(x), as_x(y)) {
        (Bit::Zero, _) | (_, Bit::Zero) => Bit::Zero,
        (Bit::One, Bit::One) => Bit::One,
        _ => Bit::X,
    }
}

#[must_use]
fn bit_or(x: Bit, y: Bit) -> Bit {
    match (as_x(x), as_x(y)) {
        (Bit::One, _) | (_, Bit::One) => Bit::One,
        (Bit::Zero, Bit::Zero) => Bit::Zero,
        _ => Bit::X,
    }
}

#[must_use]
fn bit_xor(x: Bit, y: Bit) -> Bit {
    match (as_x(x), as_x(y)) {
        (Bit::Zero, b) | (b, Bit::Zero) => b,
        (Bit::One, b) | (b, Bit::One) => bit_not(b),
        _ => Bit::X,
    }
}

#[must_use]
fn bit_not(x: Bit) -> Bit {
    match as_x(x) {
        Bit::Zero => Bit::One,
        Bit::One => Bit::Zero,
        _ => Bit::X,
    }
}

impl Ref {
    /// A vector of `width` copies of `bit`.
    #[must_use]
    pub fn filled(width: usize, bit: Bit) -> Ref {
        Ref {
            bits: vec![bit; width],
        }
    }

    /// Build from bits written most significant first, as Verilog writes them.
    #[must_use]
    pub fn from_msb(bits: &[Bit]) -> Ref {
        let mut bits = bits.to_vec();
        bits.reverse();
        Ref { bits }
    }

    /// The bits, most significant first.
    #[must_use]
    pub fn to_msb(&self) -> Vec<Bit> {
        let mut bits = self.bits.clone();
        bits.reverse();
        bits
    }

    #[must_use]
    pub fn width(&self) -> usize {
        self.bits.len()
    }

    /// The bit at Verilog index `i`; an index outside the vector reads `z`.
    #[must_use]
    pub fn bit(&self, i: usize) -> Bit {
        self.bits.get(i).copied().unwrap_or(Bit::Z)
    }

    /// Sets the bit at Verilog index `i`; an index outside the vector is ignored.
    pub fn set_bit(&mut self, i: usize, bit: Bit) {
        if let Some(slot) = self.bits.get_mut(i) {
            *slot = bit;
        }
    }

    #[must_use]
    pub fn has_unknown(&self) -> bool {
        self.bits.iter().any(|b| b.is_unknown())
    }

    /// True when every bit is known and at least one is one, false when every
    /// bit is known and zero, `None` when the answer depends on an unknown bit.
    #[must_use]
    pub fn truth(&self) -> Option<bool> {
        if self.bits.contains(&Bit::One) {
            Some(true)
        } else if self.has_unknown() {
            None
        } else {
            Some(false)
        }
    }

    /// Extend or truncate to `width`, replicating the sign bit when `sign` is
    /// [`Sign::Signed`] and filling with zero otherwise.
    #[must_use]
    pub fn resized(&self, width: usize, sign: Sign) -> Ref {
        let mut out = vec![Bit::Zero; width];
        for (i, slot) in out.iter_mut().enumerate().take(self.width()) {
            *slot = self.bit(i);
        }
        if width > self.width() && sign == Sign::Signed {
            let fill = self.bit(self.width().wrapping_sub(1));
            for slot in &mut out[self.width()..] {
                *slot = fill;
            }
        }
        Ref { bits: out }
    }

    fn zip(&self, other: &Ref, width: usize, f: impl Fn(Bit, Bit) -> Bit) -> Ref {
        let mut out = vec![Bit::Zero; width];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = f(self.bit(i), other.bit(i));
        }
        Ref { bits: out }
    }

    fn map(&self, width: usize, f: impl Fn(Bit) -> Bit) -> Ref {
        let mut out = vec![Bit::Zero; width];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = f(self.bit(i));
        }
        Ref { bits: out }
    }

    // ---- bitwise (IEEE 1364-2005 §5.1.6) ----

    #[must_use]
    pub fn and(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        self.resized(width, sign)
            .zip(&other.resized(width, sign), width, bit_and)
    }

    #[must_use]
    pub fn or(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        self.resized(width, sign)
            .zip(&other.resized(width, sign), width, bit_or)
    }

    #[must_use]
    pub fn xor(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        self.resized(width, sign)
            .zip(&other.resized(width, sign), width, bit_xor)
    }

    #[must_use]
    pub fn xnor(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        self.resized(width, sign)
            .zip(&other.resized(width, sign), width, |x, y| {
                bit_not(bit_xor(x, y))
            })
    }

    #[must_use]
    pub fn not(&self, width: usize, sign: Sign) -> Ref {
        self.resized(width, sign).map(width, bit_not)
    }

    // ---- reduction (IEEE 1364-2005 §5.1.7) ----

    #[must_use]
    pub fn reduce_and(&self) -> Bit {
        if self.bits.contains(&Bit::Zero) {
            Bit::Zero
        } else if self.has_unknown() {
            Bit::X
        } else {
            Bit::One
        }
    }

    #[must_use]
    pub fn reduce_or(&self) -> Bit {
        if self.bits.contains(&Bit::One) {
            Bit::One
        } else if self.has_unknown() {
            Bit::X
        } else {
            Bit::Zero
        }
    }

    #[must_use]
    pub fn reduce_xor(&self) -> Bit {
        if self.has_unknown() {
            Bit::X
        } else if self.bits.iter().filter(|&&b| b == Bit::One).count() % 2 == 0 {
            Bit::Zero
        } else {
            Bit::One
        }
    }

    #[must_use]
    fn not_bit(bit: Bit) -> Bit {
        match bit {
            Bit::Zero => Bit::One,
            Bit::One => Bit::Zero,
            _ => Bit::X,
        }
    }

    #[must_use]
    pub fn reduce_nand(&self) -> Bit {
        Self::not_bit(self.reduce_and())
    }

    #[must_use]
    pub fn reduce_nor(&self) -> Bit {
        Self::not_bit(self.reduce_or())
    }

    #[must_use]
    pub fn reduce_xnor(&self) -> Bit {
        Self::not_bit(self.reduce_xor())
    }

    // ---- logical (IEEE 1364-2005 §5.1.5) ----

    #[must_use]
    pub fn logical_and(&self, other: &Ref) -> Bit {
        match (self.truth(), other.truth()) {
            (Some(false), _) | (_, Some(false)) => Bit::Zero,
            (Some(true), Some(true)) => Bit::One,
            _ => Bit::X,
        }
    }

    #[must_use]
    pub fn logical_or(&self, other: &Ref) -> Bit {
        match (self.truth(), other.truth()) {
            (Some(true), _) | (_, Some(true)) => Bit::One,
            (Some(false), Some(false)) => Bit::Zero,
            _ => Bit::X,
        }
    }

    #[must_use]
    pub fn logical_not(&self) -> Bit {
        match self.truth() {
            Some(v) => Bit::from_bool(!v),
            None => Bit::X,
        }
    }

    // ---- arithmetic (IEEE 1364-2005 §5.1.1) ----

    /// Both operands extended to `width`, which is never narrowed below either
    /// operand: the references evaluate at the operands' width and truncate.
    fn at_eval_width(&self, other: &Ref, width: usize, sign: Sign) -> (Ref, Ref) {
        let eval = width.max(self.width()).max(other.width());
        (self.resized(eval, sign), other.resized(eval, sign))
    }

    fn digit(&self, i: usize) -> u32 {
        match self.bit(i) {
            Bit::One => 1,
            _ => 0,
        }
    }

    fn from_u64(value: u64, width: usize) -> Ref {
        let mut out = vec![Bit::Zero; width];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = Bit::from_bool(i < 64 && (value >> i) & 1 == 1);
        }
        Ref { bits: out }
    }

    /// Two's complement negation at `width`, bit by bit.
    #[must_use]
    pub fn neg(&self, width: usize, sign: Sign) -> Ref {
        // An unknown bit anywhere in the operand gives all `x`, even in a part
        // a narrower context would drop: the operand is never narrowed.
        if self.has_unknown() {
            return Ref::filled(width, Bit::X);
        }
        let zero = Ref::from_u64(0, width);
        zero.sub(&self.resized(width, sign), width, Sign::Unsigned)
    }

    #[must_use]
    pub fn add(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        let (a, b) = self.at_eval_width(other, width, sign);
        if a.has_unknown() || b.has_unknown() {
            return Ref::filled(width, Bit::X);
        }
        let mut out = vec![Bit::Zero; a.width()];
        let mut carry = 0u32;
        for (i, slot) in out.iter_mut().enumerate() {
            let sum = a.digit(i) + b.digit(i) + carry;
            *slot = Bit::from_bool(sum & 1 == 1);
            carry = sum >> 1;
        }
        Ref { bits: out }.resized(width, Sign::Unsigned)
    }

    #[must_use]
    pub fn sub(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        let (a, b) = self.at_eval_width(other, width, sign);
        if a.has_unknown() || b.has_unknown() {
            return Ref::filled(width, Bit::X);
        }
        let mut out = vec![Bit::Zero; a.width()];
        let mut borrow = 0i32;
        for (i, slot) in out.iter_mut().enumerate() {
            let diff = a.digit(i) as i32 - b.digit(i) as i32 - borrow;
            if diff < 0 {
                *slot = Bit::from_bool(diff & 1 != 0);
                borrow = 1;
            } else {
                *slot = Bit::from_bool(diff == 1);
                borrow = 0;
            }
        }
        Ref { bits: out }.resized(width, Sign::Unsigned)
    }

    #[must_use]
    pub fn mul(&self, other: &Ref, width: usize, sign: Sign) -> Ref {
        let (a, b) = self.at_eval_width(other, width, sign);
        if a.has_unknown() || b.has_unknown() {
            return Ref::filled(width, Bit::X);
        }
        let eval = a.width();
        let mut acc = Ref::from_u64(0, eval);
        for i in 0..eval {
            if b.bit(i) == Bit::One {
                let mut shifted = vec![Bit::Zero; eval];
                for (j, slot) in shifted.iter_mut().enumerate().skip(i) {
                    *slot = a.bit(j - i);
                }
                acc = acc.add(&Ref { bits: shifted }, eval, Sign::Unsigned);
            }
        }
        acc.resized(width, Sign::Unsigned)
    }

    fn known(&self) -> Option<Vec<u64>> {
        if self.has_unknown() {
            return None;
        }
        let lanes = self.width().div_ceil(64);
        let mut limbs = vec![0u64; lanes];
        for i in 0..self.width() {
            if self.bit(i) == Bit::One {
                limbs[i / 64] |= 1 << (i % 64);
            }
        }
        Some(limbs)
    }

    fn is_zero(&self) -> bool {
        self.bits.iter().all(|&b| b == Bit::Zero)
    }

    fn is_negative(&self, sign: Sign) -> bool {
        sign == Sign::Signed && self.width() > 0 && self.bit(self.width() - 1) == Bit::One
    }

    /// Unsigned division and remainder by long division, one bit at a time.
    /// Returns `None` when the divisor is zero.
    #[must_use]
    pub fn udivmod(&self, other: &Ref) -> Option<(Ref, Ref)> {
        let width = self.width();
        debug_assert_eq!(width, other.width());
        if other.is_zero() {
            return None;
        }
        let mut quotient = Ref::from_u64(0, width);
        let mut rem = Ref::from_u64(0, width);
        for i in (0..width).rev() {
            rem = rem.shl_fill(1, Bit::Zero);
            rem.set_bit(0, self.bit(i));
            if rem.uge(other) {
                rem = rem.sub(other, width, Sign::Unsigned);
                quotient.set_bit(i, Bit::One);
            }
        }
        Some((quotient, rem))
    }

    fn uge(&self, other: &Ref) -> bool {
        match (0..self.width())
            .rev()
            .find(|&i| self.bit(i) != other.bit(i))
        {
            None => true,
            Some(i) => self.bit(i) == Bit::One,
        }
    }

    #[must_use]
    fn shl_fill(&self, n: usize, fill: Bit) -> Ref {
        let width = self.width();
        let mut out = vec![Bit::Zero; width];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = if i >= n { self.bit(i - n) } else { fill };
        }
        Ref { bits: out }
    }

    /// Division with Verilog sign rules: the quotient truncates toward zero and
    /// the remainder takes the sign of the dividend. `None` on division by zero.
    #[must_use]
    pub fn div(&self, other: &Ref, width: usize, sign: Sign) -> Option<Ref> {
        let (a, b) = self.at_eval_width(other, width, sign);
        let eval = a.width();
        if a.has_unknown() || b.has_unknown() {
            return Some(Ref::filled(width, Bit::X));
        }
        let neg_a = a.is_negative(sign);
        let neg_b = b.is_negative(sign);
        let ua = if neg_a {
            a.neg(width, Sign::Unsigned)
        } else {
            a
        };
        let ub = if neg_b {
            b.neg(width, Sign::Unsigned)
        } else {
            b
        };
        let (q, _) = ua.udivmod(&ub)?;
        Some(
            if neg_a != neg_b {
                q.neg(eval, Sign::Unsigned)
            } else {
                q
            }
            .resized(width, Sign::Unsigned),
        )
    }

    #[must_use]
    pub fn rem(&self, other: &Ref, width: usize, sign: Sign) -> Option<Ref> {
        let (a, b) = self.at_eval_width(other, width, sign);
        let eval = a.width();
        if a.has_unknown() || b.has_unknown() {
            return Some(Ref::filled(width, Bit::X));
        }
        let neg_a = a.is_negative(sign);
        let neg_b = b.is_negative(sign);
        let ua = if neg_a {
            a.neg(width, Sign::Unsigned)
        } else {
            a
        };
        let ub = if neg_b {
            b.neg(width, Sign::Unsigned)
        } else {
            b
        };
        let (_, r) = ua.udivmod(&ub)?;
        Some(
            if neg_a {
                r.neg(eval, Sign::Unsigned)
            } else {
                r
            }
            .resized(width, Sign::Unsigned),
        )
    }

    /// The power operator. A negative exponent means `1 / base**|exp|`; a zero
    /// base with a negative exponent divides by zero and gives `x`.
    #[must_use]
    pub fn pow(&self, exp: &Ref, width: usize, sign: Sign, exp_sign: Sign) -> Ref {
        let base = self.resized(width, sign);
        let e = exp.clone();
        if base.has_unknown() || e.has_unknown() {
            return Ref::filled(width, Bit::X);
        }
        let negative = e.is_negative(exp_sign);
        if negative {
            // 1 / base**n with integer division: zero for |base| > 1, the base
            // itself for |base| == 1, and x when there is nothing to divide by.
            if base.is_zero() {
                return Ref::filled(width, Bit::X);
            }
            let one = Ref::from_u64(1, width);
            let minus_one = one.neg(width, Sign::Unsigned);
            if base == one || (sign == Sign::Signed && base == minus_one) {
                let n = e.neg(width, Sign::Unsigned);
                return if n.bit(0) == Bit::One { base } else { one };
            }
            return Ref::from_u64(0, width);
        }
        let one = Ref::from_u64(1, width);
        let mut result = one;
        // The exponent keeps its own width: every one of its bits takes part.
        for i in (0..width.max(e.width())).rev() {
            result = result.mul(&result, width, Sign::Unsigned);
            if e.bit(i) == Bit::One {
                result = result.mul(&base, width, Sign::Unsigned);
            }
        }
        result
    }

    // ---- shifts (IEEE 1364-2005 §5.1.8) ----

    #[must_use]
    pub fn shl(&self, amount: usize) -> Ref {
        self.shl_fill(amount, Bit::Zero)
    }

    #[must_use]
    pub fn shr(&self, amount: usize, arithmetic: bool, sign: Sign) -> Ref {
        let width = self.width();
        let fill = if arithmetic && sign == Sign::Signed {
            self.bit(width - 1)
        } else {
            Bit::Zero
        };
        let mut out = vec![Bit::Zero; width];
        for (i, slot) in out.iter_mut().enumerate() {
            *slot = if i + amount < width {
                self.bit(i + amount)
            } else {
                fill
            };
        }
        Ref { bits: out }
    }

    // ---- comparisons (IEEE 1364-2005 §5.1.3, §5.1.4) ----

    #[must_use]
    pub fn eq(&self, other: &Ref, sign: Sign) -> Bit {
        let width = self.width().max(other.width());
        let a = self.resized(width, sign);
        let b = other.resized(width, sign);
        let mut ambiguous = false;
        for i in 0..width {
            let (x, y) = (a.bit(i), b.bit(i));
            if x.is_known() && y.is_known() {
                if x != y {
                    return Bit::Zero;
                }
            } else {
                ambiguous = true;
            }
        }
        if ambiguous {
            Bit::X
        } else {
            Bit::One
        }
    }

    #[must_use]
    pub fn ne(&self, other: &Ref, sign: Sign) -> Bit {
        Self::not_bit(self.eq(other, sign))
    }

    #[must_use]
    pub fn case_eq(&self, other: &Ref, sign: Sign) -> Bit {
        let width = self.width().max(other.width());
        let a = self.resized(width, sign);
        let b = other.resized(width, sign);
        for i in 0..width {
            if a.bit(i) != b.bit(i) {
                return Bit::Zero;
            }
        }
        Bit::One
    }

    #[must_use]
    pub fn case_ne(&self, other: &Ref, sign: Sign) -> Bit {
        Self::not_bit(self.case_eq(other, sign))
    }

    fn ordering(&self, other: &Ref, sign: Sign) -> Option<core::cmp::Ordering> {
        let width = self.width().max(other.width());
        let a = self.resized(width, sign);
        let b = other.resized(width, sign);
        if a.has_unknown() || b.has_unknown() {
            return None;
        }
        if a.is_negative(sign) != b.is_negative(sign) {
            return Some(if a.is_negative(sign) {
                core::cmp::Ordering::Less
            } else {
                core::cmp::Ordering::Greater
            });
        }
        for i in (0..width).rev() {
            if a.bit(i) != b.bit(i) {
                return Some(if a.bit(i) == Bit::One {
                    core::cmp::Ordering::Greater
                } else {
                    core::cmp::Ordering::Less
                });
            }
        }
        Some(core::cmp::Ordering::Equal)
    }

    #[must_use]
    pub fn lt(&self, other: &Ref, sign: Sign) -> Bit {
        self.ordering(other, sign)
            .map_or(Bit::X, |o| Bit::from_bool(o.is_lt()))
    }

    #[must_use]
    pub fn le(&self, other: &Ref, sign: Sign) -> Bit {
        self.ordering(other, sign)
            .map_or(Bit::X, |o| Bit::from_bool(o.is_le()))
    }

    #[must_use]
    pub fn gt(&self, other: &Ref, sign: Sign) -> Bit {
        self.ordering(other, sign)
            .map_or(Bit::X, |o| Bit::from_bool(o.is_gt()))
    }

    #[must_use]
    pub fn ge(&self, other: &Ref, sign: Sign) -> Bit {
        self.ordering(other, sign)
            .map_or(Bit::X, |o| Bit::from_bool(o.is_ge()))
    }

    // ---- conditional (IEEE 1364-2005 §5.1.9) ----

    #[must_use]
    pub fn select(cond: &Ref, if_true: &Ref, if_false: &Ref, width: usize, sign: Sign) -> Ref {
        let t = if_true.resized(width, sign);
        let f = if_false.resized(width, sign);
        match cond.truth() {
            Some(true) => t,
            Some(false) => f,
            None => t.zip(&f, width, |x, y| if x == y { x } else { Bit::X }),
        }
    }

    // ---- structure ----

    #[must_use]
    pub fn concat(parts: &[&Ref]) -> Ref {
        let mut bits = Vec::new();
        for part in parts {
            bits.extend(part.bits.iter().copied());
        }
        Ref { bits }
    }

    #[must_use]
    pub fn replicate(&self, count: usize) -> Ref {
        let mut bits = Vec::new();
        for _ in 0..count {
            bits.extend(self.bits.iter().copied());
        }
        Ref { bits }
    }

    /// `[base+:len]` (`ascending`) or `[base-:len]` with the base read as a
    /// `sign`-ed integer; an unknown base reads all `x`, and positions outside
    /// the vector, below bit 0 included, read `x` for a negative base too.
    #[must_use]
    pub fn part_select_indexed(&self, base: &Ref, sign: Sign, len: usize, ascending: bool) -> Ref {
        if base.has_unknown() {
            return Ref::filled(len, Bit::X);
        }
        let negative =
            sign == Sign::Signed && base.width() > 0 && base.bit(base.width() - 1) == Bit::One;
        if negative {
            // Bit `k` of the result is index `base + k`; a negative index reads `x`.
            let magnitude = base.neg(base.width(), Sign::Unsigned);
            if base.width() > usize::BITS as usize {
                return Ref::filled(len, Bit::X);
            }
            let m: usize = (0..magnitude.width())
                .filter(|&i| magnitude.bit(i) == Bit::One)
                .map(|i| 1usize << i)
                .sum();
            let out: Vec<Bit> = (0..len)
                .rev()
                .map(|k| {
                    if !ascending {
                        return Bit::X;
                    }
                    k.checked_sub(m)
                        .map_or(Bit::X, |index| self.part_select(index, index).bit(0))
                })
                .collect();
            return Ref::from_msb(&out);
        }
        if base.width() > usize::BITS as usize {
            return Ref::filled(len, Bit::X);
        }
        let acc: usize = (0..base.width())
            .filter(|&i| base.bit(i) == Bit::One)
            .map(|i| 1usize << i)
            .sum();
        if ascending {
            return self.part_select(acc + len - 1, acc);
        }
        // `[acc -: len]`: positions below bit 0 read `x`, the rest is selected.
        let out: Vec<Bit> = (0..len)
            .rev()
            .map(|k| {
                // bit `k` of the result is index `acc + 1 + k - len`
                (acc + 1 + k)
                    .checked_sub(len)
                    .map_or(Bit::X, |index| self.part_select(index, index).bit(0))
            })
            .collect();
        Ref::from_msb(&out)
    }

    /// Bits `lsb..=msb`, most significant first. Positions outside the vector read `x`.
    #[must_use]
    pub fn part_select(&self, msb: usize, lsb: usize) -> Ref {
        let mut out = vec![Bit::Zero; msb - lsb + 1];
        for (k, slot) in out.iter_mut().enumerate() {
            let index = lsb + k;
            *slot = if index < self.width() {
                self.bit(index)
            } else {
                Bit::X
            };
        }
        Ref { bits: out }
    }

    /// The limbs of a known value; `None` when any bit is unknown.
    #[must_use]
    pub fn limbs(&self) -> Option<Vec<u64>> {
        self.known()
    }
}

impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for bit in (0..self.width()).rev() {
            f.write_char(self.bit(bit).as_char())?;
        }
        Ok(())
    }
}

/// Formats a one-bit result the way Verilog's `%b` prints it.
#[must_use]
pub fn bit_string(bit: Bit) -> String {
    format!("{bit}")
}

#[cfg(test)]
mod tests {
    use super::Ref;
    use crate::Bit;
    use crate::Sign;
    use alloc::string::ToString;
    use alloc::vec::Vec;

    fn dec(width: usize, v: u128) -> Ref {
        Ref::from_msb(
            &(0..width)
                .rev()
                .map(|i| Bit::from_bool(i < 128 && v >> i & 1 == 1))
                .collect::<Vec<Bit>>(),
        )
    }

    #[test]
    fn long_division_examples() {
        let (q, r) = dec(8, 100).udivmod(&dec(8, 7)).unwrap();
        assert_eq!(q.to_string(), "00001110");
        assert_eq!(r.to_string(), "00000010");
        assert_eq!(
            dec(4, 9)
                .div(&dec(4, 3), 4, Sign::Unsigned)
                .unwrap()
                .to_string(),
            "0011"
        );
        assert!(dec(8, 200).div(&dec(8, 0), 8, Sign::Unsigned).is_none());
        assert_eq!(
            dec(4, 5)
                .pow(&dec(4, 3), 8, Sign::Unsigned, Sign::Unsigned)
                .to_string(),
            "01111101"
        );
        assert_eq!(
            dec(4, 0)
                .pow(&dec(4, 3), 8, Sign::Unsigned, Sign::Unsigned)
                .to_string(),
            "00000000"
        );
        assert_eq!(
            dec(1, 1)
                .pow(&dec(1, 1), 3, Sign::Signed, Sign::Signed)
                .to_string(),
            "111"
        );
    }
}
