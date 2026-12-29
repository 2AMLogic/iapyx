//! Whether a system timing check is violated (IEEE 1800 clause 31): one
//! elaborated [`TimingCheck`], its limits and the timed events of its
//! signals into the violations, and what a violation does to the notifier.
//!
//! [`evaluate`] is pure and needs no scheduler. It covers `$setup`, `$hold`,
//! `$setuphold`, `$recovery`, `$removal`, `$recrem`, `$width` and `$period`,
//! with limits that are not negative. Anything it does not evaluate is an
//! [`Error`], never an empty list of violations. Nothing calls it yet.
//!
//! # Windows
//!
//! With `t` the time of the event that records and `c` that of the event
//! that checks, a violation is:
//!
//! | Check | Records | Checks | Violation | Clause |
//! |---|---|---|---|---|
//! | `$setup` | data | reference | `0 < c - t < limit` | §31.3.1 |
//! | `$hold` | reference | data | `0 <= c - t < limit` | §31.3.2 |
//! | `$removal` | data | reference | `0 < c - t < limit` | §31.3.4 |
//! | `$recovery` | reference | data | `0 <= c - t < limit` | §31.3.5 |
//! | `$width` | reference edge | opposite edge | `threshold < c - t < limit` | §31.4.4 |
//! | `$period` | reference edge | same edge | `c - t < limit` | §31.4.5 |
//!
//! `$setuphold` is `$setup` and `$hold` (§31.3.3), and `$recrem` is
//! `$recovery` and `$removal` (§31.3.6), each with its own limit, so a zero
//! limit gives an empty window on that side.
//!
//! One checking event gives at most one violation of a window, against the
//! latest recording event that can break it. Events are listed in the order
//! in which they happen, also within one time.
//!
//! When both limits of `$setuphold` or `$recrem` are positive, that order
//! says which of two events of one time checks the other (§31.3.3, §31.3.6):
//! the later one does, against the latest event of the other signal listed
//! before it. A reference event that checks a data event of its own time
//! breaks `$setup` or `$removal`, and the reverse breaks `$hold` or
//! `$recovery`.
//!
//! Otherwise the answer for two signals does not depend on the order of
//! events of one time: an event at the time of the checking one does not hide
//! an earlier one from the windows that leave out their end. The events of
//! `$width` and `$period` are of one signal and are read in the order given.
//!
//! # Events and conditions
//!
//! An edge is matched on the `from` and `to` of an event, with `z` read as
//! `x` (§31.5). `posedge` is `01`, `0x` and `x1`; `negedge` is `10`, `1x` and
//! `x0`; `edge` is all six; a list is what it names. An event without an edge
//! specifier counts whatever its bits are, since a change of any bit of a
//! vector is one transition of it (§31.8). Where a vector has an edge, the
//! caller gives the bits of its least significant bit.
//!
//! The opposite edge of `$width` has each pair of the reference edge
//! reversed. That is this module's reading for an `edge [ ... ]` list.
//!
//! The caller samples the low bit of the conditioning signal. For a
//! scalar comparison such as `en !== 0` this is `en`. An `x` input enables
//! the event only for scalar `==` and `!=` comparisons (IEEE 1800-2017
//! §31.7). This module treats `z` like `x` here.

use std::fmt;

use iapyx_value::Bit;

use crate::design::{
    Design, Edge, TimingCheck, TimingCheckArgument, TimingCheckCondition, TimingCheckEdge,
    TimingCheckEvent, TimingCheckKind,
};

/// Which event of the check a signal transition belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// The signal of the reference event; the only one of `$width` and
    /// `$period`.
    Reference,
    /// The signal of the data event.
    Data,
}

/// A transition of a signal of the check. A signal that is both the reference
/// and the data signal is listed once for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// In the unit of the limits.
    pub time: u64,
    pub port: Port,
    pub from: Bit,
    pub to: Bit,
    /// The least significant bit of the signal identified by
    /// [`TimingCheckEvent::conditioning`] at this time. For `en !== 0`,
    /// supply `en` itself. For `$width` and `$period` sample the reference
    /// event's condition. Supply `None` for an unconditional event.
    pub condition: Option<Bit>,
}

/// The values of the constant arguments of a check, as the run chose or
/// annotated them.
#[derive(Clone, Copy, Debug)]
pub struct Limits<'a> {
    /// In the order of [`TimingCheck::limits`].
    pub limits: &'a [i64],
    /// The threshold of `$width`; zero when it has none, and for every other
    /// check.
    pub threshold: i64,
}

/// A violation of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Violation {
    /// When the checking event happens: the time of the violation.
    pub time: u64,
    /// When the event that recorded the time happened.
    pub timestamp: u64,
    /// The window broken: the kind of the check, but `$setup` or `$hold` for
    /// `$setuphold`, and `$recovery` or `$removal` for `$recrem`.
    pub window: TimingCheckKind,
}

