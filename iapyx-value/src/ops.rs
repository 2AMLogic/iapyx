//! Operators on [`Vec4`], with the semantics of IEEE 1364-2005 clause 5.
//!
//! Every operator here evaluates its operands at a context `width`: the
//! operands are extended to that width first (sign extended when the
//! expression is signed), the operator runs, and the result is truncated back
//! to the width. Callers pass the width the language rules give the
//! expression (see [`crate::width`]).
//!
//! Two rules run through the module:
//!
//! * Expressions treat `z` as `x` (IEEE 1364-2005 §5.1.6, §5.1.7). A `z` bit
//!   has both planes clear, so the bitwise formulas OR an "unknown" mask
//!   (`!(a ^ b)`) into each operand's planes before the plane algebra runs,
//!   which turns every `z` into `x`.
//! * Any unknown bit in an operand of an arithmetic, relational or shift
//!   operator makes the whole result `x` (IEEE 1364-2005 §5.1.1, §5.1.3,
//!   §5.1.8). Those operators test [`Vec4::is_two_state`] first and otherwise
//!   run the two-state kernels of [`crate::limbs`] on the 1-or-x plane.

use alloc::vec;
use alloc::vec::Vec;

use crate::bit::Bit;
use crate::limbs;
use crate::vec4::{lanes_for, tail_mask, Vec4};
use crate::width::Sign;

/// Apply `f` lane by lane to two equal-length vectors and canonicalize the result.
fn lane_zip(
    a: &Vec4,
    b: &Vec4,
    width: u32,
    mut f: impl FnMut(u64, u64, u64, u64) -> (u64, u64),
) -> Vec4 {
    let lanes = lanes_for(width);
    let mut words = alloc::vec![0u64; 2 * lanes];
    let (out_a, out_b) = words.split_at_mut(lanes);
    let (a0, a1) = a.planes();
    let (b0, b1) = b.planes();
    for i in 0..lanes {
        let (x, y) = f(a0[i], a1[i], b0[i], b1[i]);
        out_a[i] = x;
        out_b[i] = y;
    }
    let mut v = Vec4::from_parts(width, words.into_boxed_slice());
    v.canonicalize();
    v
}

/// Apply `f` lane by lane to one vector and canonicalize the result.
fn lane_map(a: &Vec4, width: u32, mut f: impl FnMut(u64, u64) -> (u64, u64)) -> Vec4 {
    let lanes = lanes_for(width);
    let mut words = alloc::vec![0u64; 2 * lanes];
    let (out_a, out_b) = words.split_at_mut(lanes);
    let (a0, a1) = a.planes();
    for i in 0..lanes {
        let (x, y) = f(a0[i], a1[i]);
        out_a[i] = x;
        out_b[i] = y;
    }
    let mut v = Vec4::from_parts(width, words.into_boxed_slice());
    v.canonicalize();
    v
}

/// Fold both planes of `v` into one accumulator per plane, masking the tail lane.
fn fold_planes(v: &Vec4, mut f: impl FnMut(u64, u64, u64) -> (u64, u64)) -> (u64, u64) {
    let (a, b) = v.planes();
    let mut acc0 = 0u64;
    let mut acc1 = 0u64;
    for i in 0..v.lanes() {
        let mask = if i + 1 == v.lanes() {
            tail_mask(v.width())
        } else {
            u64::MAX
        };
        let (x, y) = f(a[i], b[i], mask);
        acc0 |= x;
        acc1 |= y;
    }
    (acc0, acc1)
}

/// `true` when any bit inside the width is `x` or `z`.
fn any_unknown(v: &Vec4) -> bool {
    let (unknown, _) = fold_planes(v, |a, b, m| (!(a ^ b) & m, 0));
    unknown != 0
}

/// Build a vector from a two's complement value held in `lanes_for(width)` limbs.
fn from_value(value: &[u64], width: u32) -> Vec4 {
    Vec4::from_value(width, value)
}

/// Shift a plane left by `n` bits; vacated bits are left zero.
pub(crate) fn shift_left(src: &[u64], out: &mut [u64], n: usize) {
    let (lane_shift, bits) = (n / 64, (n % 64) as u32);
    for (i, o) in out.iter_mut().enumerate() {
        if i < lane_shift {
            *o = 0;
            continue;
        }
        let idx = i - lane_shift;
        let mut w = src.get(idx).copied().unwrap_or(0) << bits;
        if bits > 0 && idx > 0 {
            w |= src[idx - 1] >> (64 - bits);
        }
        *o = w;
    }
}

