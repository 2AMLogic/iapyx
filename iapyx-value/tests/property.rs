//! Property tests: every operator against the bit-at-a-time reference model.

use iapyx_value::reference::Ref;
use iapyx_value::strength::{resolve, Drive, Driver, Strength};
use iapyx_value::vec2::bit_of;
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
        assert_same(va.part_select_indexed(&vbase, s, len, true), a.part_select_indexed(&base, s, len as usize, true), "+:")?;
        assert_same(va.part_select_indexed(&vbase, s, len, false), a.part_select_indexed(&base, s, len as usize, false), "-:")?;
    }

    #[test]
    fn two_state_matches_four_state(
        a in known_vector(150), b in known_vector(150), e in known_vector(9),
        s in sign(), es in sign(), extra in 0..20u32, context in 1..170u32,
    ) {
        let (ra, rb, re) = (of(&a), of(&b), of(&e));
        let two = |v: &Vec4| Vec2::from_vec4(v).unwrap();
        let (a2, b2, e2) = (two(&ra), two(&rb), two(&re));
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
        // `context` is drawn without regard to the operand widths, so it is
        // often below them. The operands are not narrowed to it before `/`,
        // `%` or `**` runs, and `Vec4` is the expected value: its all-`x`
        // result is the `None` of the two-state path.
        let known = |v: Vec4| v.is_two_state().then_some(v);
        let four = |v: Option<Vec2>| v.map(|v| v.to_vec4());
        prop_assert_eq!(four(a2.div(&b2, context, s)), known(ra.div(&rb, context, s)), "/ at context {}", context);
        prop_assert_eq!(four(a2.rem(&b2, context, s)), known(ra.rem(&rb, context, s)), "% at context {}", context);
        prop_assert_eq!(four(a2.pow(&e2, context, s, es)), known(ra.pow(&re, context, s, es)), "** at context {}", context);
    }

    #[test]
    fn two_state_remaining_operators_match_four_state(
        a in known_vector(200), b in known_vector(200), e in known_vector(9),
        s in sign(), es in sign(), extra in 0..70u32, count in 1..4u32,
        len in 1..40u32, asc in any::<bool>(),
    ) {
        let (ra, rb, re) = (of(&a), of(&b), of(&e));
        let two = |v: &Vec4| Vec2::from_vec4(v).unwrap();
        let (a2, b2, e2) = (two(&ra), two(&rb), two(&re));
        let w = ra.width().max(rb.width()) + extra;
        assert_same(a2.or(&b2, w, s).to_vec4(), from(&ra.or(&rb, w, s)), "| 2-state")?;
        assert_same(a2.not(w, s).to_vec4(), from(&ra.not(w, s)), "~ 2-state")?;
        assert_same(a2.neg(w, s).to_vec4(), from(&ra.neg(w, s)), "neg 2-state")?;
        assert_same(a2.shr(&e2, w).to_vec4(), from(&ra.shr(&re, w, Sign::Unsigned)), ">> 2-state")?;
        assert_bit(bit_of(a2.reduce_and()), ra.reduce_and(), "&a 2-state")?;
        assert_bit(bit_of(a2.reduce_or()), ra.reduce_or(), "|a 2-state")?;
        assert_bit(bit_of(a2.reduce_xor()), ra.reduce_xor(), "^a 2-state")?;
        assert_bit(bit_of(a2.equals(&b2)), ra.eq(&rb, Sign::Unsigned), "== 2-state")?;
        assert_bit(bit_of(a2.le(&b2, s)), ra.le(&rb, s), "<= 2-state")?;
        assert_bit(bit_of(a2.gt(&b2, s)), ra.gt(&rb, s), "> 2-state")?;
        assert_bit(bit_of(a2.ge(&b2, s)), ra.ge(&rb, s), ">= 2-state")?;
        assert_same(Vec2::concat(&[&a2, &b2]).to_vec4(), from(&Vec4::concat(&[&ra, &rb])), "{,} 2-state")?;
        assert_same(a2.replicate(count).to_vec4(), from(&ra.replicate(count)), "{n{}} 2-state")?;
        let msb = ra.width() - 1;
        let lsb = msb / 2;
        assert_same(a2.part_select(msb, lsb).unwrap().to_vec4(), from(&ra.part_select(msb, lsb).unwrap()), "[:] 2-state")?;
        // Positions outside the vector read `x` in four-state and `0` in
        // two-state, so compare only when the four-state answer is known.
        let wide = Vec4::from_u64(200, 5);
        for (b2, b4) in [(&e2, &re), (&two(&wide), &wide)] {
            let want = ra.part_select_indexed(b4, es, len, asc);
            if want.is_two_state() {
                assert_same(a2.part_select_indexed(b2, es, len, asc).to_vec4(), from(&want), "[+:] 2-state")?;
            }
        }
        let pw = w.max(70);
        let got = a2.pow(&e2, pw, s, es).map(|v| v.to_vec4());
        let want = ra.pow(&re, pw, s, es);
        match got {
            Some(v) => assert_same(v, from(&want), "** 2-state")?,
            None => prop_assert!(!want.is_two_state(), "** 2-state: None only for x"),
        }
    }
}

