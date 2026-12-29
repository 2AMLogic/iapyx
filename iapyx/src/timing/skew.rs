//! `$skew`, `$timeskew` and `$fullskew` (IEEE 1800 §31.4.1 to §31.4.3).
//!
//! All three report `c - t > limit`. An event-based check reports at the
//! timecheck event. A timer-based one reports at `t + limit`, once every
//! event of that time has been seen without one that stops it.
//!
//! The events of one time are taken as one: the enabled reference events,
//! then the enabled data events, then those whose condition is false, so
//! that simultaneous transitions of the two signals are no violation,
//! whatever their order.

use super::{Port, Violation};
use crate::design::TimingCheckKind;

/// A transition that matches the edge of its event of the check.
#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub time: u64,
    pub port: Port,
    /// Whether the `&&&` condition holds.
    pub enabled: bool,
}

#[derive(Clone, Copy)]
pub(super) struct Skew {
    pub kind: TimingCheckKind,
    /// The limit after a reference event and after a data event; only
    /// `$fullskew` reads the second.
    pub limits: [u64; 2],
    pub event_based: bool,
    pub remain_active: bool,
    /// The time the run has reached.
    pub horizon: u64,
}

/// The port whose event started the window, and when.
type Window = Option<(Port, u64)>;

impl Skew {
    fn limit(&self, port: Port) -> u64 {
        match port {
            Port::Data if self.kind == TimingCheckKind::FullSkew => self.limits[1],
            _ => self.limits[0],
        }
    }

    fn violation(&self, time: u64, timestamp: u64, found: &mut Vec<Violation>) {
        found.push(Violation {
            time,
            timestamp,
            window: self.kind,
        });
    }

    /// Ends a timer-based window whose limit ran out before `now`, or at it
    /// when `inclusive`.
    fn expire(&self, window: &mut Window, now: u64, inclusive: bool, found: &mut Vec<Violation>) {
        if self.event_based || self.kind == TimingCheckKind::Skew {
            return;
        }
        let Some((port, timestamp)) = *window else {
            return;
        };
        if let Some(time) = timestamp.checked_add(self.limit(port)) {
            if time < now || (inclusive && time == now) {
                self.violation(time, timestamp, found);
                *window = None;
            }
        }
    }

    /// `edges` are in time order.
    pub(super) fn run(&self, edges: &[Edge], found: &mut Vec<Violation>) {
        let mut window = None;
        for now in edges.chunk_by(|a, b| a.time == b.time) {
            self.expire(&mut window, now[0].time, false, found);
            if self.kind == TimingCheckKind::FullSkew {
                self.either_order(&mut window, now, found);
            } else {
                self.reference_first(&mut window, now, found);
            }
        }
        self.expire(&mut window, self.horizon, true, found);
    }

    /// `$skew` and `$timeskew` over the events of one time.
    fn reference_first(&self, window: &mut Window, now: &[Edge], found: &mut Vec<Violation>) {
        let time = now[0].time;
        let skew = self.kind == TimingCheckKind::Skew;
        for edge in now {
            if edge.port == Port::Reference && edge.enabled {
                *window = Some((Port::Reference, time));
            }
        }
        for edge in now {
            let Some((_, timestamp)) = *window else { break };
            if edge.port != Port::Data || !edge.enabled {
                continue;
            }
            let late = time - timestamp > self.limits[0];
            if skew || self.event_based {
                if late {
                    self.violation(time, timestamp, found);
                    if !skew && !self.remain_active {
                        *window = None;
                    }
                }
            } else if !late {
                *window = None;
            }
        }
        let disabled = now
            .iter()
            .any(|edge| edge.port == Port::Reference && !edge.enabled);
        if disabled && !skew && !self.remain_active {
            *window = None;
        }
    }

    /// `$fullskew` over the events of one time.
    fn either_order(&self, window: &mut Window, now: &[Edge], found: &mut Vec<Violation>) {
        let time = now[0].time;
        let enabled = |port| now.iter().any(|edge| edge.port == port && edge.enabled);
        if enabled(Port::Reference) && enabled(Port::Data) {
            *window = None;
            return;
        }
        for edge in now.iter().filter(|edge| edge.enabled) {
            match *window {
                Some((port, timestamp)) if port != edge.port => {
                    if time - timestamp <= self.limit(port) {
                        *window = None;
                    } else {
                        // Only an event-based window outlives its limit.
                        self.violation(time, timestamp, found);
                        *window = Some((edge.port, time));
                    }
                }
                _ => *window = Some((edge.port, time)),
            }
        }
        for edge in now.iter().filter(|edge| !edge.enabled) {
            if !self.remain_active && window.is_some_and(|(port, _)| port == edge.port) {
                *window = None;
            }
        }
    }
}