/// Shift a plane right by `n` bits; vacated bits are left zero.
pub(crate) fn shift_right(src: &[u64], out: &mut [u64], n: usize) {
    let (lane_shift, bits) = (n / 64, (n % 64) as u32);
    for (i, o) in out.iter_mut().enumerate() {
        let idx = i + lane_shift;
        if idx >= src.len() {
            *o = 0;
            continue;
        }
        let mut w = src[idx] >> bits;
        if bits > 0 {
            w |= src.get(idx + 1).copied().unwrap_or(0) << (64 - bits);
        }
        *o = w;
    }
}

/// Per lane, the bits below `n` (the positions a left shift vacates).
fn vacated_low(width: u32, n: usize, lane: usize) -> u64 {
    let lo = 64 * lane;
    let full = if lo + 64 <= n {
        u64::MAX
    } else if lo >= n {
        0
    } else {
        (1u64 << (n - lo)) - 1
    };
    full & if lane + 1 == lanes_for(width) {
        tail_mask(width)
    } else {
        u64::MAX
    }
}

/// Per lane, the bits at or above `width - n` (the positions a right shift vacates).
pub(crate) fn vacated_high(width: u32, n: usize, lane: usize) -> u64 {
    let start = width as usize - n.min(width as usize);
    let lo = 64 * lane;
    let full = if lo >= start {
        u64::MAX
    } else if lo + 64 <= start {
        0
    } else {
        !((1u64 << (start - lo)) - 1)
    };
    full & if lane + 1 == lanes_for(width) {
        tail_mask(width)
    } else {
        u64::MAX
    }
}

/// The value of a known vector as a `u128`; `None` when it is unknown or too large to hold.
fn known_value(v: &Vec4) -> Option<u128> {
    if !v.is_two_state() {
        return None;
    }
    let p = v.one_plane();
    match p.len() {
        0 => Some(0),
        1 => Some(p[0] as u128),
        _ => {
            if p[2..].iter().any(|&w| w != 0) {
                None
            } else {
                Some(p[0] as u128 | (p[1] as u128) << 64)
            }
        }
    }
}

/// Copy the planes of `src` into `dst` (two planes of `lanes` lanes) starting at bit `offset`.
fn copy_at(src: &Vec4, dst: &mut [u64], lanes: usize, offset: usize) {
    let (s0, s1) = src.planes();
    for (plane, s) in [s0, s1].iter().enumerate() {
        let base = plane * lanes;
        for (i, &w) in s.iter().enumerate() {
            if w == 0 {
                continue;
            }
            let pos = offset + 64 * i;
            let dl = pos / 64;
            let sh = pos % 64;
            if dl < lanes {
                dst[base + dl] |= w << sh;
            }
            if sh > 0 && dl + 1 < lanes {
                dst[base + dl + 1] |= w >> (64 - sh);
            }
        }
    }
}

/// Write bits `lsb..lsb+64*lanes` of `src` into `dst`; positions at or above
/// the source width become `x`.
fn copy_range(src: &Vec4, dst: &mut [u64], lanes: usize, lsb: usize) {
    let (s0, s1) = src.planes();
    for j in 0..lanes {
        let o = lsb + 64 * j;
        let k = o / 64;
        let sh = o % 64;
        let mut v0 = 0u64;
        let mut v1 = 0u64;
        if k < s0.len() {
            v0 = s0[k] >> sh;
            v1 = s1[k] >> sh;
            if sh > 0 {
                v0 |= s0.get(k + 1).copied().unwrap_or(0) << (64 - sh);
                v1 |= s1.get(k + 1).copied().unwrap_or(0) << (64 - sh);
            }
        }
        let width = src.width() as usize;
        let valid = if o + 64 <= width {
            u64::MAX
        } else if o >= width {
            0
        } else {
            (1u64 << (width - o)) - 1
        };
        dst[j] = (v0 & valid) | !valid;
        dst[lanes + j] = (v1 & valid) | !valid;
    }
}

fn negate_bit(bit: Bit) -> Bit {
    match bit {
        Bit::Zero => Bit::One,
        Bit::One => Bit::Zero,
        _ => Bit::X,
    }
}