#[test]
fn two_state_short_lane_slices_zero_extend() {
    assert_eq!(Vec2::from_u64(128, 5).to_u128(), Some(5));
    assert_eq!(Vec2::from_planes(200, &[1, 2]).plane(), &[1, 2, 0, 0]);
    assert_eq!(Vec2::from_u128(150, 7).plane(), &[7, 0, 0]);
    let base = Vec2::from_u64(64, 3).resized(128, Sign::Unsigned);
    let p = base.pow(&Vec2::from_u64(8, 5), 128, Sign::Unsigned, Sign::Unsigned);
    assert_eq!(p.unwrap().to_u128(), Some(243));
}

#[test]
fn two_state_signed_resize_from_zero_width() {
    assert_eq!(Vec2::zero(0).resized(8, Sign::Signed), Vec2::zero(8));
}

/// A context narrower than an operand does not narrow the operand before
/// `/`, `%` or `**` runs, on the two-state path as on the four-state one.
/// Every operand here is nine bits wide and every context eight.
#[test]
fn two_state_narrow_context_keeps_the_operand_bits() {
    let two = |v: &Vec4| Vec2::from_vec4(v).unwrap();
    let four = |v: Option<Vec2>| v.map(|v| v.to_vec4());
    let bits = |text: &str| Vec4::parse(text).unwrap();
    // `9'b100000010` read as signed is -254.
    let divisions = [
        (256, 2, Sign::Unsigned, "10000000", "00000000"),
        (5, 256, Sign::Unsigned, "00000000", "00000101"),
        (257, 3, Sign::Unsigned, "01010101", "00000010"),
        (0b1_0000_0010, 3, Sign::Signed, "10101100", "11111110"),
    ];
    for (a, b, sign, quotient, remainder) in divisions {
        let (a, b) = (Vec4::from_u64(9, a), Vec4::from_u64(9, b));
        assert_eq!(a.div(&b, 8, sign), bits(quotient), "{a:?} / {b:?}");
        assert_eq!(a.rem(&b, 8, sign), bits(remainder), "{a:?} % {b:?}");
        let (a2, b2) = (two(&a), two(&b));
        assert_eq!(
            four(a2.div(&b2, 8, sign)),
            Some(bits(quotient)),
            "{a:?} / {b:?}, two-state"
        );
        assert_eq!(
            four(a2.rem(&b2, 8, sign)),
            Some(bits(remainder)),
            "{a:?} % {b:?}, two-state"
        );
    }
    // A negative exponent: `1 / base**|exp|` is zero for a base that is
    // neither `1` nor `-1`, and the base is neither before it is narrowed.
    let minus_one = Vec4::from_u64(4, 0b1111);
    for base in [257, 256] {
        let base = Vec4::from_u64(9, base);
        let zero = bits("00000000");
        assert_eq!(
            base.pow(&minus_one, 8, Sign::Unsigned, Sign::Signed),
            zero,
            "{base:?} ** -1"
        );
        let got = two(&base).pow(&two(&minus_one), 8, Sign::Unsigned, Sign::Signed);
        assert_eq!(four(got), Some(zero), "{base:?} ** -1, two-state");
    }
}

