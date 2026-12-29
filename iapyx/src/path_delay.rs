//! When the output of a module path changes: which path gives the delay, and
//! what a second transition does to one still pending (IEEE 1364-2001 §14.3
//! and §14.6; IEEE 1800-2017 §30.5 and §30.7, whose numbers are cited here).
//!
//! Both are pure functions of values the caller resolves: delays in ticks of
//! one time unit, condition results and the times the inputs changed. Nothing
//! here schedules an event, reads SDF, or applies the distributed delays of
//! §30.6. A path connects one input to one output bit; a vector path is one
//! such path per bit.

use iapyx_value::Bit;

/// A simulation time or a delay, in ticks.
pub type Time = u64;

/// The delay of a module path for each of the twelve changes between
/// distinct values of 0, 1, x and z (IEEE 1800 §30.5.1, §30.5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransitionDelays([[Time; 4]; 4]);

fn index(bit: Bit) -> usize {
    match bit {
        Bit::Zero => 0,
        Bit::One => 1,
        Bit::Z => 2,
        Bit::X => 3,
    }
}

impl TransitionDelays {
    /// The delays a path declaration writes, in order: one, two, three, six
    /// or twelve of them (Table 30-2), a negative one treated as zero
    /// (§30.5.1). `None` for any other number.
    ///
    /// With fewer than twelve, a change to `x` takes the shortest delay from
    /// the same value to a known one, and a change from `x` the longest delay
    /// to the same value from a known one (§30.5.2, Table 30-3).
    pub fn new(values: &[i64]) -> Option<Self> {
        let v: Vec<Time> = values.iter().map(|&v| v.max(0) as Time).collect();
        let [t01, t10, t0z, tz1, t1z, tz0, t0x, tx1, t1x, tx0, txz, tzx] =
            expand_delays(&v, Time::min, Time::max)?;
        // Rows are the value before, columns the value after: 0, 1, z, x.
        Some(TransitionDelays([
            [0, t01, t0z, t0x],
            [t10, 0, t1z, t1x],
            [tz0, tz1, 0, tzx],
            [tx0, tx1, txz, 0],
        ]))
    }

    /// The delay of the change from `from` to `to`; `None` when they are the
    /// same value, which is no transition.
    pub fn delay(&self, from: Bit, to: Bit) -> Option<Time> {
        (from != to).then(|| self.0[index(from)][index(to)])
    }
}

/// A list of one, two, three, six or twelve delays expanded to the twelve
/// transitions (IEEE 1800 §30.5.1, Table 30-2), in the order 0->1, 1->0,
/// 0->z, z->1, 1->z, z->0, 0->x, x->1, 1->x, x->0, x->z, z->x. `None` for any
/// other number. A negative delay is for the caller to treat first.
///
/// With fewer than twelve, `min` and `max` give the delays of the transitions
/// to and from `x` (§30.5.2, Table 30-3).
pub(crate) fn expand_delays<T: Copy>(
    values: &[T],
    min: impl Fn(T, T) -> T,
    max: impl Fn(T, T) -> T,
) -> Option<[T; 12]> {
    // Two and three values are short forms of the six of the transitions
    // between `0`, `1` and `z`.
    let [t01, t10, t0z, tz1, t1z, tz0] = match *values {
        [t] => [t; 6],
        [r, f] => [r, f, r, r, f, f],
        [r, f, z] => [r, f, z, r, z, f],
        [a, b, c, d, e, f] => [a, b, c, d, e, f],
        _ => return values.try_into().ok(),
    };
    Some([
        t01,
        t10,
        t0z,
        tz1,
        t1z,
        tz0,
        min(t01, t0z),
        max(t01, tz1),
        min(t10, t1z),
        max(t10, tz0),
        max(t0z, t1z),
        min(tz0, tz1),
    ])
}

/// The pulse limits of a path (§30.7): a pulse narrower than `reject` is
/// rejected, one narrower than `error` and no narrower than `reject` is `x`,
/// and any other passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub reject: Time,
    /// Taken as `reject` where it is below it.
    pub error: Time,
}

/// The condition of a path, as evaluated when the output is to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    Unconditional,
    /// The least significant bit of an `if` expression. `x` and `z` count as
    /// true (§30.4.4.1).
    If(Bit),
    /// `ifnone` (§30.4.4.4).
    Ifnone,
}

/// One module path to the output bit that is to change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Path {
    /// Tells the sources apart: paths with the same number have the same
    /// source, which is what `ifnone` looks at.
    pub source: usize,
    pub condition: Condition,
    /// When the source last made a transition that activates this path;
    /// `None` when it made none, as when its edge does not match
    /// (§30.4.3). The condition of such a path still silences `ifnone`.
    pub changed_at: Option<Time>,
    pub delays: TransitionDelays,
    /// `None` is the default, both limits equal to the delay (§30.7).
    pub limits: Option<Limits>,
}