/// Why a check was not evaluated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// `$skew`, `$timeskew`, `$fullskew` or `$nochange`.
    Check(TimingCheckKind),
    /// An argument that changes the result and is not implemented.
    Argument(TimingCheckArgument),
    /// A negative limit or threshold, the value given.
    Negative(i64),
    /// Not as many limits as the check has, or a threshold for a check other
    /// than `$width`.
    Limits(TimingCheckKind),
    /// The event at this index is earlier than the one before it.
    Order(usize),
    /// The event at this index is a data event of `$width` or `$period`.
    Port(usize),
    /// The event at this index has a condition value and the check has no
    /// condition there, or the reverse.
    Condition(usize),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Check(kind) => write!(
                f,
                "`{}` is not evaluated yet (IEEE 1800 {})",
                kind.name(),
                kind.clause()
            ),
            Error::Argument(argument) => write!(
                f,
                "the {} argument of a timing check is not evaluated yet",
                argument.name()
            ),
            Error::Negative(value) => write!(
                f,
                "a negative timing check limit or threshold, {value}, is not evaluated \
                 (IEEE 1800 §31.9)"
            ),
            Error::Limits(kind) => {
                write!(f, "wrong limits or threshold for `{}`", kind.name())
            }
            Error::Order(index) => write!(f, "event {index} is earlier than the one before it"),
            Error::Port(index) => write!(
                f,
                "event {index} is a data event, and the check has one signal"
            ),
            Error::Condition(index) => write!(
                f,
                "event {index} and the check disagree on whether it has a condition"
            ),
        }
    }
}

impl std::error::Error for Error {}

/// The notifier after a violation (IEEE 1800-2017 §31.6, Table 31-13).
/// For `x`, iapyx chooses `0` from the two permitted values.
pub fn toggle_notifier(value: Bit) -> Bit {
    match value {
        Bit::X | Bit::One => Bit::Zero,
        Bit::Zero => Bit::One,
        Bit::Z => Bit::Z,
    }
}

/// An event of the check, as it is matched against a transition.
struct Matcher<'a> {
    edge: Option<&'a TimingCheckEdge>,
    condition: Option<TimingCheckCondition>,
}

impl<'a> Matcher<'a> {
    fn new(design: &Design, event: &'a TimingCheckEvent) -> Self {
        Matcher {
            edge: event.edge.as_ref(),
            condition: event.conditioning(design),
        }
    }

    /// The sample and the predicate were checked for presence together.
    fn enabled(&self, sample: Option<Bit>) -> bool {
        match (self.condition, sample) {
            (None, None) => true,
            (Some(test), Some(Bit::X | Bit::Z)) => test.unknown_enables,
            (Some(test), Some(bit)) => bit == test.active,
            _ => false,
        }
    }

    fn matches(&self, from: Bit, to: Bit) -> bool {
        let Some(edge) = self.edge else { return true };
        let known = |bit| if bit == Bit::Z { Bit::X } else { bit };
        let (from, to) = (known(from), known(to));
        match edge {
            TimingCheckEdge::Edge(Edge::Posedge) => posedge(from, to),
            TimingCheckEdge::Edge(Edge::Negedge) => posedge(to, from),
            TimingCheckEdge::Edge(Edge::Both) => posedge(from, to) || posedge(to, from),
            TimingCheckEdge::Transitions(list) => list
                .iter()
                .any(|named| (known(named.from), known(named.to)) == (from, to)),
        }
    }
}

/// `01`, `0x` or `x1`, of bits that are not `z`.
fn posedge(from: Bit, to: Bit) -> bool {
    matches!(
        (from, to),
        (Bit::Zero, Bit::One | Bit::X) | (Bit::X, Bit::One)
    )
}