/// The bit-at-a-time model of net resolution (IEEE 1364-2005 §7.10.3, §7.10.4).
/// Every driver stands for what it might be driving on a bit: its value at
/// its side strength, and for `x` either side, a highz side driving nothing.
/// Each choice of one possibility per driver is resolved with the
/// strongest-side rule; the bit takes a value only if every choice gives the
/// same one, else `x`, and its strength ranges over the levels the choices
/// resolve to.
fn resolve_bit_by_bit(drivers: &[(Drive, &Ref)]) -> (Ref, Vec<(u8, u8)>) {
    type Pulls = Vec<(u8, Bit)>;
    fn strongest(pulls: &[(u8, Bit)]) -> (Bit, u8) {
        let top = pulls.iter().map(|(level, _)| *level).max().unwrap_or(0);
        let values: Vec<Bit> = pulls
            .iter()
            .filter(|(level, _)| *level == top)
            .map(|(_, bit)| *bit)
            .collect();
        match values.first() {
            None => (Bit::Z, 0),
            Some(bit) if values.iter().all(|b| b == bit) => (*bit, top),
            Some(_) => (Bit::X, top),
        }
    }
    let width = drivers.iter().map(|(_, v)| v.width()).max().unwrap_or(0);
    let mut out = vec![Bit::Z; width];
    let mut range = vec![(0u8, 0u8); width];
    for i in 0..width {
        let mut choices: Vec<Pulls> = vec![Vec::new()];
        for (drive, value) in drivers {
            let (s0, s1) = drive.sides(value.bit(i));
            let pull = |strength: Strength, bit: Bit| -> Pulls {
                if strength == Strength::HighZ {
                    Vec::new()
                } else {
                    vec![(strength.level(), bit)]
                }
            };
            let options = match value.bit(i) {
                Bit::Zero => vec![pull(s0, Bit::Zero)],
                Bit::One => vec![pull(s1, Bit::One)],
                Bit::X => vec![pull(s0, Bit::Zero), pull(s1, Bit::One)],
                Bit::Z => vec![Vec::new()],
            };
            choices = choices
                .iter()
                .flat_map(|choice| {
                    options.iter().map(move |option| {
                        let mut choice = choice.clone();
                        choice.extend(option.iter().copied());
                        choice
                    })
                })
                .collect();
        }
        let outcomes: Vec<(Bit, u8)> = choices.iter().map(|c| strongest(c)).collect();
        let first = outcomes[0];
        out[i] = if outcomes.iter().all(|o| o.0 == first.0) {
            first.0
        } else {
            Bit::X
        };
        range[i] = (
            outcomes.iter().map(|o| o.1).min().unwrap_or(0),
            outcomes.iter().map(|o| o.1).max().unwrap_or(0),
        );
    }
    (
        Ref::from_msb(&out.into_iter().rev().collect::<Vec<Bit>>()),
        range,
    )
}

fn ambiguous_bit() -> impl Strategy<Value = Bit> {
    prop_oneof![
        6 => Just(Bit::X),
        2 => Just(Bit::Zero),
        2 => Just(Bit::One),
        1 => Just(Bit::Z),
    ]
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
        prop_assert_eq!(resolve(&drivers).value.to_string(), expected.0.to_string(), "resolve");
    }

    #[test]
    fn ambiguous_strength_resolution(a in vector(100, || ambiguous_bit().boxed()), b in vector(100, || ambiguous_bit().boxed()), c in vector(100, || ambiguous_bit().boxed()), d0 in 0u8..8, d1 in 0u8..8, d2 in 0u8..8, d3 in 0u8..8, d4 in 0u8..8, d5 in 0u8..8) {
        let drives = [Drive::new(Strength::from_level(d0).unwrap(), Strength::from_level(d1).unwrap()), Drive::new(Strength::from_level(d2).unwrap(), Strength::from_level(d3).unwrap()), Drive::new(Strength::from_level(d4).unwrap(), Strength::from_level(d5).unwrap())];
        let (va, vb, vc) = (of(&a), of(&b), of(&c));
        let values = [&va, &vb, &vc];
        let drivers: Vec<Driver<'_>> = drives.iter().zip(values.iter()).map(|(drive, value)| Driver { drive: *drive, value }).collect();
        let expected = resolve_bit_by_bit(&[(drives[0], &a), (drives[1], &b), (drives[2], &c)]);
        let got = resolve(&drivers);
        prop_assert_eq!(got.value.to_string(), expected.0.to_string(), "resolve");
        let bounds: Vec<(u8, u8)> = got.strength_low.iter().zip(&got.strength_high).map(|(low, high)| (*low, *high)).collect();
        prop_assert_eq!(bounds, expected.1, "strength range");
    }
}

