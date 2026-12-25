//! The integer conversions: `%d`, `%b`, `%o`, `%h`, `%c`, `%s`, `%u` and `%z`.

use iapyx_value::{Bit, Sign, Vec4};

use super::{Problem, Spec};

/// The value as `%0d` writes it: in decimal with its sign, or one letter for
/// a value that is not two-state (IEEE 1364-2005 §17.1.1.2 to §17.1.1.4).
pub(crate) fn decimal(bits: &Vec4, sign: Sign) -> String {
    if !bits.is_two_state() {
        return unknown_letter(&bits.to_bits()).to_string();
    }
    let negative =
        sign == Sign::Signed && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One;
    if negative {
        format!("-{}", digits(&bits.neg(bits.width(), Sign::Unsigned)))
    } else {
        digits(bits)
    }
}

/// The decimal digits of a two-state value read as unsigned.
fn digits(bits: &Vec4) -> String {
    const CHUNK: u64 = 10_000_000_000_000_000_000;
    let mut limbs: Vec<u64> = bits.one_plane().to_owned();
    // Nineteen digits a pass, least significant first.
    let mut chunks = Vec::new();
    loop {
        while limbs.last() == Some(&0) {
            limbs.pop();
        }
        if limbs.is_empty() {
            break;
        }
        let mut remainder = 0u128;
        for limb in limbs.iter_mut().rev() {
            let current = remainder << 64 | u128::from(*limb);
            // The quotient of a remainder below the divisor fits a limb.
            *limb = (current / u128::from(CHUNK)) as u64;
            remainder = current % u128::from(CHUNK);
        }
        chunks.push(remainder as u64);
    }
    let mut text = chunks.pop().unwrap_or(0).to_string();
    for chunk in chunks.iter().rev() {
        text.push_str(&format!("{chunk:019}"));
    }
    text
}

/// The letter for bits that are not all known, as Icarus Verilog 13.0 and
/// Verilator 5.054 write it: `x` when every bit is `x`, `X` when some are,
/// `z` when every bit is `z` and `Z` when some are and none is `x`, so that
/// bits with `x` and `z` give `X`.
fn unknown_letter(bits: &[Bit]) -> char {
    let x_bits = bits.iter().filter(|&&bit| bit == Bit::X).count();
    let z_bits = bits.iter().filter(|&&bit| bit == Bit::Z).count();
    if x_bits > 0 {
        if x_bits == bits.len() {
            'x'
        } else {
            'X'
        }
    } else if z_bits == bits.len() {
        'z'
    } else {
        'Z'
    }
}

/// The width `%d` gives a value of this size: that of the longest number it
/// can hold, with a place for the sign of a signed one (IEEE 1364-2005
/// §17.1.1.3).
fn decimal_width(width: u32, sign: Sign) -> usize {
    if width == 0 {
        return 1;
    }
    match sign {
        Sign::Unsigned => digits(&Vec4::ones(width)).len(),
        Sign::Signed => {
            let mut least = Vec4::zero(width);
            least.set_bit(width - 1, Bit::One);
            digits(&least).len() + 1
        }
    }
}

/// Pad a number: to the width the conversion gives, or else to `automatic`.
/// Zeros go after the sign.
fn number(spec: Spec, text: &str, automatic: usize, out: &mut Vec<u8>) {
    let width = match spec.width {
        Some(width) => width,
        None => automatic,
    };
    match text.strip_prefix('-') {
        Some(magnitude) if spec.fill() == b'0' => {
            out.push(b'-');
            spec.pad(out, magnitude.as_bytes(), width.saturating_sub(1), b'0');
        }
        _ => spec.pad(out, text.as_bytes(), width, spec.fill()),
    }
}

pub(super) fn write_decimal(spec: Spec, bits: &Vec4, sign: Sign, out: &mut Vec<u8>) {
    let automatic = match spec.width {
        Some(_) => 0,
        None => decimal_width(bits.width(), sign),
    };
    number(spec, &decimal(bits, sign), automatic, out);
}

/// A real under `%d`: rounded away from zero at a half (IEEE 1364-2005
/// §4.8.2), in as many places as it takes.
pub(super) fn write_real_decimal(spec: Spec, value: f64, out: &mut Vec<u8>) -> Result<(), Problem> {
    if !value.is_finite() {
        return Err(Problem::Incompatible);
    }
    number(spec, &format!("{:.0}", value.round()), 0, out);
    Ok(())
}

