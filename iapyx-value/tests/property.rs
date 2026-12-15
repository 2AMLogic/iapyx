//! Property tests: every operator against the bit-at-a-time reference model.

use iapyx_value::reference::Ref;
use iapyx_value::strength::{resolve, Drive, Driver, Strength};
use iapyx_value::{Bit, Sign, Vec2, Vec4};
use proptest::prelude::*;
use std::string::ToString;

fn any_bit() -> impl Strategy<Value = Bit> {
    prop_oneof![
        4 => Just(Bit::Zero),
        4 => Just(Bit::One),
        1 => Just(Bit::X),
        1 => Just(Bit::Z),
    ]
}

fn known_bit() -> impl Strategy<Value = Bit> {
    prop_oneof![Just(Bit::Zero), Just(Bit::One)]
}

fn vector(max_width: usize, bit: fn() -> BoxedStrategy<Bit>) -> impl Strategy<Value = Ref> {
    (1..=max_width)
        .prop_flat_map(move |w| prop::collection::vec(bit(), w))
        .prop_map(|bits| Ref::from_msb(&bits))
}

fn any_vector(max_width: usize) -> impl Strategy<Value = Ref> {
    vector(max_width, || any_bit().boxed())
}

fn known_vector(max_width: usize) -> impl Strategy<Value = Ref> {
    vector(max_width, || known_bit().boxed())
}

fn of(r: &Ref) -> Vec4 {
    Vec4::from_bits(&r.to_msb())
}

fn from(v: &Vec4) -> Ref {
    Ref::from_msb(&v.to_bits())
}

fn sign() -> impl Strategy<Value = Sign> {
    prop_oneof![Just(Sign::Signed), Just(Sign::Unsigned)]
}

fn assert_same(v: Vec4, r: Ref, what: &str) -> Result<(), TestCaseError> {
    prop_assert_eq!(v.width() as usize, r.width(), "{}: width", what);
    prop_assert_eq!(from(&v), r, "{}", what);
    Ok(())
}

