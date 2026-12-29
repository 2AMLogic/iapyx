//! Resolution of a net under its declared net type (IEEE 1800-2017 §6.6,
//! §28.12).
//!
//! [`resolve_net`] adds what the net type says to the plain strength
//! resolution of [`resolve`]: wired logic, the implicit pulls of `tri0` and
//! `tri1`, the supply drivers of `supply0` and `supply1`, and the charge a
//! `trireg` holds. It is a pure function of the drivers and, for a `trireg`,
//! of the value the net held before; it knows nothing of time, so charge
//! decay, switch networks and charge sharing are outside it. The rules, with
//! their clauses, are written out in `docs/net-resolution.md`.

use alloc::vec::Vec;
use core::fmt;

use crate::bit::Bit;
use crate::strength::{resolve, Drive, Driver, Resolved, Strength};
use crate::vec4::Vec4;

/// The size of the capacitor of a `trireg` net. A declaration that names none
/// is [`Charge::Medium`] (§6.3.2.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Charge {
    /// `trireg (small)`
    Small,
    /// `trireg (medium)`
    #[default]
    Medium,
    /// `trireg (large)`
    Large,
}

impl Charge {
    /// The strength level a stored value has.
    #[must_use]
    pub const fn strength(self) -> Strength {
        match self {
            Charge::Small => Strength::Small,
            Charge::Medium => Strength::Medium,
            Charge::Large => Strength::Large,
        }
    }
}

/// The net type a net is resolved under, with the state the type needs.
#[derive(Clone, Copy, Debug)]
pub enum NetKind<'a> {
    /// `wire`
    Wire,
    /// `tri`, the same as `wire`.
    Tri,
    /// `uwire`, resolved as `wire`. The **caller** must enforce that no bit
    /// is connected to more than one driver (§6.6.2): a driver that drives
    /// `z` and one that is not connected to a bit look the same here.
    Uwire,
    /// `wand`
    Wand,
    /// `triand`, the same as `wand`.
    Triand,
    /// `wor`
    Wor,
    /// `trior`, the same as `wor`.
    Trior,
    /// `tri0`: a `pull0` driver is always present.
    Tri0,
    /// `tri1`: a `pull1` driver is always present.
    Tri1,
    /// `supply0`: a `supply0` driver is always present.
    Supply0,
    /// `supply1`: a `supply1` driver is always present.
    Supply1,
    /// `trireg`: keeps the last driven value while nothing drives it.
    Trireg {
        /// The declared charge strength.
        charge: Charge,
        /// The value the net had before this resolution, as wide as the net
        /// and free of `z`. Pass [`Vec4::unknown`] before the first one
        /// (§6.7.1) and the previous [`Resolved::value`] afterwards.
        held: &'a Vec4,
    },
}

/// Why a net could not be resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetError {
    /// A driver is not as wide as the net.
    DriverWidth {
        /// The position of the driver in the list.
        index: usize,
        /// The width of the net.
        net: u32,
        /// The width of the driver's value.
        found: u32,
    },
    /// The held value of a `trireg` is not as wide as the net.
    HeldWidth {
        /// The width of the net.
        net: u32,
        /// The width of the held value.
        found: u32,
    },
    /// The held value of a `trireg` has a `z` bit, which is no stored charge.
    HeldHighImpedance {
        /// The lowest such bit.
        bit: u32,
    },
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::DriverWidth { index, net, found } => {
                write!(f, "driver {index} is {found} bits wide on a {net}-bit net")
            }
            NetError::HeldWidth { net, found } => {
                write!(f, "the held value is {found} bits wide on a {net}-bit net")
            }
            NetError::HeldHighImpedance { bit } => {
                write!(f, "bit {bit} of the held value of a trireg is z")
            }
        }
    }
}

impl core::error::Error for NetError {}

