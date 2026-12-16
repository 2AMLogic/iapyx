//! A constant value: an integral value of a width and a signedness, a real,
//! or a string.
//!
//! The bits of an integral value are a [`Vec4`] of `iapyx-value`, so `x`
//! and `z` travel through constant expressions the way they do through the
//! operators of the standard. A real that an unknown bit produced is NaN.

use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::{DataType, RealType};

/// A constant value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    /// The bits of an integral value, read as two's complement when the sign
    /// is signed.
    Int(Vec4, Sign),
    /// A real; NaN when the value is unknown.
    Real(f64),
    /// A SystemVerilog string stores bytes.
    Str(Vec<u8>),
}

impl Value {
    /// The low `width` bits of `value` (IEEE 1364-2005 §5.4.1 truncates a
    /// value assigned to a narrower variable).
    pub fn int(value: i128, width: u32, sign: Sign) -> Value {
        Value::Int(Vec4::from_u128(width, value as u128), sign)
    }

    /// The bits with their sign.
    pub fn from_bits(bits: Vec4, sign: Sign) -> Value {
        Value::Int(bits, sign)
    }

    /// One bit: `1` for `true` and `0` for `false`, unsigned.
    pub fn bit(value: bool) -> Value {
        Value::int(i128::from(value), 1, Sign::Unsigned)
    }

    /// The single bit of a comparison or a reduction: `x` for [`Bit::X`].
    pub fn from_bit(bit: Bit) -> Value {
        match bit {
            Bit::Zero => Value::bit(false),
            Bit::One => Value::bit(true),
            Bit::X => Value::unknown(1, Sign::Unsigned),
            Bit::Z => Value::unknown(1, Sign::Unsigned),
        }
    }

    /// Every bit `x`: the value of what is not known.
    pub fn unknown(width: u32, sign: Sign) -> Value {
        Value::Int(Vec4::unknown(width), sign)
    }

    /// Every bit the same: what `'0`, `'1`, `'x` and `'z` fill a context with.
    pub fn filled(bit: Bit, width: u32, sign: Sign) -> Value {
        Value::Int(Vec4::filled(width, bit), sign)
    }

    pub fn real(value: f64) -> Value {
        Value::Real(value)
    }

    /// The bits of a string: each byte eight bits, the first character the
    /// most significant, unsigned (IEEE 1364-2005 §2.6.1; IEEE 1800-2017
    /// §5.9).
    pub fn string_bits(text: &str) -> Vec4 {
        Self::byte_string_bits(text.as_bytes())
    }

    pub(crate) fn byte_string_bits(bytes: &[u8]) -> Vec4 {
        let bits: Vec<Bit> = bytes
            .iter()
            .flat_map(|byte| {
                (0..8)
                    .rev()
                    .map(move |bit| Bit::from_bool(byte >> bit & 1 == 1))
            })
            .collect();
        Vec4::from_bits(&bits)
    }

    /// A string constant from UTF-8 text.
    pub fn string(text: &str) -> Value {
        Value::Str(text.as_bytes().to_vec())
    }

    /// The bits of an integral value.
    pub fn bits(&self) -> Option<&Vec4> {
        match self {
            Value::Int(bits, _) => Some(bits),
            Value::Real(_) | Value::Str(_) => None,
        }
    }

    /// The real, or the integral value read as a real; `None` for a string
    /// and when an integral value has an unknown bit.
    pub fn as_real(&self) -> Option<f64> {
        match self {
            Value::Real(real) => Some(*real),
            Value::Int(bits, sign) if bits.is_two_state() => Some(real_of_bits(bits, *sign)),
            Value::Int(_, _) | Value::Str(_) => None,
        }
    }

