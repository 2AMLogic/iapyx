//! The `$finish` time of a run, read from the line the simulator prints
//! when the design finishes.

use crate::vcd::TimeUnit;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FinishTime {
    pub femtoseconds: u128,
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

fn femtoseconds(text: &str) -> Option<(u128, String)> {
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
    let scale_word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let rest = &rest[scale_word.len()..];
    let unit_word: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let unit = TimeUnit::parse(&unit_word)?;
    let per_unit = u128::from(unit.femtoseconds());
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
    let written = match parenthesised {
        true => format!("{amount} ({scale_word}{unit_word})"),
        false => format!("{amount}{unit_word}"),
    };
    Some((whole * per_unit + part, written))
}

pub fn from_log(text: &str) -> Option<FinishTime> {
    let anchor = ANCHORS.iter().find(|anchor| text.contains(**anchor))?;
    let (femtoseconds, written) = femtoseconds(after_anchor(text, anchor)?)?;
    Some(FinishTime {
        femtoseconds,
        text: written,
    })
}
