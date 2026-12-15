//! The single four-state logic value.

use core::fmt;
use core::fmt::Write;

/// One bit of four-state logic: `0`, `1`, `x` (unknown) or `z` (high impedance).
///
/// The value set is the one IEEE 1364-2005 clause 3 and IEEE 1800-2017 clause 6
/// define for nets and variables.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bit {
    /// Logic zero.
    Zero,
    /// Logic one.
    One,
    /// Unknown: the bit may be zero or one.
    X,
    /// High impedance: nothing drives the bit.
    Z,
}

impl Bit {
    /// All four values, in the order `0 1 x z`.
    pub const ALL: [Bit; 4] = [Bit::Zero, Bit::One, Bit::X, Bit::Z];

    /// Rebuild a bit from its planes: `a` set means "0 or x", `b` set means "1 or x".
    #[must_use]
    pub const fn from_planes(a: bool, b: bool) -> Bit {
        match (a, b) {
            (true, false) => Bit::Zero,
            (false, true) => Bit::One,
            (true, true) => Bit::X,
            (false, false) => Bit::Z,
        }
    }

    /// The two planes of this bit: ("0 or x", "1 or x").
    #[must_use]
    pub const fn planes(self) -> (bool, bool) {
        match self {
            Bit::Zero => (true, false),
            Bit::One => (false, true),
            Bit::X => (true, true),
            Bit::Z => (false, false),
        }
    }

    /// `true` for `Zero` and `One`.
    #[must_use]
    pub const fn is_known(self) -> bool {
        matches!(self, Bit::Zero | Bit::One)
    }

    /// `true` for `X` and `Z`.
    #[must_use]
    pub const fn is_unknown(self) -> bool {
        matches!(self, Bit::X | Bit::Z)
    }

    /// The character Verilog prints for this value: `0`, `1`, `x` or `z`.
    #[must_use]
    pub const fn as_char(self) -> char {
        match self {
            Bit::Zero => '0',
            Bit::One => '1',
            Bit::X => 'x',
            Bit::Z => 'z',
        }
    }

    /// Parse one character of a Verilog literal: `0`, `1`, `x`/`X`, `z`/`Z`/`?`.
    #[must_use]
    pub const fn from_char(c: char) -> Option<Bit> {
        match c {
            '0' => Some(Bit::Zero),
            '1' => Some(Bit::One),
            'x' | 'X' => Some(Bit::X),
            'z' | 'Z' | '?' => Some(Bit::Z),
            _ => None,
        }
    }

    /// `Some(false)` for zero, `Some(true)` for one, `None` for `X` and `Z`.
    #[must_use]
    pub const fn as_bool(self) -> Option<bool> {
        match self {
            Bit::Zero => Some(false),
            Bit::One => Some(true),
            _ => None,
        }
    }

    /// The known bit for a boolean.
    #[must_use]
    pub const fn from_bool(value: bool) -> Bit {
        if value {
            Bit::One
        } else {
            Bit::Zero
        }
    }
}

impl fmt::Display for Bit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_char(self.as_char())
    }
}

#[cfg(test)]
mod tests {
    use super::Bit;

    #[test]
    fn planes_round_trip() {
        for bit in Bit::ALL {
            let (a, b) = bit.planes();
            assert_eq!(Bit::from_planes(a, b), bit);
            assert_eq!(Bit::from_char(bit.as_char()), Some(bit));
            assert_eq!(bit.is_known(), !bit.is_unknown());
        }
        assert_eq!(Bit::from_char('?'), Some(Bit::Z));
        assert_eq!(Bit::from_char('2'), None);
    }
}
