//! Number literals: the lexical conventions of IEEE 1364-2005 §2.5, and
//! the unbased literals of IEEE 1800-2017 §5.7. A string literal is read by
//! [`iapyx_syntax::string`], the one reader of its escapes.

pub(crate) mod digits;

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{SyntaxKind, SyntaxNode};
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
}

impl LiteralError {
    pub fn message(&self) -> String {
        match self {
            LiteralError::ZeroSize => "a number may not be zero bits wide".to_owned(),
            LiteralError::TooWide(width) => {
                format!("a number may not be {width} bits wide: the widest is {MAX_WIDTH}")
            }
            LiteralError::BadDigit => "a digit is not one of the number's base".to_owned(),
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
    let bits = digits::based(digits, base, size.unwrap_or(MAX_WIDTH), |_| invalid = true);
    if invalid {
        return Err(LiteralError::BadDigit);
    }
    if base == 10 {
        // A decimal x or z is valid only when every digit denotes it.
        let first = bits[0];
        if !first.is_known()
            && !digits
                .chars()
                .all(|ch| ch == '_' || Bit::from_char(ch) == Some(first))
        {
            return Err(LiteralError::BadDigit);
        }
    }
    let needed = u32::try_from(bits.len()).unwrap_or(u32::MAX);
    let width = size.unwrap_or(needed.max(32));
    if width > MAX_WIDTH {
        return Err(LiteralError::TooWide(width));
    }
    Ok(Literal {
        value: digits::fit(&bits, width),
        width,
        sign,
    })
}

/// A wide plain decimal range bound may use the full signed 64-bit index
/// range of an elaborated design. Read its directly written sign and
/// magnitude here before the expression evaluator's 32-bit decimal rule.
/// Ordinary literal operators use the expression evaluator.
pub(crate) fn decimal_index(expr: &SyntaxNode) -> Option<i64> {
    let (number, negative) = match expr.kind() {
        SyntaxKind::UNARY_EXPR => {
            let unary = ast::UnaryExpr::from_syntax(expr.clone());
            match (unary.op(), unary.operand()) {
                (Some(op @ ("+" | "-")), Some(number)) => (number, op == "-"),
                _ => return None,
            }
        }
        SyntaxKind::NUMBER => (expr.clone(), false),
        _ => return None,
    };
    if number.kind() != SyntaxKind::NUMBER
        || number.first_token()?.kind() != SyntaxKind::INT_NUMBER
        || number.first_token() != number.last_token()
    {
        return None;
    }
    let magnitude: i128 = number.first_token_text()?.replace('_', "").parse().ok()?;
    if magnitude <= i128::from(i32::MAX) {
        return None;
    }
    i64::try_from(if negative {
        magnitude.checked_neg()?
    } else {
        magnitude
    })
    .ok()
}

/// A decimal integer such as `5` or `1_000`: 32 bits and signed, whatever
/// its value, so a larger one keeps its low 32 bits (IEEE 1364-2005
/// §2.5.1; IEEE 1800-2017 §5.7.1).
pub fn decimal(text: &str) -> Result<Literal, LiteralError> {
    if text.trim_matches('_').is_empty() {
        return Err(LiteralError::BadDigit);
    }
    let bits = digits::decimal(text, 32).map_err(|_| LiteralError::BadDigit)?;
    Ok(Literal {
        value: digits::fit(&bits, 32),
        width: 32,
        sign: Sign::Signed,
    })
}

/// A real such as `1.5`, `2e10` or `3.5E-3`.
pub fn real(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    digits.parse().ok()
}

/// The value of an integral number literal, as an index reads it in an
/// expression, so `2'd5` is 1: for a reader that has no evaluator, where the
/// grammar asks for an `integral_number`, as in the range of an enum name
/// (IEEE 1800-2017 §6.19, Annex A.2.2.1). `None` when `node` is not an
/// integral number, or its value is not known or too large.
pub(crate) fn integral_number(node: &SyntaxNode) -> Option<i128> {
    let number = ast::Number::cast(node.clone())?;
    if number.is_real() || number.is_time_literal() {
        return None;
    }
    let read = if number.is_based() {
        let base = number.base()?;
        let radix = match base
            .to_ascii_lowercase()
            .chars()
            .find(|c| c.is_ascii_alphabetic() && *c != 's')
        {
            Some('b') => 2,
            Some('o') => 8,
            Some('d') => 10,
            Some('h') => 16,
            _ => return None,
        };
        let size = match number.size() {
            Some(text) => Some(text.replace('_', "").parse::<u32>().ok()?),
            None => None,
        };
        based(size, radix, false, number.digits().unwrap_or_default()).ok()?
    } else {
        decimal(node.first_token_text()?).ok()?
    };
    if !read.value.is_two_state() {
        return None;
    }
    i128::try_from(read.value.to_u128()?).ok()
}

#[cfg(test)]
mod tests {
    use iapyx_value::{Sign, Vec4};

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
        // 2^129 + 1 needs two bits above the low 128.
        assert_eq!(
            based(None, 10, false, "680564733841876926926749214863536422913")
                .unwrap()
                .value,
            Vec4::from_value(130, &[1, 0, 2])
        );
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
            decimal("340282366920938463463374607431768211456")
                .unwrap()
                .value,
            Vec4::zero(32)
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

    /// A bound of the range of an enum name is read as a constant is, and
    /// an integral number of a known value alone is one (IEEE 1800-2017
    /// §6.19, Annex A.2.2.1).
    #[test]
    fn an_integral_number_is_read_as_a_constant_is() {
        use iapyx_syntax::ast::AstNode;
        use iapyx_syntax::Language;

        use super::integral_number;

        let read = |text: &str| {
            let parse = Language::SystemVerilog
                .parse(&format!("module m; localparam P = {text}; endmodule"));
            let number = parse
                .syntax()
                .descendants()
                .find_map(iapyx_syntax::ast::Number::cast)
                .expect("a number");
            integral_number(number.syntax())
        };
        assert_eq!(read("3"), Some(3));
        assert_eq!(read("1_0"), Some(10));
        assert_eq!(read("2'd2"), Some(2));
        assert_eq!(read("'d3"), Some(3));
        assert_eq!(read("8'sd3"), Some(3));
        assert_eq!(read("4'h3"), Some(3));
        // A sized literal is the constant its size keeps, as both
        // references read it.
        assert_eq!(read("2'd5"), Some(1));
        for text in ["2'bx", "2'b1?", "1.5", "'0", "1ns"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