    /// The string's bytes.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Value::Str(bytes) => Some(bytes),
            Value::Int(_, _) | Value::Real(_) => None,
        }
    }

    /// The string as text when its bytes are valid UTF-8.
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(self.as_bytes()?).ok()
    }

    /// Whether the value is not known: an integral value with an `x` or a
    /// `z`, or a real that is NaN.
    pub fn is_unknown(&self) -> bool {
        match self {
            Value::Int(bits, _) => !bits.is_two_state(),
            Value::Real(real) => real.is_nan(),
            Value::Str(_) => false,
        }
    }

    /// The width of an integral value.
    pub fn width(&self) -> Option<u32> {
        self.bits().map(Vec4::width)
    }

    /// The signedness of an integral value.
    pub fn sign(&self) -> Option<Sign> {
        match self {
            Value::Int(_, sign) => Some(*sign),
            Value::Real(_) | Value::Str(_) => None,
        }
    }

    /// The bits of an integral value as an unsigned number, when every bit
    /// is known and they fit in 128.
    pub fn to_u128(&self) -> Option<u128> {
        self.bits()?.to_u128()
    }

    /// The integral value as a signed number, read with its own sign, when
    /// every bit is known and it fits in 128.
    pub fn to_i128(&self) -> Option<i128> {
        let bits = self.bits()?;
        let magnitude = bits.to_u128()?;
        match self {
            Value::Int(_, Sign::Signed)
                if bits.width() < 128 && magnitude >> (bits.width() - 1) & 1 == 1 =>
            {
                Some(magnitude as i128 - (1i128 << bits.width()))
            }
            _ => Some(magnitude as i128),
        }
    }

    /// Whether the value is true: `None` when an unknown bit decides it
    /// (IEEE 1364-2005 §5.1.4).
    pub fn truth(&self) -> Option<bool> {
        match self {
            Value::Int(bits, _) => bits.truth(),
            Value::Real(real) => (!real.is_nan()).then_some(*real != 0.0),
            Value::Str(bytes) => Some(bytes.iter().any(|&byte| byte != 0)),
        }
    }

    /// The bits of an unknown integral value, or `None` when they are all
    /// known: what an operator that an unknown bit makes unknown returns.
    pub fn unknown_bits(&self) -> Option<Vec4> {
        match self {
            Value::Int(bits, _) => (!bits.is_two_state()).then(|| bits.clone()),
            Value::Real(_) | Value::Str(_) => None,
        }
    }

    /// The integral value extended or truncated to `width` bits: the sign
    /// bit fills when `fill` is signed, zeros otherwise (IEEE 1364-2005
    /// §5.4.1). The value keeps its own signedness. A real or a string is
    /// returned as it is.
    pub fn resized(&self, width: u32, fill: Sign) -> Value {
        match self {
            Value::Int(bits, sign) => Value::Int(bits.resized(width, fill), *sign),
            Value::Real(_) | Value::Str(_) => self.clone(),
        }
    }

    /// The value assigned to a variable of type `target` (IEEE 1364-2005
    /// §5.4.1, §5.4.2; IEEE 1800-2017 §6.3.2, §6.12, §11.8.2): an integral
    /// value is extended by its own signedness and truncated, a real rounds
    /// half away from zero, an `x` or a `z` becomes `0` in a two-state type,
    /// and a string is its bytes. A value that cannot take the type is
    /// returned as it is, for the caller to report.
    pub fn convert_to(&self, target: &DataType) -> Value {
        match target {
            DataType::Vector(vector) => {
                let width = vector.width();
                let sign = vector.sign;
                match self {
                    Value::Int(bits, own) => {
                        let mut converted = bits.resized(width, *own);
                        if vector.element.is_two_state() {
                            converted = collapse_unknown(&converted);
                        }
                        Value::Int(converted, sign)
                    }
                    Value::Real(real) => {
                        Value::Int(round_to_bits(*real, width, target.is_two_state()), sign)
                    }
                    Value::Str(bytes) => Value::Int(
                        Value::byte_string_bits(bytes).resized(width, Sign::Unsigned),
                        sign,
                    ),
                }
            }
            DataType::Struct(record) if record.packed => {
                let width = record.width();
                let sign = record.sign;
                match self {
                    Value::Int(bits, own) => Value::Int(bits.resized(width, *own), sign),
                    Value::Real(real) => {
                        Value::Int(round_to_bits(*real, width, target.is_two_state()), sign)
                    }
                    Value::Str(bytes) => Value::Int(
                        Value::byte_string_bits(bytes).resized(width, Sign::Unsigned),
                        sign,
                    ),
                }
            }
            DataType::Enum(enumeration) => self.convert_to(&enumeration.base),
            DataType::Real(RealType::Shortreal) => {
                let rounded = match self {
                    Value::Int(bits, sign) => shortreal_of_bits(bits, *sign),
                    Value::Real(real) => *real as f32,
                    Value::Str(_) => f32::NAN,
                };
                Value::Real(f64::from(rounded))
            }
            DataType::Real(_) => Value::Real(self.as_real().unwrap_or(f64::NAN)),
            DataType::String => match self {
                Value::Str(_) => self.clone(),
                Value::Real(real) => Value::Str(real.to_string().into_bytes()),
                Value::Int(bits, _) => Value::Str(bytes_of(bits)),
            },
            DataType::Array(_)
            | DataType::Struct(_)
            | DataType::Chandle
            | DataType::Event
            | DataType::Void
            | DataType::Named(_)
            | DataType::Error => self.clone(),
        }
    }

    /// Whether the integral value fills every one of its bits with `bit`.
    pub fn is_filled_with(&self, bit: Bit) -> bool {
        match self {
            Value::Int(bits, _) => (0..bits.width()).all(|i| bits.bit(i) == bit),
            Value::Real(_) | Value::Str(_) => false,
        }
    }
}

