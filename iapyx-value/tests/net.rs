//! Net types against expectations derived from the clauses of IEEE 1800-2017,
//! written out by hand. The comparison with Icarus Verilog is in
//! `differential.rs`.

use iapyx_value::{
    resolve, resolve_net, Charge, Drive, Driver, NetError, NetKind, Resolved, Strength, Vec4,
};

fn v(text: &str) -> Vec4 {
    Vec4::parse(text).unwrap()
}

/// Resolve drivers written as `(drive, value)` on a net as wide as `width`.
fn net(kind: NetKind<'_>, width: u32, drivers: &[(Drive, &str)]) -> Resolved {
    let values: Vec<Vec4> = drivers.iter().map(|d| v(d.1)).collect();
    let drivers: Vec<Driver<'_>> = drivers
        .iter()
        .zip(&values)
        .map(|(d, value)| Driver { drive: d.0, value })
        .collect();
    resolve_net(kind, width, &drivers).unwrap()
}

fn assert_net(r: &Resolved, value: &str, low: &[u8], high: &[u8]) {
    assert_eq!(r.value.to_string(), value);
    // Strengths are listed here as the value is written, most significant first.
    let msb_first = |s: &[u8]| s.iter().rev().copied().collect::<Vec<u8>>();
    assert_eq!(msb_first(&r.strength_low), low, "low of {value}");
    assert_eq!(msb_first(&r.strength_high), high, "high of {value}");
}

const WEAK: Drive = Drive::WEAK;
const PULL: Drive = Drive::PULL;
const STRONG: Drive = Drive::STRONG;
const SUPPLY: Drive = Drive::new(Strength::Supply, Strength::Supply);

const ALL_KINDS: [NetKind<'static>; 11] = [
    NetKind::Wire,
    NetKind::Tri,
    NetKind::Uwire,
    NetKind::Wand,
    NetKind::Triand,
    NetKind::Wor,
    NetKind::Trior,
    NetKind::Tri0,
    NetKind::Tri1,
    NetKind::Supply0,
    NetKind::Supply1,
];

#[test]
fn a_net_with_no_drivers_has_its_declared_width() {
    for kind in ALL_KINDS {
        let r = net(kind, 3, &[]);
        let (value, level) = match kind {
            NetKind::Tri0 => ("000", 5),
            NetKind::Tri1 => ("111", 5),
            NetKind::Supply0 => ("000", 7),
            NetKind::Supply1 => ("111", 7),
            _ => ("zzz", 0),
        };
        assert_net(&r, value, &[level; 3], &[level; 3]);
        assert_eq!(net(kind, 3, &[(STRONG, "zzz")]), r, "{kind:?} all z");
    }
}

#[test]
fn a_partially_driven_bus_keeps_the_other_bits_undriven() {
    let drivers = [(STRONG, "z1zz"), (STRONG, "0zzz")];
    assert_net(
        &net(NetKind::Wire, 4, &drivers),
        "01zz",
        &[6, 6, 0, 0],
        &[6, 6, 0, 0],
    );
    assert_net(
        &net(NetKind::Tri1, 4, &drivers),
        "0111",
        &[6, 6, 5, 5],
        &[6, 6, 5, 5],
    );
}

#[test]
fn a_width_that_is_not_the_nets_is_an_error() {
    let value = v("01");
    let drivers = [Driver {
        drive: STRONG,
        value: &value,
    }];
    assert_eq!(
        resolve_net(NetKind::Wire, 4, &drivers),
        Err(NetError::DriverWidth {
            index: 0,
            net: 4,
            found: 2
        })
    );
    let trireg = |held| NetKind::Trireg {
        charge: Charge::Medium,
        held,
    };
    assert_eq!(
        resolve_net(trireg(&value), 3, &[]),
        Err(NetError::HeldWidth { net: 3, found: 2 })
    );
    assert_eq!(
        resolve_net(trireg(&v("z1")), 2, &[]),
        Err(NetError::HeldHighImpedance { bit: 1 })
    );
}

