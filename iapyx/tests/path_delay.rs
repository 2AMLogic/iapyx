//! Module path delay selection and pulse filtering, `iapyx::path_delay`, by
//! the clauses of IEEE 1800-2017 (clause 14 of IEEE 1364-2001). What the
//! references can show of them is in `path_delay_differential.rs`.

use iapyx::path_delay::{
    schedule, select, Condition, Event, Limits, Path, PulseMode, Time, Timing, TransitionDelays,
};
use iapyx_value::Bit::{self, One as I, Zero as O, X, Z};

/// The twelve changes, in the order twelve delays are written.
const CHANGES: [(Bit, Bit); 12] = [
    (O, I),
    (I, O),
    (O, Z),
    (Z, I),
    (I, Z),
    (Z, O),
    (O, X),
    (X, I),
    (I, X),
    (X, O),
    (X, Z),
    (Z, X),
];

fn table(values: &[i64]) -> [Time; 12] {
    let delays = TransitionDelays::new(values).expect("a legal number of delays");
    CHANGES.map(|(from, to)| delays.delay(from, to).expect("a change"))
}

/// §30.5.1, Table 30-2, and §30.5.2, Table 30-3.
#[test]
fn every_legal_number_of_delays_gives_every_change() {
    assert_eq!(table(&[7]), [7; 12]);
    assert_eq!(
        table(&[11, 13]),
        [11, 13, 11, 11, 13, 13, 11, 11, 13, 13, 13, 11]
    );
    assert_eq!(
        table(&[11, 13, 17]),
        [11, 13, 17, 11, 17, 13, 11, 11, 13, 13, 17, 11]
    );
    // The example of §30.5.2.
    assert_eq!(
        table(&[5, 12, 17, 10, 6, 22]),
        [5, 12, 17, 10, 6, 22, 5, 10, 6, 22, 17, 10]
    );
    // Twelve values are used as written, the x entries included, even
    // against the rules §30.5.2 derives.
    let explicit = [11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53];
    assert_eq!(table(&explicit), explicit.map(|v| v as Time));
}

/// §30.5.1: a negative delay is zero, also where an x delay derives from it.
#[test]
fn a_negative_delay_is_zero() {
    assert_eq!(table(&[-4]), [0; 12]);
    assert_eq!(table(&[-4, 6]), [0, 6, 0, 0, 6, 6, 0, 0, 6, 6, 6, 0]);
    let mut explicit = [1; 12];
    explicit[7] = -1;
    assert_eq!(table(&explicit)[7], 0);
}

#[test]
fn other_numbers_of_delays_and_no_change_give_nothing() {
    for count in [0, 4, 5, 7, 11, 13] {
        assert_eq!(TransitionDelays::new(&vec![1; count]), None, "{count}");
    }
    let delays = TransitionDelays::new(&[1]).unwrap();
    for value in [O, I, X, Z] {
        assert_eq!(delays.delay(value, value), None);
    }
}

fn path(source: usize, condition: Condition, changed_at: Time, delays: &[i64]) -> Path {
    Path {
        source,
        condition,
        changed_at: Some(changed_at),
        delays: TransitionDelays::new(delays).unwrap(),
        limits: None,
    }
}

fn delay(paths: &[Path], from: Bit, to: Bit) -> Option<Time> {
    select(paths, from, to).map(|timing| timing.delay)
}

/// §30.5.3: the most recent source wins over a shorter delay.
#[test]
fn the_most_recent_source_gives_the_delay() {
    let older = path(0, Condition::Unconditional, 10, &[2]);
    let newer = path(1, Condition::Unconditional, 11, &[9]);
    assert_eq!(delay(&[older, newer], O, I), Some(9));
    assert_eq!(delay(&[newer, older], O, I), Some(9));
}