/// Round an integer directly to binary32. Rounding via binary64 can lose
/// the bit that decides which side of a binary32 midpoint the integer is on.
fn shortreal_of_bits(bits: &Vec4, sign: Sign) -> f32 {
    if !bits.is_two_state() {
        return f32::NAN;
    }
    let negative = sign.is_signed() && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One;
    let absolute;
    let magnitude = if negative {
        absolute = bits.neg(bits.width(), sign);
        &absolute
    } else {
        bits
    };
    // Every finite binary32 magnitude fits in an unsigned 128-bit integer.
    let value = if (128..magnitude.width()).any(|i| magnitude.bit(i) == Bit::One) {
        f32::INFINITY
    } else {
        magnitude
            .resized(magnitude.width().min(128), Sign::Unsigned)
            .to_u128()
            .unwrap_or(0) as f32
    };
    if negative {
        -value
    } else {
        value
    }
}

/// Convert a known integer's magnitude to binary64 after taking its sign
/// in two's complement.
fn real_of_bits(bits: &Vec4, sign: Sign) -> f64 {
    if sign.is_signed() && bits.width() > 0 && bits.bit(bits.width() - 1) == Bit::One {
        return -unsigned_real(&bits.neg(bits.width(), sign));
    }
    unsigned_real(bits)
}

fn unsigned_real(bits: &Vec4) -> f64 {
    if let Some(value) = bits.to_u128() {
        return value as f64;
    }
    let words = bits.one_plane();
    let Some(last) = words.iter().rposition(|&word| word != 0) else {
        return 0.0;
    };
    let width = last as u32 * 64 + (64 - words[last].leading_zeros());
    if width > 1024 {
        return f64::INFINITY;
    }
    // Retain the leading 53 bits and round once, using the next bit and
    // every bit below it to distinguish a tie from a value above halfway.
    let discarded = width.saturating_sub(f64::MANTISSA_DIGITS);
    let mut significand = (discarded..width).rev().fold(0u64, |value, i| {
        (value << 1) | u64::from(bits.bit(i) == Bit::One)
    });
    if discarded > 0
        && bits.bit(discarded - 1) == Bit::One
        && (significand & 1 == 1 || (0..discarded - 1).any(|i| bits.bit(i) == Bit::One))
    {
        significand += 1;
    }
    significand as f64 * 2f64.powi(discarded as i32)
}

