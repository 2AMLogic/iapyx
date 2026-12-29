//! The delays of the delayed reference and data signals that negative limits
//! of `$setuphold` and `$recrem` require (IEEE 1800 §31.9), and the limits
//! that are evaluated on the delayed signals.
//!
//! With `x` the delay of the reference signal less that of the data signal, a
//! check is evaluated on the delayed signals with these limits (§31.9.1,
//! "these checks shall have their limits adjusted accordingly"):
//!
//! | Check | Adjusted |
//! |---|---|
//! | `$setup`, `$removal` | `limit + x` |
//! | `$hold`, `$recovery` | `limit - x` |
//! | `$setuphold` | `setup + x`, `hold - x` |
//! | `$recrem` | `recovery - x`, `removal + x` |
//! | `$nochange` | `start + x`, `end - x` |
//!
//! A `$setuphold` or `$recrem` with a negative limit needs both adjusted
//! limits to be at least one unit, so that its window, which leaves out both
//! ends (§31.9.1 a), overlaps the reference edge. [`solve_delays`] gives each
//! signal the least delay, not negative, that does this for all the checks of
//! its instance. The unit of the limits is therefore the simulation precision.

use std::collections::HashMap;

use super::{Error, Port};
use crate::design::{Design, ExprId, InstanceId, TimingCheck, TimingCheckKind};

/// The delays of the signals of one check. A check of one signal has
/// `data` equal to `reference`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Delays {
    pub reference: u64,
    pub data: u64,
}

impl Delays {
    /// The reference delay less the data delay.
    pub(super) fn shift(self) -> i128 {
        i128::from(self.reference) - i128::from(self.data)
    }
}

/// A check and the limits the run chose or annotated for it.
#[derive(Clone, Copy, Debug)]
pub struct Annotated<'a> {
    pub check: &'a TimingCheck,
    pub limits: &'a [i64],
}

/// What to evaluate one check with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solved {
    pub delays: Delays,
    /// The limits given, but for the negative ones changed to zero to make
    /// the delays consistent. They are not adjusted by the delays:
    /// [`super::evaluate`] does that.
    pub limits: Vec<i64>,
}

/// A warning §31.9.1 requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// No delays satisfy the negative limits, and this one, `value`, was
    /// changed to zero.
    Zeroed {
        check: usize,
        limit: usize,
        value: i64,
    },
    /// The limit adjusted by the delays is zero or less, and zero is used.
    Clamped { check: usize, limit: usize },
}

/// The limits of a check of `kind` on signals delayed so that the reference
/// delay less the data delay is `shift`. Skew checks use the undelayed
/// signals, and the two events of `$width` and `$period` are of one signal.
pub(super) fn adjust(kind: TimingCheckKind, limits: &[i64], shift: i128) -> Vec<i128> {
    use TimingCheckKind as Kind;
    let signs: [i128; 2] = match kind {
        Kind::Setup | Kind::Removal => [1, 1],
        Kind::Hold | Kind::Recovery => [-1, -1],
        Kind::SetupHold | Kind::NoChange => [1, -1],
        Kind::RecRem => [-1, 1],
        Kind::Width | Kind::Period | Kind::Skew | Kind::TimeSkew | Kind::FullSkew => [0, 0],
    };
    limits
        .iter()
        .zip(signs)
        .map(|(&limit, sign)| i128::from(limit) + sign * shift)
        .collect()
}

/// Whether the check is a `$setuphold` or `$recrem` with a negative limit.
fn is_negative(kind: TimingCheckKind, limits: &[i64]) -> bool {
    matches!(kind, TimingCheckKind::SetupHold | TimingCheckKind::RecRem)
        && limits.len() == 2
        && limits.iter().any(|&limit| limit < 0)
}

/// The least delays with `to >= from + least` for every `(from, to, least)`,
/// or `None` when there are none.
fn longest_paths(signals: usize, edges: &[(usize, usize, i128)]) -> Option<Vec<i128>> {
    let mut delays = vec![0; signals];
    for _ in 0..=signals {
        let mut changed = false;
        for &(from, to, least) in edges {
            if delays[from] + least > delays[to] {
                delays[to] = delays[from] + least;
                changed = true;
            }
        }
        if !changed {
            return Some(delays);
        }
    }
    None
}

