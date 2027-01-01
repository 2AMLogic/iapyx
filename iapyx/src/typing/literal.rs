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
    /// Whether the number loses something to its size as the leftmost bits
    /// are dropped (IEEE 1364-2005 §2.5.1): a whole digit, or a one of the
    /// leftmost digit kept in part. `3'h3` loses nothing. A number without
    /// a size has none to fall short of.
    pub truncated: bool,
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
    /// A decimal number with more than one `x` or `z` digit.
    ExtraUnknown,
    /// A size that is no 32-bit number, as it is written.
    BadSize(String),
    /// A base that is none of `b`, `o`, `d` and `h`, as it is written.
    BadBase(String),
}

impl LiteralError {
    pub fn message(&self) -> String {
        match self {
            LiteralError::ZeroSize => "a number may not be zero bits wide".to_owned(),
            LiteralError::TooWide(width) => {
                format!("a number may not be {width} bits wide: the widest is {MAX_WIDTH}")
            }
            LiteralError::BadDigit => "a digit is not one of the number's base".to_owned(),
            LiteralError::ExtraUnknown => {
                "a decimal number may not have more than one `x` or `z` digit".to_owned()
            }
            LiteralError::BadSize(size) => format!("`{size}` is not a number size"),
            LiteralError::BadBase(base) => format!("`{base}` is not a number base"),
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
    if base == 10 && !bits[0].is_known() {
        // A decimal x or z is the one digit of its number: the grammar
        // writes it alone, with underscores after it (IEEE 1364-2005 Annex
        // A.8.7; IEEE 1800-2017 Annex A.8.7). Beside a decimal digit it is
        // no digit of the base, and a second x or z is one too many.
        let written = || digits.chars().filter(|ch| *ch != '_');
        if !written().all(|ch| matches!(Bit::from_char(ch), Some(Bit::X | Bit::Z))) {
            return Err(LiteralError::BadDigit);
        }
        if written().count() > 1 {
            return Err(LiteralError::ExtraUnknown);
        }
    }
    let needed = u32::try_from(bits.len()).unwrap_or(u32::MAX);
    let width = size.unwrap_or(needed.max(32));
    if width > MAX_WIDTH {
        return Err(LiteralError::TooWide(width));
    }
    // A binary, octal or hexadecimal digit is written as all of its bits,
    // the leading zeros of a `3` among them, so those alone are no loss.
    let dropped = needed.saturating_sub(width);
    let truncated = if base == 10 {
        dropped > 0
    } else {
        dropped >= base.ilog2() || bits[..dropped as usize].contains(&Bit::One)
    };
    Ok(Literal {
        value: digits::fit(&bits, width),
        width,
        sign,
        truncated,
    })
}

/// A wide plain decimal bound or select may use the full signed 64-bit index
/// range of an elaborated design. Read its directly written sign and
/// magnitude here before the expression evaluator's 32-bit decimal rule.
/// Ordinary literal operators use the expression evaluator. Parentheses
/// around the bound or the number change neither. `None` for a magnitude
/// outside the signed 64-bit range, which [`decimal_magnitude`] still
/// reads, so that a caller that diagnoses an unusable index sees the number
/// that was written rather than a truncated one.
pub(crate) fn decimal_index(expr: &SyntaxNode) -> Option<i64> {
    i64::try_from(decimal_magnitude(expr)?.ok()?).ok()
}

/// The sign and magnitude of a directly written wide plain decimal, before
/// the expression evaluator's 32-bit decimal rule. Only `None` permits
/// ordinary sizing. A decimal too wide even for `i128` gives `Some(Err(_))`.
pub(crate) fn decimal_magnitude(
    expr: &SyntaxNode,
) -> Option<Result<i128, std::num::ParseIntError>> {
    let expr = &ungrouped(expr)?;
    let (number, negative) = match expr.kind() {
        SyntaxKind::UNARY_EXPR => {
            let unary = ast::UnaryExpr::from_syntax(expr.clone());
            match (unary.op(), unary.operand()) {
                (Some(op @ ("+" | "-")), Some(number)) => (ungrouped(&number)?, op == "-"),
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
    // Parse the sign with the digits so i128::MIN is representable.
    let mut digits = number.first_token_text()?.replace('_', "");
    if negative {
        digits.insert(0, '-');
    }
    let value = digits.parse::<i128>();
    if matches!(value, Ok(n) if n.unsigned_abs() <= i32::MAX as u128) {
        return None;
    }
    Some(value)
}

/// The node inside any parentheses and the `EXPR` wrappers around them.
fn ungrouped(expr: &SyntaxNode) -> Option<SyntaxNode> {
    let mut node = expr.clone();
    loop {
        node = match node.kind() {
            SyntaxKind::PAREN_EXPR => ast::ParenExpr::from_syntax(node).inner()?,
            SyntaxKind::EXPR => node
                .children()
                .find(|c| c.kind() != SyntaxKind::ATTRIBUTE)?,
            _ => return Some(node),
        };
    }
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
        truncated: false,
    })
}

/// A real such as `1.5`, `2e10` or `3.5E-3`.
pub fn real(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    digits.parse().ok()
}

/// Decode an integral number once its context has selected the integer
/// grammar (IEEE 1800-2017 Annex A.8.7). The one reader of the size, the
/// base and the digits a number writes: the constant evaluator and the
/// lowering pass both call it, and each words and recovers from a refusal
/// itself.
pub(crate) fn integral_number(number: &ast::Number) -> Result<Literal, LiteralError> {
    let Some(base) = number.base() else {
        return decimal(number.syntax().first_token_text().unwrap_or_default());
    };
    let signed = base.contains(['s', 'S']);
    let radix = match base.chars().next_back().map(|c| c.to_ascii_lowercase()) {
        Some('b') => 2,
        Some('o') => 8,
        Some('d') => 10,
        Some('h') => 16,
        _ => return Err(LiteralError::BadBase(base.to_owned())),
    };
    let size = number
        .size()
        .map(|text| {
            text.replace('_', "")
                .parse::<u32>()
                .map_err(|_| LiteralError::BadSize(text.to_owned()))
        })
        .transpose()?;
    based(size, radix, signed, number.digits().unwrap_or_default())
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
        assert_eq!(
            based(Some(8), 10, false, "zz"),
            Err(LiteralError::ExtraUnknown)
        );
        assert_eq!(based(Some(8), 16, false, ""), Err(LiteralError::BadDigit));
    }

    #[test]
    fn a_sized_number_tells_when_it_writes_more_digits_than_its_size_keeps() {
        let truncated = |size, base, digits| based(size, base, false, digits).unwrap().truncated;
        assert!(truncated(Some(8), 16, "1FF"));
        // A digit is a digit: the leftmost one dropped may be a zero.
        assert!(truncated(Some(12), 16, "0Fx1"));
        // A decimal number is as wide as its value needs.
        assert!(truncated(Some(3), 10, "9"));
        assert!(truncated(Some(8), 10, "0300"));
        assert!(!truncated(Some(4), 10, "9"));
        // The leading zero bits of a digit are no digit of their own, and
        // neither are the `x` and `z` bits the size keeps a part of.
        assert!(!truncated(Some(3), 16, "3"));
        assert!(!truncated(Some(3), 16, "_3"));
        assert!(!truncated(Some(1), 8, "1"));
        assert!(!truncated(Some(5), 16, "xx"));
        assert!(!truncated(Some(3), 16, "z"));
        // A one that is dropped is a loss, and so is a whole digit.
        assert!(truncated(Some(3), 16, "F"));
        assert!(truncated(Some(5), 16, "3F"));
        assert!(truncated(Some(4), 16, "0F"));
        assert!(truncated(Some(3), 2, "zzzz"));
        assert!(!truncated(Some(8), 10, "0255"));
        assert!(!truncated(Some(8), 16, "FF"));
        assert!(!truncated(Some(8), 2, "x"));
        // Without a size there is none to fall short of.
        assert!(!truncated(None, 16, "FFFFFFFFFF"));
        assert!(!decimal("5000000000").unwrap().truncated);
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
        assert_eq!(
            LiteralError::ExtraUnknown.message(),
            "a decimal number may not have more than one `x` or `z` digit"
        );
        assert_eq!(
            LiteralError::BadSize("4_294_967_296".to_owned()).message(),
            "`4_294_967_296` is not a number size"
        );
        assert_eq!(
            LiteralError::BadBase("'q".to_owned()).message(),
            "`'q` is not a number base"
        );
        assert_eq!(MAX_WIDTH, 1_048_576);
    }

    #[test]
    fn an_integral_number_is_read_as_a_constant_is() {
        use iapyx_syntax::ast::AstNode;
        use iapyx_syntax::Language;

        use super::integral_number;

        let number = |text: &str| {
            let parse = Language::SystemVerilog
                .parse(&format!("module m; localparam P = {text}; endmodule"));
            let number = parse
                .syntax()
                .descendants()
                .find_map(iapyx_syntax::ast::Number::cast)
                .expect("a number");
            integral_number(&number)
        };
        let read = |text: &str| {
            let read = number(text).unwrap();
            (read.value.to_u128(), read.sign)
        };
        assert_eq!(read("3"), (Some(3), Sign::Signed));
        assert_eq!(read("1_0"), (Some(10), Sign::Signed));
        assert_eq!(read("2'd2"), (Some(2), Sign::Unsigned));
        assert_eq!(read("'d3"), (Some(3), Sign::Unsigned));
        assert_eq!(read("8'sd3"), (Some(3), Sign::Signed));
        assert_eq!(read("2'Sb11"), (Some(3), Sign::Signed));
        assert_eq!(read("4'h3"), (Some(3), Sign::Unsigned));
        assert_eq!(read("2'd5"), (Some(1), Sign::Unsigned));
        assert_eq!(read("2'b1?"), (None, Sign::Unsigned));
        // Whether digits were dropped is the caller's to report.
        assert!(number("2'd5").unwrap().truncated);
        assert!(!number("2'd2").unwrap().truncated);
        // A refusal says which rule refuses, and the caller words it.
        assert_eq!(number("0'd1"), Err(LiteralError::ZeroSize));
        assert_eq!(
            number("1_048_577'd1"),
            Err(LiteralError::TooWide(MAX_WIDTH + 1))
        );
        assert_eq!(
            number("4_294_967_296'd1"),
            Err(LiteralError::BadSize("4_294_967_296".to_owned()))
        );
        // A decimal number is digits, or one `x` digit, or one `z` digit,
        // and the value of a based number has a digit (IEEE 1364-2005
        // §2.5.1 and Annex A.8.7).
        for text in ["8'd1x", "8'dx1", "8'd1z", "8'h_"] {
            assert_eq!(number(text), Err(LiteralError::BadDigit), "{text}");
        }
        // The grammar writes the one `x` or `z` digit with underscores
        // after it (Annex A.8.7 of IEEE 1364-2005 and of IEEE 1800-2017):
        // a second one is refused, in either case and as `?`, whatever the
        // size and the sign.
        for text in [
            "8'dzz", "8'dz_z", "8'dxx", "8'd?z", "8'dZz", "8'd??", "8'dxz", "'dzz", "8'sdzz",
        ] {
            assert_eq!(number(text), Err(LiteralError::ExtraUnknown), "{text}");
        }
        for (text, value, sign) in [
            ("8'dx", "xxxxxxxx", Sign::Unsigned),
            ("8'dX", "xxxxxxxx", Sign::Unsigned),
            ("8'dx__", "xxxxxxxx", Sign::Unsigned),
            ("8'dz", "zzzzzzzz", Sign::Unsigned),
            ("8'dZ", "zzzzzzzz", Sign::Unsigned),
            ("8'dz_", "zzzzzzzz", Sign::Unsigned),
            ("8'd?", "zzzzzzzz", Sign::Unsigned),
            ("'dz", "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz", Sign::Unsigned),
            ("8'sdx", "xxxxxxxx", Sign::Signed),
        ] {
            let read = number(text).unwrap_or_else(|error| panic!("{text}: {error:?}"));
            assert_eq!(
                (read.value.to_string().as_str(), read.sign),
                (value, sign),
                "{text}"
            );
        }
    }
}