/// Every `x` and `z` of a two-state conversion becomes `0` (IEEE 1800-2017
/// §6.3.2: a two-state type holds no other value).
fn collapse_unknown(bits: &Vec4) -> Vec4 {
    let mut converted = Vec4::zero(bits.width());
    for i in 0..bits.width() {
        if bits.bit(i) == Bit::One {
            converted.set_bit(i, Bit::One);
        }
    }
    converted
}

/// A real as the bits of an integral type: rounded half away from zero
/// (IEEE 1364-2005 §5.4.1), then truncated to `width`. NaN is all `x`, or
/// all `0` in a two-state type; a value too large for the type wraps, as a
/// real assigned to an integer does.
fn round_to_bits(real: f64, width: u32, two_state: bool) -> Vec4 {
    if real.is_nan() {
        return if two_state {
            Vec4::zero(width)
        } else {
            Vec4::unknown(width)
        };
    }
    let rounded = if real < 0.0 {
        (real - 0.5).ceil()
    } else {
        (real + 0.5).floor()
    };
    if rounded.abs() >= 340282366920938463463374607431768211456.0 {
        return if real < 0.0 {
            Vec4::ones(width)
        } else {
            Vec4::zero(width)
        };
    }
    let integer = rounded as i128;
    Vec4::from_u128(width, integer as u128)
}

/// The bytes of an integral value, most significant first, without the
/// leading zero bytes a string does not hold (IEEE 1800-2017 §6.16).
fn bytes_of(bits: &Vec4) -> Vec<u8> {
    (0..bits.width())
        .rev()
        .step_by(8)
        .map(|top| {
            let count = 8.min(top + 1);
            (0..count).fold(0u8, |byte, offset| {
                byte << 1 | u8::from(bits.bit(top - offset) == Bit::One)
            })
        })
        .skip_while(|byte| *byte == 0)
        .collect()
}

