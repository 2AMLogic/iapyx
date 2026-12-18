//! The constant values elaboration computes: the value of a parameter, of a
//! genvar at one iteration of a loop, and of a range bound (IEEE 1364-2005
//! §12.2.2; IEEE 1800 §6.20.2).

use iapyx_value::{Bit, Sign, Vec4};

/// The bits of an integer that does not fit them, or an unknown or a high
/// impedance, as the standard's operators give them (IEEE 1364-2005 §4.8,
/// §5.1); the real types and the string type are the other two value types.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// An integral constant: its bits and whether they are read as two's
    /// complement (IEEE 1364-2005 §5.5.1).
    Int(Vec4, Sign),
    Real(f64),
    /// SystemVerilog strings hold bytes (IEEE 1800 §6.16).
    Str(Vec<u8>),
    /// A data type: the value of a type parameter (IEEE 1800 §6.20.3).
    Type(crate::design::Type),
    /// The elements of a fixed-size unpacked array, the one at its left
    /// bound first; an array of arrays holds arrays (IEEE 1800 §6.7).
    Array {
        left: i128,
        right: i128,
        elements: Vec<Value>,
    },
    /// An expression elaboration could not evaluate. The diagnostic was
    /// reported where the expression is, and the error travels silently to
    /// whoever consumes the value.
    Error,
}

impl Value {
    /// A SystemVerilog string omits zero bytes (IEEE 1800 §6.16).
    pub(super) fn string_from_bytes(bytes: impl IntoIterator<Item = u8>) -> Self {
        Self::Str(bytes.into_iter().filter(|&byte| byte != 0).collect())
    }

    /// Convert known packed character bits to a string (IEEE 1800 §6.16).
    pub(super) fn string_from_bits(bits: &Vec4) -> Option<Self> {
        if !bits.is_two_state() {
            return None;
        }
        let mut raw = bits.to_bits();
        while !raw.len().is_multiple_of(8) {
            raw.insert(0, Bit::Zero);
        }
        let bytes = raw.chunks(8).map(|byte| {
            byte.iter()
                .fold(0u8, |byte, bit| (byte << 1) | u8::from(*bit == Bit::One))
        });
        Some(Self::string_from_bytes(bytes))
    }

    /// An unsigned constant of `width` bits.
    #[cfg(test)]
    pub fn uint(width: u32, value: u128) -> Value {
        Value::Int(Vec4::from_u128(width, value), Sign::Unsigned)
    }

    /// An integer constant of at least 32 bits, signed, grown until it fits
    /// (IEEE 1364-2005 §2.5.1 for a decimal literal without a size).
    pub fn integer(value: i128) -> Value {
        let mut width = 32;
        while width < 128 && (value >> (width - 1)) != (value >> 127) {
            width *= 2;
        }
        Value::Int(Vec4::from_u128(width, value as u128), Sign::Signed)
    }

    /// An `int` result: 32 signed bits whatever the number, as the array
    /// query functions give (IEEE 1800-2017 §20.7).
    pub fn int32(value: i128) -> Value {
        Value::Int(Vec4::from_u128(32, value as u128), Sign::Signed)
    }

    /// The bits of an integral value, when it is one.
    pub fn bits(&self) -> Option<&Vec4> {
        match self {
            Value::Int(bits, _) => Some(bits),
            Value::Real(_)
            | Value::Str(_)
            | Value::Type(_)
            | Value::Array { .. }
            | Value::Error => None,
        }
    }

    /// Whether the value is a data type or an array, which no operator of a
    /// constant expression takes as an operand.
    pub fn is_aggregate(&self) -> bool {
        matches!(self, Value::Type(_) | Value::Array { .. })
    }

    /// The value as a known integer that fits in 128 bits, sign extended for
    /// a signed value; `None` for `x` or `z` bits, a wider value or another
    /// type.
    pub fn to_i128(&self) -> Option<i128> {
        match self {
            Value::Int(bits, sign) => {
                let unsigned = bits.to_u128()?;
                let width = bits.width();
                if *sign == Sign::Signed && width == 128 {
                    // The sign bit is the top bit of the 128: reinterpret.
                    return Some(unsigned as i128);
                }
                let raw = i128::try_from(unsigned).ok()?;
                if *sign == Sign::Signed && width > 0 && width < 128 && raw >> (width - 1) & 1 == 1
                {
                    Some((unsigned | (!0u128 << width)) as i128)
                } else {
                    Some(raw)
                }
            }
            Value::Real(_)
            | Value::Str(_)
            | Value::Type(_)
            | Value::Array { .. }
            | Value::Error => None,
        }
    }

