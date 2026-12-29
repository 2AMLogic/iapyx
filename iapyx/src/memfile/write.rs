//! Prints the words of a memory as `$writememb` and `$writememh` write them
//! (IEEE 1800-2017 §21.5).

use std::fmt::Write;

use iapyx_value::Vec4;

use super::{Base, Diagnostic, Problem, Severity};

/// The text of a memory file: one word a line with every digit of its
/// width, as [`super::read`] needs them. `words` are the elements from the
/// address `low` up. Without addresses every word is written from the
/// lowest address; with them, from `start` to `finish`, downward when
/// `start` is above `finish` (IEEE 1800-2017 §21.5.3). No address is
/// written, as the range of an unpacked array is its declaration's. An
/// address of the call that is not one of the words' is an error, and
/// nothing is written.
pub fn write(
    words: &[Vec4],
    low: i64,
    base: Base,
    start: Option<i64>,
    finish: Option<i64>,
) -> (String, Vec<Diagnostic>) {
    let mut diagnostics = Vec::new();
    let low = i128::from(low);
    let high = low + words.len() as i128 - 1;
    for (problem, which, address) in [
        (Problem::StartOutOfRange, "start", start),
        (Problem::FinishOutOfRange, "finish", finish),
    ] {
        if let Some(address) = address {
            if !(low..=high).contains(&i128::from(address)) {
                diagnostics.push(Diagnostic {
                    position: None,
                    severity: Severity::Error,
                    problem,
                    message: format!(
                        "the {which} address {address} is not one of the memory's, {low} to {high}"
                    ),
                });
                return (String::new(), diagnostics);
            }
        }
    }
    let first = start.map_or(low, i128::from);
    let last = finish.map_or(high, i128::from);
    let count = if words.is_empty() {
        0
    } else {
        first.abs_diff(last) + 1
    };
    let mut text = String::new();
    for step in 0..count {
        let address = if first <= last {
            first + step as i128
        } else {
            first - step as i128
        };
        let word = &words[(address - low) as usize];
        let _ = writeln!(text, "{}", crate::format::digits(base.into(), word));
    }
    (text, diagnostics)
}