/// Numeric order of two known vectors of equal width; `None` if either has an unknown bit.
fn ordered(a: &Vec4, b: &Vec4, sign: Sign) -> Option<core::cmp::Ordering> {
    if !a.is_two_state() || !b.is_two_state() {
        return None;
    }
    if sign == Sign::Unsigned {
        return Some(limbs::cmp(a.one_plane(), b.one_plane()));
    }
    let width = a.width();
    let neg_a = limbs::is_negative(a.one_plane(), width);
    let neg_b = limbs::is_negative(b.one_plane(), width);
    if neg_a != neg_b {
        return Some(if neg_a {
            core::cmp::Ordering::Less
        } else {
            core::cmp::Ordering::Greater
        });
    }
    Some(limbs::cmp(a.one_plane(), b.one_plane()))
}

/// Signed division with Verilog's rules: the quotient truncates toward zero
/// and the remainder carries the sign of the dividend. `None` on division by zero.
fn divmod_signed(a: &[u64], b: &[u64], width: u32, sign: Sign) -> Option<(Vec<u64>, Vec<u64>)> {
    let neg_a = sign == Sign::Signed && limbs::is_negative(a, width);
    let neg_b = sign == Sign::Signed && limbs::is_negative(b, width);
    let va = if neg_a {
        limbs::negated_at(a, width)
    } else {
        a.to_vec()
    };
    let vb = if neg_b {
        limbs::negated_at(b, width)
    } else {
        b.to_vec()
    };
    let (q, r) = limbs::divmod(&va, &vb)?;
    let out_q = if neg_a != neg_b {
        limbs::negated_at(&q, width)
    } else {
        q
    };
    let out_r = if neg_a {
        limbs::negated_at(&r, width)
    } else {
        r
    };
    Some((out_q, out_r))
}

impl Vec4 {
    /// Extend or truncate to `width` bits: the sign bit is replicated when
    /// `sign` is [`Sign::Signed`], zeros fill otherwise (IEEE 1364-2005 §5.4).
    pub fn resized(&self, width: u32, sign: Sign) -> Vec4 {
        if width == self.width() {
            return self.clone();
        }
        let lanes = lanes_for(width);
        let mut words = alloc::vec![0u64; 2 * lanes];
        let n = self.lanes().min(lanes);
        let (a, b) = self.planes();
        words[..n].copy_from_slice(&a[..n]);
        words[lanes..lanes + n].copy_from_slice(&b[..n]);
        if width > self.width() {
            // The fill bit's planes: zero for unsigned extension, the sign bit for signed.
            let (fa, fb) = if sign == Sign::Signed && self.width() > 0 {
                self.bit(self.width() - 1).planes()
            } else {
                (true, false)
            };
            let fill = |f: bool| if f { u64::MAX } else { 0 };
            let beyond = !tail_mask(self.width());
            if !self.width().is_multiple_of(64) {
                words[n - 1] |= fill(fa) & beyond;
                words[lanes + n - 1] |= fill(fb) & beyond;
            }
            words[n..lanes].iter_mut().for_each(|w| *w = fill(fa));
            words[lanes + n..].iter_mut().for_each(|w| *w = fill(fb));
        }
        let mut v = Vec4::from_parts(width, words.into_boxed_slice());
        v.canonicalize();
        v
    }

    // ---- bitwise (IEEE 1364-2005 §5.1.6) ----

    /// Bitwise `and` at `width`.
    pub fn and(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        lane_zip(&a, &b, width, |a0, a1, b0, b1| {
            let (p0, p1) = (a0 | !(a0 ^ a1), a1 | !(a0 ^ a1));
            let (q0, q1) = (b0 | !(b0 ^ b1), b1 | !(b0 ^ b1));
            (p0 | q0, p1 & q1)
        })
    }

    /// Bitwise `or` at `width`.
    pub fn or(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        lane_zip(&a, &b, width, |a0, a1, b0, b1| {
            let (p0, p1) = (a0 | !(a0 ^ a1), a1 | !(a0 ^ a1));
            let (q0, q1) = (b0 | !(b0 ^ b1), b1 | !(b0 ^ b1));
            (p0 & q0, p1 | q1)
        })
    }