#[test]
fn wire_tri_and_uwire_agree_with_plain_resolution() {
    let drives = [
        WEAK,
        STRONG,
        Drive::new(Strength::Weak, Strength::Strong),
        Drive::new(Strength::Supply, Strength::HighZ),
    ];
    let (a, b) = (v("00001111xxxxzzzz"), v("01xz01xz01xz01xz"));
    for first in drives {
        for second in drives {
            let drivers = [
                Driver {
                    drive: first,
                    value: &a,
                },
                Driver {
                    drive: second,
                    value: &b,
                },
            ];
            for kind in [NetKind::Wire, NetKind::Tri, NetKind::Uwire] {
                assert_eq!(resolve_net(kind, 16, &drivers).unwrap(), resolve(&drivers));
            }
        }
    }
}

/// Tables 6-3 and 6-4: every ordered pair of `0`, `1`, `x` and `z` at one
/// strength.
#[test]
fn wired_logic_follows_the_truth_tables() {
    let (a, b) = ("00001111xxxxzzzz", "01xz01xz01xz01xz");
    let and = "000001x10xxx01xz";
    let or = "01x01111x1xx01xz";
    let levels: Vec<u8> = (0..16).map(|i| if i == 15 { 0 } else { 6 }).collect();
    for (kind, want) in [
        (NetKind::Wand, and),
        (NetKind::Triand, and),
        (NetKind::Wor, or),
        (NetKind::Trior, or),
    ] {
        let r = net(kind, 16, &[(STRONG, a), (STRONG, b)]);
        assert_net(&r, want, &levels, &levels);
    }
}

/// §28.12.1: the stronger signal dominates; wired logic only settles a tie
/// (§28.12.4), and the strength is that of the combined signals.
#[test]
fn wired_logic_applies_only_between_equal_strengths() {
    for kind in [NetKind::Wand, NetKind::Wor] {
        assert_net(
            &net(kind, 1, &[(PULL, "0"), (STRONG, "1")]),
            "1",
            &[6],
            &[6],
        );
        assert_net(
            &net(kind, 1, &[(STRONG, "0"), (PULL, "1")]),
            "0",
            &[6],
            &[6],
        );
        assert_net(
            &net(kind, 1, &[(STRONG, "x"), (WEAK, "0")]),
            "x",
            &[6],
            &[6],
        );
        assert_net(&net(kind, 1, &[(WEAK, "1"), (WEAK, "1")]), "1", &[3], &[3]);
    }
}

/// An `x` whose two sides differ is a `0` at one level or a `1` at the other,
/// and each choice goes through the wired table (§28.12.4).
#[test]
fn wired_logic_with_asymmetric_x_strengths() {
    // (strong1, weak0): a weak 0 or a strong 1.
    let x = (Drive::new(Strength::Weak, Strength::Strong), "x");
    let and = |other| net(NetKind::Wand, 1, &[x, other]);
    let or = |other| net(NetKind::Wor, 1, &[x, other]);
    // strong 0: the weak 0 loses, the strong 1 ties: and gives 0, or gives x.
    assert_net(&and((STRONG, "0")), "0", &[6], &[6]);
    assert_net(&or((STRONG, "0")), "x", &[6], &[6]);
    // strong 1: a 1 whichever the x is.
    assert_net(&and((STRONG, "1")), "1", &[6], &[6]);
    assert_net(&or((STRONG, "1")), "1", &[6], &[6]);
    // weak 1: the weak 0 ties: and gives 0 or the strong 1, or gives 1.
    assert_net(&and((WEAK, "1")), "x", &[3], &[6]);
    assert_net(&or((WEAK, "1")), "1", &[3], &[6]);
    // weak 0: ties the weak 0, loses to the strong 1.
    assert_net(&and((WEAK, "0")), "x", &[3], &[6]);
    assert_net(&or((WEAK, "0")), "x", &[3], &[6]);
    // pull 0 beats the weak 0 and loses to the strong 1.
    assert_net(&and((PULL, "0")), "x", &[5], &[6]);
    // A side at highz can leave the net undriven, so the bit stays x.
    let l = (Drive::new(Strength::Weak, Strength::HighZ), "x");
    assert_net(&net(NetKind::Wand, 1, &[l]), "x", &[0], &[3]);
    assert_net(&net(NetKind::Wor, 1, &[l]), "x", &[0], &[3]);
}