/// §30.5.3, example 1: among equal latest times the smallest delay of the
/// change at hand, whatever the order of the paths.
#[test]
fn simultaneous_sources_give_the_smallest_delay_of_the_change() {
    let a = path(0, Condition::Unconditional, 5, &[6, 9]);
    let b = path(1, Condition::Unconditional, 5, &[5, 11]);
    for paths in [[a, b], [b, a]] {
        assert_eq!(delay(&paths, O, I), Some(5));
        assert_eq!(delay(&paths, I, O), Some(9));
    }
}

/// §30.4.4.1, §30.5.3: a false condition takes a path out, and x and z count
/// as true.
#[test]
fn conditions_choose_the_eligible_paths() {
    for (bit, expected) in [(O, 8), (I, 3), (X, 3), (Z, 3)] {
        let guarded = path(0, Condition::If(bit), 9, &[3]);
        let other = path(1, Condition::Unconditional, 9, &[8]);
        assert_eq!(delay(&[guarded, other], O, I), Some(expected), "{bit:?}");
    }
    // A newer source whose condition is false leaves the older one.
    let older = path(0, Condition::Unconditional, 1, &[4]);
    let newer = path(1, Condition::If(O), 2, &[2]);
    assert_eq!(delay(&[older, newer], O, I), Some(4));
    assert_eq!(delay(&[newer], O, I), None);
}

/// §30.4.4.4.
#[test]
fn ifnone_applies_when_no_condition_of_its_source_holds() {
    let none = path(0, Condition::Ifnone, 5, &[15]);
    // A condition of another source says nothing about this one.
    let elsewhere = path(1, Condition::If(I), 1, &[1]);
    let matching = path(0, Condition::If(I), 5, &[20]);
    let failing = path(0, Condition::If(O), 5, &[2]);
    assert_eq!(delay(&[none, failing, elsewhere], O, I), Some(15));
    assert_eq!(delay(&[none, matching, elsewhere], O, I), Some(20));
    assert_eq!(delay(&[none], O, I), Some(15));
    // An edge-sensitive path whose edge did not occur still has its say.
    let other_edge = Path {
        changed_at: None,
        ..matching
    };
    assert_eq!(delay(&[none, other_edge], O, I), None);
}

/// §30.7: by default both limits are the selected delay, and a tie of delays
/// is decided without regard to order.
#[test]
fn limits_follow_the_selected_path() {
    let a = path(0, Condition::Unconditional, 5, &[10]);
    assert_eq!(
        select(&[a], O, I),
        Some(Timing {
            delay: 10,
            reject: 10,
            error: 10
        })
    );
    let b = Path {
        limits: Some(Limits {
            reject: 3,
            error: 8,
        }),
        ..a
    };
    for paths in [[a, b], [b, a]] {
        let timing = select(&paths, O, I).unwrap();
        assert_eq!((timing.reject, timing.error), (3, 8));
    }
    let inverted = Path {
        limits: Some(Limits {
            reject: 6,
            error: 2,
        }),
        ..a
    };
    let timing = select(&[inverted], O, I).unwrap();
    assert_eq!((timing.reject, timing.error), (6, 6));
}

const EVENT: PulseMode = PulseMode {
    on_detect: false,
    show_cancelled: false,
};
const DETECT: PulseMode = PulseMode {
    on_detect: true,
    ..EVENT
};
const SHOW: PulseMode = PulseMode {
    show_cancelled: true,
    ..EVENT
};
const DETECT_SHOW: PulseMode = PulseMode {
    on_detect: true,
    show_cancelled: true,
};

fn at(time: Time, value: Bit) -> Event {
    Event { time, value }
}

fn timing(delay: Time, reject: Time, error: Time) -> Timing {
    Timing {
        delay,
        reject,
        error,
    }
}

/// The output is 0 with a rise due at 20; the driver falls at `now`.
fn fall(now: Time, timing: Timing, mode: PulseMode) -> Vec<Event> {
    schedule(O, &[at(20, I)], now, O, timing, mode)
}