    /// Bitwise `xor` at `width`.
    pub fn xor(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        lane_zip(&a, &b, width, |a0, a1, b0, b1| {
            let (p0, p1) = (a0 | !(a0 ^ a1), a1 | !(a0 ^ a1));
            let (q0, q1) = (b0 | !(b0 ^ b1), b1 | !(b0 ^ b1));
            ((p0 & q0) | (p1 & q1), (p0 & q1) | (p1 & q0))
        })
    }

    /// Bitwise `xnor` (`~^`) at `width`.
    pub fn xnor(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        let (a, b) = (self.resized(width, sign), other.resized(width, sign));
        lane_zip(&a, &b, width, |a0, a1, b0, b1| {
            let (p0, p1) = (a0 | !(a0 ^ a1), a1 | !(a0 ^ a1));
            let (q0, q1) = (b0 | !(b0 ^ b1), b1 | !(b0 ^ b1));
            ((p0 & q1) | (p1 & q0), (p0 & q0) | (p1 & q1))
        })
    }

    /// Bitwise `not` at `width`.
    pub fn not(&self, width: u32, sign: Sign) -> Vec4 {
        let a = self.resized(width, sign);
        lane_map(&a, width, |a0, a1| {
            let u = !(a0 ^ a1);
            (a1 | u, a0 | u)
        })
    }

    // ---- reduction (IEEE 1364-2005 §5.1.7) ----

    /// Reduction `and`: `0` if any bit is `0`, else `x` if any bit is unknown, else `1`.
    pub fn reduce_and(&self) -> Bit {
        if self.width() == 0 {
            return Bit::One;
        }
        let (any0, _) = fold_planes(self, |a, b, m| (a & !b & m, 0));
        if any0 != 0 {
            Bit::Zero
        } else if any_unknown(self) {
            Bit::X
        } else {
            Bit::One
        }
    }

    /// Reduction `nand`.
    pub fn reduce_nand(&self) -> Bit {
        negate_bit(self.reduce_and())
    }

    /// Reduction `or`: `1` if any bit is `1`, else `x` if any bit is unknown, else `0`.
    pub fn reduce_or(&self) -> Bit {
        if self.width() == 0 {
            return Bit::Zero;
        }
        let (_, any1) = fold_planes(self, |a, b, m| (0, b & !a & m));
        if any1 != 0 {
            Bit::One
        } else if any_unknown(self) {
            Bit::X
        } else {
            Bit::Zero
        }
    }

    /// Reduction `nor`.
    pub fn reduce_nor(&self) -> Bit {
        negate_bit(self.reduce_or())
    }

