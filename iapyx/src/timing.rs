//! Whether a system timing check is violated (IEEE 1800 clause 31): one
//! elaborated [`TimingCheck`], its limits and the timed events of its
//! signals into the violations, and what a violation does to the notifier.
//!
//! [`evaluate`] is pure and needs no scheduler. It covers the twelve checks;
//! what the standard does not admit is an [`Error`], never an empty list of
//! violations. Nothing calls it yet.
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
//! | `$skew`, `$timeskew` | reference | data | `c - t > limit` | §31.4.1, §31.4.2 |
//! | `$fullskew` | either | the other | `c - t > limit` | §31.4.3 |
//!
//! `$nochange` has a window around a level of the reference signal (§31.4.6).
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
//! # Negative limits
//!
//! [`solve_delays`] gives the delays of the delayed reference and data
//! signals (§31.9). The events given to [`evaluate`] are those of the delayed
//! signals: each transition at the time it reaches the check, its conditions
//! sampled then. [`Limits::limits`] stay as written or annotated, and
//! [`evaluate`] adjusts them by [`Limits::delays`]. A violation has the times
//! of the delayed signals (§31.9.3). The skew checks use the undelayed
//! signals and no delays (§31.9.1).
//!
//! # Timestamp and timecheck conditions
//!
//! With neither limit of `$setuphold` or `$recrem` negative, the timestamp
//! condition gates an event as the one that records and the timecheck
//! condition as the one that checks. A negative limit fixes which signal is
//! which (Tables 31-3 and 31-6): the reference signal is the timestamp one
//! for a negative setup or removal limit, the data signal for a negative hold
//! or recovery limit, and each signal's events are gated by its condition
//! alone. §31.9.2 speaks of the delayed signal that transitions first; its
//! examples associate the conditions this way. Either condition enables only
//! when its sample is `1`, which is this module's choice for `x` and `z`.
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

mod delays;
mod nochange;
mod skew;

use std::fmt;

use iapyx_value::Bit;

use crate::design::{
    Design, Edge, TimingCheck, TimingCheckCondition, TimingCheckEdge, TimingCheckEvent,
    TimingCheckKind,
};

pub use delays::{solve_delays, Annotated, Delays, Solved, Warning};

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
    /// The least significant bit of the timestamp condition of
    /// `$setuphold` or `$recrem` at this time, `None` when the check has
    /// none.
    pub timestamp_condition: Option<Bit>,
    /// As [`Self::timestamp_condition`], for the timecheck condition.
    pub timecheck_condition: Option<Bit>,
}