#[test]
fn wired_logic_over_more_than_two_drivers_and_more_than_one_lane() {
    let zeros = "0".repeat(70);
    let ones = "1".repeat(70);
    let drivers = [(STRONG, &*ones), (STRONG, &*zeros), (STRONG, &*ones)];
    assert_eq!(net(NetKind::Wand, 70, &drivers).value.to_string(), zeros);
    assert_eq!(net(NetKind::Wor, 70, &drivers).value.to_string(), ones);
}

/// §6.6.5 and §28.15.1: an implicit pull driver that is always there.
#[test]
fn tri0_and_tri1_pull_with_strength_pull() {
    for (kind, own, other) in [(NetKind::Tri0, "0", "1"), (NetKind::Tri1, "1", "0")] {
        assert_net(&net(kind, 1, &[(STRONG, "z")]), own, &[5], &[5]);
        // Weaker: the pull stays.
        assert_net(&net(kind, 1, &[(WEAK, other)]), own, &[5], &[5]);
        // Equal and opposing.
        assert_net(&net(kind, 1, &[(PULL, other)]), "x", &[5], &[5]);
        // Stronger and opposing.
        assert_net(&net(kind, 1, &[(STRONG, other)]), other, &[6], &[6]);
    }
}

/// §6.6.6 and §28.15.3.
#[test]
fn supply_nets_drive_with_strength_supply() {
    for (kind, own, other) in [(NetKind::Supply0, "0", "1"), (NetKind::Supply1, "1", "0")] {
        assert_net(&net(kind, 1, &[(STRONG, "z")]), own, &[7], &[7]);
        assert_net(&net(kind, 1, &[(STRONG, other)]), own, &[7], &[7]);
        assert_net(&net(kind, 1, &[(STRONG, "x")]), own, &[7], &[7]);
        assert_net(&net(kind, 1, &[(SUPPLY, other)]), "x", &[7], &[7]);
        assert_net(&net(kind, 1, &[(SUPPLY, own)]), own, &[7], &[7]);
    }
}

/// Resolve a `trireg` as wide as `held`.
fn trireg(charge: Charge, held: &Vec4, drive: Drive, value: &str) -> Resolved {
    net(
        NetKind::Trireg { charge, held },
        held.width(),
        &[(drive, value)],
    )
}

/// §6.6.4, §6.7.1 (starts as `x`) and §28.15.2 (charge strengths).
#[test]
fn trireg_keeps_the_last_driven_value_as_charge() {
    for (charge, level) in [(Charge::Small, 1), (Charge::Medium, 2), (Charge::Large, 4)] {
        let initial = trireg(charge, &Vec4::unknown(1), STRONG, "z");
        assert_net(&initial, "x", &[level], &[level]);
        for first in ["0", "1", "x"] {
            let driven = trireg(charge, &initial.value, STRONG, first);
            assert_net(&driven, first, &[6], &[6]);
            let released = trireg(charge, &driven.value, STRONG, "z");
            assert_net(&released, first, &[level], &[level]);
            let again = trireg(charge, &released.value, STRONG, "z");
            assert_eq!(again, released);
            // A driver weaker than a large charge still drives the net.
            let other = if first == "1" { "0" } else { "1" };
            let redriven = trireg(charge, &released.value, WEAK, other);
            assert_net(&redriven, other, &[3], &[3]);
        }
    }
    assert_eq!(Charge::default(), Charge::Medium);
}

#[test]
fn trireg_bits_are_driven_or_hold_one_by_one() {
    let held = v("10x1");
    let r = trireg(Charge::Large, &held, PULL, "z1z0");
    assert_net(&r, "11x0", &[4, 5, 4, 5], &[4, 5, 4, 5]);
}

/// An `x` with a `highz` side may not drive at all: the bit is then what the
/// driver would put there or the charge.
#[test]
fn trireg_with_a_driver_that_may_not_drive() {
    let l = Drive::new(Strength::Weak, Strength::HighZ);
    let h = Drive::new(Strength::HighZ, Strength::Weak);
    let r = |held: &str, drive| trireg(Charge::Small, &v(held), drive, "x");
    assert_net(&r("0", l), "0", &[1], &[3]);
    assert_net(&r("1", l), "x", &[1], &[3]);
    assert_net(&r("x", l), "x", &[1], &[3]);
    assert_net(&r("1", h), "1", &[1], &[3]);
    assert_net(&r("0", h), "x", &[1], &[3]);
}
