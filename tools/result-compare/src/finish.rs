//! The `$finish` time of a run, read from the line the simulator prints
//! when the design finishes.

use crate::vcd::TimeUnit;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishTime {
    pub femtoseconds: u128,
    /// Half the unit the log prints the time in: Verilator rounds its
    /// `$finish` time to a whole number of that unit, so the time is
    /// known to within it. Icarus prints the time in the simulation's
    /// precision, and the slack is 0.
    pub slack: u128,
    /// The time as the log prints it, for the divergence message.
    pub text: String,
}

/// Icarus Verilog 13.0 prints `<file>:<line>: $finish called at <time> (<unit>)`;
/// Verilator 5.x prints `- Verilator: $finish at <time><unit>;`.
const ANCHORS: [&str; 2] = ["$finish called at ", "$finish at "];

fn after_anchor<'a>(text: &'a str, anchor: &str) -> Option<&'a str> {
    let start = text.rfind(anchor)? + anchor.len();
    Some(&text[start..])
}

fn femtoseconds(text: &str) -> Option<(u128, u128, String)> {
    let rest = text.trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let mut rest = &rest[digits.len()..];
    let mut fraction = String::new();
    if let Some(after_dot) = rest.strip_prefix('.') {
        fraction = after_dot
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        rest = &after_dot[fraction.len()..];
    }
    let bare = rest.trim_start();
    let (rest, parenthesised) = match bare.strip_prefix('(') {
        Some(after) => (after, true),
        None => (bare, false),
    };
    let scale_word: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let rest = &rest[scale_word.len()..];
    let unit_word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let unit = TimeUnit::parse(&unit_word)?;
    // Icarus prints the simulation precision as `(<multiplier><unit>)`, e.g.
    // `(10ps)`, and the time in multiples of it; a bare unit is a multiplier of 1.
    let multiplier: u128 = if scale_word.is_empty() {
        1
    } else {
        scale_word.parse().ok()?
    };
    let per_unit = u128::from(unit.femtoseconds()) * multiplier;
    let whole: u128 = digits.parse().ok()?;
    let scale = 10_u128.pow(u32::try_from(fraction.len()).ok()?);
    let part: u128 = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u128>().ok()? * per_unit / scale
    };
    let amount = match fraction.is_empty() {
        true => digits,
        false => format!("{digits}.{fraction}"),
    };
    let (written, slack) = match parenthesised {
        true => (format!("{amount} ({scale_word}{unit_word})"), 0),
        false => (
            format!("{amount}{unit_word}"),
            u128::from(unit.femtoseconds()) / 2,
        ),
    };
    Some((whole * per_unit + part, slack, written))
}

pub fn from_log(text: &str) -> Option<FinishTime> {
    let anchor = ANCHORS.iter().find(|anchor| text.contains(**anchor))?;
    let (femtoseconds, slack, written) = femtoseconds(after_anchor(text, anchor)?)?;
    Some(FinishTime {
        femtoseconds,
        slack,
        text: written,
    })
}