/// The bits a real takes in `width` bits, found bit by bit from the real
/// alone: the rounded magnitude is divided by ascending powers of two, each
/// exactly while the quotient is an integer, which gives the power of two
/// the magnitude is a multiple of and the odd part above it. A negative
/// real is the two's complement of its magnitude.
fn real_bit_by_bit(width: u32, real: f64) -> String {
    let magnitude = real.round().abs();
    let (odd, twos) = (0u32..1024)
        .find(|&i| {
            let quotient = magnitude / 2f64.powi(i as i32);
            quotient != quotient.trunc()
        })
        .map_or((0u64, 0u32), |first| {
            let twos = first - 1;
            ((magnitude / 2f64.powi(twos as i32)) as u64, twos)
        });
    let mut carry = 1u64;
    let bits: Vec<bool> = (0..width)
        .map(|i| {
            let magnitude_bit = i >= twos && i - twos < 64 && odd >> (i - twos) & 1 == 1;
            if real >= 0.0 {
                return magnitude_bit;
            }
            let sum = u64::from(!magnitude_bit) + carry;
            carry = sum >> 1;
            sum & 1 == 1
        })
        .collect();
    bits.iter()
        .rev()
        .map(|&bit| if bit { '1' } else { '0' })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    fn real_conversion(negative in any::<bool>(), exponent in 0u16..0x7ff, fraction in any::<u64>(), width in 1u32..1100) {
        let real = f64::from_bits(u64::from(negative) << 63 | u64::from(exponent) << 52 | fraction >> 12);
        prop_assert_eq!(Vec4::from_real(width, real, false).to_string(), real_bit_by_bit(width, real), "{:?} in {} bits", real, width);
        prop_assert_eq!(Vec4::from_real(width, real, true), Vec4::from_real(width, real, false), "{:?} in {} bits, two-state", real, width);
    }
}

/// Expected values below are written out by hand (checked against Icarus
/// Verilog 13.0 and Verilator 5.054), not derived from the reference model,
/// so a defect the model shares with the library cannot hide.
#[test]
fn power_uses_every_exponent_bit() {
    let at = |base: u64, bw: u32, exp: u64, ew: u32, width: u32| {
        Vec4::from_u64(bw, base)
            .pow(
                &Vec4::from_u64(ew, exp),
                width,
                Sign::Unsigned,
                Sign::Unsigned,
            )
            .to_string()
    };
    // 2**256 is 0 in eight bits, not 1: bit 8 of the exponent is above the base width.
    assert_eq!(at(2, 8, 256, 32, 8), "00000000");
    assert_eq!(at(6, 8, 1024, 32, 8), "00000000");
    // an exponent wider than 64 bits, with its only set bit above bit 63
    let mut wide = Vec4::from_u64(65, 0);
    wide.set_bit(64, Bit::One);
    assert_eq!(
        Vec4::from_u64(8, 2)
            .pow(&wide, 8, Sign::Unsigned, Sign::Unsigned)
            .to_string(),
        "00000000"
    );
    assert_eq!(at(2, 8, 512, 65, 8), "00000000");
    // an odd base is unaffected by exponent bits above the width
    assert_eq!(at(3, 8, 256, 32, 8), "00000001");
    // the shorter-exponent case still works
    assert_eq!(at(2, 8, 7, 3, 8), "10000000");
    // the two-state path agrees
    let two2 = |w: u32, v: u64| Vec2::from_vec4(&Vec4::from_u64(w, v)).unwrap();
    let two = two2(8, 2).pow(&two2(32, 256), 8, Sign::Unsigned, Sign::Unsigned);
    assert_eq!(two.unwrap().to_string(), "00000000");
    // and so does the reference model
    let r = from(&Vec4::from_u64(8, 2)).pow(
        &from(&Vec4::from_u64(32, 256)),
        8,
        Sign::Unsigned,
        Sign::Unsigned,
    );
    assert_eq!(
        r.to_msb().iter().map(|b| b.as_char()).collect::<String>(),
        "00000000"
    );
}

