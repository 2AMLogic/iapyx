//! Net resolution with strengths (IEEE 1364-2005 §7.10).
//!
//! A net with several drivers takes, on every bit, the value of the strongest
//! driver: the strongest `0` side against the strongest `1` side, the higher
//! strength wins, equal strengths give `x`, and no driver at all gives `z`
//! (§7.10.2, §7.10.3). Supply strength is simply the top of the scale, so a
//! supply driver beats every other driver and two supply drivers of opposite
//! value give `x`.
//!
//! A driver's value and strength are kept apart because a driver can pull
//! with different strengths in the two directions (`(strong1, weak0)` in
//! Verilog): its 0 side strength applies while it drives `0` or `x`, its 1
//! side while it drives `1` or `x`, and `z` drives nothing. An `x` from a
//! driver with two different strengths is what the standard calls an
//! ambiguous strength (§7.10.4): the driver is a `0` at its 0 side strength or
//! a `1` at its 1 side strength, and the strength of the result is then a
//! range of levels, not one. [`resolve`] tries both: the net takes a value
//! only when every choice gives the same one, and otherwise it is `x`; the
//! range is the weakest and the strongest level the choices resolve to. A
//! `pull0` driver against `(strong1, weak0)` driving `x` therefore gives `x`
//! (`56X` in the `%v` strength display), a `pull1` driver gives `1` at pull or
//! strong (`651`), and a `strong1` driver gives `1` at strong (`St1`). The
//! reading, with the clauses, is written out in this crate's README.

use alloc::vec;
use alloc::vec::Vec;

use crate::bit::Bit;
use crate::vec4::Vec4;

/// A strength level, ordered from high impedance (drives nothing) to supply.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Strength {
    /// Drives nothing: the strength of a `z`.
    HighZ = 0,
    /// The weakest charge strength of a capacitive network.
    Small = 1,
    /// The middle charge strength.
    Medium = 2,
    /// The strongest charge strength.
    Large = 4,
    /// A weak gate or resistor pull.
    Weak = 3,
    /// The strength of `pullup` and `pulldown`.
    Pull = 5,
    /// The default strength of gates and continuous assignments.
    Strong = 6,
    /// The strength of a `supply0` or `supply1` net.
    Supply = 7,
}

impl Strength {
    /// Every level from high impedance to supply.
    pub const ALL: [Strength; 8] = [
        Strength::HighZ,
        Strength::Small,
        Strength::Medium,
        Strength::Weak,
        Strength::Large,
        Strength::Pull,
        Strength::Strong,
        Strength::Supply,
    ];

    /// The numeric level, 0 for high impedance through 7 for supply.
    #[must_use]
    pub const fn level(self) -> u8 {
        self as u8
    }

    /// The level for a number 0 through 7.
    #[must_use]
    pub const fn from_level(level: u8) -> Option<Strength> {
        if level > 7 {
            return None;
        }
        Some(Strength::ALL[level as usize])
    }

    /// The keyword the language uses for the level.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Strength::HighZ => "highz",
            Strength::Small => "small",
            Strength::Medium => "medium",
            Strength::Large => "large",
            Strength::Weak => "weak",
            Strength::Pull => "pull",
            Strength::Strong => "strong",
            Strength::Supply => "supply",
        }
    }
}

/// The two-sided drive strength of one driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drive {
    /// The level it pulls with while its value is `0` or `x`.
    pub strength0: Strength,
    /// The level it pulls with while its value is `1` or `x`.
    pub strength1: Strength,
}

impl Drive {
    /// A `supply0` net.
    pub const SUPPLY0: Drive = Drive::new(Strength::Supply, Strength::HighZ);
    /// A `supply1` net.
    pub const SUPPLY1: Drive = Drive::new(Strength::HighZ, Strength::Supply);
    /// The default for gates and continuous assignments.
    pub const STRONG: Drive = Drive::new(Strength::Strong, Strength::Strong);
    /// `pullup` and `pulldown` primitives.
    pub const PULL: Drive = Drive::new(Strength::Pull, Strength::Pull);
    /// A weak pull on both sides.
    pub const WEAK: Drive = Drive::new(Strength::Weak, Strength::Weak);

    /// A drive with the given 0 side and 1 side strengths.
    #[must_use]
    pub const fn new(strength0: Strength, strength1: Strength) -> Drive {
        Drive {
            strength0,
            strength1,
        }
    }