/// The delays and limits of `checks`, checks of `design`, in their order.
///
/// Pass all checks of an instance together. They share delays by resolved
/// object and bit range (§31.9.1). The skew checks use the original signals.
/// While no delays satisfy an instance's negative limits, its smallest
/// negative limit in signed order is set to zero, with ties resolved in
/// input order.
///
/// # Errors
///
/// Returns an error if a terminal is unresolved or a required delay exceeds
/// the representable range of simulation times.
pub fn solve_delays(
    design: &Design,
    checks: &[Annotated<'_>],
) -> Result<(Vec<Solved>, Vec<Warning>), Error> {
    use TimingCheckKind as Kind;

    let mut signals = HashMap::new();
    let mut signal = |expr: ExprId, check, port| {
        let bits = design
            .specify_facts()
            .terminals
            .get(&expr)
            .ok_or(Error::UnresolvedTerminal { check, port })?;
        let object = design
            .root_object(expr)
            .ok_or(Error::UnresolvedTerminal { check, port })?;
        let next = signals.len();
        Ok(*signals.entry((object, *bits)).or_insert(next))
    };
    let ports = checks
        .iter()
        .enumerate()
        .map(|(index, Annotated { check, .. })| {
            let reference = signal(check.reference.signal, index, Port::Reference)?;
            let data = check
                .data
                .as_ref()
                .map_or(Ok(reference), |data| signal(data.signal, index, Port::Data))?;
            Ok((reference, data))
        })
        .collect::<Result<Vec<_>, Error>>()?;

    let mut limits: Vec<Vec<i64>> = checks.iter().map(|c| c.limits.to_vec()).collect();
    let mut warnings = Vec::new();
    let mut instances: Vec<InstanceId> = Vec::new();
    for Annotated { check, .. } in checks {
        if !instances.contains(&check.instance) {
            instances.push(check.instance);
        }
    }
    let mut delays = vec![0; signals.len()];
    for instance in instances {
        let own: Vec<usize> = (0..checks.len())
            .filter(|&index| checks[index].check.instance == instance)
            .collect();
        loop {
            let mut edges = Vec::new();
            for &index in &own {
                let kind = checks[index].check.kind;
                if !is_negative(kind, &limits[index]) {
                    continue;
                }
                // `x >= 1 - before` and `x <= after - 1`, where `before` is
                // the setup or the removal limit.
                let (mut before, mut after) = (limits[index][0], limits[index][1]);
                if kind == Kind::RecRem {
                    std::mem::swap(&mut before, &mut after);
                }
                let (reference, data) = ports[index];
                edges.push((data, reference, 1 - i128::from(before)));
                edges.push((reference, data, 1 - i128::from(after)));
            }
            if let Some(found) = longest_paths(signals.len(), &edges) {
                for &index in &own {
                    let (reference, data) = ports[index];
                    delays[reference] = found[reference];
                    delays[data] = found[data];
                }
                break;
            }
            // Edges exist only for a check with a negative limit.
            let (check, limit) = own
                .iter()
                .filter(|&&index| is_negative(checks[index].check.kind, &limits[index]))
                .flat_map(|&index| [(index, 0), (index, 1)])
                .filter(|&(index, limit)| limits[index][limit] < 0)
                .min_by_key(|&(index, limit)| (limits[index][limit], index, limit))
                .expect("inconsistent delays come from a negative limit");
            warnings.push(Warning::Zeroed {
                check,
                limit,
                value: limits[check][limit],
            });
            limits[check][limit] = 0;
        }
    }

    let solved = limits
        .into_iter()
        .enumerate()
        .map(|(index, limits)| {
            let kind = checks[index].check.kind;
            if matches!(kind, Kind::Skew | Kind::TimeSkew | Kind::FullSkew) {
                return Ok(Solved {
                    delays: Delays::default(),
                    limits,
                });
            }
            let natural = |signal: usize, port| {
                let delay = delays[signal];
                u64::try_from(delay).map_err(|_| Error::DelayOverflow {
                    check: index,
                    port,
                    delay,
                })
            };
            let (reference, data) = ports[index];
            let delays = Delays {
                reference: natural(reference, Port::Reference)?,
                data: natural(data, Port::Data)?,
            };
            if delays.shift() != 0 && kind != Kind::NoChange && !is_negative(kind, &limits) {
                for (limit, value) in adjust(kind, &limits, delays.shift()).iter().enumerate() {
                    if *value <= 0 {
                        warnings.push(Warning::Clamped {
                            check: index,
                            limit,
                        });
                    }
                }
            }
            Ok(Solved { delays, limits })
        })
        .collect::<Result<_, Error>>()?;
    Ok((solved, warnings))
}
