//! Number literals: the lexical conventions of IEEE 1364-2005 §2.5, and
//! the unbased literals of IEEE 1800-2017 §5.7. A string literal is read by
//! [`iapyx_syntax::string`], the one reader of its escapes.

pub(crate) mod digits;

use iapyx_value::{Bit, Sign, Vec4};

/// The widest vector a constant may have: 2^20 bits. The standards set no
/// limit; a tool does, and a wider one is reported rather than allocated.
pub const MAX_WIDTH: u32 = 1 << 20;

/// A number literal read: its bits, its width and its signedness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Literal {
    pub value: Vec4,
    pub width: u32,
    pub sign: Sign,
}

/// Why a number literal cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiteralError {
    /// A size of zero.
    ZeroSize,
    /// A size over [`MAX_WIDTH`].
    TooWide(u32),
    /// A digit that is not one of the base.
    BadDigit,
    /// A decimal number that does not fit in 128 bits.
    TooLarge,
}

impl LiteralError {
    pub fn message(&self) -> String {
        match self {
            LiteralError::ZeroSize => "a number may not be zero bits wide".to_owned(),
            LiteralError::TooWide(width) => {
                format!("a number may not be {width} bits wide: the widest is {MAX_WIDTH}")
            }
            LiteralError::BadDigit => "a digit is not one of the number's base".to_owned(),
            LiteralError::TooLarge => "the number is too large".to_owned(),
        }
    }
}

/// A based number `'h7F`, `8'sd15`, `4'b1x0?`: `size` is `None` when none is
/// written. An unsized number is at least 32 bits and as wide as its digits
/// need; a sized one is padded on the left, with zeros, or with `x` or `z`
/// when its leftmost digit is, and truncated on the left when it has more
/// digits than the size holds (IEEE 1364-2005 §2.5.1).
pub fn based(
    size: Option<u32>,
    base: u32,
    signed: bool,
    digits: &str,
) -> Result<Literal, LiteralError> {
    if let Some(0) = size {
        return Err(LiteralError::ZeroSize);
    }
    if let Some(width) = size.filter(|width| *width > MAX_WIDTH) {
        return Err(LiteralError::TooWide(width));
    }
    let sign = if signed { Sign::Signed } else { Sign::Unsigned };
    if !matches!(base, 2 | 8 | 10 | 16) || digits.trim_matches('_').is_empty() {
        return Err(LiteralError::BadDigit);
    }
    let mut invalid = false;
    let bits = digits::based(digits, base, u128::BITS, |_| invalid = true);
    if invalid {
        return Err(LiteralError::BadDigit);
    }
    let needed = u32::try_from(bits.len()).unwrap_or(u32::MAX);
    let width = if base == 10 {
        // Typing accepts decimal magnitudes through 128 bits. A decimal x or
        // z is valid only when every digit denotes that same unknown value.
        if needed > u128::BITS {
            return Err(LiteralError::TooLarge);
        }
        let first = bits[0];
        if !first.is_known()
            && !digits
                .chars()
                .all(|ch| ch == '_' || Bit::from_char(ch) == Some(first))
        {
            return Err(LiteralError::BadDigit);
        }
        size.unwrap_or(32)
    } else {
        size.unwrap_or(needed.max(32))
    };
    if width > MAX_WIDTH {
        return Err(LiteralError::TooWide(width));
    }
    Ok(Literal {
        value: digits::fit(&bits, width),
        width,
        sign,
    })
}

/// A decimal integer such as `5` or `1_000`: 32 bits and signed, whatever
/// its value, so a larger one keeps its low 32 bits (IEEE 1364-2005
/// §2.5.1; IEEE 1800-2017 §5.7.1).
pub fn decimal(text: &str) -> Result<Literal, LiteralError> {
    let bits = digits::decimal(text, u128::BITS).map_err(|_| LiteralError::TooLarge)?;
    if bits.len() > u128::BITS as usize || text.trim_matches('_').is_empty() {
        return Err(LiteralError::TooLarge);
    }
    Ok(Literal {
        value: digits::fit(&bits, 32),
        width: 32,
        sign: Sign::Signed,
    })
}

/// A decimal integer as elaboration reads it: signed, 32 bits at least, and
/// as wide as its value needs plus a clear sign bit, so a larger one keeps its
/// value. Icarus Verilog 13.0 and Verilator 5.054 both select the first arm of
/// `4294967296 ? 1 : 2` (IEEE 1364-2005 §5.4.1 leaves the width of an
/// unsized constant larger than 32 bits to the tool; #513 settles the
/// literal's own width).
pub fn decimal_keeping_value(text: &str) -> Result<Literal, LiteralError> {
    let bits = digits::decimal(text, u128::BITS).map_err(|_| LiteralError::TooLarge)?;
    if bits.len() > u128::BITS as usize || text.trim_matches('_').is_empty() {
        return Err(LiteralError::TooLarge);
    }
    let width = (u32::try_from(bits.len()).unwrap_or(u32::MAX) + 1).max(32);
    Ok(Literal {
        value: digits::fit(&bits, width),
        width,
        sign: Sign::Signed,
    })
}