    /// Reduction `xor`: the parity of the ones, `x` if any bit is unknown.
    pub fn reduce_xor(&self) -> Bit {
        if any_unknown(self) {
            return Bit::X;
        }
        let ones: u32 = self
            .one_plane()
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let mask = if i + 1 == self.lanes() {
                    tail_mask(self.width())
                } else {
                    u64::MAX
                };
                (w & mask).count_ones()
            })
            .sum();
        if ones & 1 == 1 {
            Bit::One
        } else {
            Bit::Zero
        }
    }

    /// Reduction `xnor` (`~^`).
    pub fn reduce_xnor(&self) -> Bit {
        negate_bit(self.reduce_xor())
    }

    // ---- logical (IEEE 1364-2005 §5.1.5) ----

    /// Whether the vector is true: `Some(true)` if any bit is a known `1`,
    /// `Some(false)` if every bit is a known `0`, `None` when it depends on an unknown bit.
    pub fn truth(&self) -> Option<bool> {
        let (_, any1) = fold_planes(self, |a, b, m| (0, b & !a & m));
        if any1 != 0 {
            Some(true)
        } else if any_unknown(self) {
            None
        } else {
            Some(false)
        }
    }

    /// Logical `&&`: one bit, `x` when neither operand settles the answer.
    pub fn logical_and(&self, other: &Vec4) -> Bit {
        match (self.truth(), other.truth()) {
            (Some(false), _) | (_, Some(false)) => Bit::Zero,
            (Some(true), Some(true)) => Bit::One,
            _ => Bit::X,
        }
    }

    /// Logical `||`.
    pub fn logical_or(&self, other: &Vec4) -> Bit {
        match (self.truth(), other.truth()) {
            (Some(true), _) | (_, Some(true)) => Bit::One,
            (Some(false), Some(false)) => Bit::Zero,
            _ => Bit::X,
        }
    }

    /// Logical `!`.
    pub fn logical_not(&self) -> Bit {
        self.truth()
            .map_or(Bit::X, |t| if t { Bit::Zero } else { Bit::One })
    }

    // ---- arithmetic (IEEE 1364-2005 §5.1.1) ----

    /// Unary minus at `width`.
    pub fn neg(&self, width: u32, sign: Sign) -> Vec4 {
        // An unknown bit anywhere in the operand gives all `x`, even in a part
        // a narrower context would drop (see `binary_known`).
        if !self.is_two_state() {
            return Vec4::unknown(width);
        }
        let a = self.resized(width, sign);
        let mut out = vec![0u64; a.lanes()];
        limbs::neg(a.one_plane(), &mut out);
        from_value(&out, width)
    }

    /// Run a two-state kernel on both operands. An unknown bit anywhere in
    /// either operand gives all `x`, even in a part a narrower context would
    /// drop, and the operands are never narrowed below their own width before
    /// the operator runs: both reference simulators do the same, and IEEE
    /// 1364-2005 §5.4.2 only says how an operand is extended to the context.
    fn binary_known(
        &self,
        other: &Vec4,
        width: u32,
        sign: Sign,
        f: impl FnOnce(&[u64], &[u64], &mut [u64]),
    ) -> Vec4 {
        if !self.is_two_state() || !other.is_two_state() {
            return Vec4::unknown(width);
        }
        let eval = width.max(self.width()).max(other.width());
        let a = self.resized(eval, sign);
        let b = other.resized(eval, sign);
        let mut out = vec![0u64; a.lanes()];
        f(a.one_plane(), b.one_plane(), &mut out);
        from_value(&out, eval).resized(width, Sign::Unsigned)
    }

    /// Addition at `width`, modulo `2^width`.
    pub fn add(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.binary_known(other, width, sign, limbs::add)
    }

    /// Subtraction at `width`, modulo `2^width`.
    pub fn sub(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.binary_known(other, width, sign, limbs::sub)
    }

    /// Multiplication at `width`, modulo `2^width`.
    pub fn mul(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.binary_known(other, width, sign, limbs::mul)
    }

    fn divide(&self, other: &Vec4, width: u32, sign: Sign, want_remainder: bool) -> Vec4 {
        if !self.is_two_state() || !other.is_two_state() {
            return Vec4::unknown(width);
        }
        let eval = width.max(self.width()).max(other.width());
        let a = self.resized(eval, sign);
        let b = other.resized(eval, sign);
        if limbs::is_zero(b.one_plane()) {
            return Vec4::unknown(width);
        }
        let (q, r) = divmod_signed(a.one_plane(), b.one_plane(), eval, sign)
            .unwrap_or_else(|| (vec![0; a.lanes()], vec![0; a.lanes()]));
        from_value(if want_remainder { &r } else { &q }, eval).resized(width, Sign::Unsigned)
    }

    /// Division at `width`: the quotient truncates toward zero and any operand
    /// that is unknown, or a divisor of zero, gives all `x`.
    pub fn div(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.divide(other, width, sign, false)
    }

    /// Modulus at `width`: the remainder takes the sign of the dividend.
    pub fn rem(&self, other: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.divide(other, width, sign, true)
    }

    /// The power operator at `width`, modulo `2^width`. The base is read
    /// with `sign` and the exponent, which is self-determined, with its own
    /// `exp_sign`. A negative exponent means `1 / base**|exp|`, so a zero base
    /// with a negative exponent gives `x`.
    pub fn pow(&self, exp: &Vec4, width: u32, sign: Sign, exp_sign: Sign) -> Vec4 {
        if !self.is_two_state() || !exp.is_two_state() {
            return Vec4::unknown(width);
        }
        let eval = width.max(self.width());
        let context = width;
        let width = eval;
        // The exponent is self-determined and keeps its own width, so every
        // one of its bits takes part, not only those below the base width.
        let exp_bits = eval.max(exp.width());
        let base = self.resized(eval, sign);
        // The exponent is self-determined: it keeps its own width.
        let e = exp.clone();
        let lanes = base.lanes();
        let one = {
            let mut v = vec![0u64; lanes];
            v[0] = 1;
            v
        };
        if exp_sign == Sign::Signed && limbs::is_negative(e.one_plane(), e.width()) {
            if limbs::is_zero(base.one_plane()) {
                return Vec4::unknown(context);
            }
            let one_at_width = from_value(&one, width);
            let minus_one_at_width = from_value(&limbs::negated(&one), width);
            // Only a signed base can hold `-1`; an unsigned all-ones base is `2^w - 1`
            // (IEEE 1364-2005 §5.1.6, Table 5-6: "any other").
            if base == one_at_width || (sign == Sign::Signed && base == minus_one_at_width) {
                let odd = e.bit(0) == Bit::One;
                return if odd { base } else { one_at_width }.resized(context, Sign::Unsigned);
            }
            return Vec4::zero(context);
        }
        let mut result = one.clone();
        for i in (0..exp_bits).rev() {
            let mut t = vec![0u64; lanes];
            limbs::mul(&result, &result, &mut t);
            result = t;
            if e.bit(i) == Bit::One {
                let mut t = vec![0u64; lanes];
                limbs::mul(&result, base.one_plane(), &mut t);
                result = t;
            }
        }
        from_value(&result, width).resized(context, Sign::Unsigned)
    }

    // ---- shifts (IEEE 1364-2005 §5.1.8) ----

    fn shift_amount(&self, amount: &Vec4) -> Option<usize> {
        if !amount.is_two_state() {
            return None;
        }
        Some(known_value(amount).unwrap_or(1 << 40).min(1 << 40) as usize)
    }

    /// Shift left by `amount` bits at `width`, filling with zeros. An unknown
    /// amount gives all `x`.
    pub fn shl(&self, amount: &Vec4, width: u32, sign: Sign) -> Vec4 {
        let a = self.resized(width, sign);
        let Some(n) = self.shift_amount(amount) else {
            return Vec4::unknown(width);
        };
        let lanes = a.lanes();
        let mut words = alloc::vec![0u64; 2 * lanes];
        let (out_a, out_b) = words.split_at_mut(lanes);
        let (a0, a1) = a.planes();
        shift_left(a0, out_a, n);
        shift_left(a1, out_b, n);
        for lane in 0..lanes {
            let vacated = vacated_low(width, n, lane);
            out_a[lane] |= vacated;
            out_b[lane] &= !vacated;
        }
        let mut v = Vec4::from_parts(width, words.into_boxed_slice());
        v.canonicalize();
        v
    }

    fn shift_right_fill(&self, amount: &Vec4, width: u32, sign: Sign, arithmetic: bool) -> Vec4 {
        let a = self.resized(width, sign);
        let Some(n) = self.shift_amount(amount) else {
            return Vec4::unknown(width);
        };
        let (fa, fb) = if arithmetic && sign == Sign::Signed && width > 0 {
            a.bit(width - 1).planes()
        } else {
            (true, false)
        };
        let lanes = a.lanes();
        let mut words = alloc::vec![0u64; 2 * lanes];
        let (out_a, out_b) = words.split_at_mut(lanes);
        let (a0, a1) = a.planes();
        shift_right(a0, out_a, n);
        shift_right(a1, out_b, n);
        for lane in 0..lanes {
            let vacated = vacated_high(width, n, lane);
            out_a[lane] = if fa {
                out_a[lane] | vacated
            } else {
                out_a[lane] & !vacated
            };
            out_b[lane] = if fb {
                out_b[lane] | vacated
            } else {
                out_b[lane] & !vacated
            };
        }
        let mut v = Vec4::from_parts(width, words.into_boxed_slice());
        v.canonicalize();
        v
    }

    /// Logical shift right by `amount` bits at `width`, filling with zeros.
    pub fn shr(&self, amount: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.shift_right_fill(amount, width, sign, false)
    }

    /// Arithmetic shift right (`>>>`): the fill is the sign bit when `sign` is
    /// [`Sign::Signed`], zero otherwise.
    pub fn shr_arithmetic(&self, amount: &Vec4, width: u32, sign: Sign) -> Vec4 {
        self.shift_right_fill(amount, width, sign, true)
    }

    // ---- comparisons (IEEE 1364-2005 §5.1.3, §5.1.4) ----

    fn compare_width(&self, other: &Vec4) -> u32 {
        self.width().max(other.width())
    }

    /// Logical equality: `x` when unknown bits make the answer ambiguous.
    pub fn eq(&self, other: &Vec4, sign: Sign) -> Bit {
        let w = self.compare_width(other);
        let a = self.resized(w, sign);
        let b = other.resized(w, sign);
        let (ka, kb) = (known_mask(&a), known_mask(&b));
        let (a0, a1) = a.planes();
        let (b0, b1) = b.planes();
        let mut differs = 0u64;
        let mut ambiguous = 0u64;
        for i in 0..a.lanes() {
            let m = if i + 1 == a.lanes() {
                tail_mask(w)
            } else {
                u64::MAX
            };
            let both = ka[i] & kb[i] & m;
            differs |= both & ((a0[i] ^ b0[i]) | (a1[i] ^ b1[i]));
            ambiguous |= m & !both;
        }
        if differs != 0 {
            Bit::Zero
        } else if ambiguous != 0 {
            Bit::X
        } else {
            Bit::One
        }
    }

    /// Logical inequality.
    pub fn ne(&self, other: &Vec4, sign: Sign) -> Bit {
        negate_bit(self.eq(other, sign))
    }

    /// Case equality (`===`): every bit equal, `x` and `z` included. Never `x`.
    pub fn case_eq(&self, other: &Vec4, sign: Sign) -> Bit {
        let w = self.compare_width(other);
        let a = self.resized(w, sign);
        let b = other.resized(w, sign);
        let (a0, a1) = a.planes();
        let (b0, b1) = b.planes();
        let mut differs = 0u64;
        for i in 0..a.lanes() {
            differs |= (a0[i] ^ b0[i]) | (a1[i] ^ b1[i]);
        }
        if differs == 0 {
            Bit::One
        } else {
            Bit::Zero
        }
    }

    /// Case inequality (`!==`).
    pub fn case_ne(&self, other: &Vec4, sign: Sign) -> Bit {
        negate_bit(self.case_eq(other, sign))
    }

    /// Less than: `x` if either operand has an unknown bit. Signed when `sign` is signed.
    pub fn lt(&self, other: &Vec4, sign: Sign) -> Bit {
        let w = self.compare_width(other);
        let (a, b) = (self.resized(w, sign), other.resized(w, sign));
        ordered(&a, &b, sign).map_or(Bit::X, |o| if o.is_lt() { Bit::One } else { Bit::Zero })
    }

    /// Less than or equal.
    pub fn le(&self, other: &Vec4, sign: Sign) -> Bit {
        let w = self.compare_width(other);
        let (a, b) = (self.resized(w, sign), other.resized(w, sign));
        ordered(&a, &b, sign).map_or(Bit::X, |o| if o.is_le() { Bit::One } else { Bit::Zero })
    }

    /// Greater than.
    pub fn gt(&self, other: &Vec4, sign: Sign) -> Bit {
        let w = self.compare_width(other);
        let (a, b) = (self.resized(w, sign), other.resized(w, sign));
        ordered(&a, &b, sign).map_or(Bit::X, |o| if o.is_gt() { Bit::One } else { Bit::Zero })
    }

    /// Greater than or equal.
    pub fn ge(&self, other: &Vec4, sign: Sign) -> Bit {
        let w = self.compare_width(other);
        let (a, b) = (self.resized(w, sign), other.resized(w, sign));
        ordered(&a, &b, sign).map_or(Bit::X, |o| if o.is_ge() { Bit::One } else { Bit::Zero })
    }

    // ---- conditional (IEEE 1364-2005 §5.1.9) ----

    /// The conditional operator at `width`: a true condition selects
    /// `if_true`, a false one `if_false`, and an unknown condition merges the
    /// two bit by bit, differing bits becoming `x`.
    pub fn select(cond: &Vec4, if_true: &Vec4, if_false: &Vec4, width: u32, sign: Sign) -> Vec4 {
        let t = if_true.resized(width, sign);
        match cond.truth() {
            Some(true) => t,
            Some(false) => if_false.resized(width, sign),
            None => {
                let f = if_false.resized(width, sign);
                lane_zip(&t, &f, width, |t0, t1, f0, f1| {
                    let same = !(t0 ^ f0) & !(t1 ^ f1);
                    ((t0 & same) | !same, (t1 & same) | !same)
                })
            }
        }
    }

    // ---- structure (IEEE 1364-2005 §5.1.10, §5.1.11) ----

    /// Concatenation: the first part is the most significant. Panics when the
    /// total width does not fit in a `u32`.
    pub fn concat(parts: &[&Vec4]) -> Vec4 {
        let width = crate::width::concat(&parts.iter().map(|p| p.width()).collect::<Vec<_>>())
            .expect("concatenation width overflows");
        let lanes = lanes_for(width);
        let mut words = alloc::vec![0u64; 2 * lanes];
        let mut offset = 0usize;
        for part in parts.iter().rev() {
            copy_at(part, &mut words, lanes, offset);
            offset += part.width() as usize;
        }
        let mut v = Vec4::from_parts(width, words.into_boxed_slice());
        v.canonicalize();
        v
    }

    /// Replication: `count` copies, the first the most significant.
    pub fn replicate(&self, count: u32) -> Vec4 {
        let width =
            crate::width::replication(self.width(), count).expect("replication width overflows");
        let lanes = lanes_for(width);
        let mut words = alloc::vec![0u64; 2 * lanes];
        let mut offset = 0usize;
        for _ in 0..count {
            copy_at(self, &mut words, lanes, offset);
            offset += self.width() as usize;
        }
        let mut v = Vec4::from_parts(width, words.into_boxed_slice());
        v.canonicalize();
        v
    }

    /// Part select `[msb:lsb]`; positions outside the vector read `x`. `None`
    /// when `msb < lsb`.
    pub fn part_select(&self, msb: u32, lsb: u32) -> Option<Vec4> {
        if msb < lsb {
            return None;
        }
        let len = msb - lsb + 1;
        let lanes = lanes_for(len);
        let mut words = alloc::vec![0u64; 2 * lanes];
        copy_range(self, &mut words, lanes, lsb as usize);
        let mut v = Vec4::from_parts(len, words.into_boxed_slice());
        v.canonicalize();
        Some(v)
    }

    /// Indexed part select `[base+:len]` (`ascending`) or `[base-:len]`. The
    /// base is read with its own `sign`. An unknown base gives all `x`;
    /// positions outside the vector, above the top or below bit 0, read `x`,
    /// and the rest is selected (IEEE 1364-2005 §5.2.1), also for a negative
    /// signed base.
    pub fn part_select_indexed(&self, base: &Vec4, sign: Sign, len: u32, ascending: bool) -> Vec4 {
        let all_x = || Vec4::unknown(len);
        if !base.is_two_state() {
            return all_x();
        }
        let negative =
            sign == Sign::Signed && base.width() > 0 && base.bit(base.width() - 1) == Bit::One;
        if negative {
            // `[-k +: len]`: the lowest `k` positions are below bit 0 and read
            // `x`; a descending select from a negative base is entirely below.
            let magnitude = base.neg(base.width(), Sign::Unsigned);
            let k = match known_value(&magnitude) {
                Some(k) if ascending && k < len as u128 => k as u32,
                _ => return all_x(),
            };
            let kept = self.part_select(len - k - 1, 0).expect("msb >= lsb");
            return Vec4::concat(&[&kept, &Vec4::unknown(k)]);
        }
        let Some(b) = known_value(base) else {
            return all_x();
        };
        if !ascending && b + 1 < len as u128 {
            // `[b -: len]` reaches below bit 0: only those positions read `x`
            // (IEEE 1364-2005 §5.2.1); bits `b..=0` are still selected.
            let below = len - (b as u32 + 1);
            let kept = self.part_select(b as u32, 0).expect("msb >= lsb");
            return Vec4::concat(&[&kept, &Vec4::unknown(below)]);
        }
        let lsb = if ascending { b } else { b + 1 - len as u128 };
        if lsb > u32::MAX as u128 {
            return all_x();
        }
        self.part_select(
            (lsb + len as u128 - 1).min(u32::MAX as u128) as u32,
            lsb as u32,
        )
        .unwrap_or_else(all_x)
    }
}

/// The known mask (`a ^ b`) of every lane, tail masked.
fn known_mask(v: &Vec4) -> Vec<u64> {
    let (a, b) = v.planes();
    a.iter()
        .zip(b)
        .enumerate()
        .map(|(i, (x, y))| {
            let m = if i + 1 == v.lanes() {
                tail_mask(v.width())
            } else {
                u64::MAX
            };
            (x ^ y) & m
        })
        .collect()
}