    /// The value as a real (IEEE 1364-2005 §4.8.2, §5.4.1).
    pub fn to_f64(&self) -> Option<f64> {
        match self {
            Value::Int(bits, sign) => {
                if !bits.is_two_state() {
                    return None;
                }
                Some(match self.to_i128() {
                    Some(value) if *sign == Sign::Signed => value as f64,
                    _ => {
                        let width = bits.width() as usize;
                        let mut lanes: Vec<u64> = bits.one_plane().to_vec();
                        let negative = *sign == Sign::Signed
                            && width > 0
                            && lanes[(width - 1) / 64] >> ((width - 1) % 64) & 1 == 1;
                        if negative {
                            // Two's complement magnitude at the value's width.
                            let mut carry = true;
                            for lane in lanes.iter_mut() {
                                let (sum, overflow) = (!*lane).overflowing_add(carry as u64);
                                *lane = sum;
                                carry = overflow;
                            }
                            if !width.is_multiple_of(64) {
                                let last = lanes.len() - 1;
                                lanes[last] &= (1u64 << (width % 64)) - 1;
                            }
                        }
                        let mut value = 0f64;
                        for lane in lanes.iter().rev() {
                            value = value * 18446744073709551616.0 + *lane as f64;
                        }
                        if negative {
                            -value
                        } else {
                            value
                        }
                    }
                })
            }
            Value::Real(real) => Some(*real),
            Value::Str(_) | Value::Type(_) | Value::Array { .. } | Value::Error => None,
        }
    }

    /// Whether a value is true: `x` when an unknown bit makes the answer
    /// ambiguous (IEEE 1364-2005 §5.1.9). A string is an unsigned vector in
    /// an expression, eight bits a character, so it is true when a byte is
    /// not zero (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9).
    pub fn truth(&self) -> Option<bool> {
        match self {
            Value::Int(bits, _) => bits.truth(),
            Value::Real(real) => Some(*real != 0.0),
            Value::Str(bytes) => Some(bytes.iter().any(|&byte| byte != 0)),
            Value::Type(_) | Value::Array { .. } | Value::Error => None,
        }
    }

    /// The value as `$display` writes it with `%0d`: an integer in decimal,
    /// with its sign (IEEE 1364-2005 §17.1.1.2), and, for a value that is
    /// not two-state, [`unknown_letter`].
    pub fn format_decimal(&self) -> String {
        match self {
            Value::Int(bits, sign) => {
                if !bits.is_two_state() {
                    return unknown_letter(&bits.to_bits()).to_owned();
                }
                let negative = *sign == Sign::Signed
                    && bits.width() > 0
                    && bits.bit(bits.width() - 1) == Bit::One;
                let magnitude = if negative {
                    bits.neg(bits.width(), Sign::Unsigned)
                } else {
                    bits.clone()
                };
                let mut digits = Vec::new();
                let mut limbs: Vec<u64> = magnitude.one_plane().to_owned();
                loop {
                    let mut remainder = 0u128;
                    let mut all_zero = true;
                    for lane in limbs.iter_mut().rev() {
                        let current = remainder << 64 | u128::from(*lane);
                        *lane = u64::try_from(current / 10).unwrap_or(u64::MAX);
                        remainder = current % 10;
                        if *lane != 0 {
                            all_zero = false;
                        }
                    }
                    digits.push(b'0' + remainder as u8);
                    if all_zero {
                        break;
                    }
                }
                digits.reverse();
                let digits = String::from_utf8(digits).expect("decimal digits");
                if negative {
                    format!("-{digits}")
                } else {
                    digits
                }
            }
            Value::Real(real) => format!("{}", real.round()),
            Value::Str(bytes) => String::from_utf8_lossy(bytes).into_owned(),
            Value::Type(ty) => ty.to_string(),
            Value::Array { elements, .. } => {
                let shown: Vec<String> = elements.iter().map(Value::format_decimal).collect();
                format!("'{{{}}}", shown.join(", "))
            }
            Value::Error => "<error>".to_owned(),
        }
    }
}

/// The letter `$display` writes with `%0d` for the bits of a value that is
/// not two-state, as Icarus Verilog 13.0 and Verilator 5.054 write it: `x`
/// when every bit is `x`, `X` when some are, `z` when every bit is `z` and
/// `Z` when some are and none is `x`, so that a value with `x` and `z`
/// prints `X`.
fn unknown_letter(bits: &[Bit]) -> &'static str {
    let x_bits = bits.iter().filter(|&&bit| bit == Bit::X).count();
    let z_bits = bits.iter().filter(|&&bit| bit == Bit::Z).count();
    if x_bits > 0 {
        if x_bits == bits.len() {
            "x"
        } else {
            "X"
        }
    } else if z_bits == bits.len() {
        "z"
    } else {
        "Z"
    }
}