/// A negative signed base keeps the in-range positions (IEEE 1364-2005 §5.2.1).
/// Values are written out by hand and checked against Icarus Verilog 13.0.
#[test]
fn negative_base_indexed_select_keeps_in_range_bits() {
    let v = Vec4::from_u64(8, 0b1010_1100);
    let base = |value: i64| Vec4::from_u64(8, value as u64 & 0xff);
    let sel = |value: i64, len: u32, up: bool| {
        v.part_select_indexed(&base(value), Sign::Signed, len, up)
            .to_string()
    };
    assert_eq!(sel(-1, 8, true), "0101100x");
    assert_eq!(sel(-3, 8, true), "01100xxx");
    assert_eq!(sel(-8, 8, true), "xxxxxxxx");
    assert_eq!(sel(-1, 8, false), "xxxxxxxx");
    // the same bits read as an unsigned base are a large positive index
    assert_eq!(
        v.part_select_indexed(&base(-1), Sign::Unsigned, 8, true)
            .to_string(),
        "xxxxxxxx"
    );
    // two-state path and the bit-at-a-time model agree
    let v2 = Vec2::from_vec4(&v).unwrap();
    let b2 = Vec2::from_vec4(&base(-1)).unwrap();
    assert_eq!(
        v2.part_select_indexed(&b2, Sign::Signed, 8, true)
            .to_string(),
        "01011000"
    );
    let r = Ref::from_msb(
        &v.to_string()
            .chars()
            .map(|c| if c == '1' { Bit::One } else { Bit::Zero })
            .collect::<Vec<_>>(),
    );
    let rb = from(&base(-1));
    assert_eq!(
        r.part_select_indexed(&rb, Sign::Signed, 8, true)
            .to_msb()
            .iter()
            .map(|b| b.as_char())
            .collect::<String>(),
        "0101100x"
    );
}

/// An unsigned all-ones base is `2^w - 1`, not `-1` (IEEE 1364-2005 §5.1.6, Table 5-6).
#[test]
fn unsigned_all_ones_base_with_negative_exponent_is_zero() {
    let base = Vec4::from_u64(8, 0xff);
    let exp = Vec4::from_u64(8, (-3i64) as u64 & 0xff);
    let at = |sign: Sign| base.pow(&exp, 8, sign, Sign::Signed).to_string();
    assert_eq!(at(Sign::Unsigned), "00000000");
    assert_eq!(at(Sign::Signed), "11111111");
    let b2 = Vec2::from_vec4(&base).unwrap();
    let e2 = Vec2::from_vec4(&exp).unwrap();
    assert_eq!(
        b2.pow(&e2, 8, Sign::Unsigned, Sign::Signed)
            .unwrap()
            .to_string(),
        "00000000"
    );
}

