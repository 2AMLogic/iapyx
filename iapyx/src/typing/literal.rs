//! Number and string literals: the lexical conventions of IEEE 1364-2005
//! §2.5 and §2.6, and the unbased literals and escapes of IEEE 1800-2017
//! §5.7 and §5.9.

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

/// The bits of `digits` in `base`, most significant first: an `x` digit is
/// all `x`, a `z` or `?` digit all `z`, and `_` is nothing.
fn digit_bits(digits: &str, base: u32) -> Option<Vec<Bit>> {
    let per_digit = match base {
        2 => 1,
        8 => 3,
        16 => 4,
        _ => return None,
    };
    let mut bits = Vec::with_capacity(digits.len() * per_digit as usize);
    for c in digits.chars() {
        match c {
            '_' => {}
            'x' | 'X' => bits.extend(std::iter::repeat_n(Bit::X, per_digit as usize)),
            'z' | 'Z' | '?' => bits.extend(std::iter::repeat_n(Bit::Z, per_digit as usize)),
            c => {
                let digit = c.to_digit(16).filter(|digit| *digit < base)?;
                for shift in (0..per_digit).rev() {
                    bits.push(Bit::from_bool(digit >> shift & 1 == 1));
                }
            }
        }
    }
    Some(bits)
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
    let text: String = digits.chars().filter(|c| *c != '_').collect();
    if base == 10 {
        let width = size.unwrap_or(32);
        let value = match text.chars().next() {
            Some('x') | Some('X') if text.chars().all(|c| matches!(c, 'x' | 'X')) => {
                Vec4::unknown(width)
            }
            Some('z') | Some('Z') | Some('?')
                if text.chars().all(|c| matches!(c, 'z' | 'Z' | '?')) =>
            {
                Vec4::high_impedance(width)
            }
            _ => {
                if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit()) {
                    return Err(LiteralError::BadDigit);
                }
                let number: u128 = text.parse().map_err(|_| LiteralError::TooLarge)?;
                Vec4::from_u128(width, number)
            }
        };
        return Ok(Literal { value, width, sign });
    }
    let bits = digit_bits(&text, base).ok_or(LiteralError::BadDigit)?;
    let needed = u32::try_from(bits.len()).unwrap_or(u32::MAX);
    let width = size.unwrap_or_else(|| needed.max(32));
    if width > MAX_WIDTH {
        return Err(LiteralError::TooWide(width));
    }
    if bits.is_empty() {
        return Err(LiteralError::BadDigit);
    }
    let fill = bits[0];
    let fill = if fill.is_known() { Bit::Zero } else { fill };
    let mut fitted: Vec<Bit> = Vec::with_capacity(width as usize);
    fitted.extend(std::iter::repeat_n(
        fill,
        width as usize - bits.len().min(width as usize),
    ));
    let keep = bits.len().min(width as usize);
    fitted.extend(&bits[bits.len() - keep..]);
    Ok(Literal {
        value: Vec4::from_bits(&fitted),
        width,
        sign,
    })
}

/// A decimal integer such as `5` or `1_000`: 32 bits and signed, whatever
/// its value, so a larger one keeps its low 32 bits (IEEE 1364-2005
/// §2.5.1; IEEE 1800-2017 §5.7.1).
pub fn decimal(text: &str) -> Result<Literal, LiteralError> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    let number: u128 = digits.parse().map_err(|_| LiteralError::TooLarge)?;
    Ok(Literal {
        value: Vec4::from_u128(32, number),
        width: 32,
        sign: Sign::Signed,
    })
}

/// A real such as `1.5`, `2e10` or `3.5E-3`.
pub fn real(text: &str) -> Option<f64> {
    let digits: String = text.chars().filter(|c| *c != '_').collect();
    digits.parse().ok()
}

/// The characters of a string literal, its escapes read (IEEE 1364-2005
/// §2.6.1; IEEE 1800-2017 §5.9.2 adds `\v`, `\f`, `\a` and `\x`).
pub fn string(token: &str) -> String {
    let inner = token
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(token);
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('v') => out.push('\u{0b}'),
            Some('f') => out.push('\u{0c}'),
            Some('a') => out.push('\u{07}'),
            Some('\\') => out.push('\\'),
            Some('"') => out.push('"'),
            Some('\n') => {}
            Some('x') => {
                let hex: String = chars
                    .by_ref()
                    .take_while(|c| c.is_ascii_hexdigit())
                    .collect();
                if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                    out.push(char::from_u32(u32::from(byte)).unwrap_or('\u{fffd}'));
                }
            }
            Some(digit) if digit.is_digit(8) => {
                let mut value = digit.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    match chars.clone().next().filter(|c| c.is_digit(8)) {
                        Some(_) => {
                            value =
                                value * 8 + chars.next().and_then(|c| c.to_digit(8)).unwrap_or(0)
                        }
                        None => break,
                    }
                }
                out.push(char::from_u32(value).unwrap_or('\u{fffd}'));
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use iapyx_value::Sign;

    use super::{based, decimal, real, string, LiteralError, MAX_WIDTH};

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
    fn reals_and_strings() {
        assert_eq!(real("1.5"), Some(1.5));
        assert_eq!(real("2e10"), Some(2e10));
        assert_eq!(real("3.5E-3"), Some(0.0035));
        assert_eq!(real("1_0.5"), Some(10.5));
        assert_eq!(real("abc"), None);
        assert_eq!(string("\"ab\""), "ab");
        assert_eq!(string("\"a\\\"b\""), "a\"b");
        assert_eq!(string("\"a\\nb\\tc\\\\d\""), "a\nb\tc\\d");
        assert_eq!(string("\"\\101\\x42\""), "AB");
        assert_eq!(string("\"\\7\""), "\u{7}");
        assert_eq!(string("\"\\v\\f\\a\""), "\u{0b}\u{0c}\u{7}");
        assert_eq!(string("\"\\\nab\""), "ab");
        assert_eq!(string("\"\\q\""), "q");
        assert_eq!(string("\"a\\\\\""), "a\\");
        assert_eq!(string("bare"), "bare");
        assert_eq!(
            LiteralError::ZeroSize.message(),
            "a number may not be zero bits wide"
        );
        assert!(LiteralError::TooWide(9).message().contains('9'));
        assert!(!LiteralError::BadDigit.message().is_empty());
        assert_eq!(MAX_WIDTH, 1_048_576);
    }
}
