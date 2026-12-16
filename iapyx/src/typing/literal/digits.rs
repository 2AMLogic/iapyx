//! Integer digits in source order. The callers choose the literal width
//! and how to report or recover from invalid digits.

use iapyx_value::{Bit, Vec4};

/// Decode a based literal, retaining good non-decimal digits for recovery.
/// An x or z in a decimal literal stands for the entire magnitude.
pub(crate) fn based(
    text: &str,
    radix: u32,
    decimal_limit: u32,
    mut invalid: impl FnMut(char),
) -> Vec<Bit> {
    if radix == 10 {
        return decimal(text, decimal_limit).unwrap_or_else(|ch| match Bit::from_char(ch) {
            Some(bit @ (Bit::X | Bit::Z)) => vec![bit],
            _ => {
                invalid(ch);
                vec![Bit::Zero]
            }
        });
    }
    let per_digit = radix.ilog2();
    let mut bits = Vec::new();
    for ch in text.chars().filter(|&ch| ch != '_') {
        if let Some(bit @ (Bit::X | Bit::Z)) = Bit::from_char(ch) {
            bits.extend(std::iter::repeat_n(bit, per_digit as usize));
        } else if let Some(digit) = ch.to_digit(radix) {
            for shift in (0..per_digit).rev() {
                bits.push(Bit::from_bool(digit >> shift & 1 != 0));
            }
        } else {
            invalid(ch);
        }
    }
    bits
}

/// Keep the low bits and pad on the left with zeros, or with the leading
/// x or z digit (IEEE 1364-2005 §2.5.1).
pub(crate) fn fit(bits: &[Bit], width: u32) -> Vec4 {
    let fill = match bits.first() {
        Some(bit @ (Bit::X | Bit::Z)) => *bit,
        _ => Bit::Zero,
    };
    let mut value = Vec4::filled(width, fill);
    for (index, &bit) in bits.iter().rev().take(width as usize).enumerate() {
        value.set_bit(index as u32, bit);
    }
    value
}

/// Accumulates decimal digits with a bounded number of words. Keeps an overflow
/// marker ahead of the low words so callers can diagnose discarded digits.
pub(crate) fn decimal(digits: &str, width: u32) -> Result<Vec<Bit>, char> {
    let max_words = width.div_ceil(32) as usize;
    let mut words: Vec<u32> = Vec::new();
    let mut overflow = false;
    for ch in digits.chars().filter(|&ch| ch != '_') {
        let Some(digit) = ch.to_digit(10) else {
            return Err(ch);
        };
        let mut carry = u64::from(digit);
        for word in &mut words {
            let product = 10 * u64::from(*word) + carry;
            *word = product as u32;
            carry = product >> 32;
        }
        if carry != 0 {
            if words.len() < max_words {
                words.push(carry as u32);
            } else {
                overflow = true;
            }
        }
    }
    let mut bits = Vec::new();
    if overflow {
        bits.push(Bit::One);
    }
    for word in words.into_iter().rev() {
        for shift in (0..32).rev() {
            let set = word >> shift & 1 != 0;
            if set || !bits.is_empty() {
                bits.push(if set { Bit::One } else { Bit::Zero });
            }
        }
    }
    if bits.is_empty() {
        bits.push(Bit::Zero);
    }
    Ok(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_based_digits_are_reported_in_order_and_skipped() {
        let mut invalid = String::new();
        let bits = based("1_2g0?", 2, 4, |ch| invalid.push(ch));
        assert_eq!(invalid, "2g");
        assert_eq!(bits, [Bit::One, Bit::Zero, Bit::Z]);
    }
}
