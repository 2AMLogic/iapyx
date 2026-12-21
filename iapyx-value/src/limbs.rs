//! Two-state arithmetic over little-endian `u64` limbs.
//!
//! These are the kernels behind the two-state fast path: once a four-state
//! operator knows that no operand bit is `x` or `z`, it works on the 1-or-x
//! plane as an ordinary unsigned integer of `n` limbs and only the sign rules
//! of the operator differ. Every result is taken modulo `2^(64 n)`, which is
//! exactly the truncation a Verilog expression of that width performs.
//! Division and the power operator read the sign of an operand, so
//! [`divmod_signed`] and [`pow`] also take the width the limbs hold and give
//! their results modulo `2^width`.
//!
//! The loops are written one limb at a time over plain slices so the compiler
//! can lower them to whatever vector instructions the target has; there are no
//! target-specific intrinsics here.

use alloc::vec;
use alloc::vec::Vec;

use crate::width::Sign;

/// `out = a + b` modulo `2^(64 n)`. All slices have the same length `n`.
pub fn add(a: &[u64], b: &[u64], out: &mut [u64]) {
    let mut carry = 0u64;
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        let (s1, c1) = x.overflowing_add(y);
        let (s2, c2) = s1.overflowing_add(carry);
        *o = s2;
        carry = (c1 as u64) + (c2 as u64);
    }
}

/// `out = a - b` modulo `2^(64 n)`. All slices have the same length `n`.
pub fn sub(a: &[u64], b: &[u64], out: &mut [u64]) {
    let mut borrow = 0u64;
    for ((o, &x), &y) in out.iter_mut().zip(a).zip(b) {
        let (d1, b1) = x.overflowing_sub(y);
        let (d2, b2) = d1.overflowing_sub(borrow);
        *o = d2;
        borrow = (b1 as u64) + (b2 as u64);
    }
}

/// `out = -a` modulo `2^(64 n)`. All slices have the same length `n`.
pub fn neg(a: &[u64], out: &mut [u64]) {
    let mut carry = 1u64;
    for (o, &x) in out.iter_mut().zip(a) {
        let (s1, c1) = (!x).overflowing_add(carry);
        *o = s1;
        carry = c1 as u64;
    }
}

/// `out = a * b` modulo `2^(64 n)`. All slices have the same length `n`.
pub fn mul(a: &[u64], b: &[u64], out: &mut [u64]) {
    out.fill(0);
    for (i, &bi) in b.iter().enumerate() {
        if bi == 0 {
            continue;
        }
        let mut carry = 0u128;
        for (o, &ai) in out[i..].iter_mut().zip(a) {
            let t = ai as u128 * bi as u128 + *o as u128 + carry;
            *o = t as u64;
            carry = t >> 64;
        }
    }
}

/// Clear the bits at and above `width` so the limb vector is a canonical `width`-bit value.
pub fn mask_to_width(limbs: &mut [u64], width: u32) {
    if !width.is_multiple_of(64) {
        if let Some(last) = limbs.last_mut() {
            *last &= (1u64 << (width % 64)) - 1;
        }
    }
}

/// A negated copy of `a`, modulo `2^width`.
#[must_use]
pub fn negated_at(a: &[u64], width: u32) -> Vec<u64> {
    let mut out = negated(a);
    mask_to_width(&mut out, width);
    out
}

/// A negated copy of `a`, modulo `2^(64 n)`.
#[must_use]
pub fn negated(a: &[u64]) -> Vec<u64> {
    let mut out = vec![0u64; a.len()];
    neg(a, &mut out);
    out
}

/// Numeric order of two equal-length, zero-extended limb vectors.
pub fn cmp(a: &[u64], b: &[u64]) -> core::cmp::Ordering {
    for (&x, &y) in a.iter().rev().zip(b.iter().rev()) {
        match x.cmp(&y) {
            core::cmp::Ordering::Equal => {}
            other => return other,
        }
    }
    core::cmp::Ordering::Equal
}

/// `true` when every limb is zero.
pub fn is_zero(a: &[u64]) -> bool {
    a.iter().all(|&x| x == 0)
}