/// A real such as `1.5`, `2e10` or `3.5E-3`.
pub fn real(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use iapyx_value::Sign;

    use super::{based, decimal, real, LiteralError, MAX_WIDTH};

    #[test]
    fn based_numbers_take_their_size_and_pad_or_truncate() {
        let hex = based(Some(8), 16, false, "7F").unwrap();
        assert_eq!(hex.value.to_string(), "01111111");
        assert_eq!(hex.width, 8);
        assert_eq!(hex.sign, Sign::Unsigned);
        assert_eq!(
            based(Some(8), 16, true, "FF").unwrap().value.to_string(),
            "11111111"
        );
        assert_eq!(based(Some(8), 16, true, "FF").unwrap().sign, Sign::Signed);
        assert_eq!(
            based(Some(4), 2, false, "1x0?").unwrap().value.to_string(),
            "1x0z"
        );
        assert_eq!(
            based(Some(16), 16, false, "F").unwrap().value.to_string(),
            "0000000000001111"
        );
        assert_eq!(
            based(Some(8), 2, false, "x").unwrap().value.to_string(),
            "xxxxxxxx"
        );
        assert_eq!(
            based(Some(8), 2, false, "z").unwrap().value.to_string(),
            "zzzzzzzz"
        );
        assert_eq!(
            based(Some(4), 2, false, "1").unwrap().value.to_string(),
            "0001"
        );
        assert_eq!(
            based(Some(8), 16, false, "1FF").unwrap().value.to_string(),
            "11111111"
        );
        assert_eq!(
            based(Some(8), 2, false, "0000_1000")
                .unwrap()
                .value
                .to_string(),
            "00001000"
        );
        assert_eq!(
            based(Some(12), 8, false, "777").unwrap().value.to_string(),
            "000111111111"
        );
        assert_eq!(
            based(Some(4), 10, false, "9").unwrap().value.to_string(),
            "1001"
        );
        assert_eq!(
            based(Some(4), 10, false, "x").unwrap().value.to_string(),
            "xxxx"
        );
        assert_eq!(
            based(Some(32), 10, false, "z").unwrap().value.to_string(),
            "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
        );
        assert_eq!(
            based(Some(8), 10, false, "300").unwrap().value.to_u128(),
            Some(44)
        );
        assert_eq!(based(Some(0), 16, false, "1"), Err(LiteralError::ZeroSize));
        assert_eq!(
            based(Some(MAX_WIDTH + 1), 16, false, "1"),
            Err(LiteralError::TooWide(MAX_WIDTH + 1))
        );
        assert_eq!(based(Some(8), 2, false, "12"), Err(LiteralError::BadDigit));
        assert_eq!(based(Some(8), 10, false, "1x"), Err(LiteralError::BadDigit));
        assert_eq!(based(Some(8), 16, false, ""), Err(LiteralError::BadDigit));
    }

    #[test]
    fn unsized_numbers_are_at_least_32_bits() {
        let hex = based(None, 16, false, "1F").unwrap();
        assert_eq!((hex.width, hex.sign), (32, Sign::Unsigned));
        assert_eq!(hex.value.to_string(), "00000000000000000000000000011111");
        assert_eq!(based(None, 16, false, "FFFFFFFFFF").unwrap().width, 40);
        assert_eq!(
            based(None, 16, false, "1_0000_0000")
                .unwrap()
                .value
                .to_u128(),
            Some(1 << 32)
        );
        assert_eq!(based(None, 2, false, "1").unwrap().width, 32);
        assert_eq!(based(None, 8, false, "7").unwrap().width, 32);
        assert_eq!(based(None, 10, false, "5").unwrap().width, 32);
        let five = decimal("5").unwrap();
        assert_eq!((five.width, five.sign), (32, Sign::Signed));
        assert_eq!(five.value.to_u128(), Some(5));
        assert_eq!(
            decimal("5000000000").unwrap().value.to_string(),
            "00101010000001011111001000000000"
        );
        assert_eq!(
            decimal("5000000000").unwrap().value.to_u128(),
            Some(705_032_704)
        );
        assert_eq!(decimal("1_000").unwrap().value.to_u128(), Some(1000));
        assert_eq!(
            decimal("340282366920938463463374607431768211456"),
            Err(LiteralError::TooLarge)
        );
    }

    #[test]
    fn reals() {
        assert_eq!(real("1.5"), Some(1.5));
        assert_eq!(real("2e10"), Some(2e10));
        assert_eq!(real("3.5E-3"), Some(0.0035));
        assert_eq!(real("1_0.5"), Some(10.5));
        assert_eq!(real("abc"), None);
        assert_eq!(
            LiteralError::ZeroSize.message(),
            "a number may not be zero bits wide"
        );
        assert!(LiteralError::TooWide(9).message().contains('9'));
        assert!(!LiteralError::BadDigit.message().is_empty());
        assert_eq!(MAX_WIDTH, 1_048_576);
    }
}