/// The values of the constant arguments of a check, as the run chose or
/// annotated them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Limits<'a> {
    /// In the order of [`TimingCheck::limits`].
    pub limits: &'a [i64],
    /// The threshold of `$width`; zero when it has none, and for every other
    /// check.
    pub threshold: i64,
    /// What [`solve_delays`] gave for the check.
    pub delays: Delays,
    /// Whether the event-based flag of `$timeskew` or `$fullskew` is set.
    pub event_based: bool,
    /// Whether their remain-active flag is set.
    pub remain_active: bool,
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
    /// A negative limit or threshold where the standard admits none, the
    /// value given.
    Negative(i64),
    /// The delays do not realise this negative limit of `$setuphold` or
    /// `$recrem`: see [`solve_delays`].
    Delays(i64),
    /// Not as many limits as the check has, a threshold for a check other
    /// than `$width` or a flag the check does not have.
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
            Error::Negative(value) => write!(
                f,
                "a negative timing check limit or threshold, {value}, is not admitted here \
                 (IEEE 1800 §31.9)"
            ),
            Error::Delays(value) => write!(
                f,
                "the delays of the timing check signals do not realise the negative limit \
                 {value} (IEEE 1800 §31.9)"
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
/// in the order they happen. `end` is the time up to which every event has
/// been given, the last event's when that is later: the timer-based skew
/// checks, and `$nochange` with a negative end offset, report without a
/// later event. The result is in the order of the violations' times. The
/// notifier is not read: each violation toggles it once
/// ([`toggle_notifier`]).
pub fn evaluate(
    design: &Design,
    check: &TimingCheck,
    limits: Limits<'_>,
    events: &[Event],
    end: u64,
) -> Result<Vec<Violation>, Error> {
    use TimingCheckKind as Kind;

    let kind = check.kind;
    let count = match kind {
        Kind::SetupHold | Kind::RecRem | Kind::FullSkew | Kind::NoChange => 2,
        _ => 1,
    };
    let timed = matches!(kind, Kind::TimeSkew | Kind::FullSkew);
    if limits.limits.len() != count
        || (kind != Kind::Width && limits.threshold != 0)
        || (limits.event_based && !(timed && check.event_based.is_some()))
        || (limits.remain_active && !(timed && check.remain_active.is_some()))
    {
        return Err(Error::Limits(kind));
    }
    // The limit that is negative, of a check that admits one.
    let negative = limits.limits.iter().copied().find(|&limit| limit < 0);
    let admitted = matches!(kind, Kind::SetupHold | Kind::RecRem | Kind::NoChange);
    if let Some(value) = negative.filter(|_| !admitted) {
        return Err(Error::Negative(value));
    }
    let threshold =
        u64::try_from(limits.threshold).map_err(|_| Error::Negative(limits.threshold))?;
    let adjusted = delays::adjust(kind, limits.limits, limits.delays.shift());
    if let Some(value) = negative.filter(|_| kind != Kind::NoChange) {
        if adjusted.iter().any(|&limit| limit < 1) {
            return Err(Error::Delays(value));
        }
    }
    let natural = |value: &i128| u64::try_from((*value).max(0)).unwrap_or(u64::MAX);
    let limit = natural(&adjusted[0]);
    let second = adjusted.get(1).map_or(0, natural);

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
        if event.condition.is_some() != matcher.condition.is_some()
            || event.timestamp_condition.is_some() != check.timestamp_condition.is_some()
            || event.timecheck_condition.is_some() != check.timecheck_condition.is_some()
        {
            return Err(Error::Condition(index));
        }
    }
    let horizon = end.max(previous);

    let matcher = |port: Port| match port {
        Port::Reference => Some(&reference),
        Port::Data => data.as_ref(),
    };
    // Whether the transition is one of its event's, whatever the condition.
    let edge = |event: &Event| {
        matcher(event.port).is_some_and(|matcher| matcher.matches(event.from, event.to))
    };
    let counts = |event: &Event| {
        edge(event) && matcher(event.port).is_some_and(|matcher| matcher.enabled(event.condition))
    };
    // The signal a negative limit makes the timestamp one.
    let stamping = match (kind, limits.limits) {
        (Kind::SetupHold, &[setup, hold]) => port_of_negative(setup, hold),
        (Kind::RecRem, &[recovery, removal]) => port_of_negative(removal, recovery),
        _ => None,
    };
    // Whether the event may record, and whether it may check.
    let roles = |event: &Event| {
        let stamp = event.timestamp_condition.is_none_or(|bit| bit == Bit::One);
        let check = event.timecheck_condition.is_none_or(|bit| bit == Bit::One);
        match stamping {
            None => (stamp, check),
            Some(port) if port == event.port => (stamp, stamp),
            Some(_) => (check, check),
        }
    };
    // The times of the events of one port that count and pass `role`.
    let times = |port: Port, role: fn((bool, bool)) -> bool| -> Vec<u64> {
        events
            .iter()
            .filter(|event| event.port == port && counts(event) && role(roles(event)))
            .map(|event| event.time)
            .collect()
    };
    let record: fn((bool, bool)) -> bool = |(record, _)| record;
    let checking: fn((bool, bool)) -> bool = |(_, check)| check;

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
            for pair in times(Port::Reference, record).windows(2) {
                if pair[1] - pair[0] < limit {
                    found.push(Violation {
                        time: pair[1],
                        timestamp: pair[0],
                        window: kind,
                    });
                }
            }
        }
        Kind::NoChange => {
            let mut levels: Vec<nochange::Level> = Vec::new();
            for event in events {
                if event.port != Port::Reference || !reference.enabled(event.condition) {
                    continue;
                }
                let open = levels.last_mut().filter(|(_, trailing)| trailing.is_none());
                match open {
                    Some(level) if reference.matches(event.to, event.from) => {
                        level.1 = Some(event.time);
                    }
                    None if reference.matches(event.from, event.to) => {
                        levels.push((event.time, None));
                    }
                    _ => {}
                }
            }
            let changes = times(Port::Data, checking);
            let offsets = [adjusted[0], adjusted[1]];
            nochange::run(&levels, &changes, offsets, horizon, &mut found);
        }
        Kind::Skew | Kind::TimeSkew | Kind::FullSkew => {
            let edges: Vec<skew::Edge> = events
                .iter()
                .filter(|event| edge(event))
                .map(|event| skew::Edge {
                    time: event.time,
                    port: event.port,
                    enabled: counts(event),
                })
                .collect();
            skew::Skew {
                kind,
                limits: [limit, second],
                event_based: limits.event_based,
                remain_active: limits.remain_active,
                horizon,
            }
            .run(&edges, &mut found);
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
            for event in events.iter().filter(|event| counts(event)) {
                let (own, other, (window, limit)) = match event.port {
                    Port::Reference => (&mut referenced, changed, before),
                    Port::Data => (&mut changed, referenced, after),
                };
                let (records, checks) = roles(event);
                if let Some(timestamp) = other.filter(|_| checks) {
                    if event.time - timestamp < limit {
                        found.push(Violation {
                            time: event.time,
                            timestamp,
                            window,
                        });
                    }
                }
                if records {
                    *own = Some(event.time);
                }
            }
        }
        Kind::Setup
        | Kind::Hold
        | Kind::Removal
        | Kind::Recovery
        | Kind::SetupHold
        | Kind::RecRem => {
            // A window that the data event opens and the reference event
            // checks, which leaves out both ends.
            let before = |window, limit, found: &mut Vec<Violation>| {
                let stamps = times(Port::Data, record);
                let checks = times(Port::Reference, checking);
                scan(&stamps, &checks, false, window, limit, found);
            };
            // A window that the reference event opens and the data event
            // checks, which holds its beginning.
            let after = |window, limit, found: &mut Vec<Violation>| {
                let stamps = times(Port::Reference, record);
                let checks = times(Port::Data, checking);
                scan(&stamps, &checks, true, window, limit, found);
            };
            match kind {
                Kind::Setup | Kind::Removal => before(kind, limit, &mut found),
                Kind::Hold | Kind::Recovery => after(kind, limit, &mut found),
                Kind::SetupHold => {
                    before(Kind::Setup, limit, &mut found);
                    after(Kind::Hold, second, &mut found);
                }
                _ => {
                    after(Kind::Recovery, limit, &mut found);
                    before(Kind::Removal, second, &mut found);
                }
            }
        }
    }
    found.sort_by_key(|violation| (violation.time, violation.timestamp));
    Ok(found)
}

/// The timestamp signal of `$setuphold` or `$recrem`, when a limit is
/// negative: `before` is the setup or removal limit.
fn port_of_negative(before: i64, after: i64) -> Option<Port> {
    if before < 0 {
        Some(Port::Reference)
    } else if after < 0 {
        Some(Port::Data)
    } else {
        None
    }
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