/// The digits of `shift` bits each, most significant first, all of them.
fn radix_digits(shift: u32, bits: &Vec4) -> Vec<u8> {
    if bits.width() == 0 {
        return vec![b'0'];
    }
    let count = bits.width().div_ceil(shift);
    let mut group = Vec::with_capacity(shift as usize);
    (0..count)
        .rev()
        .map(|digit| {
            let low = digit * shift;
            group.clear();
            // The top digit has only the bits the value has.
            group.extend((low..bits.width().min(low.saturating_add(shift))).map(|i| bits.bit(i)));
            if group.iter().all(|&bit| matches!(bit, Bit::Zero | Bit::One)) {
                let value = group
                    .iter()
                    .rev()
                    .fold(0u8, |value, &bit| value << 1 | u8::from(bit == Bit::One));
                b"0123456789abcdef"[usize::from(value)]
            } else {
                unknown_letter(&group) as u8
            }
        })
        .collect()
}

/// `%b`, `%o` and `%h`. The zero flag drops leading zeros where no width
/// keeps the automatic size, as in `%0h`. Before a width it pads with zeros,
/// and the digits of the automatic size stay, unless left-justified.
fn radix(spec: Spec, mut digits: &[u8], out: &mut Vec<u8>) {
    if spec.zero && (spec.left || spec.width == Some(0)) {
        while digits.len() > 1 && digits[0] == b'0' {
            digits = &digits[1..];
        }
    }
    let width = spec.width.unwrap_or(digits.len());
    spec.pad(out, digits, width, spec.fill());
}

pub(super) fn write_radix(spec: Spec, shift: u32, bits: &Vec4, out: &mut Vec<u8>) {
    let digits = radix_digits(shift, bits);
    let spec = match spec.width {
        // `%-h` justifies within the automatic size.
        None => Spec {
            width: Some(digits.len()),
            zero: false,
            ..spec
        },
        Some(_) => spec,
    };
    radix(spec, &digits, out);
}

/// A real under `%b`, `%o` or `%h`: rounded, as 64 bits of two's complement,
/// without leading zeros. One that 64 bits cannot hold is refused.
pub(super) fn write_real_radix(
    spec: Spec,
    shift: u32,
    value: f64,
    out: &mut Vec<u8>,
) -> Result<(), Problem> {
    let rounded = value.round();
    if !(rounded >= i64::MIN as f64 && rounded < i64::MAX as f64) {
        return Err(Problem::Unsupported);
    }
    let digits = radix_digits(shift, &Vec4::from_real(64, value, false));
    let first = digits
        .iter()
        .position(|&digit| digit != b'0')
        .unwrap_or(digits.len() - 1);
    let spec = Spec {
        width: Some(spec.width.unwrap_or(0)),
        ..spec
    };
    radix(spec, &digits[first..], out);
    Ok(())
}

/// The bytes of a value, most significant first, its unknown bits read as 0.
pub(super) fn known_bytes(bits: &Vec4) -> Vec<u8> {
    let (zeros, ones) = (bits.zero_plane(), bits.one_plane());
    (0..bits.width().div_ceil(8) as usize)
        .rev()
        .map(|byte| {
            let (lane, shift) = (byte / 8, byte % 8 * 8);
            ((ones[lane] & !zeros[lane]) >> shift) as u8
        })
        .collect()
}

/// The text of `%s`: a byte for every eight bits, a space for a zero byte.
/// With a width, `%0` included, the leading zero bytes are dropped (IEEE
/// 1364-2005 §17.1.1.7).
pub(super) fn string(spec: Spec, bits: &Vec4) -> Vec<u8> {
    let mut bytes = known_bytes(bits);
    if spec.width.is_some() {
        let first = bytes
            .iter()
            .position(|&byte| byte != 0)
            .unwrap_or(bytes.len());
        bytes.drain(..first);
    }
    for byte in &mut bytes {
        if *byte == 0 {
            *byte = b' ';
        }
    }
    bytes
}

/// `%u` and `%z` (IEEE 1800-2017 §21.2.1.2; IEEE 1364-2005 §17.1.1.2): 32-bit
/// words, least significant first, each in little-endian byte order. `%u`
/// writes the value with unknown bits as 0; `%z` writes the `aval` and `bval`
/// words of the VPI encoding.
pub(super) fn write_unformatted(four_state: bool, bits: &Vec4, out: &mut Vec<u8>) {
    let (zeros, ones) = (bits.zero_plane(), bits.one_plane());
    for word in 0..bits.width().div_ceil(32) as usize {
        let (lane, shift) = (word / 2, word % 2 * 32);
        let zero = (zeros[lane] >> shift) as u32;
        let one = (ones[lane] >> shift) as u32;
        // The bits of this word that the value has.
        let left = bits.width() - word as u32 * 32;
        let mask = if left >= 32 {
            u32::MAX
        } else {
            (1 << left) - 1
        };
        if four_state {
            // 0, 1, z and x are (0,0), (1,0), (0,1) and (1,1).
            let aval = one & mask;
            let bval = !(zero ^ one) & mask;
            out.extend_from_slice(&aval.to_le_bytes());
            out.extend_from_slice(&bval.to_le_bytes());
        } else {
            out.extend_from_slice(&(one & !zero & mask).to_le_bytes());
        }
    }
}