fn assert_bit(v: Bit, r: Bit, what: &str) -> Result<(), TestCaseError> {
    prop_assert_eq!(v, r, "{}", what);
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn bitwise(a in any_vector(150), b in any_vector(150), extra in 0..80u32, s in sign()) {
        let (va, vb) = (of(&a), of(&b));
        let w = va.width().max(vb.width()) + extra;
        let ws = w as usize;
        assert_same(va.and(&vb, w, s), a.and(&b, ws, s), "and")?;
        assert_same(va.or(&vb, w, s), a.or(&b, ws, s), "or")?;
        assert_same(va.xor(&vb, w, s), a.xor(&b, ws, s), "xor")?;
        assert_same(va.xnor(&vb, w, s), a.xnor(&b, ws, s), "xnor")?;
        assert_same(va.not(w, s), a.not(ws, s), "not")?;
    }

    #[test]
    fn resize(a in any_vector(150), w in 0..200u32, s in sign()) {
        assert_same(of(&a).resized(w, s), a.resized(w as usize, s), "resize")?;
    }

    #[test]
    fn reductions(a in any_vector(150)) {
        let v = of(&a);
        assert_bit(v.reduce_and(), a.reduce_and(), "&")?;
        assert_bit(v.reduce_nand(), a.reduce_nand(), "~&")?;
        assert_bit(v.reduce_or(), a.reduce_or(), "|")?;
        assert_bit(v.reduce_nor(), a.reduce_nor(), "~|")?;
        assert_bit(v.reduce_xor(), a.reduce_xor(), "^")?;
        assert_bit(v.reduce_xnor(), a.reduce_xnor(), "~^")?;
        assert_bit(v.truth().map_or(Bit::X, Bit::from_bool), a.truth().map_or(Bit::X, Bit::from_bool), "truth")?;
    }

    #[test]
    fn logical(a in any_vector(150), b in any_vector(150)) {
        let (va, vb) = (of(&a), of(&b));
        assert_bit(va.logical_and(&vb), a.logical_and(&b), "&&")?;
        assert_bit(va.logical_or(&vb), a.logical_or(&b), "||")?;
        assert_bit(va.logical_not(), a.logical_not(), "!")?;
    }

    #[test]
    fn arithmetic(a in any_vector(96), b in any_vector(96), extra in 0..24u32, s in sign()) {
        let (va, vb) = (of(&a), of(&b));
        let w = va.width().max(vb.width()) + extra;
        let ws = w as usize;
        assert_same(va.neg(w, s), a.neg(ws, s), "neg")?;
        assert_same(va.add(&vb, w, s), a.add(&b, ws, s), "+")?;
        assert_same(va.sub(&vb, w, s), a.sub(&b, ws, s), "-")?;
        assert_same(va.mul(&vb, w, s), a.mul(&b, ws, s), "*")?;
    }

    #[test]
    fn division(a in any_vector(70), b in any_vector(70), s in sign()) {
        let (va, vb) = (of(&a), of(&b));
        let w = va.width().max(vb.width()) + 3;
        let ws = w as usize;
        let x = Ref::filled(ws, Bit::X);
        prop_assert_eq!(from(&va.div(&vb, w, s)), a.div(&b, ws, s).unwrap_or(x.clone()), "/");
        prop_assert_eq!(from(&va.rem(&vb, w, s)), a.rem(&b, ws, s).unwrap_or(x.clone()), "%");
    }

    #[test]
    fn division_wide(a in any_vector(200), b in any_vector(200)) {
        let (va, vb) = (of(&a), of(&b));
        let w = va.width().max(vb.width()) + 65;
        let ws = w as usize;
        let x = Ref::filled(ws, Bit::X);
        prop_assert_eq!(from(&va.div(&vb, w, Sign::Unsigned)), a.div(&b, ws, Sign::Unsigned).unwrap_or(x.clone()), "/");
        prop_assert_eq!(from(&va.rem(&vb, w, Sign::Unsigned)), a.rem(&b, ws, Sign::Unsigned).unwrap_or(x.clone()), "%");
        prop_assert_eq!(from(&va.div(&vb, w, Sign::Signed)), a.div(&b, ws, Sign::Signed).unwrap_or(x), "/");
    }

    #[test]
    fn power(a in any_vector(12), e in any_vector(12), s in sign(), es in sign()) {
        let (va, ve) = (of(&a), of(&e));
        let w = va.width() + 2;
        let ws = w as usize;
        assert_same(va.pow(&ve, w, s, es), a.pow(&e, ws, s, es), "**")?;
    }

    #[test]
    fn shifts(a in any_vector(130), n in 0u32..300, s in sign()) {
        let va = of(&a);
        let w = va.width() + 7;
        let amt = Vec4::from_u64(9, n as u64);
        let ea = a.resized(w as usize, s);
        prop_assert_eq!(from(&va.shl(&amt, w, s)), ea.shl(n as usize), "<<");
        prop_assert_eq!(from(&va.shr(&amt, w, s)), ea.shr(n as usize, false, s), ">>");
        prop_assert_eq!(from(&va.shr_arithmetic(&amt, w, s)), ea.shr(n as usize, true, s), ">>>");
        let bad = Vec4::parse("1x").unwrap();
        assert_same(va.shl(&bad, w, s), Ref::filled(w as usize, Bit::X), "<< x")?;
        assert_same(va.shr(&bad, w, s), Ref::filled(w as usize, Bit::X), ">> x")?;
    }

    #[test]
    fn comparisons(a in any_vector(130), b in any_vector(130), s in sign()) {
        let (va, vb) = (of(&a), of(&b));
        assert_bit(va.eq(&vb, s), a.eq(&b, s), "==")?;
        assert_bit(va.ne(&vb, s), a.ne(&b, s), "!=")?;
        assert_bit(va.case_eq(&vb, s), a.case_eq(&b, s), "===")?;
        assert_bit(va.case_ne(&vb, s), a.case_ne(&b, s), "!==")?;
        assert_bit(va.lt(&vb, s), a.lt(&b, s), "<")?;
        assert_bit(va.le(&vb, s), a.le(&b, s), "<=")?;
        assert_bit(va.gt(&vb, s), a.gt(&b, s), ">")?;
        assert_bit(va.ge(&vb, s), a.ge(&b, s), ">=")?;
    }

    #[test]
    fn conditional(c in any_vector(20), a in any_vector(130), b in any_vector(130), extra in 0..20u32, s in sign()) {
        let (vc, va, vb) = (of(&c), of(&a), of(&b));
        let w = va.width().max(vb.width()) + extra;
        assert_same(Vec4::select(&vc, &va, &vb, w, s), Ref::select(&c, &a, &b, w as usize, s), "?:")?;
    }

    #[test]
    fn structure(a in any_vector(130), b in any_vector(130), n in 0u32..4, msb in 0u32..150, lsb in 0u32..150, base in any_vector(9), s in sign()) {
        let (va, vb) = (of(&a), of(&b));
        assert_same(Vec4::concat(&[&va, &vb, &va]), Ref::concat(&[&a, &b, &a]), "concat")?;
        assert_same(va.replicate(n), a.replicate(n as usize), "replicate")?;
        if msb >= lsb {
            assert_same(va.part_select(msb, lsb).unwrap(), a.part_select(msb as usize, lsb as usize), "part select")?;
        }
        let len = (msb % 9) + 1;
        let vbase = of(&base);
        assert_same(va.part_select_indexed(&vbase, s, len, true), indexed(&a, &base, s, len as usize, true), "+:")?;
        assert_same(va.part_select_indexed(&vbase, s, len, false), indexed(&a, &base, s, len as usize, false), "-:")?;
    }

    #[test]
    fn two_state_matches_four_state(a in known_vector(150), b in known_vector(150), s in sign(), extra in 0..20u32) {
        let (ra, rb) = (of(&a), of(&b));
        let (a2, b2) = (Vec2::from_vec4(&ra).unwrap(), Vec2::from_vec4(&rb).unwrap());
        let w = ra.width().max(rb.width()) + extra;
        assert_same(a2.add(&b2, w, s).to_vec4(), a.add(&b, w as usize, s), "+ 2-state")?;
        assert_same(a2.sub(&b2, w, s).to_vec4(), a.sub(&b, w as usize, s), "- 2-state")?;
        assert_same(a2.mul(&b2, w, s).to_vec4(), a.mul(&b, w as usize, s), "* 2-state")?;
        assert_same(a2.and(&b2, w, s).to_vec4(), a.and(&b, w as usize, s), "& 2-state")?;
        assert_same(a2.xor(&b2, w, s).to_vec4(), a.xor(&b, w as usize, s), "^ 2-state")?;
        prop_assert_eq!(a2.div(&b2, w, s).map(|v| from(&v.to_vec4())), a.div(&b, w as usize, s).filter(|r| !r.has_unknown()), "/");
        prop_assert_eq!(a2.rem(&b2, w, s).map(|v| from(&v.to_vec4())), a.rem(&b, w as usize, s).filter(|r| !r.has_unknown()), "%");
        prop_assert_eq!(a2.lt(&b2, s), a.lt(&b, s) == Bit::One, "<");
        prop_assert_eq!(a2.to_u128(), ra.to_u128(), "u128");
        let amt = Vec4::from_u64(9, (300 - w.min(299)) as u64);
        let amt2 = Vec2::from_vec4(&amt).unwrap();
        assert_same(a2.shl(&b2, w).to_vec4(), from(&ra.shl(&rb, w, Sign::Unsigned)), "<< 2-state")?;
        assert_same(a2.shr_arithmetic(&amt2, w, s).to_vec4(), from(&ra.shr_arithmetic(&amt, w, s)), ">>> 2-state")?;
        assert_same(a2.resized(w + 5, s).to_vec4(), from(&ra.resized(w + 5, s)), "resize 2-state")?;
    }
}