/// The delay and the pulse limits of one transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    pub delay: Time,
    pub reject: Time,
    pub error: Time,
}

/// The timing of the change of the output from `from` to `to` (§30.5.3):
/// of the paths whose condition holds, those whose source changed most
/// recently are active, and the smallest delay among them is used. `None`
/// when no path is active or `from` is `to`.
///
/// Active paths of equal delay can differ in their pulse limits, which the
/// standard does not decide. The one with the lowest error limit, then the
/// lowest reject limit, is used, so that the order of the paths has no
/// effect.
pub fn select(paths: &[Path], from: Bit, to: Bit) -> Option<Timing> {
    let holds = |path: &Path| match path.condition {
        Condition::Unconditional => true,
        Condition::If(bit) => bit != Bit::Zero,
        Condition::Ifnone => !paths.iter().any(|other| {
            other.source == path.source
                && matches!(other.condition, Condition::If(bit) if bit != Bit::Zero)
        }),
    };
    let eligible = || paths.iter().filter(|path| holds(path));
    let latest = eligible().filter_map(|path| path.changed_at).max()?;
    eligible()
        .filter(|path| path.changed_at == Some(latest))
        .filter_map(|path| {
            let delay = path.delays.delay(from, to)?;
            let limits = path.limits.unwrap_or(Limits {
                reject: delay,
                error: delay,
            });
            Some(Timing {
                delay,
                reject: limits.reject,
                error: limits.error.max(limits.reject),
            })
        })
        .min_by_key(|timing| (timing.delay, timing.error, timing.reject))
}

/// A value the output takes at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub time: Time,
    pub value: Bit,
}

/// The pulse controls of an output (§30.7.4). The default is
/// `pulsestyle_onevent` and `noshowcancelled`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PulseMode {
    /// `pulsestyle_ondetect`: an `x` starts when its pulse is detected, not
    /// at the time of the leading edge (§30.7.4.1).
    pub on_detect: bool,
    /// `showcancelled`: a trailing edge before its leading one leaves an `x`
    /// (§30.7.4.2).
    pub show_cancelled: bool,
}

/// The pending events of an output bit after its driver changes to `value`
/// at `now`, replacing `pending`.
///
/// `current` is the value the output has, and `pending` the events that have
/// not happened yet, in time order, all after `now`. `timing` is that of the
/// change from the last scheduled value (the last of `pending`, or
/// `current`) to `value`, which is the delay of the trailing edge of a pulse
/// (§30.7). The events returned are in time order; two may share a time,
/// and then happen in that order.
///
/// A pulse is the last pending event and the new one. Its width is the time
/// between the two:
///
/// * below zero, the leading edge is cancelled, or with `show_cancelled` the
///   output is `x` from the trailing edge, or from `now` with `on_detect`, to
///   the time of the leading edge, when it takes `value` (§30.7.4.2);
/// * below the reject limit, the leading edge is cancelled and `value` is
///   due at the time of the trailing edge;
/// * below the error limit, the leading edge becomes `x`, at `now` with
///   `on_detect`, and `value` follows at the time of the trailing edge;
/// * otherwise both edges happen.
///
/// An event that does not change the value before it is left out. What a
/// rejected pulse leaves when `value` is not the value before it, as for a
/// pulse from 0 to 1 ended by `x`, the standard does not say; `value` is
/// scheduled by the delay given.
pub fn schedule(
    current: Bit,
    pending: &[Event],
    now: Time,
    value: Bit,
    timing: Timing,
    mode: PulseMode,
) -> Vec<Event> {
    let mut events = pending.to_vec();
    let due = now.saturating_add(timing.delay);
    let Some(leading) = events.pop() else {
        push(&mut events, current, due, value);
        return events;
    };
    if value == leading.value {
        events.push(leading);
        return events;
    }
    let detected = |edge: Time| if mode.on_detect { now } else { edge };
    match due.checked_sub(leading.time) {
        None => {
            if mode.show_cancelled {
                push(&mut events, current, detected(due), Bit::X);
                push(&mut events, current, leading.time, value);
            } else {
                push(&mut events, current, due, value);
            }
        }
        Some(width) if width >= timing.error => {
            events.push(leading);
            push(&mut events, current, due, value);
        }
        Some(width) => {
            if width >= timing.reject {
                push(&mut events, current, detected(leading.time), Bit::X);
            }
            push(&mut events, current, due, value);
        }
    }
    events
}

/// Makes the output `value` from `time` on, dropping the events after it.
fn push(events: &mut Vec<Event>, current: Bit, time: Time, value: Bit) {
    while events.last().is_some_and(|event| event.time > time) {
        events.pop();
    }
    if events.last().map_or(current, |event| event.value) != value {
        events.push(Event { time, value });
    }
}