/// `true` when bit `i` is set.
fn bit(a: &[u64], i: u32) -> bool {
    a[i as usize / 64] >> (i % 64) & 1 == 1
}

/// `true` when bit `width - 1` is set: the sign bit of a `width`-bit value.
pub fn is_negative(a: &[u64], width: u32) -> bool {
    width > 0 && bit(a, width - 1)
}

/// Unsigned division with remainder. Both slices have the same length `n`.
/// Returns `None` when the divisor is zero.
pub fn divmod(num: &[u64], den: &[u64]) -> Option<(Vec<u64>, Vec<u64>)> {
    if is_zero(den) {
        return None;
    }
    if num.len() == 1 {
        return Some((vec![num[0] / den[0]], vec![num[0] % den[0]]));
    }
    if num.len() == 2 {
        let n = num[0] as u128 | (num[1] as u128) << 64;
        let d = den[0] as u128 | (den[1] as u128) << 64;
        let q = n / d;
        let r = n % d;
        return Some((
            vec![q as u64, (q >> 64) as u64],
            vec![r as u64, (r >> 64) as u64],
        ));
    }
    divmod_wide(num, den)
}

/// Division with remainder of two `width`-bit values read with `sign`, by
/// Verilog's rules: the quotient truncates toward zero and the remainder
/// carries the sign of the dividend. `None` on division by zero.
pub fn divmod_signed(a: &[u64], b: &[u64], width: u32, sign: Sign) -> Option<(Vec<u64>, Vec<u64>)> {
    let neg_a = sign == Sign::Signed && is_negative(a, width);
    let neg_b = sign == Sign::Signed && is_negative(b, width);
    let va = if neg_a {
        negated_at(a, width)
    } else {
        a.to_vec()
    };
    let vb = if neg_b {
        negated_at(b, width)
    } else {
        b.to_vec()
    };
    let (q, r) = divmod(&va, &vb)?;
    let out_q = if neg_a != neg_b {
        negated_at(&q, width)
    } else {
        q
    };
    let out_r = if neg_a { negated_at(&r, width) } else { r };
    Some((out_q, out_r))
}

/// The power operator: `base ** exp` modulo `2^width`. The base is a
/// `width`-bit value read with `sign`; the exponent keeps its own
/// `exp_width` and is read with its own `exp_sign`. A negative exponent
/// means `1 / base**|exp|`, which no value expresses for a zero base: `None`.
pub fn pow(
    base: &[u64],
    width: u32,
    sign: Sign,
    exp: &[u64],
    exp_width: u32,
    exp_sign: Sign,
) -> Option<Vec<u64>> {
    let mut one = vec![0u64; base.len()];
    if let Some(low) = one.first_mut() {
        *low = 1;
    }
    if exp_sign == Sign::Signed && is_negative(exp, exp_width) {
        if is_zero(base) {
            return None;
        }
        // Only a signed base can hold `-1`; an unsigned all-ones base is `2^w - 1`
        // (IEEE 1364-2005 §5.1.6, Table 5-6: "any other").
        let minus_one = sign == Sign::Signed && base == negated_at(&one, width);
        if base == one || minus_one {
            let odd = bit(exp, 0);
            return Some(if odd { base.to_vec() } else { one });
        }
        return Some(vec![0u64; base.len()]);
    }
    // Square and multiply from the top bit of the exponent down. The exponent
    // is self-determined, so every one of its bits takes part, not only those
    // below the base width.
    let mut result = one;
    let mut next = vec![0u64; base.len()];
    for i in (0..exp_width).rev() {
        mul(&result, &result, &mut next);
        core::mem::swap(&mut result, &mut next);
        if bit(exp, i) {
            mul(&result, base, &mut next);
            core::mem::swap(&mut result, &mut next);
        }
    }
    mask_to_width(&mut result, width);
    Some(result)
}

fn to_digits(limbs: &[u64]) -> Vec<u32> {
    limbs
        .iter()
        .flat_map(|&x| [x as u32, (x >> 32) as u32])
        .collect()
}

fn from_digits(digits: &[u32], limbs: usize) -> Vec<u64> {
    let mut out = alloc::vec![0u64; limbs];
    for (i, &d) in digits.iter().enumerate().take(2 * limbs) {
        out[i / 2] |= (d as u64) << ((i % 2) * 32);
    }
    out
}

