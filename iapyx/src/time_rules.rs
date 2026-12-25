//! The rule of a `timeunit` or a `timeprecision` declaration, read once for
//! the flat scope of the typing layer and for elaboration (IEEE 1800-2017
//! §3.14.2).

use iapyx_syntax::ast::TimeunitDecl;

use crate::design::{Scale, TimeScale};

/// The scale of a scope after a declaration of it, over `current`: what the
/// scope holds so far, `None` where nothing has given it a scale. The error
/// says why the declaration is refused, which leaves the scale as it was.
///
/// Each keyword changes its own part and leaves the other, and a `timeunit`
/// with a `/` changes both. A scope with no scale takes its unit for a
/// precision it does not declare. One that declares a precision alone is in
/// the default unit, [`TimeScale::DEFAULT`], or in the precision where that
/// is the longer time.
///
/// The declarations of a scope may pass through a precision longer than the
/// unit, so the result is read through [`TimeScale::coherent`].
pub(crate) fn declare(
    current: Option<TimeScale>,
    declaration: &TimeunitDecl,
) -> Result<TimeScale, String> {
    let read = |text: &str| {
        time_literal(text).ok_or_else(|| format!("`{text}` does not read as a time unit"))
    };
    let first = read(declaration.unit().unwrap_or_default())?;
    if declaration.keyword() != Some("timeunit") {
        let default = TimeScale::DEFAULT.unit;
        let unit = current.map_or_else(
            || {
                if first.femtoseconds() > default.femtoseconds() {
                    first
                } else {
                    default
                }
            },
            |scale| scale.unit,
        );
        return Ok(TimeScale {
            unit,
            precision: first,
        });
    }
    let precision = match declaration.precision() {
        Some(text) => {
            let precision = read(text)?;
            if precision.femtoseconds() > first.femtoseconds() {
                let unit = declaration.unit().unwrap_or_default();
                return Err(format!(
                    "`{unit} / {text}` gives a precision longer than its unit"
                ));
            }
            precision
        }
        None => current.map_or(first, |scale| scale.precision),
    };
    Ok(TimeScale {
        unit: first,
        precision,
    })
}

/// The time literal of a declaration as a scale: 1, 10 or 100 of a unit. The
/// number may be written with a fraction of zeros, `1.0ns`, as the
/// `time_literal` production takes a fixed-point number (IEEE 1800-2017
/// §5.8). An underscore may separate its digits (§5.7.1), but may not be the
/// first character of a part of it: `1_0ns` reads as `10ns`.
fn time_literal(text: &str) -> Option<Scale> {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '_' && c != '.')
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(end);
    let (integer, fraction) = match number.split_once('.') {
        Some((integer, fraction)) => (integer, Some(fraction)),
        None => (number, None),
    };
    let starts_with_a_digit = |part: &str| part.starts_with(|c: char| c.is_ascii_digit());
    if !starts_with_a_digit(integer) {
        return None;
    }
    if fraction.is_some_and(|f| !starts_with_a_digit(f) || f.chars().any(|c| !"0_".contains(c))) {
        return None;
    }
    let digits: String = integer.chars().filter(|&c| c != '_').collect();
    Scale::parse(&format!("{digits}{unit}"))
}

#[cfg(test)]
mod tests {
    use super::time_literal;
    use crate::design::Scale;

    #[test]
    fn a_time_literal_is_one_ten_or_a_hundred_of_a_unit() {
        for (text, same) in [
            ("1ns", "1ns"),
            ("1.0ns", "1ns"),
            ("10.00 us", "10us"),
            ("1_0ns", "10ns"),
            ("1_0.0_0ps", "10ps"),
            ("100_.0fs", "100fs"),
        ] {
            assert_eq!(time_literal(text), Scale::parse(same), "{text}");
        }
        for text in [
            "", "ns", "2ns", "1.5ns", "1.ns", ".1ns", "1._0ns", "_1ns", "1.0.0ns", "0.1ns", "1NS",
        ] {
            assert_eq!(time_literal(text), None, "{text}");
        }
    }
}
