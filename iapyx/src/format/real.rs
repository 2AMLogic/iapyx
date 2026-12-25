//! `%e`, `%f` and `%g`, as C's `printf` writes them, which is what IEEE
//! 1364-2005 §17.1.1.2 refers these conversions to.

use super::{Spec, MAX_PRECISION};

fn special(value: f64) -> Option<String> {
    if value.is_nan() {
        // The sign of a NaN differs between platforms.
        Some("nan".to_owned())
    } else if value.is_infinite() {
        Some(if value < 0.0 { "-inf" } else { "inf" }.to_owned())
    } else {
        None
    }
}

pub(super) fn fixed(value: f64, precision: usize) -> String {
    let precision = precision.min(MAX_PRECISION);
    special(value).unwrap_or_else(|| format!("{value:.precision$}"))
}

/// The mantissa and the decimal exponent of a finite value.
fn parts(value: f64, precision: usize) -> (String, i32) {
    let text = format!("{value:.precision$e}");
    match text.split_once('e') {
        Some((mantissa, exponent)) => (mantissa.to_owned(), exponent.parse().unwrap_or(0)),
        None => (text, 0),
    }
}

fn with_exponent(mantissa: &str, exponent: i32) -> String {
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.unsigned_abs())
}

fn scientific(value: f64, precision: usize) -> String {
    special(value).unwrap_or_else(|| {
        let (mantissa, exponent) = parts(value, precision);
        with_exponent(&mantissa, exponent)
    })
}

/// `%g`, and `%#g` when `keep` is set: the zeros and the point stay.
pub(super) fn general(value: f64, precision: usize, keep: bool) -> String {
    if let Some(text) = special(value) {
        return text;
    }
    let significant = precision.clamp(1, MAX_PRECISION);
    let (mantissa, exponent) = parts(value, significant - 1);
    let trim = |text: String| {
        if text.contains('.') {
            if keep {
                text
            } else {
                text.trim_end_matches('0').trim_end_matches('.').to_owned()
            }
        } else if keep {
            format!("{text}.")
        } else {
            text
        }
    };
    match usize::try_from(exponent) {
        Ok(places) if places >= significant => with_exponent(&trim(mantissa), exponent),
        _ if exponent < -4 => with_exponent(&trim(mantissa), exponent),
        _ => {
            let decimals = i64::try_from(significant).unwrap_or(0) - 1 - i64::from(exponent);
            let decimals = usize::try_from(decimals).unwrap_or(0);
            trim(format!("{value:.decimals$}"))
        }
    }
}

pub(super) fn write(spec: Spec, letter: u8, value: f64, out: &mut Vec<u8>) {
    let precision = spec.precision.unwrap_or(6);
    let text = match letter {
        b'e' => scientific(value, precision),
        b'f' => fixed(value, precision),
        _ => general(value, precision, false),
    };
    let width = spec.width.unwrap_or(0);
    let fill = if value.is_finite() { spec.fill() } else { b' ' };
    match text.strip_prefix('-') {
        Some(magnitude) if fill == b'0' => {
            out.push(b'-');
            spec.pad(out, magnitude.as_bytes(), width.saturating_sub(1), fill);
        }
        _ => spec.pad(out, text.as_bytes(), width, fill),
    }
}