impl core::fmt::Display for Value {
    /// What `%b` prints for an integral value inside its width, `width'b`
    /// and its bits; a real as Rust prints it; a string in quotes.
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Value::Int(bits, _) => write!(f, "{}'b{}", bits.width(), bits),
            Value::Real(real) => write!(f, "{real}"),
            Value::Str(bytes) => match std::str::from_utf8(bytes) {
                Ok(text) => write!(f, "{text:?}"),
                Err(_) => {
                    let escaped: String = bytes
                        .iter()
                        .flat_map(|&byte| std::ascii::escape_default(byte).map(char::from))
                        .collect();
                    write!(f, "\"{escaped}\"")
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Value;
    use crate::typing::data_type::{DataType, RealType};
    use iapyx_value::{Bit, Sign};

    #[test]
    fn integers_keep_their_width_and_sign() {
        let value = Value::int(-1, 8, Sign::Signed);
        assert_eq!(value.to_string(), "8'b11111111");
        assert_eq!(value.to_i128(), Some(-1));
        assert_eq!(value.to_u128(), Some(255));
        assert_eq!(Value::int(300, 8, Sign::Unsigned).to_i128(), Some(44));
        assert_eq!(Value::int(5, 200, Sign::Unsigned).to_i128(), None);
        assert_eq!(Value::int(-1, 128, Sign::Signed).to_i128(), Some(-1));
        assert_eq!(Value::unknown(4, Sign::Signed).to_i128(), None);
        assert!(Value::unknown(4, Sign::Signed).is_unknown());
        assert_eq!(Value::unknown(4, Sign::Signed).width(), Some(4));
        assert_eq!(Value::unknown(4, Sign::Signed).sign(), Some(Sign::Signed));
    }

    #[test]
    fn extension_follows_the_fill_sign() {
        let negative = Value::int(-1, 8, Sign::Signed);
        assert_eq!(negative.resized(16, Sign::Signed).to_i128(), Some(-1));
        assert_eq!(negative.resized(16, Sign::Unsigned).to_i128(), Some(255));
        assert_eq!(negative.resized(4, Sign::Signed).to_string(), "4'b1111");
        assert_eq!(
            Value::unknown(8, Sign::Unsigned)
                .resized(12, Sign::Signed)
                .to_string(),
            "12'bxxxxxxxxxxxx"
        );
    }

    #[test]
    fn assignment_conversions() {
        let target = DataType::vector(16, Sign::Unsigned);
        assert_eq!(
            Value::int(-1, 8, Sign::Signed)
                .convert_to(&target)
                .to_string(),
            "16'b1111111111111111"
        );
        assert_eq!(
            Value::real(-2.5).convert_to(&target).to_string(),
            "16'b1111111111111101"
        );
        assert_eq!(
            Value::real(2.5).convert_to(&target).to_string(),
            "16'b0000000000000011"
        );
        assert_eq!(
            Value::real(3.7).convert_to(&target).to_string(),
            "16'b0000000000000100"
        );
        assert_eq!(
            Value::real(f64::NAN).convert_to(&target).to_string(),
            "16'bxxxxxxxxxxxxxxxx"
        );
        assert_eq!(
            Value::real(f64::NAN).convert_to(&DataType::int()).to_i128(),
            Some(0)
        );
        assert_eq!(
            Value::string("ab").convert_to(&target).to_string(),
            "16'b0110000101100010"
        );
        assert_eq!(
            Value::int(65, 16, Sign::Unsigned)
                .convert_to(&DataType::String)
                .as_str(),
            Some("A")
        );
        assert_eq!(
            Value::real(2.5).convert_to(&DataType::real()).as_real(),
            Some(2.5)
        );
        assert_eq!(
            Value::int(-1, 8, Sign::Signed)
                .convert_to(&DataType::real())
                .as_real(),
            Some(-1.0)
        );
        assert_eq!(
            Value::int(255, 8, Sign::Unsigned)
                .convert_to(&DataType::real())
                .as_real(),
            Some(255.0)
        );
        assert!(Value::unknown(8, Sign::Signed)
            .convert_to(&DataType::real())
            .as_real()
            .unwrap()
            .is_nan());
        assert_eq!(
            Value::int(-1, 32, Sign::Signed)
                .convert_to(&DataType::Vector(
                    crate::typing::data_type::VectorType::scalar(
                        crate::typing::data_type::ElementType::Int
                    )
                ))
                .to_i128(),
            Some(-1)
        );
        let two_state = Value::unknown(8, Sign::Unsigned).convert_to(&DataType::int());
        assert_eq!(two_state.to_i128(), Some(0));
        let single = DataType::Real(RealType::Shortreal);
        assert_eq!(
            Value::real(0.1).convert_to(&single).as_real(),
            Some(0.1f32 as f64)
        );
    }

    #[test]
    fn truth_and_strings() {
        assert_eq!(Value::bit(true).truth(), Some(true));
        assert_eq!(Value::int(0, 4, Sign::Signed).truth(), Some(false));
        assert_eq!(Value::unknown(4, Sign::Signed).truth(), None);
        assert_eq!(
            Value::from_bits(iapyx_value::Vec4::parse("1x").unwrap(), Sign::Unsigned).truth(),
            Some(true)
        );
        assert_eq!(Value::from_bit(Bit::X).to_string(), "1'bx");
        assert_eq!(Value::real(0.0).truth(), Some(false));
        assert_eq!(Value::real(f64::NAN).truth(), None);
        assert_eq!(Value::string("A").truth(), Some(true));
        assert_eq!(Value::string_bits("A").to_string(), "01000001");
        assert_eq!(Value::string("A").to_string(), "\"A\"");
        assert_eq!(
            Value::filled(Bit::One, 3, Sign::Unsigned).to_string(),
            "3'b111"
        );
        assert!(Value::filled(Bit::One, 3, Sign::Unsigned).is_filled_with(Bit::One));
        assert_eq!(Value::int(5, 8, Sign::Unsigned).unknown_bits(), None);
        assert!(Value::real(1.0).unknown_bits().is_none());
    }
}