/// §30.7: rejected below the reject limit, x from it to below the error
/// limit, passed from the error limit. The width is the fall's due time less
/// 20.
#[test]
fn pulse_widths_against_the_two_limits() {
    let limits = timing(10, 3, 8);
    let width = |w: Time| fall(10 + w, limits, EVENT);
    assert_eq!(width(0), []);
    assert_eq!(width(2), []);
    assert_eq!(width(3), [at(20, X), at(23, O)]);
    assert_eq!(width(7), [at(20, X), at(27, O)]);
    assert_eq!(width(8), [at(20, I), at(28, O)]);
    assert_eq!(width(9), [at(20, I), at(29, O)]);
}

/// §30.7: with both limits equal to the delay, a pulse as wide as the delay
/// passes and a narrower one is rejected.
#[test]
fn the_default_limits_are_inertial() {
    let limits = timing(10, 10, 10);
    assert_eq!(fall(19, limits, EVENT), []);
    assert_eq!(fall(20, limits, EVENT), [at(20, I), at(30, O)]);
    assert_eq!(fall(21, limits, EVENT), [at(20, I), at(31, O)]);
}

/// §30.7.4.1: the x starts at the leading edge's time on-event, and at the
/// time of detection on-detect.
#[test]
fn on_detect_moves_the_x_to_the_detection() {
    let limits = timing(10, 3, 8);
    assert_eq!(fall(15, limits, EVENT), [at(20, X), at(25, O)]);
    assert_eq!(fall(15, limits, DETECT), [at(15, X), at(25, O)]);
    // A rejected pulse shows no x in either style.
    assert_eq!(fall(11, limits, DETECT), []);
}

/// §30.7.4.2, Figure 30-7: a buffer of delays (4, 6) with an output of 1,
/// whose input falls at 10 and rises at 11. The fall is due at 16, the rise
/// at 15.
#[test]
fn a_trailing_edge_before_the_leading_one() {
    let run = |mode| schedule(I, &[at(16, O)], 11, I, timing(4, 4, 4), mode);
    assert_eq!(run(EVENT), []);
    assert_eq!(run(DETECT), []);
    assert_eq!(run(SHOW), [at(15, X), at(16, I)]);
    assert_eq!(run(DETECT_SHOW), [at(11, X), at(16, I)]);
    // The limits do not decide it.
    let wide = schedule(I, &[at(16, O)], 11, I, timing(4, 0, 0), SHOW);
    assert_eq!(wide, [at(15, X), at(16, I)]);
}

/// A trailing edge to a third value: the pulse's other end is not where the
/// output started.
#[test]
fn a_third_value_survives_a_cancelled_leading_edge() {
    let run = |mode| schedule(O, &[at(20, I)], 12, X, timing(5, 5, 5), mode);
    assert_eq!(run(EVENT), [at(17, X)]);
    assert_eq!(run(SHOW), [at(17, X)]);
    assert_eq!(run(DETECT_SHOW), [at(12, X)]);
    let rejected = schedule(O, &[at(20, I)], 17, Z, timing(5, 5, 5), EVENT);
    assert_eq!(rejected, [at(22, Z)]);
}

#[test]
fn a_new_transition_without_a_pulse() {
    let limits = timing(5, 5, 5);
    assert_eq!(schedule(O, &[], 10, I, limits, EVENT), [at(15, I)]);
    assert_eq!(schedule(I, &[], 10, I, limits, EVENT), []);
    // The same value again keeps its first time.
    assert_eq!(schedule(O, &[at(12, I)], 10, I, limits, EVENT), [at(12, I)]);
}

/// A pulse that follows one already filtered to x meets its trailing edge.
#[test]
fn a_third_transition_meets_the_last_event_only() {
    let limits = timing(10, 3, 8);
    let first = fall(15, limits, EVENT);
    assert_eq!(first, [at(20, X), at(25, O)]);
    // 8 after the fall at 25: passes.
    assert_eq!(
        schedule(O, &first, 23, I, limits, EVENT),
        [at(20, X), at(25, O), at(33, I)]
    );
    // 4 after it: that edge becomes x, which the output already is.
    assert_eq!(
        schedule(O, &first, 19, I, limits, EVENT),
        [at(20, X), at(29, I)]
    );
}
