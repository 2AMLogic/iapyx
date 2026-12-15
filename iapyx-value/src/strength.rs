//! Net resolution with strengths (IEEE 1364-2005 §7.10).
//!
//! A net with several drivers takes, on every bit, the value of the strongest
//! driver: the strongest `0` side against the strongest `1` side, the higher
//! strength wins, equal strengths give `x`, and no driver at all gives `z`.
//! Supply strength is simply the top of the scale, so a supply driver beats
//! every other driver and two supply drivers of opposite value give `x`.
//!
//! A driver's value and strength are kept apart because a driver can pull
//! with different strengths in the two directions (`(strong1, weak0)` in
//! Verilog): its 0 side strength applies while it drives `0` or `x`, its 1
//! side strength while it drives `1` or `x`, and `z` drives nothing. An `x`
//! from a driver with two different strengths is what the standard calls an
//! ambiguous strength (IEEE 1364-2005 §7.10.4).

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
    /// Per bit, the strength of the winning 0 side; 0 when that side does not drive.
    pub strength0: Vec<u8>,
    /// Per bit, the strength of the winning 1 side; 0 when that side does not drive.
    pub strength1: Vec<u8>,
}

/// Resolve the drivers of a net. The net is as wide as the widest driver; a
/// narrower driver leaves the remaining bits undriven. No drivers gives `z`.
#[must_use]
pub fn resolve(drivers: &[Driver<'_>]) -> Resolved {
    let width = drivers.iter().map(|d| d.value.width()).max().unwrap_or(0);
    let lanes = crate::vec4::lanes_for(width);
    let mut pull0 = vec![vec![0u64; lanes]; 8];
    let mut pull1 = vec![vec![0u64; lanes]; 8];
    for driver in drivers {
        let (a, b) = driver.value.planes();
        let (s0, s1) = (
            driver.drive.strength0.level() as usize,
            driver.drive.strength1.level() as usize,
        );
        for lane in 0..driver.value.lanes() {
            pull0[s0][lane] |= a[lane];
            pull1[s1][lane] |= b[lane];
        }
    }
    let mut zero_bits = vec![0u64; lanes];
    let mut one_bits = vec![0u64; lanes];
    let mut undecided = vec![u64::MAX; lanes];
    let mut strength0 = vec![0u8; width as usize];
    let mut strength1 = vec![0u8; width as usize];
    for level in (1..=7u8).rev() {
        let c0 = &pull0[level as usize];
        let c1 = &pull1[level as usize];
        for lane in 0..lanes {
            let open = undecided[lane];
            let both = c0[lane] & c1[lane] & open;
            let low = c0[lane] & !c1[lane] & open;
            let high = c1[lane] & !c0[lane] & open;
            zero_bits[lane] |= low | both;
            one_bits[lane] |= high | both;
            undecided[lane] &= !(c0[lane] | c1[lane]);
            for (bits, side) in [(c0[lane] & open, 0), (c1[lane] & open, 1)] {
                let mut rest = bits;
                while rest != 0 {
                    let bit = rest.trailing_zeros() as usize;
                    rest &= rest - 1;
                    let index = 64 * lane + bit;
                    if side == 0 {
                        strength0[index] = level;
                    } else {
                        strength1[index] = level;
                    }
                }
            }
        }
    }
    Resolved {
        value: Vec4::from_planes(width, &zero_bits, &one_bits),
        strength0,
        strength1,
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
        assert_eq!(one("0", Drive::SUPPLY0).strength0, vec![7]);
        assert_eq!(one("1", Drive::SUPPLY0).value.to_string(), "z");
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
        assert_eq!(r.strength0, vec![6]);
        assert_eq!(r.strength1, vec![0]);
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
        assert_eq!(supply_b.strength1, vec![7, 6]);
        let ambiguous = resolve(&[
            Driver {
                drive: Drive::new(Strength::Weak, Strength::Strong),
                value: &Vec4::unknown(1),
            },
            Driver {
                drive: Drive::new(Strength::Pull, Strength::Pull),
                value: &Vec4::zero(1),
            },
        ]);
        assert_eq!(ambiguous.value.to_string(), "1");
        assert_eq!(resolve(&[]).value.to_string(), "");
        assert_eq!(Strength::from_level(8), None);
        assert_eq!(Strength::Supply.as_str(), "supply");
    }
}
