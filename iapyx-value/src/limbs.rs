//! Two-state arithmetic over little-endian `u64` limbs.
//!
//! These are the kernels behind the two-state fast path: once a four-state
//! operator knows that no operand bit is `x` or `z`, it works on the 1-or-x
//! plane as an ordinary unsigned integer of `n` limbs and only the sign rules
//! of the operator differ. Every result is taken modulo `2^(64 n)`, which is
//! exactly the truncation a Verilog expression of that width performs.
//!
//! The loops are written one limb at a time over plain slices so the compiler
//! can lower them to whatever vector instructions the target has; there are no
//! target-specific intrinsics here.

use alloc::vec;
use alloc::vec::Vec;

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

/// `true` when bit `width - 1` is set: the sign bit of a `width`-bit value.
pub fn is_negative(a: &[u64], width: u32) -> bool {
    width > 0 && a[(width - 1) as usize / 64] >> ((width - 1) % 64) & 1 == 1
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
    use super::{add, cmp, divmod, is_negative, mul, neg, sub};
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
}