/// Resolve a net of `width` bits under its net type.
///
/// The result is always `width` bits wide, with no drivers too. Every driver
/// must be exactly `width` bits; a driver of only part of a bus is written
/// with `z` in the other bits.
///
/// # Errors
///
/// [`NetError`] when a driver or the held value of a `trireg` has the wrong
/// width, or the held value has a `z` bit.
pub fn resolve_net(
    kind: NetKind<'_>,
    width: u32,
    drivers: &[Driver<'_>],
) -> Result<Resolved, NetError> {
    for (index, driver) in drivers.iter().enumerate() {
        let found = driver.value.width();
        if found != width {
            return Err(NetError::DriverWidth {
                index,
                net: width,
                found,
            });
        }
    }
    if let NetKind::Trireg { held, .. } = kind {
        let found = held.width();
        if found != width {
            return Err(NetError::HeldWidth { net: width, found });
        }
        if let Some(bit) = (0..width).find(|&i| held.bit(i) == Bit::Z) {
            return Err(NetError::HeldHighImpedance { bit });
        }
    }

    // The driver the net type itself adds. A `z` one drives nothing and only
    // gives a net with no drivers its width.
    let (drive, value) = match kind {
        NetKind::Tri0 => (Drive::PULL, Vec4::zero(width)),
        NetKind::Tri1 => (Drive::PULL, Vec4::ones(width)),
        NetKind::Supply0 => (Drive::SUPPLY0, Vec4::zero(width)),
        NetKind::Supply1 => (Drive::SUPPLY1, Vec4::ones(width)),
        _ => (Drive::STRONG, Vec4::high_impedance(width)),
    };
    let mut all = Vec::with_capacity(drivers.len() + 1);
    all.extend_from_slice(drivers);
    all.push(Driver {
        drive,
        value: &value,
    });
    let mut resolved = resolve(&all);

    match kind {
        NetKind::Wand | NetKind::Triand => wired(&mut resolved, drivers, Bit::Zero),
        NetKind::Wor | NetKind::Trior => wired(&mut resolved, drivers, Bit::One),
        NetKind::Trireg { charge, held } => store(&mut resolved, drivers, charge, held),
        _ => {}
    }
    Ok(resolved)
}

/// Apply wired logic (§28.12.4) to the bits plain resolution left `x`.
/// `controlling` is the value that wins a tie in strength: `0` for wired and,
/// `1` for wired or. The strength of a wired net is that of a `wire`, so only
/// the value changes.
///
/// As in [`resolve`], an `x` driver stands for a `0` at its 0 side strength or
/// a `1` at its 1 side strength, and the bit takes a value only when every
/// choice gives it.
fn wired(resolved: &mut Resolved, drivers: &[Driver<'_>], controlling: Bit) {
    for i in 0..resolved.value.width() {
        // A bit that can also be `z` stays `x`.
        if resolved.value.bit(i) != Bit::X || resolved.strength_low[i as usize] == 0 {
            continue;
        }
        // Per value (0, 1): the strongest decided driver, and the strongest
        // that can drive it.
        let mut decided = [Strength::HighZ; 2];
        let mut possible = [Strength::HighZ; 2];
        for driver in drivers {
            let bit = driver.value.bit(i);
            let (s0, s1) = driver.drive.sides(bit);
            possible = [possible[0].max(s0), possible[1].max(s1)];
            if bit != Bit::X {
                decided = [decided[0].max(s0), decided[1].max(s1)];
            }
        }
        let (win, lose) = if controlling == Bit::Zero {
            (0, 1)
        } else {
            (1, 0)
        };
        let can_win = possible[win] > Strength::HighZ && possible[win] >= decided[lose];
        let can_lose = possible[lose] > decided[win];
        if can_win != can_lose {
            let value = if can_win { win } else { lose };
            resolved
                .value
                .set_bit(i, if value == 0 { Bit::Zero } else { Bit::One });
        }
    }
}

/// Apply the charge of a `trireg` (§6.6.4) to the bits nothing drives, or may
/// not drive.
fn store(resolved: &mut Resolved, drivers: &[Driver<'_>], charge: Charge, held: &Vec4) {
    let level = charge.strength().level();
    for i in 0..resolved.value.width() {
        let at = i as usize;
        // A nonzero low bound: something drives the bit for certain.
        if resolved.strength_low[at] != 0 {
            continue;
        }
        let stored = held.bit(i);
        if resolved.strength_high[at] == 0 {
            resolved.value.set_bit(i, stored);
            resolved.strength_low[at] = level;
            resolved.strength_high[at] = level;
            continue;
        }
        // Only `x` drivers with a highz side are left: the bit is either
        // driven by some of them or holds its charge.
        let mut low = level;
        let (mut can0, mut can1) = (false, false);
        for driver in drivers {
            let (s0, s1) = driver.drive.sides(driver.value.bit(i));
            for side in [s0, s1] {
                if side != Strength::HighZ {
                    low = low.min(side.level());
                }
            }
            can0 |= s0 != Strength::HighZ;
            can1 |= s1 != Strength::HighZ;
        }
        let unchanged = (stored == Bit::Zero && !can1) || (stored == Bit::One && !can0);
        resolved
            .value
            .set_bit(i, if unchanged { stored } else { Bit::X });
        resolved.strength_low[at] = low;
        resolved.strength_high[at] = resolved.strength_high[at].max(level);
    }
}