/// Long division on 32-bit digits: normalize, estimate each quotient digit
/// from the two leading digits, multiply and subtract, then add back when the
/// estimate was one too large. This is Algorithm D of Knuth, *The Art of
/// Computer Programming* 4.3.1.
fn divmod_wide(num: &[u64], den: &[u64]) -> Option<(Vec<u64>, Vec<u64>)> {
    const BASE: u64 = 1 << 32;
    let limbs = num.len();
    let digits = limbs * 2;
    let u = to_digits(num);
    let v = to_digits(den);
    let n = v.iter().rposition(|&d| d != 0)? + 1;
    if n == 1 {
        let d = v[0] as u64;
        let mut r = 0u64;
        let mut q = alloc::vec![0u32; digits];
        for i in (0..digits).rev() {
            let cur = (r << 32) | u[i] as u64;
            q[i] = (cur / d) as u32;
            r = cur % d;
        }
        return Some((from_digits(&q, limbs), from_digits(&[r as u32], limbs)));
    }
    let shift = v[n - 1].leading_zeros();
    let up = |i: usize, src: &[u32]| -> u32 {
        let lo = src[i].wrapping_shl(shift);
        let hi = if shift > 0 && i > 0 {
            src[i - 1] >> (32 - shift)
        } else {
            0
        };
        lo | hi
    };
    let vn: Vec<u32> = (0..n).map(|i| up(i, &v)).collect();
    let mut un: Vec<u32> = (0..digits).map(|i| up(i, &u)).collect();
    // The top digit of the normalized dividend holds only the bits shifted out of the last digit.
    un.push(if shift > 0 {
        u[digits - 1] >> (32 - shift)
    } else {
        0
    });
    let mut q = alloc::vec![0u32; digits];
    for j in (0..=digits - n).rev() {
        let top = (un[j + n] as u64) << 32 | un[j + n - 1] as u64;
        let mut qhat = top / vn[n - 1] as u64;
        let mut rhat = top % vn[n - 1] as u64;
        while qhat >= BASE || qhat * vn[n - 2] as u64 > ((rhat << 32) | un[j + n - 2] as u64) {
            qhat -= 1;
            rhat += vn[n - 1] as u64;
            if rhat >= BASE {
                break;
            }
        }
        let mut carry: i64 = 0;
        for i in 0..n {
            let p = qhat * vn[i] as u64;
            let t = un[i + j] as i64 - carry - (p & 0xffff_ffff) as i64;
            un[i + j] = t as u32;
            carry = (p >> 32) as i64 - (t >> 32);
        }
        let t = un[j + n] as i64 - carry;
        un[j + n] = t as u32;
        q[j] = qhat as u32;
        if t < 0 {
            q[j] -= 1;
            let mut c: u64 = 0;
            for i in 0..n {
                let t = un[i + j] as u64 + vn[i] as u64 + c;
                un[i + j] = t as u32;
                c = t >> 32;
            }
            un[j + n] = un[j + n].wrapping_add(c as u32);
        }
    }
    let rem: Vec<u32> = (0..n)
        .map(|i| {
            (un[i] >> shift)
                | if shift > 0 && i + 1 < n {
                    un[i + 1] << (32 - shift)
                } else {
                    0
                }
        })
        .collect();
    Some((from_digits(&q, limbs), from_digits(&rem, limbs)))
}

#[cfg(test)]
mod tests {
    use super::{add, cmp, divmod, divmod_signed, is_negative, mul, neg, pow, sub};
    use crate::width::Sign;
    use alloc::vec;
    use alloc::vec::Vec;

    fn wide(hi: u64, mid: u64, lo: u64) -> Vec<u64> {
        vec![lo, mid, hi]
    }