/// The violations of `check`, a check of `design`, over `events`, which are
/// in the order they happen. The result is in the order of the violations' times. The
/// notifier is not read: each violation toggles it once
/// ([`toggle_notifier`]).
///
/// The delayed signals of `$setuphold` and `$recrem` are accepted and not
/// read: with limits that are not negative they are copies of the reference
/// and data signals (§31.9).
pub fn evaluate(
    design: &Design,
    check: &TimingCheck,
    limits: Limits<'_>,
    events: &[Event],
) -> Result<Vec<Violation>, Error> {
    use TimingCheckKind as Kind;

    let kind = check.kind;
    let count = match kind {
        Kind::Skew | Kind::TimeSkew | Kind::FullSkew | Kind::NoChange => {
            return Err(Error::Check(kind))
        }
        Kind::SetupHold | Kind::RecRem => 2,
        _ => 1,
    };
    if check.timestamp_condition.is_some() {
        return Err(Error::Argument(TimingCheckArgument::TimestampCondition));
    }
    if check.timecheck_condition.is_some() {
        return Err(Error::Argument(TimingCheckArgument::TimecheckCondition));
    }
    if limits.limits.len() != count || (kind != Kind::Width && limits.threshold != 0) {
        return Err(Error::Limits(kind));
    }
    let natural = |value: i64| u64::try_from(value).map_err(|_| Error::Negative(value));
    let limit = natural(limits.limits[0])?;
    let second = limits
        .limits
        .get(1)
        .map_or(Ok(0), |value| natural(*value))?;
    let threshold = natural(limits.threshold)?;

    let reference = Matcher::new(design, &check.reference);
    let data = check.data.as_ref().map(|data| Matcher::new(design, data));
    let mut previous = 0;
    for (index, event) in events.iter().enumerate() {
        if event.time < previous {
            return Err(Error::Order(index));
        }
        previous = event.time;
        let matcher = match event.port {
            Port::Reference => &reference,
            Port::Data => data.as_ref().ok_or(Error::Port(index))?,
        };
        if event.condition.is_some() != matcher.condition.is_some() {
            return Err(Error::Condition(index));
        }
    }

    // The times of the events of one port that count.
    let times = |port: Port| -> Vec<u64> {
        let matcher = match port {
            Port::Reference => Some(&reference),
            Port::Data => data.as_ref(),
        };
        matcher.map_or_else(Vec::new, |matcher| {
            events
                .iter()
                .filter(|event| {
                    event.port == port
                        && matcher.enabled(event.condition)
                        && matcher.matches(event.from, event.to)
                })
                .map(|event| event.time)
                .collect()
        })
    };

    let mut found = Vec::new();
    match kind {
        Kind::Width => {
            let mut start = None;
            for event in events {
                if !reference.enabled(event.condition) {
                    continue;
                }
                // The opposite edge is the reference edge run backwards.
                if reference.matches(event.to, event.from) {
                    if let Some(timestamp) = start.take() {
                        let width = event.time - timestamp;
                        if threshold < width && width < limit {
                            found.push(Violation {
                                time: event.time,
                                timestamp,
                                window: kind,
                            });
                        }
                    }
                }
                if reference.matches(event.from, event.to) {
                    start = Some(event.time);
                }
            }
        }
        Kind::Period => {
            for pair in times(Port::Reference).windows(2) {
                if pair[1] - pair[0] < limit {
                    found.push(Violation {
                        time: pair[1],
                        timestamp: pair[0],
                        window: kind,
                    });
                }
            }
        }
        // Both limits are positive: each event checks the other signal's
        // latest one, so the order within one time matters.
        Kind::SetupHold | Kind::RecRem if limit > 0 && second > 0 => {
            // The window a reference event checks, then that of a data event.
            let (before, after) = if kind == Kind::SetupHold {
                ((Kind::Setup, limit), (Kind::Hold, second))
            } else {
                ((Kind::Removal, second), (Kind::Recovery, limit))
            };
            let (mut referenced, mut changed) = (None, None);
            for event in events {
                let (matcher, own, other, (window, limit)) = match event.port {
                    Port::Reference => (Some(&reference), &mut referenced, changed, before),
                    Port::Data => (data.as_ref(), &mut changed, referenced, after),
                };
                if !matcher.is_some_and(|matcher| {
                    matcher.enabled(event.condition) && matcher.matches(event.from, event.to)
                }) {
                    continue;
                }
                if let Some(timestamp) = other {
                    if event.time - timestamp < limit {
                        found.push(Violation {
                            time: event.time,
                            timestamp,
                            window,
                        });
                    }
                }
                *own = Some(event.time);
            }
        }
        _ => {
            let references = times(Port::Reference);
            let datas = times(Port::Data);
            // A window that the data event opens and the reference event
            // checks, which leaves out both ends.
            let before = |window, limit, found: &mut Vec<Violation>| {
                scan(&datas, &references, false, window, limit, found);
            };
            // A window that the reference event opens and the data event
            // checks, which holds its beginning.
            let after = |window, limit, found: &mut Vec<Violation>| {
                scan(&references, &datas, true, window, limit, found);
            };
            match kind {
                Kind::Setup | Kind::Removal => before(kind, limit, &mut found),
                Kind::Hold | Kind::Recovery => after(kind, limit, &mut found),
                Kind::SetupHold => {
                    before(Kind::Setup, limit, &mut found);
                    after(Kind::Hold, second, &mut found);
                }
                Kind::RecRem => {
                    after(Kind::Recovery, limit, &mut found);
                    before(Kind::Removal, second, &mut found);
                }
                _ => unreachable!("refused or handled above"),
            }
        }
    }
    found.sort_by_key(|violation| (violation.time, violation.timestamp));
    Ok(found)
}

/// For each time of `checks`, the latest of `stamps` before it, or at it
/// when `inclusive`, and a violation when the two are less than `limit`
/// apart. Both lists are in time order.
fn scan(
    stamps: &[u64],
    checks: &[u64],
    inclusive: bool,
    window: TimingCheckKind,
    limit: u64,
    found: &mut Vec<Violation>,
) {
    for &time in checks {
        let end = stamps.partition_point(|&stamp| stamp < time || (inclusive && stamp == time));
        if let Some(&timestamp) = stamps[..end].last() {
            if time - timestamp < limit {
                found.push(Violation {
                    time,
                    timestamp,
                    window,
                });
            }
        }
    }
}