    /// The levels this drive contributes to the two sides of the resolution
    /// for a bit of its value.
    #[must_use]
    pub const fn sides(self, bit: Bit) -> (Strength, Strength) {
        match bit {
            Bit::Zero => (self.strength0, Strength::HighZ),
            Bit::One => (Strength::HighZ, self.strength1),
            Bit::X => (self.strength0, self.strength1),
            Bit::Z => (Strength::HighZ, Strength::HighZ),
        }
    }
}

/// One driver of a net.
#[derive(Clone, Copy, Debug)]
pub struct Driver<'a> {
    /// How hard it drives.
    pub drive: Drive,
    /// What it drives.
    pub value: &'a Vec4,
}

/// The result of resolving a net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// The value every reader of the net sees.
    pub value: Vec4,
    /// Per bit, the weakest level the resolved value can have; 0 when the bit
    /// is `z`, or can be.
    pub strength_low: Vec<u8>,
    /// Per bit, the strongest level the resolved value can have; 0 when the
    /// bit is `z`.
    pub strength_high: Vec<u8>,
}

/// Resolve the drivers of a net. The net is as wide as the widest driver; a
/// narrower driver leaves the remaining bits undriven. No drivers gives `z`.
///
/// A bit is `1` when its strongest decided `1` driver outpulls every decided
/// `0` driver and the 0 side of every `x`, `0` when its strongest decided `0`
/// driver outpulls every decided `1` driver and the 1 side of every `x`, and
/// `x` otherwise (IEEE 1364-2005 §7.10.3, §7.10.4). The two bounds of its
/// strength are the weakest and the strongest level the drivers' possible
/// values resolve to; they are equal unless an `x` driver has two different
/// side strengths.
#[must_use]
pub fn resolve(drivers: &[Driver<'_>]) -> Resolved {
    let width = drivers.iter().map(|d| d.value.width()).max().unwrap_or(0);
    let lanes = crate::vec4::lanes_for(width);
    // Per level, the bits pulled by a decided 0 or 1, by the 0 side or the 1
    // side of an x, and by an x whose weaker side reaches that level.
    let mut pull0 = vec![vec![0u64; lanes]; 8];
    let mut pull1 = vec![vec![0u64; lanes]; 8];
    let mut side0 = vec![vec![0u64; lanes]; 8];
    let mut side1 = vec![vec![0u64; lanes]; 8];
    let mut weaker = vec![vec![0u64; lanes]; 8];
    for driver in drivers {
        let (a, b) = driver.value.planes();
        let s0 = driver.drive.strength0.level() as usize;
        let s1 = driver.drive.strength1.level() as usize;
        for lane in 0..driver.value.lanes() {
            let x = a[lane] & b[lane];
            pull0[s0][lane] |= a[lane] & !b[lane];
            pull1[s1][lane] |= b[lane] & !a[lane];
            side0[s0][lane] |= x;
            side1[s1][lane] |= x;
            weaker[s0.min(s1)][lane] |= x;
        }
    }
    // Scanning down from supply, `seen` holds the bits pulled at the current
    // level or above and `top` the highest level reached, for each of the
    // five pulls. A pull first seen at a level is beaten by a decided pull
    // of the other value only when that one is above the level.
    let mut seen = vec![vec![0u64; lanes]; 5];
    let mut top = vec![vec![0u8; width as usize]; 5];
    let mut one_over_0 = vec![0u64; lanes];
    let mut one_over_side = vec![0u64; lanes];
    let mut zero_over_1 = vec![0u64; lanes];
    let mut zero_over_side = vec![0u64; lanes];
    for level in (1..=7u8).rev() {
        let l = level as usize;
        let level_pulls = [&pull0[l], &pull1[l], &side0[l], &side1[l], &weaker[l]];
        for lane in 0..lanes {
            let mut fresh = [0u64; 5];
            for k in 0..5 {
                fresh[k] = level_pulls[k][lane] & !seen[k][lane];
                seen[k][lane] |= fresh[k];
                let mut rest = fresh[k];
                while rest != 0 {
                    let bit = rest.trailing_zeros() as usize;
                    rest &= rest - 1;
                    top[k][64 * lane + bit] = level;
                }
            }
            let above_0 = seen[0][lane] & !fresh[0];
            let above_1 = seen[1][lane] & !fresh[1];
            one_over_0[lane] |= fresh[0] & above_1;
            one_over_side[lane] |= fresh[2] & above_1;
            zero_over_1[lane] |= fresh[1] & above_0;
            zero_over_side[lane] |= fresh[3] & above_0;
        }
    }
    let mut one_bits = vec![0u64; lanes];
    let mut zero_bits = vec![0u64; lanes];
    for lane in 0..lanes {
        let any0 = seen[0][lane];
        let any1 = seen[1][lane];
        let side_any0 = seen[2][lane];
        let side_any1 = seen[3][lane];
        let one = (one_over_0[lane] | !any0 & any1) & (one_over_side[lane] | !side_any0 & any1);
        let zero = (zero_over_1[lane] | !any1 & any0) & (zero_over_side[lane] | !side_any1 & any0);
        let undecided = (any0 | any1 | side_any0 | side_any1) & !(one | zero);
        one_bits[lane] = one | undecided;
        zero_bits[lane] = zero | undecided;
    }
    let mut strength_low = vec![0u8; width as usize];
    let mut strength_high = vec![0u8; width as usize];
    for lane in 0..lanes {
        let mut rest = seen[0][lane] | seen[1][lane] | seen[2][lane] | seen[3][lane];
        while rest != 0 {
            let bit = rest.trailing_zeros() as usize;
            rest &= rest - 1;
            let i = 64 * lane + bit;
            let (k0, k1, p, q, m) = (top[0][i], top[1][i], top[2][i], top[3][i], top[4][i]);
            let on = 1u64 << bit;
            let (low, high) = if one_bits[lane] & on != 0 && zero_bits[lane] & on == 0 {
                (k1, k1.max(q))
            } else if zero_bits[lane] & on != 0 && one_bits[lane] & on == 0 {
                (k0, k0.max(p))
            } else {
                (k0.max(k1).max(m), k0.max(k1).max(p).max(q))
            };
            strength_low[i] = low;
            strength_high[i] = high;
        }
    }
    Resolved {
        value: Vec4::from_planes(width, &zero_bits, &one_bits),
        strength_low,
        strength_high,
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve, Drive, Driver, Resolved, Strength};
    use crate::Vec4;
    use alloc::string::ToString;
    use alloc::vec;

    fn one(value: &str, drive: Drive) -> Resolved {
        resolve(&[Driver {
            drive,
            value: &Vec4::parse(value).unwrap(),
        }])
    }

    #[test]
    fn single_driver_keeps_value() {
        for s in ["0", "1", "x", "z", "1x0z"] {
            assert_eq!(one(s, Drive::STRONG).value.to_string(), s);
        }
        let supply0 = one("0", Drive::SUPPLY0);
        assert_eq!(
            (supply0.strength_low, supply0.strength_high),
            (vec![7], vec![7])
        );
        assert_eq!(one("1", Drive::SUPPLY0).value.to_string(), "z");
        let z = one("z", Drive::SUPPLY0);
        assert_eq!(
            (z.strength_low.clone(), z.strength_high.clone()),
            (vec![0], vec![0])
        );
    }

    #[test]
    fn levels_follow_the_standards_table() {
        // IEEE 1364-2005 §7.10-7.11: supply 7, strong 6, pull 5, large 4,
        // weak 3, medium 2, small 1, highz 0. Written out, not read back
        // through `from_level`.
        let table = [
            (Strength::Supply, 7),
            (Strength::Strong, 6),
            (Strength::Pull, 5),
            (Strength::Large, 4),
            (Strength::Weak, 3),
            (Strength::Medium, 2),
            (Strength::Small, 1),
            (Strength::HighZ, 0),
        ];
        for (strength, level) in table {
            assert_eq!(strength.level(), level, "{}", strength.as_str());
            assert_eq!(Strength::from_level(level), Some(strength));
        }
        assert!(Strength::Large > Strength::Weak);
        let (zero, one) = (Vec4::parse("0").unwrap(), Vec4::parse("1").unwrap());
        let r = resolve(&[
            Driver {
                drive: Drive::new(Strength::Large, Strength::Large),
                value: &zero,
            },
            Driver {
                drive: Drive::WEAK,
                value: &one,
            },
        ]);
        assert_eq!(r.value.to_string(), "0");
    }

    #[test]
    fn reported_strength_is_the_winning_one() {
        let zero = Vec4::parse("0").unwrap();
        let r = resolve(&[
            Driver {
                drive: Drive::STRONG,
                value: &zero,
            },
            Driver {
                drive: Drive::WEAK,
                value: &zero,
            },
        ]);
        assert_eq!(r.value.to_string(), "0");
        assert_eq!(r.strength_low, vec![6]);
        assert_eq!(r.strength_high, vec![6]);
    }

    #[test]
    fn strongest_wins_and_ties_give_x() {
        let (a, b) = (Vec4::parse("10").unwrap(), Vec4::parse("01").unwrap());
        let tie = resolve(&[
            Driver {
                drive: Drive::STRONG,
                value: &a,
            },
            Driver {
                drive: Drive::STRONG,
                value: &b,
            },
        ]);
        assert_eq!(tie.value.to_string(), "xx");
        assert_eq!(tie.strength_low, vec![6, 6]);
        assert_eq!(tie.strength_high, vec![6, 6]);
        let weak_b = resolve(&[
            Driver {
                drive: Drive::STRONG,
                value: &a,
            },
            Driver {
                drive: Drive::WEAK,
                value: &b,
            },
        ]);
        assert_eq!(weak_b.value.to_string(), "10");
        let supply_b = resolve(&[
            Driver {
                drive: Drive::STRONG,
                value: &a,
            },
            Driver {
                drive: Drive::SUPPLY1,
                value: &b,
            },
        ]);
        assert_eq!(supply_b.value.to_string(), "11");
        assert_eq!(supply_b.strength_high, vec![7, 6]);
        assert_eq!(resolve(&[]).value.to_string(), "");
        assert_eq!(Strength::from_level(8), None);
        assert_eq!(Strength::Supply.as_str(), "supply");
    }

    /// Values and ranges written out by hand and checked against Icarus
    /// Verilog 13.0: `(strong1, weak0)` driving `x` is a `0` at weak or a `1`
    /// at strong (IEEE 1364-2005 §7.10.4), so the net follows whichever the
    /// other driver leaves open.
    #[test]
    fn ambiguous_strength_tries_both_sides() {
        let (x, zero, one) = (Vec4::unknown(1), Vec4::zero(1), Vec4::ones(1));
        let ambiguous = |drive: Drive, value: &Vec4| {
            let r = resolve(&[
                Driver {
                    drive: Drive::new(Strength::Weak, Strength::Strong),
                    value: &x,
                },
                Driver { drive, value },
            ]);
            (r.value.to_string(), r.strength_low[0], r.strength_high[0])
        };
        // pull0 outpulls the weak 0 side but not the strong 1 side: x, 56X
        assert_eq!(
            ambiguous(Drive::new(Strength::Pull, Strength::Pull), &zero),
            ("x".to_string(), 5, 6)
        );
        // pull1 leaves only a 1, at pull or strong: 651
        assert_eq!(
            ambiguous(Drive::new(Strength::Pull, Strength::Pull), &one),
            ("1".to_string(), 5, 6)
        );
        // weak0 ties the weak 0 side: x, 36X
        assert_eq!(ambiguous(Drive::WEAK, &zero), ("x".to_string(), 3, 6));
        // strong0 meets the strong 1 side: x at strong
        assert_eq!(ambiguous(Drive::STRONG, &zero), ("x".to_string(), 6, 6));
        // strong1 outpulls the weak 0 side: 1 at strong
        assert_eq!(ambiguous(Drive::STRONG, &one), ("1".to_string(), 6, 6));
        // Two ambiguous drivers whose weak sides can meet: x from weak to strong
        let both = resolve(&[
            Driver {
                drive: Drive::new(Strength::Weak, Strength::Strong),
                value: &x,
            },
            Driver {
                drive: Drive::new(Strength::Strong, Strength::Weak),
                value: &x,
            },
        ]);
        assert_eq!(both.value.to_string(), "x");
        assert_eq!((both.strength_low[0], both.strength_high[0]), (3, 6));
        // An x on a highz side is the value or z: x from highz to the strength
        let highz = resolve(&[Driver {
            drive: Drive::new(Strength::Weak, Strength::HighZ),
            value: &x,
        }]);
        assert_eq!(highz.value.to_string(), "x");
        assert_eq!((highz.strength_low[0], highz.strength_high[0]), (0, 3));
    }

    /// Three drivers, written out by hand: a weak 0 from the first with the
    /// third's pull 0 ties the second's pull 1, so the net can be `x` at pull
    /// (IEEE 1364-2005 §7.10.3), whatever order the drivers come in. Icarus
    /// Verilog 13.0 gives `1` for one source order of these drivers and `x`
    /// for the other; see the crate README.
    #[test]
    fn three_ambiguous_drivers_do_not_depend_on_order() {
        let (x, zero, one) = (Vec4::unknown(1), Vec4::zero(1), Vec4::ones(1));
        let mut drivers = [
            Driver {
                drive: Drive::new(Strength::Weak, Strength::Supply),
                value: &x,
            },
            Driver {
                drive: Drive::PULL,
                value: &one,
            },
            Driver {
                drive: Drive::new(Strength::Pull, Strength::HighZ),
                value: &zero,
            },
        ];
        for _ in 0..3 {
            let r = resolve(&drivers);
            assert_eq!(r.value.to_string(), "x");
            assert_eq!((r.strength_low[0], r.strength_high[0]), (5, 7));
            drivers.rotate_left(1);
        }
    }
}