    #[test]
    fn add_sub_mul_wrap() {
        let a = vec![u64::MAX, 1, 0];
        let b = vec![1, 1, 7];
        let mut out = vec![0; 3];
        add(&a, &b, &mut out);
        assert_eq!(out, vec![0, 3, 7]);
        let mut out2 = vec![0; 3];
        sub(&out, &b, &mut out2);
        assert_eq!(out2, a);
        neg(&a, &mut out);
        assert_eq!(out, vec![1, u64::MAX - 1, u64::MAX]);
        mul(&wide(0, 0, 1 << 32), &wide(0, 0, 1 << 32), &mut out);
        assert_eq!(out, vec![0, 1, 0]);
        assert_eq!(cmp(&a, &b), core::cmp::Ordering::Less);
        assert!(is_negative(&[0, 0, 1 << 61], 190));
        assert!(!is_negative(&[0, 0, 1 << 61], 189));
    }

    #[test]
    fn division() {
        let cases: [(Vec<u64>, Vec<u64>); 4] = [
            (vec![0, 0, 1], vec![3, 0, 0]),
            (vec![u64::MAX, u64::MAX, u64::MAX], vec![0, 0, 1 << 63]),
            (
                vec![0x1234_5678_9abc_def0, 0x0fed_cba9_8765_4321, 7],
                vec![9, 0, 0],
            ),
            (vec![1, 0, 0], vec![u64::MAX, u64::MAX, u64::MAX]),
        ];
        for (n, d) in cases {
            let (q, r) = divmod(&n, &d).unwrap();
            let mut back = vec![0; n.len()];
            mul(&q, &d, &mut back);
            let mut sum = vec![0; n.len()];
            add(&back, &r, &mut sum);
            assert_eq!(sum, n);
            assert_eq!(cmp(&r, &d), core::cmp::Ordering::Less);
        }
        assert!(divmod(&[5, 0, 0], &[0, 0, 0]).is_none());
    }

    #[test]
    fn signed_division() {
        let at8 = |n: i64| vec![n as u64 & 0xff];
        // The quotient truncates toward zero; the remainder takes the dividend's sign.
        for (a, b, q, r) in [
            (-7, 2, -3, -1),
            (7, -2, -3, 1),
            (-7, -2, 3, -1),
            (7, 2, 3, 1),
        ] {
            let got = divmod_signed(&at8(a), &at8(b), 8, Sign::Signed);
            assert_eq!(got, Some((at8(q), at8(r))), "{a} / {b}");
        }
        // Read as unsigned, the bits of -7 are 249.
        let got = divmod_signed(&at8(-7), &at8(2), 8, Sign::Unsigned);
        assert_eq!(got, Some((vec![124], vec![1])));
        assert!(divmod_signed(&at8(-7), &at8(0), 8, Sign::Signed).is_none());
    }

    #[test]
    fn power() {
        let (u, s) = (Sign::Unsigned, Sign::Signed);
        assert_eq!(pow(&[3], 8, u, &[5], 4, u), Some(vec![243]));
        // Modulo `2^width`, not `2^64`: 243 at seven bits.
        assert_eq!(pow(&[3], 7, u, &[5], 4, u), Some(vec![115]));
        assert_eq!(pow(&[2, 0], 128, u, &[65], 7, u), Some(vec![0, 2]));
        // The exponent `4'b1111` is 15 read as unsigned and -1 read as signed.
        assert_eq!(pow(&[3], 8, u, &[0b1111], 4, u), Some(vec![107]));
        assert_eq!(pow(&[3], 8, u, &[0b1111], 4, s), Some(vec![0]));
        assert_eq!(pow(&[1], 8, u, &[0b1111], 4, s), Some(vec![1]));
        assert_eq!(pow(&[0], 8, u, &[0b1111], 4, s), None);
        // Only a signed base holds -1: itself to an odd power, 1 to an even one.
        assert_eq!(pow(&[0xff], 8, s, &[0b1111], 4, s), Some(vec![0xff]));
        assert_eq!(pow(&[0xff], 8, s, &[0b1110], 4, s), Some(vec![1]));
        assert_eq!(pow(&[0xff], 8, u, &[0b1111], 4, s), Some(vec![0]));
        // A zero-width base has no limbs, and so no low limb to hold the one.
        assert_eq!(pow(&[], 0, u, &[5], 4, u), Some(vec![]));
        assert_eq!(pow(&[], 0, u, &[0b1111], 4, s), None);
    }
}
