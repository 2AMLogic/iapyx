//! Compares two dumps signal by signal at each time, under the
//! end-of-time-step rule written down in `docs/comparison.md`: the values
//! a dump holds after every change at one time are applied are compared,
//! and the order of the changes within that time is not.

use std::collections::HashMap;

use crate::value::{Bit, Value};
use crate::vcd::{Dump, VarKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Compare only the signals both dumps declare, instead of requiring
    /// every signal of either dump in the other.
    pub intersection: bool,
    /// Start comparing a signal at the first time the reference holds a
    /// known bit in it: while the reference value is all `x` and `z`, the
    /// actual is not compared. For a two-state simulator beside a
    /// four-state one, which read a design's initial `x` as `0`.
    pub known_start: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub signals: usize,
    pub time_steps: usize,
    pub first_time: Option<u128>,
    pub last_time: Option<u128>,
    pub only_in_reference: Vec<String>,
    pub only_in_actual: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Divergence {
    SignalSet {
        only_in_reference: Vec<String>,
        only_in_actual: Vec<String>,
    },
    Declaration {
        path: String,
        reference: String,
        actual: String,
    },
    Value {
        time: u128,
        path: String,
        reference: String,
        actual: String,
    },
}

fn unknown(value: &Value) -> bool {
    match value {
        Value::Bits(bits) => bits.iter().all(|bit| matches!(bit, Bit::X | Bit::Z)),
        Value::Real(_) | Value::Text(_) => false,
    }
}

fn same(reference: &Value, actual: &Value) -> bool {
    match (reference, actual) {
        (Value::Real(a), Value::Real(b)) => a == b || (a.is_nan() && b.is_nan()),
        _ => reference == actual,
    }
}

fn describe(variable: &crate::vcd::Variable) -> String {
    match variable.kind {
        VarKind::Bits => format!("{} bits", variable.width),
        VarKind::Real => "a real".to_string(),
        VarKind::Text => "a string".to_string(),
    }
}

fn shown(value: &Option<Value>) -> String {
    value
        .as_ref()
        .map(Value::display)
        .unwrap_or_else(|| "no value".to_string())
}

fn femtoseconds(dump: &Dump) -> Vec<u128> {
    let per_tick = dump.timescale.femtoseconds_per_tick();
    dump.steps
        .iter()
        .map(|step| u128::from(step.time) * per_tick)
        .collect()
}

/// A divergence time in the ticks of `timescale`; in femtoseconds when
/// the ticks of that timescale do not divide it evenly.
pub fn format_time(femtoseconds: u128, timescale: crate::vcd::Timescale) -> String {
    let per_tick = timescale.femtoseconds_per_tick();
    match femtoseconds % per_tick {
        0 => format!("{} ({})", femtoseconds / per_tick, timescale.display()),
        _ => format!("{femtoseconds} fs"),
    }
}

pub fn compare(reference: &Dump, actual: &Dump, options: Options) -> Result<Summary, Divergence> {
    let actual_index: HashMap<&str, usize> = actual
        .variables
        .iter()
        .enumerate()
        .map(|(index, variable)| (variable.path.as_str(), index))
        .collect();
    let reference_index: HashMap<&str, usize> = reference
        .variables
        .iter()
        .enumerate()
        .map(|(index, variable)| (variable.path.as_str(), index))
        .collect();
    let only_in_reference: Vec<String> = reference
        .variables
        .iter()
        .filter(|variable| !actual_index.contains_key(variable.path.as_str()))
        .map(|variable| variable.path.clone())
        .collect();
    let only_in_actual: Vec<String> = actual
        .variables
        .iter()
        .filter(|variable| !reference_index.contains_key(variable.path.as_str()))
        .map(|variable| variable.path.clone())
        .collect();
    if !options.intersection && (!only_in_reference.is_empty() || !only_in_actual.is_empty()) {
        return Err(Divergence::SignalSet {
            only_in_reference,
            only_in_actual,
        });
    }
    let reference_to_actual: Vec<Option<usize>> = reference
        .variables
        .iter()
        .map(|variable| actual_index.get(variable.path.as_str()).copied())
        .collect();
    let actual_to_reference: Vec<Option<usize>> = actual
        .variables
        .iter()
        .map(|variable| reference_index.get(variable.path.as_str()).copied())
        .collect();
    for variable in &reference.variables {
        if let Some(&index) = actual_index.get(variable.path.as_str()) {
            let other = &actual.variables[index];
            let shape = |variable: &crate::vcd::Variable| {
                (
                    variable.kind,
                    match variable.kind {
                        VarKind::Bits => variable.width,
                        _ => 0,
                    },
                )
            };
            if shape(variable) != shape(other) {
                return Err(Divergence::Declaration {
                    path: variable.path.clone(),
                    reference: describe(variable),
                    actual: describe(other),
                });
            }
        }
    }

    let reference_times = femtoseconds(reference);
    let actual_times = femtoseconds(actual);
    let mut reference_values: Vec<Option<Value>> = vec![None; reference.variables.len()];
    let mut actual_values: Vec<Option<Value>> = vec![None; actual.variables.len()];
    let (mut r, mut a) = (0, 0);
    let mut time_steps = 0;
    let mut touched: Vec<usize> = Vec::new();
    let mut first_time = None;
    let mut last_time = None;
    while r < reference.steps.len() || a < actual.steps.len() {
        let time = match (reference_times.get(r), actual_times.get(a)) {
            (Some(&x), Some(&y)) => x.min(y),
            (Some(&x), None) => x,
            (None, Some(&y)) => y,
            (None, None) => break,
        };
        touched.clear();
        while reference_times.get(r) == Some(&time) {
            for (index, value) in &reference.steps[r].changes {
                reference_values[*index] = Some(value.clone());
                touched.push(*index);
            }
            r += 1;
        }
        while actual_times.get(a) == Some(&time) {
            for (index, value) in &actual.steps[a].changes {
                actual_values[*index] = Some(value.clone());
                if let Some(index) = actual_to_reference[*index] {
                    touched.push(index);
                }
            }
            a += 1;
        }
        touched.sort_unstable();
        touched.dedup();
        for &index in &touched {
            let Some(other) = reference_to_actual[index] else {
                continue;
            };
            let unknown_start =
                options.known_start && reference_values[index].as_ref().is_some_and(unknown);
            let differs = !unknown_start
                && match (
                    reference_values[index].as_ref(),
                    actual_values[other].as_ref(),
                ) {
                    (Some(left), Some(right)) => !same(left, right),
                    (None, None) => false,
                    _ => true,
                };
            if differs {
                return Err(Divergence::Value {
                    time,
                    path: reference.variables[index].path.clone(),
                    reference: shown(&reference_values[index]),
                    actual: shown(&actual_values[other]),
                });
            }
        }
        first_time.get_or_insert(time);
        last_time = Some(time);
        time_steps += 1;
    }
    Ok(Summary {
        signals: reference_to_actual
            .iter()
            .filter(|other| other.is_some())
            .count(),
        time_steps,
        first_time,
        last_time,
        only_in_reference,
        only_in_actual,
    })
}
