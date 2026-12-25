//! `%t` under `$timeformat` (IEEE 1364-2005 §17.3.2; IEEE 1800-2017 §20.4.2).

use iapyx_value::{Sign, Vec4};

use super::{integer, real, Argument, Context, Problem, Spec, TimeFormat, MAX_FIELD_WIDTH};

/// The width of `%t` before any `$timeformat`.
const DEFAULT_WIDTH: u32 = 20;

pub(super) fn write(
    spec: Spec,
    argument: &Argument,
    bits: Option<(&Vec4, Sign)>,
    context: &Context<'_>,
    out: &mut Vec<u8>,
) -> Result<(), Problem> {
    let default;
    let format = match context.time_format {
        Some(format) => format,
        None => {
            default = TimeFormat {
                units: context.time_precision,
                precision: 0,
                suffix: Vec::new(),
                min_width: DEFAULT_WIDTH,
            };
            &default
        }
    };
    // Powers of ten from the caller's unit to the unit written.
    let shift = i32::from(context.time_unit) - i32::from(format.units);
    let precision = (format.precision as usize).min(super::MAX_PRECISION);
    let text = match (bits, argument) {
        (Some((bits, sign)), _) => shifted(&integer::decimal(bits, sign), shift, precision),
        (None, Argument::Real(value) | Argument::Realtime(value)) => {
            real::fixed(value * 10f64.powi(shift), precision)
        }
        _ => return Err(Problem::Incompatible),
    };
    let mut text = text.into_bytes();
    let room = MAX_FIELD_WIDTH.saturating_sub(text.len());
    text.extend(format.suffix.iter().take(room));
    let width = spec
        .width
        .unwrap_or_else(|| (format.min_width as usize).min(MAX_FIELD_WIDTH));
    spec.pad(out, &text, width, spec.fill());
    Ok(())
}

/// An integral time moved `shift` decimal places and cut, not rounded, after
/// `precision` decimals, as Icarus Verilog does. The letter of an unknown value
/// moves as a digit does.
fn shifted(number: &str, shift: i32, precision: usize) -> String {
    let (sign, digits) = match number.strip_prefix('-') {
        Some(digits) => ("-", digits),
        None => ("", number),
    };
    let mut whole;
    let mut fraction;
    if let Ok(up) = usize::try_from(shift) {
        whole = digits.to_owned();
        if digits != "0" {
            whole.extend(std::iter::repeat_n('0', up));
        }
        fraction = String::new();
    } else {
        let down = shift.unsigned_abs() as usize;
        if digits.len() > down {
            let (high, low) = digits.split_at(digits.len() - down);
            whole = high.to_owned();
            fraction = low.to_owned();
        } else {
            whole = "0".to_owned();
            fraction = "0".repeat(down - digits.len());
            fraction.push_str(digits);
        }
    }
    fraction.truncate(precision);
    fraction.extend(std::iter::repeat_n('0', precision - fraction.len()));
    if precision > 0 {
        whole.push('.');
        whole.push_str(&fraction);
    }
    format!("{sign}{whole}")
}