#[test]
fn descending_indexed_select_keeps_in_range_bits() {
    let v = Vec4::from_bits(&[
        Bit::One,
        Bit::Zero,
        Bit::One,
        Bit::Zero,
        Bit::One,
        Bit::One,
        Bit::Zero,
        Bit::Zero,
    ]); // 8'b1010_1100
    let b = Vec4::from_u64(3, 2);
    let s = Sign::Unsigned;
    // v[b -: 8]: bits 2..0 selected, the five positions below bit 0 read x
    assert_eq!(
        v.part_select_indexed(&b, s, 8, false).to_string(),
        "100xxxxx"
    );
    assert_eq!(
        v.part_select_indexed(&b, s, 8, true).to_string(),
        "xx101011"
    );
    // only reaching exactly bit 0 is fully in range
    assert_eq!(v.part_select_indexed(&b, s, 3, false).to_string(), "100");
    // the model and the two-state path agree
    let r = Ref::from_msb(
        &v.to_string()
            .chars()
            .map(|c| if c == '1' { Bit::One } else { Bit::Zero })
            .collect::<Vec<_>>(),
    );
    let rb = from(&Vec4::from_u64(3, 2));
    assert_eq!(
        r.part_select_indexed(&rb, s, 8, false)
            .to_msb()
            .iter()
            .map(|b| b.as_char())
            .collect::<String>(),
        "100xxxxx"
    );
    let v2 = Vec2::from_vec4(&Vec4::from_u64(8, 0b1010_1100)).unwrap();
    let b2 = Vec2::from_vec4(&Vec4::from_u64(3, 2)).unwrap();
    assert_eq!(
        v2.part_select_indexed(&b2, s, 8, false).to_string(),
        "10000000"
    );
}

/// An ascending select whose range runs past `u32::MAX` is still `len` bits
/// wide: every position is out of range and reads `x`, `0` on the two-state
/// plane (IEEE 1364-2005 §5.2.1).
#[test]
fn ascending_indexed_select_past_u32_max_keeps_full_width() {
    let v = Vec4::from_u64(8, 0b1010_1100);
    let v2 = Vec2::from_vec4(&v).unwrap();
    let r = Ref::from_msb(
        &v.to_string()
            .chars()
            .map(|c| if c == '1' { Bit::One } else { Bit::Zero })
            .collect::<Vec<_>>(),
    );
    let s = Sign::Unsigned;
    for base in [0xFFFFFFF8u64, 0xFFFFFFFD, 0xFFFFFFFF] {
        let b = Vec4::from_u64(32, base);
        let b2 = Vec2::from_vec4(&b).unwrap();
        let sel = v.part_select_indexed(&b, s, 8, true);
        assert_eq!(sel.width(), 8, "four-state width, base {base:#x}");
        assert_eq!(sel.to_string(), "xxxxxxxx", "four-state, base {base:#x}");
        let sel2 = v2.part_select_indexed(&b2, s, 8, true);
        assert_eq!(sel2.width(), 8, "two-state width, base {base:#x}");
        assert_eq!(sel2.to_string(), "00000000", "two-state, base {base:#x}");
        let got = r.part_select_indexed(&from(&b), s, 8, true);
        assert_eq!(got.width(), 8, "model width, base {base:#x}");
        assert_eq!(got.to_string(), "xxxxxxxx", "model, base {base:#x}");
    }
    let top = Vec4::from_u64(32, 0xFFFFFFFF);
    let top2 = Vec2::from_vec4(&top).unwrap();
    assert_eq!(
        v.part_select_indexed(&top, s, 8, false).to_string(),
        "xxxxxxxx"
    );
    assert_eq!(
        v2.part_select_indexed(&top2, s, 8, false).to_string(),
        "00000000"
    );
    let all_ones_128 = Vec4::from_bits(&[Bit::One; 128]);
    let all_ones_128_2 = Vec2::from_vec4(&all_ones_128).unwrap();
    assert_eq!(
        v.part_select_indexed(&all_ones_128, s, 8, true).to_string(),
        "xxxxxxxx"
    );
    assert_eq!(
        v2.part_select_indexed(&all_ones_128_2, s, 8, true)
            .to_string(),
        "00000000"
    );
    assert_eq!(
        r.part_select_indexed(&from(&all_ones_128), s, 8, true)
            .to_string(),
        "xxxxxxxx"
    );
}

#[test]
fn negation_of_an_unknown_operand_ignores_a_narrow_context() {
    // the x is above the 2-bit context, but the operand is never narrowed
    let a = Vec4::from_bits(&[Bit::X, Bit::One, Bit::Zero]);
    assert_eq!(a.neg(2, Sign::Unsigned).to_string(), "xx");
}
