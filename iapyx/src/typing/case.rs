//! How a `case` compares its selector with its items (IEEE 1364-2005 §9.5;
//! IEEE 1800-2017 §12.5): one rule for the statement of a constant function
//! and for the generate construct, which has no rule of its own (IEEE
//! 1364-2005 §12.4.3; IEEE 1800-2017 §27.5).

use iapyx_value::width::expression_sign;
use iapyx_value::{Bit, Sign, Vec4};

use crate::typing::data_type::DataType;
use crate::typing::evaluator::{Context, SELF};
use crate::typing::expr::{integral_bits, real_of};
use crate::typing::value::{bytes_of, convert_string_bits, Value};

/// The comparison of one `case`. The types of the selector and of all the
/// items determine it, those of the items after the match included.
#[derive(Clone, Copy, Debug)]
pub(crate) enum CaseComparison {
    /// Every expression is integral. Each is read in this context, the width
    /// of the longest, and as unsigned when one is unsigned (§12.5).
    Integral(Context),
    /// A real is among them and no string: all compare as reals, an integral
    /// expression read on its own, by its own sign and with an `x` or a `z`
    /// bit as 0 (§6.12.2).
    Real,
    /// A string is among them. Each expression is read on its own. A string
    /// and an integral value compare by their characters (§6.16), and two
    /// integral values by their bits as unsigned values, which is what the
    /// characters of a string are (§5.9).
    String,
}

impl CaseComparison {
    /// The comparison the types of the expressions determine, or the index
    /// of the first expression it cannot read: one that is neither integral,
    /// a real nor a string, or a real beside a string. An expression with no
    /// type, whose own report stands, takes no part. [`Self::refused`] gives
    /// the rule the expression at that index breaks.
    pub(crate) fn of(types: &[DataType]) -> Result<Self, usize> {
        let beside_string = types.contains(&DataType::String);
        let compares = |ty: &DataType| match ty {
            DataType::Real(_) => !beside_string,
            DataType::String | DataType::Error => true,
            ty => ty.is_integral(),
        };
        if let Some(index) = types.iter().position(|ty| !compares(ty)) {
            return Err(index);
        }
        Ok(if beside_string {
            Self::String
        } else if types.iter().any(DataType::is_real) {
            Self::Real
        } else {
            Self::Integral(Context {
                width: types.iter().filter_map(DataType::bit_width).max(),
                sign: Some(expression_sign(types.iter().filter_map(DataType::sign))),
                zero_replication: false,
            })
        })
    }

    /// The rule the expression at `index` breaks, among the `types`
    /// [`Self::of`] reads: which expression it is, the selector or an arm,
    /// what it shall be, and the type it has. Each reader of a `case`
    /// reports it in these words.
    pub(crate) fn refused(types: &[DataType], index: usize) -> String {
        let beside_string = types.contains(&DataType::String);
        let rule = match (index == 0, beside_string) {
            (true, true) => {
                "the selector of a `case` shall be integral or a string where an arm is a string"
            }
            (true, false) => "the selector of a `case` shall be integral, a real or a string",
            (false, true) => {
                "an arm of a `case` beside a string shall be a string or an integral value"
            }
            (false, false) => "an arm of a `case` shall be integral, a real or a string",
        };
        format!("{rule}, and this is a {}", types[index])
    }

    /// The context each expression is read in.
    pub(crate) fn context(self) -> Context {
        match self {
            Self::Integral(at) => at,
            Self::Real | Self::String => SELF,
        }
    }

    /// Whether an item matches the selector, each read in
    /// [`CaseComparison::context`]. `None` for a value of a type the
    /// comparison was not made from.
    pub(crate) fn matches(
        self,
        selector: &Value,
        item: &Value,
        dont_cares: DontCares,
    ) -> Option<bool> {
        Some(match (self, selector, item) {
            (Self::Integral(at), selector, item) => dont_cares.equal(
                &integral_bits(selector)?,
                &integral_bits(item)?,
                at.sign.unwrap_or_default(),
            ),
            (Self::Real, selector, item) => real_of(selector)? == real_of(item)?,
            (Self::String, Value::Str(selector), Value::Str(item)) => selector == item,
            (Self::String, Value::Int(selector, _), Value::Int(item, _)) => {
                dont_cares.equal(selector, item, Sign::Unsigned)
            }
            (Self::String, Value::Str(text), Value::Int(bits, _))
            | (Self::String, Value::Int(bits, _), Value::Str(text)) => {
                // An assignment to a string gives the characters of known
                // bits. An unknown bit is in no character, so the bits of
                // the string are compared, and only a do-not-care passes.
                if bits.is_two_state() {
                    bytes_of(bits) == *text
                } else {
                    let width = bits.width().max(8 * text.len() as u32);
                    dont_cares.equal(&convert_string_bits(text, width), bits, Sign::Unsigned)
                }
            }
            (Self::String, ..) => return None,
        })
    }
}

/// The bits a comparison passes over in the selector and in the items: none
/// for `case`, `z` for `casez`, `x` and `z` for `casex` (IEEE 1364-2005
/// §9.5.1; IEEE 1800-2017 §12.5.1).
#[derive(Clone, Copy, Debug)]
pub(crate) enum DontCares {
    None,
    Z,
    XAndZ,
}

impl DontCares {
    /// The do-not-cares of a `case` that starts with `keyword`.
    pub(crate) fn of_keyword(keyword: &str) -> Self {
        match keyword {
            "casez" => Self::Z,
            "casex" => Self::XAndZ,
            _ => Self::None,
        }
    }

    fn holds(self, bit: Bit) -> bool {
        match self {
            Self::None => false,
            Self::Z => bit == Bit::Z,
            Self::XAndZ => matches!(bit, Bit::X | Bit::Z),
        }
    }

    /// Whether every bit of two vectors is the same or a do-not-care, the
    /// shorter vector extended by `sign`.
    pub(super) fn equal(self, first: &Vec4, second: &Vec4, sign: Sign) -> bool {
        let width = first.width().max(second.width());
        let (first, second) = (first.resized(width, sign), second.resized(width, sign));
        (0..width).all(|index| {
            let (first, second) = (first.bit(index), second.bit(index));
            first == second || self.holds(first) || self.holds(second)
        })
    }
}
