//! The constant values elaboration computes: the value of a parameter, of a
//! genvar at one iteration of a loop, and of a range bound (IEEE 1364-2005
//! §12.2.2; IEEE 1800 §6.20.2).

use iapyx_value::{Bit, Sign, Vec4};

use crate::design::Element;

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
    /// In a literal, [`iapyx_syntax::string::unescape`] decodes each escape
    /// as one byte (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9.2).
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
    /// Convert known packed character bits to a string (IEEE 1800 §6.16).
    pub(super) fn string_from_bits(bits: &Vec4) -> Option<Self> {
        if !bits.is_two_state() {
            return None;
        }
        Some(Self::Str(crate::typing::value::bytes_of(bits)))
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

    /// The value as a known integer that fits in 128 bits, read as two's
    /// complement for a signed value; `None` for `x` or `z` bits, a wider
    /// value, an unsigned value above `i128::MAX` or another type.
    pub fn to_i128(&self) -> Option<i128> {
        match self {
            Value::Int(bits, Sign::Signed) => crate::typing::value::signed_i128(bits),
            Value::Int(bits, _) => i128::try_from(bits.to_u128()?).ok(),
            Value::Real(_)
            | Value::Str(_)
            | Value::Type(_)
            | Value::Array { .. }
            | Value::Error => None,
        }
    }

    /// Whether the number is less than another: two integral values by what
    /// each is, whatever its width and its sign, and a real and any other by
    /// the reals they read as. False when an `x` or a `z` leaves no order, or
    /// when either is no number.
    pub(in crate::elab) fn is_below(&self, other: &Value) -> bool {
        if let (Value::Int(bits, sign), Value::Int(other, other_sign)) = (self, other) {
            // One bit more than either has holds both as signed values.
            let width = bits.width().max(other.width()) + 1;
            return bits
                .resized(width, *sign)
                .lt(&other.resized(width, *other_sign), Sign::Signed)
                == iapyx_value::Bit::One;
        }
        let known = |value: &Value| match value {
            Value::Int(bits, _) if !bits.is_two_state() => None,
            value => value.real(),
        };
        matches!((known(self), known(other)), (Some(this), Some(other)) if this < other)
    }

    /// The real a value reads as where a constant expression makes it one:
    /// an integral value by its known bits, as the typing layer converts it,
    /// with an `x` or a `z` reading 0 (IEEE 1364-2005 §4.8.2), as Icarus
    /// Verilog 13.0 and Verilator 5.054 read `8'hx1 + 0.5` as 1.5; a real as
    /// it is; and a string by its bytes, the unsigned constant it stands for
    /// (IEEE 1364-2005 §2.6.1). A `real` or a `realtime` parameter and a real
    /// generate-case comparison use this conversion. `None` for a value that
    /// is no number.
    pub(super) fn real(&self) -> Option<f64> {
        use crate::typing::Value as Typed;
        match self {
            Value::Int(bits, sign) => Typed::Int(bits.clone(), *sign).as_real(),
            Value::Real(real) => Some(*real),
            Value::Str(bytes) => {
                Typed::Int(Typed::byte_string_bits(bytes), Sign::Unsigned).as_real()
            }
            Value::Type(_) | Value::Array { .. } | Value::Error => None,
        }
    }

    /// The real a parameter of the real type `element` holds of a value:
    /// [`Value::real`] for a `real` and a `realtime`, and for a `shortreal`
    /// the value rounded to single precision once, as the typing layer casts
    /// it to `shortreal` (IEEE 1800-2017 §6.12, §6.24.1). An integral value
    /// and a string keep their bits and their sign until that conversion: a
    /// `real` on the way would round a wide one twice, and to another
    /// `shortreal` where the first rounding lands on the midpoint of two. An
    /// `x` or a `z` reads 0 and a string is the unsigned constant it stands
    /// for, as in [`Value::real`]. `None` for a value that is no number.
    pub(super) fn real_of(&self, element: Element) -> Option<f64> {
        use crate::typing::{DataType, Value as Typed};
        if element != Element::ShortReal {
            return self.real();
        }
        let typed = match self {
            Value::Int(bits, sign) => Typed::Int(bits.clone(), *sign),
            Value::Real(real) => Typed::Real(*real),
            Value::Str(bytes) => Typed::Str(bytes.clone()),
            Value::Type(_) | Value::Array { .. } | Value::Error => return None,
        };
        typed.cast_to_real(&DataType::shortreal()).as_real()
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