fn indexed(v: &Ref, base: &Ref, sign: Sign, len: usize, ascending: bool) -> Ref {
    let w = v.width();
    let mut out = vec![Bit::X; len];
    let negative =
        sign == Sign::Signed && base.width() > 0 && base.bit(base.width() - 1) == Bit::One;
    if let Some(acc) = ref_to_usize(base).filter(|_| !negative) {
        let lo = if ascending {
            Some(acc)
        } else {
            acc.checked_sub(len - 1)
        };
        let Some(lo) = lo else {
            return Ref::from_msb(&out);
        };
        for (k, slot) in out.iter_mut().enumerate() {
            let index = lo + len - 1 - k;
            if index < w {
                *slot = v.bit(index);
            }
        }
    }
    Ref::from_msb(&out)
}

fn ref_to_usize(r: &Ref) -> Option<usize> {
    if r.has_unknown() || r.width() > usize::BITS as usize {
        return None;
    }
    Some(
        (0..r.width())
            .filter(|&i| r.bit(i) == Bit::One)
            .map(|i| 1usize << i)
            .sum(),
    )
}

fn resolve_bit_by_bit(drivers: &[(Drive, &Ref)]) -> Ref {
    let width = drivers.iter().map(|(_, v)| v.width()).max().unwrap_or(0);
    let mut out = vec![Bit::Z; width];
    for (i, slot) in out.iter_mut().enumerate() {
        let mut s0 = Strength::HighZ;
        let mut s1 = Strength::HighZ;
        for (drive, value) in drivers {
            let (a, b) = drive.sides(value.bit(i));
            s0 = s0.max(a);
            s1 = s1.max(b);
        }
        *slot = if s0 == Strength::HighZ && s1 == Strength::HighZ {
            Bit::Z
        } else if s0 > s1 {
            Bit::Zero
        } else if s1 > s0 {
            Bit::One
        } else {
            Bit::X
        };
    }
    Ref::from_msb(&out.into_iter().rev().collect::<Vec<Bit>>())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn strength_resolution(a in any_vector(100), b in any_vector(100), c in any_vector(100), d0 in 0u8..8, d1 in 0u8..8, d2 in 0u8..8, d3 in 0u8..8, d4 in 0u8..8, d5 in 0u8..8) {
        let drives = [Drive::new(Strength::from_level(d0).unwrap(), Strength::from_level(d1).unwrap()), Drive::new(Strength::from_level(d2).unwrap(), Strength::from_level(d3).unwrap()), Drive::new(Strength::from_level(d4).unwrap(), Strength::from_level(d5).unwrap())];
        let (va, vb, vc) = (of(&a), of(&b), of(&c));
        let values = [&va, &vb, &vc];
        let drivers: Vec<Driver<'_>> = drives.iter().zip(values.iter()).map(|(drive, value)| Driver { drive: *drive, value }).collect();
        let expected = resolve_bit_by_bit(&[(drives[0], &a), (drives[1], &b), (drives[2], &c)]);
        prop_assert_eq!(resolve(&drivers).value.to_string(), expected.to_string(), "resolve");
    }
}
