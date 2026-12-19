//! Expression bit lengths and signedness.
//!
//! Verilog evaluates a context-determined expression at a width that may be
//! wider than its operands, extending the operands first (IEEE 1364-2005
//! §5.4). These helpers compute that width from the operands so the operators
//! in [`Vec4`](crate::Vec4) and [`Vec2`](crate::Vec2) can be called with the
//! right context.

/// Whether an expression's bits are read as two's complement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sign {
    /// Zero extension and unsigned comparison.
    #[default]
    Unsigned,
    /// Sign extension and signed comparison.
    Signed,
}

impl Sign {
    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(self, Sign::Signed)
    }
}

/// Width of `+ - * / % & | ^ ~^` applied to operands of the given widths.
#[must_use]
pub const fn binary(a: u32, b: u32) -> u32 {
    if a > b {
        a
    } else {
        b
    }
}

/// Self-determined width of `a ** b`: the base's width. The exponent is
/// self-determined. Both reference simulators use this width (Icarus Verilog
/// 13.0, Verilator 5.054); in an assignment context the base is extended to
/// the context width first, like any other context-determined operand.
#[must_use]
pub const fn power(base: u32) -> u32 {
    base
}

/// Width of a unary `+ - ~`.
#[must_use]
pub const fn unary(a: u32) -> u32 {
    a
}

/// Width of a shift: the left operand's width. The amount is self-determined.
#[must_use]
pub const fn shift(left: u32) -> u32 {
    left
}

/// Width of `== != === !== < <= > >= && ||` and of every reduction operator.
#[must_use]
pub const fn one_bit() -> u32 {
    1
}

/// Width of a conditional operator: the wider branch.
#[must_use]
pub const fn conditional(a: u32, b: u32) -> u32 {
    binary(a, b)
}

/// Width of a concatenation; `None` when it overflows a `u32`.
#[must_use]
pub fn concat(widths: &[u32]) -> Option<u32> {
    widths.iter().try_fold(0u32, |sum, w| sum.checked_add(*w))
}

/// Width of a replication; `None` when it overflows a `u32`.
#[must_use]
pub const fn replication(width: u32, count: u32) -> Option<u32> {
    width.checked_mul(count)
}

/// An expression is signed only when every operand is signed (IEEE 1364-2005
/// §5.5.1); one unsigned operand makes the whole expression unsigned.
///
/// Self-determined operands do not count: a shift's amount, a power's
/// exponent and a conditional's condition take no part in the signedness of
/// their expression. Pass only the context-determined operands.
#[must_use]
pub fn expression_sign(operands: impl IntoIterator<Item = Sign>) -> Sign {
    let mut operands = operands.into_iter().peekable();
    // No context-determined operand (every one is self-determined): nothing
    // makes the expression signed, so it is unsigned.
    if operands.peek().is_some() && operands.all(|s| s == Sign::Signed) {
        Sign::Signed
    } else {
        Sign::Unsigned
    }
}

#[cfg(test)]
mod tests {
    use super::{binary, concat, expression_sign, replication, Sign};

    #[test]
    fn rules() {
        assert_eq!(binary(4, 9), 9);
        assert_eq!(concat(&[4, 8, 1]), Some(13));
        assert_eq!(concat(&[u32::MAX, 1]), None);
        assert_eq!(replication(3, 0), Some(0));
        assert_eq!(expression_sign([Sign::Signed, Sign::Signed]), Sign::Signed);
        assert_eq!(
            expression_sign([Sign::Signed, Sign::Unsigned]),
            Sign::Unsigned
        );
    }
}
