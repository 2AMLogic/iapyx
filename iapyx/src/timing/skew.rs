//! `$skew`, `$timeskew` and `$fullskew` (IEEE 1800 §31.4.1 to §31.4.3).
//!
//! All three report `c - t > limit`. An event-based check reports at the
//! timecheck event. A timer-based one reports at `t + limit`, once every
//! event of that time has been seen without one that stops it.
//!
//! Edges of each port keep their order within a tick. Coincident enabled
//! edges on opposite ports can satisfy each other, regardless of which
//! port is listed first.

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
        let last_enabled = now
            .iter()
            .rposition(|edge| edge.port == Port::Reference && edge.enabled)
            .map_or(0, |index| index + 1);
        let cancels = !skew && !self.remain_active;
        // The last enabled edge supersedes the effects of earlier reference
        // edges at this tick.
        if last_enabled != 0 {
            *window = Some((Port::Reference, time));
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
        // Give coincident data edges a chance to check the latest timestamp
        // before a trailing disabled reference edge makes the check dormant.
        if cancels
            && now[last_enabled..]
                .iter()
                .any(|edge| edge.port == Port::Reference)
        {
            *window = None;
        }
    }

    /// `$fullskew` over the events of one time.
    fn either_order(&self, window: &mut Window, now: &[Edge], found: &mut Vec<Violation>) {
        let time = now[0].time;
        let edges = |port| now.iter().filter(move |edge| edge.port == port);
        let mut references = edges(Port::Reference);
        let mut data = edges(Port::Data);
        let enabled = |edge: &&Edge| edge.enabled;
        let reference_count = references.clone().filter(enabled).count();
        let data_count = data.clone().filter(enabled).count();
        let paired = reference_count.min(data_count);
        if paired > 0 {
            // Pair coincident enabled edges in each port's order. The last
            // pair leaves the check dormant. Edges after it still count.
            references.by_ref().filter(enabled).nth(paired - 1);
            data.by_ref().filter(enabled).nth(paired - 1);
            *window = None;
        }
        // At most one port has enabled edges left. A disabled edge of the
        // other port takes effect after the enabled port has been processed.
        let remaining = if reference_count >= data_count {
            references.chain(data)
        } else {
            data.chain(references)
        };
        for edge in remaining {
            if !edge.enabled {
                if !self.remain_active && window.is_some_and(|(port, _)| port == edge.port) {
                    *window = None;
                }
                continue;
            }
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
    }
}
