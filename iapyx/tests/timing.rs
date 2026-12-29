//! `iapyx::timing` against IEEE 1800 clause 31, by hand: neither pinned
//! reference evaluates a timing check, so there is no differential test.

use std::sync::Arc;

use iapyx::design::{SourceUnit, TimingCheck, TimingCheckKind as Kind};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx::timing::{
    evaluate, solve_delays, toggle_notifier, Annotated, Delays, Error, Event, Limits, Port, Solved,
    Violation, Warning,
};
use iapyx_value::Bit::{self, One as I, Zero as O, X, Z};

/// A module with one timing check, elaborated.
fn elaborated(check: &str) -> Elaborated {
    let text = format!(
        "module m(input clk, input d, input en, input [3:0] bus, output q);\n\
         reg n; wire dclk, dd;\n\
         specify\n {check};\n endspecify\n\
         endmodule\n"
    );
    let parse = iapyx_syntax::parse_systemverilog(&text);
    let unit = SourceUnit::file("m.v", Arc::from(text.as_str()));
    let found = elaborate(vec![SourceFile::with_source(parse, unit)], None);
    assert!(!found.has_errors(), "{check}: {}", found.render());
    found
}

fn only(found: &Elaborated) -> &TimingCheck {
    let checks = found.design.timing_checks();
    assert_eq!(checks.len(), 1);
    &checks[0]
}

fn try_run(
    check: &str,
    limits: &[i64],
    threshold: i64,
    events: &[Event],
) -> Result<Vec<Violation>, Error> {
    let found = elaborated(check);
    evaluate(
        &found.design,
        only(&found),
        Limits {
            limits,
            threshold,
            ..Limits::default()
        },
        events,
        0,
    )
}

/// The violations as `(time, timestamp, window)`.
fn run(check: &str, limits: &[i64], events: &[Event]) -> Vec<(u64, u64, Kind)> {
    triples(try_run(check, limits, 0, events))
}

fn triples(result: Result<Vec<Violation>, Error>) -> Vec<(u64, u64, Kind)> {
    result
        .expect("an evaluated check")
        .iter()
        .map(|v| (v.time, v.timestamp, v.window))
        .collect()
}

fn event(time: u64, port: Port, from: Bit, to: Bit) -> Event {
    Event {
        time,
        port,
        from,
        to,
        condition: None,
        timestamp_condition: None,
        timecheck_condition: None,
    }
}

/// A rise of the reference signal.
fn r(time: u64) -> Event {
    event(time, Port::Reference, O, I)
}

/// A rise of the data signal.
fn d(time: u64) -> Event {
    event(time, Port::Data, O, I)
}

fn when(condition: Bit, event: Event) -> Event {
    Event {
        condition: Some(condition),
        ..event
    }
}

const SETUP: &str = "$setup(d, posedge clk, 1)";
const HOLD: &str = "$hold(posedge clk, d, 1)";
const SETUPHOLD: &str = "$setuphold(posedge clk, d, 1, 1)";
const RECOVERY: &str = "$recovery(posedge clk, d, 1)";
const REMOVAL: &str = "$removal(posedge clk, d, 1)";
const RECREM: &str = "$recrem(posedge clk, d, 1, 1)";

/// §31.3.1: `(c - limit) < t < c`, both ends left out.
#[test]
fn setup_window() {
    let hit = |events: &[Event]| run(SETUP, &[10], events);
    assert_eq!(hit(&[d(91), r(100)]), [(100, 91, Kind::Setup)]);
    assert_eq!(hit(&[d(90), r(100)]), []);
    assert_eq!(hit(&[d(99), r(100)]), [(100, 99, Kind::Setup)]);
    assert_eq!(hit(&[d(100), r(100)]), []);
    assert_eq!(hit(&[r(100), d(100)]), []);
    assert_eq!(hit(&[r(100), d(101)]), []);
    // An event at the time of the edge hides no earlier one, in either order.
    for events in [[d(95), d(100), r(100)], [d(95), r(100), d(100)]] {
        assert_eq!(hit(&events), [(100, 95, Kind::Setup)]);
    }
    assert_eq!(run(SETUP, &[0], &[d(99), d(100), r(100)]), []);
}

/// §31.3.2: `t <= c < t + limit`.
#[test]
fn hold_window() {
    let hit = |events: &[Event]| run(HOLD, &[10], events);
    assert_eq!(hit(&[r(100), d(100)]), [(100, 100, Kind::Hold)]);
    assert_eq!(hit(&[d(100), r(100)]), [(100, 100, Kind::Hold)]);
    assert_eq!(hit(&[r(100), d(109)]), [(109, 100, Kind::Hold)]);
    assert_eq!(hit(&[r(100), d(110)]), []);
    assert_eq!(hit(&[d(99), r(100)]), []);
    assert_eq!(run(HOLD, &[0], &[r(100), d(100)]), []);
    assert_eq!(run(HOLD, &[1], &[r(100), d(100)]).len(), 1);
}

/// §31.3.3: `$setup` and `$hold` together.
#[test]
fn setuphold_windows() {
    let hit = |limits: &[i64], events: &[Event]| run(SETUPHOLD, limits, events);
    assert_eq!(hit(&[10, 5], &[d(91), r(100)]), [(100, 91, Kind::Setup)]);
    assert_eq!(hit(&[10, 5], &[d(90), r(100)]), []);
    assert_eq!(hit(&[10, 5], &[r(100), d(104)]), [(104, 100, Kind::Hold)]);
    assert_eq!(hit(&[10, 5], &[r(100), d(105)]), []);
    // The later event of one time checks the earlier one.
    assert_eq!(hit(&[10, 5], &[r(100), d(100)]), [(100, 100, Kind::Hold)]);
    assert_eq!(hit(&[10, 5], &[d(100), r(100)]), [(100, 100, Kind::Setup)]);
    // A data change before the edge replaces the earlier timestamp.
    assert_eq!(
        hit(&[10, 10], &[d(95), d(100), r(100)]),
        [(100, 100, Kind::Setup)]
    );
    assert_eq!(
        hit(&[10, 10], &[d(95), r(100), d(100)]),
        [(100, 95, Kind::Setup), (100, 100, Kind::Hold)]
    );
    // With one limit zero it is the other check alone, in either order.
    assert_eq!(hit(&[0, 5], &[d(100), r(100)]), [(100, 100, Kind::Hold)]);
    assert_eq!(hit(&[10, 0], &[d(100), r(100)]), []);
    assert_eq!(hit(&[0, 0], &[d(99), r(100), d(100)]), []);
    assert_eq!(hit(&[0, 5], &[d(99), r(100)]), []);
    // Each window breaks once, and each violation toggles the notifier.
    assert_eq!(
        hit(&[10, 5], &[d(95), r(100), d(100)]),
        [(100, 95, Kind::Setup), (100, 100, Kind::Hold)]
    );
}

/// §31.3.4: the control edge is the reference event and checks the clock
/// before it, `(c - limit) < t < c`.
#[test]
fn removal_window() {
    let hit = |events: &[Event]| run(REMOVAL, &[10], events);
    assert_eq!(hit(&[d(91), r(100)]), [(100, 91, Kind::Removal)]);
    assert_eq!(hit(&[d(90), r(100)]), []);
    assert_eq!(hit(&[d(100), r(100)]), []);
    assert_eq!(hit(&[r(100), d(101)]), []);
    assert_eq!(run(REMOVAL, &[0], &[d(99), r(100)]), []);
}

/// §31.3.5: the control edge records and the clock checks, `t <= c < t +
/// limit`.
#[test]
fn recovery_window() {
    let hit = |events: &[Event]| run(RECOVERY, &[10], events);
    assert_eq!(hit(&[r(100), d(100)]), [(100, 100, Kind::Recovery)]);
    assert_eq!(hit(&[r(100), d(109)]), [(109, 100, Kind::Recovery)]);
    assert_eq!(hit(&[r(100), d(110)]), []);
    assert_eq!(hit(&[d(99), r(100)]), []);
    assert_eq!(run(RECOVERY, &[0], &[r(100), d(100)]), []);
}

/// §31.3.6: the recovery limit first, the removal limit second.
#[test]
fn recrem_windows() {
    let hit = |limits: &[i64], events: &[Event]| run(RECREM, limits, events);
    assert_eq!(
        hit(&[10, 5], &[r(100), d(109)]),
        [(109, 100, Kind::Recovery)]
    );
    assert_eq!(hit(&[10, 5], &[r(100), d(110)]), []);
    assert_eq!(hit(&[10, 5], &[d(96), r(100)]), [(100, 96, Kind::Removal)]);
    assert_eq!(hit(&[10, 5], &[d(95), r(100)]), []);
    assert_eq!(
        hit(&[10, 5], &[r(100), d(100)]),
        [(100, 100, Kind::Recovery)]
    );
    assert_eq!(
        hit(&[10, 5], &[d(100), r(100)]),
        [(100, 100, Kind::Removal)]
    );
    assert_eq!(
        hit(&[10, 10], &[d(95), d(100), r(100)]),
        [(100, 100, Kind::Removal)]
    );
    assert_eq!(
        hit(&[10, 10], &[d(95), r(100), d(100)]),
        [(100, 95, Kind::Removal), (100, 100, Kind::Recovery)]
    );
    assert_eq!(hit(&[0, 5], &[r(100), d(100)]), []);
    assert_eq!(hit(&[0, 0], &[d(99), r(100), d(100)]), []);
}

fn pulse(rise: u64, fall: u64) -> [Event; 2] {
    [r(rise), event(fall, Port::Reference, I, O)]
}

/// §31.4.4: `threshold < width < limit`, from the edge to the opposite one.
#[test]
fn width_limit_and_threshold() {
    const WIDTH: &str = "$width(posedge clk, 1)";
    let hit = |threshold, limit, width: u64| {
        triples(try_run(
            WIDTH,
            &[limit],
            threshold,
            &pulse(100, 100 + width),
        ))
    };
    assert_eq!(hit(0, 10, 9), [(109, 100, Kind::Width)]);
    assert_eq!(hit(0, 10, 10), []);
    assert_eq!(hit(0, 10, 1), [(101, 100, Kind::Width)]);
    assert_eq!(hit(0, 10, 0), []);
    assert_eq!(hit(3, 10, 3), []);
    assert_eq!(hit(3, 10, 4), [(104, 100, Kind::Width)]);
    assert_eq!(hit(0, 0, 0), []);
    assert_eq!(hit(0, 0, 1), []);
    // The low phase is not a pulse of a `posedge` check.
    let low = [event(100, Port::Reference, I, O), r(101)];
    assert_eq!(run(WIDTH, &[10], &low), []);
    assert_eq!(
        run("$width(negedge clk, 1)", &[10], &low),
        [(101, 100, Kind::Width)]
    );
    // A bare `edge` checks both phases.
    let three = [r(100), event(102, Port::Reference, I, O), r(103)];
    assert_eq!(
        run("$width(edge clk, 1)", &[10], &three),
        [(102, 100, Kind::Width), (103, 102, Kind::Width)]
    );
    // The opposite of a list is the list reversed.
    assert_eq!(
        run("$width(edge [01] clk, 1)", &[10], &pulse(100, 102)),
        [(102, 100, Kind::Width)]
    );
}

/// §31.4.5: `c - t < limit`, edge to the next such edge.
#[test]
fn period_limit() {
    const PERIOD: &str = "$period(posedge clk, 1)";
    let hit = |limit, second: u64| run(PERIOD, &[limit], &[r(100), r(second)]);
    assert_eq!(hit(10, 109), [(109, 100, Kind::Period)]);
    assert_eq!(hit(10, 110), []);
    assert_eq!(hit(10, 100), [(100, 100, Kind::Period)]);
    assert_eq!(hit(0, 100), []);
    let falls = [r(100), event(101, Port::Reference, I, O), r(120)];
    assert_eq!(run(PERIOD, &[10], &falls), []);
}

/// Which of the sixteen pairs of bits count as the data event of `$setup`.
fn matched(edge: &str) -> Vec<(Bit, Bit)> {
    let found = elaborated(&format!("$setup({edge} d, posedge clk, 1)"));
    let mut all = Vec::new();
    for from in [O, I, X, Z] {
        for to in [O, I, X, Z] {
            let events = [event(1, Port::Data, from, to), r(2)];
            let limits = Limits {
                limits: &[10],
                ..Limits::default()
            };
            if !evaluate(&found.design, only(&found), limits, &events, 0)
                .unwrap()
                .is_empty()
            {
                all.push((from, to));
            }
        }
    }
    all
}

/// §31.5: the transitions of each edge, `z` read as `x`.
#[test]
fn edges() {
    let posedge = [(O, I), (O, X), (O, Z), (X, I), (Z, I)];
    let negedge = [(I, O), (I, X), (I, Z), (X, O), (Z, O)];
    assert_eq!(matched("posedge"), posedge);
    assert_eq!(matched("negedge"), negedge);
    let both = matched("edge");
    assert_eq!(both.len(), posedge.len() + negedge.len());
    assert!(posedge.iter().chain(&negedge).all(|e| both.contains(e)));
    assert_eq!(matched("edge [01]"), [(O, I)]);
    assert_eq!(matched("edge [0x]"), [(O, X), (O, Z)]);
    assert_eq!(matched("edge [z1, 10]"), [(I, O), (X, I), (Z, I)]);
    // No edge: any change of the signal, whatever these bits are (§31.8).
    assert_eq!(matched("").len(), 16);
}

/// §31.7 applies the scalar timing operator to the conditioning signal.
#[test]
fn conditions() {
    // (condition, expression to sample, enabling values of its low bit).
    // In particular, ordinary case inequality would yield 1 for x !== 0.
    // The timing check needs to see the x on en to disable that event.
    let cases: &[(&str, &str, &[Bit])] = &[
        ("en", "en", &[I]),
        ("~en", "en", &[O]),
        ("(en === 1'b1)", "en", &[I]),
        ("(en !== 0)", "en", &[I]),
        ("(en !== 1'B1)", "en", &[O]),
        ("(en == 1'b0)", "en", &[O, X, Z]),
        ("(en != 'B0)", "en", &[I, X, Z]),
        ("(en != 1)", "en", &[O, X, Z]),
        ("(bus == 1 /* size */ 'b 1)", "bus", &[I, X, Z]),
        // A comparison with another signal is a general expression.
        ("(en == clk)", "en == clk", &[I]),
    ];
    for &(condition, expression, enabled) in cases {
        let found = elaborated(&format!("$setup(d &&& {condition}, posedge clk, 1)"));
        let check = only(&found);
        let predicate = check
            .data
            .as_ref()
            .unwrap()
            .conditioning(&found.design)
            .unwrap();
        assert_eq!(
            found.design.expr_text(predicate.signal),
            expression,
            "{condition}"
        );
        for sample in [O, I, X, Z] {
            let limits = Limits {
                limits: &[10],
                ..Limits::default()
            };
            let events = [when(sample, d(1)), r(2)];
            let violations = evaluate(&found.design, check, limits, &events, 0).unwrap();
            assert_eq!(
                !violations.is_empty(),
                enabled.contains(&sample),
                "{condition} with {sample}"
            );
        }
    }
}

/// §31.7: a disabled event is no event, on the recording side as well.
#[test]
fn a_disabled_event_records_and_checks_nothing() {
    let check = "$hold(posedge clk &&& en, d, 1)";
    let events = [when(I, r(100)), when(O, r(104)), d(108)];
    assert_eq!(run(check, &[10], &events), [(108, 100, Kind::Hold)]);
    let width = "$width(posedge clk &&& en, 1)";
    let [rise, fall] = pulse(100, 105);
    assert_eq!(
        run(width, &[10], &[when(I, rise), when(I, fall)]),
        [(105, 100, Kind::Width)]
    );
    assert_eq!(run(width, &[10], &[when(I, rise), when(O, fall)]), []);
    assert_eq!(run(width, &[10], &[when(O, rise), when(I, fall)]), []);
    let period = "$period(posedge clk &&& en, 1)";
    let events = [when(I, r(100)), when(O, r(105)), when(I, r(108))];
    assert_eq!(run(period, &[10], &events), [(108, 100, Kind::Period)]);
}

/// A negative limit where the standard admits none is an error (§31.9), and
/// so are delays that do not realise one.
#[test]
fn what_is_not_admitted_is_an_error() {
    for (check, limits) in [
        (SETUP, vec![-1]),
        (HOLD, vec![-1]),
        (RECOVERY, vec![-1]),
        (REMOVAL, vec![-1]),
        ("$width(posedge clk, 1)", vec![-1]),
        ("$period(posedge clk, 1)", vec![-1]),
        ("$skew(posedge clk, d, 1)", vec![-1]),
        ("$timeskew(posedge clk, d, 1)", vec![-1]),
        ("$fullskew(posedge clk, d, 1, 1)", vec![1, -1]),
    ] {
        assert_eq!(
            try_run(check, &limits, 0, &[]),
            Err(Error::Negative(-1)),
            "{check}"
        );
    }
    let width = "$width(posedge clk, 1)";
    assert_eq!(try_run(width, &[1], -2, &[]), Err(Error::Negative(-2)));
    // With no delays the window of a negative limit is not realised.
    for check in [SETUPHOLD, RECREM] {
        for limits in [[-1, 3], [3, -1]] {
            assert_eq!(try_run(check, &limits, 0, &[]), Err(Error::Delays(-1)));
        }
    }
}

#[test]
fn inputs_that_do_not_fit_the_check() {
    let wrong = |check, limits: &[i64], events: &[Event]| try_run(check, limits, 0, events);
    assert_eq!(
        wrong(SETUPHOLD, &[1], &[]),
        Err(Error::Limits(Kind::SetupHold))
    );
    assert_eq!(wrong(SETUP, &[1, 1], &[]), Err(Error::Limits(Kind::Setup)));
    assert_eq!(
        try_run(SETUP, &[1], 1, &[]),
        Err(Error::Limits(Kind::Setup))
    );
    assert_eq!(wrong(SETUP, &[1], &[r(2), d(1)]), Err(Error::Order(1)));
    let period = "$period(posedge clk, 1)";
    assert_eq!(wrong(period, &[1], &[d(1)]), Err(Error::Port(0)));
    assert_eq!(
        wrong(SETUP, &[1], &[when(I, d(1))]),
        Err(Error::Condition(0))
    );
    let conditioned = "$setup(d, posedge clk &&& en, 1)";
    assert_eq!(wrong(conditioned, &[1], &[r(1)]), Err(Error::Condition(0)));
}

/// IEEE 1800-2017 §31.6, Table 31-13. iapyx chooses zero for an unknown notifier.
#[test]
fn notifier() {
    for (before, after) in [(X, O), (O, I), (I, O), (Z, Z)] {
        assert_eq!(toggle_notifier(before), after, "{before}");
    }
}

/// A fall of the reference signal.
fn rf(time: u64) -> Event {
    event(time, Port::Reference, I, O)
}

fn solve_checks(
    found: &Elaborated,
    limits: &[&[i64]],
) -> Result<(Vec<Solved>, Vec<Warning>), Error> {
    let written = found.design.timing_checks();
    assert_eq!(written.len(), limits.len());
    let annotated: Vec<_> = written
        .iter()
        .zip(limits)
        .map(|(check, &limits)| Annotated { check, limits })
        .collect();
    solve_delays(&found.design, &annotated)
}

/// The delays and limits of the checks written in `checks`.
fn solve(checks: &str, limits: &[&[i64]]) -> (Vec<Solved>, Vec<Warning>) {
    solve_checks(&elaborated(checks), limits).expect("representable delays")
}

/// The violations of one check over transitions of the undelayed signals,
/// each delayed as [`solve_delays`] says.
fn delayed(check: &str, limits: &[i64], events: &[Event]) -> Vec<(u64, u64, Kind)> {
    let (solved, _) = solve(check, &[limits]);
    let Solved { delays, limits } = &solved[0];
    let mut events: Vec<Event> = events
        .iter()
        .map(|&event| Event {
            time: event.time
                + match event.port {
                    Port::Reference => delays.reference,
                    Port::Data => delays.data,
                },
            ..event
        })
        .collect();
    events.sort_by_key(|event| event.time);
    let found = elaborated(check);
    let values = Limits {
        limits,
        delays: *delays,
        ..Limits::default()
    };
    triples(evaluate(
        &found.design,
        only(&found),
        values,
        &events,
        10_000,
    ))
}

/// Whether a data change `offset` from a reference edge at 1000 breaks the
/// check, whichever of the two is listed first.
fn breaks(check: &str, limits: &[i64], offset: i64) -> bool {
    let data = d(1000u64.checked_add_signed(offset).unwrap());
    let mut events = [r(1000), data];
    events.sort_by_key(|event| event.time);
    !delayed(check, limits, &events).is_empty()
}

/// §31.9.1 a: a negative limit shifts the window off the reference edge, and
/// both its ends are left out.
#[test]
fn negative_setuphold_and_recrem_windows() {
    // (check, limits, the offsets of the data change that bound the window)
    let cases = [
        (SETUPHOLD, [-10, 20], (10, 20)),
        (SETUPHOLD, [20, -10], (-20, -10)),
        // The recovery limit first: data less reference lies in
        // (-removal, recovery).
        (RECREM, [-10, 20], (-20, -10)),
        (RECREM, [20, -10], (10, 20)),
        // The smallest window: two units.
        (SETUPHOLD, [-10, 12], (10, 12)),
    ];
    for (check, limits, (low, high)) in cases {
        for offset in [low - 1, low, high, high + 1] {
            assert!(!breaks(check, &limits, offset), "{limits:?} {offset}");
        }
        for offset in low + 1..high {
            assert!(breaks(check, &limits, offset), "{limits:?} {offset}");
        }
    }
    // The violation has the times of the delayed signals (§31.9.3): the
    // reference one is 11 late.
    assert_eq!(
        delayed(SETUPHOLD, &[-10, 20], &[r(1000), d(1015)]),
        [(1015, 1011, Kind::Hold)]
    );
}

/// The worked example of §31.9.2, in units of its precision, 0.01: the
/// delays it gives are 10.01, 0.00, 20.02 and 2.02.
#[test]
fn delays_of_the_standards_example() {
    let checks = "$setuphold(posedge clk, d, 1, 1); $setuphold(posedge clk, bus[0], 1, 1); \
                  $setuphold(posedge clk, en, 1, 1)";
    let (solved, warnings) = solve(checks, &[&[-1000, 2000], &[2000, -1000], &[-400, 800]]);
    let delays: Vec<_> = solved.iter().map(|s| s.delays).collect();
    let pair = |reference, data| Delays { reference, data };
    assert_eq!(delays, [pair(1001, 0), pair(1001, 2002), pair(1001, 202)]);
    assert_eq!(warnings, []);
}

/// §31.9.1: one delayed signal serves every check of the signal, and every
/// edge of it.
#[test]
fn one_delay_for_each_signal() {
    let checks = "$setuphold(posedge clk, posedge d, 1, 1); \
                  $setuphold(posedge clk, negedge d, 1, 1); \
                  $width(posedge clk, 1); $setup(d, posedge clk, 1); $hold(posedge clk, d, 1)";
    let limits: [&[i64]; 5] = [&[-300, 800], &[-700, 1300], &[5], &[5], &[5]];
    let (solved, warnings) = solve(checks, &limits);
    let delays = Delays {
        reference: 701,
        data: 0,
    };
    assert_eq!(solved[0].delays, delays);
    assert_eq!(solved[1].delays, delays);
    assert_eq!(solved[2].delays.reference, 701);
    assert_eq!(solved[2].delays.data, 701);
    assert_eq!(solved[3].delays, delays);
    // §31.9.1: `$setup` grows to 706, and `$hold` would be -696.
    assert_eq!(warnings, [Warning::Clamped { check: 4, limit: 0 }]);
    let found = elaborated(checks);
    for (index, events, expected) in [
        (3, [d(100), r(801)], vec![(801, 100, Kind::Setup)]),
        (3, [d(95), r(801)], vec![]),
        (4, [r(801), d(801)], vec![]),
    ] {
        let values = Limits {
            limits: &solved[index].limits,
            delays: solved[index].delays,
            ..Limits::default()
        };
        let check = &found.design.timing_checks()[index];
        let result = evaluate(&found.design, check, values, &events, 0);
        assert_eq!(triples(result), expected, "{index} {events:?}");
    }
}

/// §31.9.1: with no delays that fit, the smallest negative limit becomes zero
/// until there are some.
#[test]
fn inconsistent_negative_limits() {
    let zeroed = |check, limit, value| Warning::Zeroed {
        check,
        limit,
        value,
    };
    // A window of one unit (§31.3.3: the sum exceeds the precision).
    let (solved, warnings) = solve(SETUPHOLD, &[&[-10, 11]]);
    assert_eq!(solved[0].limits, [0, 11]);
    assert_eq!(solved[0].delays, Delays::default());
    assert_eq!(warnings, [zeroed(0, 0, -10)]);
    // Two checks that need the delays to differ both ways.
    let checks = "$setuphold(posedge clk, posedge d, 1, 1); \
                  $setuphold(posedge clk, negedge d, 1, 1)";
    let (solved, warnings) = solve(checks, &[&[-10, 20], &[20, -5]]);
    assert_eq!(solved[0].limits, [0, 20]);
    assert_eq!(solved[1].limits, [20, -5]);
    assert_eq!(
        solved[1].delays,
        Delays {
            reference: 0,
            data: 6
        }
    );
    assert_eq!(
        warnings,
        [zeroed(0, 0, -10), Warning::Clamped { check: 0, limit: 0 }]
    );
    // In the worst case every negative limit goes, and no signal is delayed.
    let (solved, warnings) = solve(RECREM, &[&[-5, -3]]);
    assert_eq!(solved[0].limits, [0, 0]);
    assert_eq!(solved[0].delays, Delays::default());
    assert_eq!(warnings, [zeroed(0, 0, -5), zeroed(0, 1, -3)]);
}

/// §31.9.1 shares delays by signal, including equivalent selections.
#[test]
fn shared_delay_terminal_identity() {
    let with = |first, second| {
        solve(
            &format!(
                "$setuphold(posedge clk, {first}, 1, 1); \
                      $setuphold(posedge clk, {second}, 1, 1)"
            ),
            &[&[-10, 20], &[20, -5]],
        )
    };
    let same_bit = with("bus[1]", "bus[1]");
    assert_eq!(with("bus[1]", "bus[1:1]"), same_bit);
    assert_eq!(with("bus[2-1]", "bus[1]"), same_bit);
    assert_eq!(with("bus", "bus[3:0]"), with("bus", "bus"));

    for (first, second) in [("bus[1]", "bus[0]"), ("bus", "bus[1:0]")] {
        let (solved, warnings) = with(first, second);
        assert_eq!(warnings, []);
        assert_eq!(
            solved[0].delays,
            Delays {
                reference: 11,
                data: 0
            }
        );
        assert_eq!(
            solved[1].delays,
            Delays {
                reference: 11,
                data: 17
            }
        );
    }
}

fn gated(stamp: Option<Bit>, check: Option<Bit>, event: Event) -> Event {
    Event {
        timestamp_condition: stamp,
        timecheck_condition: check,
        ..event
    }
}

/// §31.3.3, §31.9.2: the conditions of the event that records and of the one
/// that checks.
#[test]
fn timestamp_and_timecheck_conditions() {
    for name in ["$setuphold", "$recrem"] {
        let stamped = format!("{name}(posedge clk, d, 1, 1, n, en)");
        let checked = format!("{name}(posedge clk, d, 1, 1, n, , en)");
        for bit in [O, I, X, Z] {
            let enabled = usize::from(bit == I);
            // With no negative limit, by the order of the events.
            for limits in [[10, 10], [10, 0], [0, 10]] {
                // Data first, then reference first.
                for events in [[d(95), r(100)], [r(100), d(105)]] {
                    let plain = format!("{name}(posedge clk, d, 1, 1)");
                    let expected = enabled * run(&plain, &limits, &events).len();
                    let [first, second] = events;
                    // The other condition of each pair is one that is false.
                    let pair = [gated(Some(bit), None, first), gated(Some(O), None, second)];
                    assert_eq!(run(&stamped, &limits, &pair).len(), expected);
                    let pair = [gated(None, Some(O), first), gated(None, Some(bit), second)];
                    assert_eq!(run(&checked, &limits, &pair).len(), expected);
                }
            }
        }
    }
}

/// §31.9.2 applies the conditions in delayed arrival order even when
/// another check adds more delay to one of the signals.
#[test]
fn conditions_follow_delayed_arrival_order() {
    for (name, before, after) in [
        ("$setuphold", Kind::Setup, Kind::Hold),
        ("$recrem", Kind::Removal, Kind::Recovery),
    ] {
        for (extra_ports, extra_limits, mut limits, delays) in [
            (
                "posedge clk, bus[0]",
                [-7, 13],
                [-3, 12],
                Delays {
                    reference: 8,
                    data: 0,
                },
            ),
            (
                "posedge bus[0], d",
                [13, -7],
                [12, -3],
                Delays {
                    reference: 0,
                    data: 8,
                },
            ),
        ] {
            if before == Kind::Removal {
                limits.swap(0, 1);
            }
            let found = elaborated(&format!(
                "{name}(posedge clk, d, 1, 1, n, en, en); \
                 $setuphold({extra_ports}, 1, 1)"
            ));
            let (solved, warnings) = solve_checks(&found, &[&limits, &extra_limits]).unwrap();
            assert_eq!(warnings, []);
            let values = Limits {
                limits: &solved[0].limits,
                delays: solved[0].delays,
                ..Limits::default()
            };
            assert_eq!(values.delays, delays);
            let check = &found.design.timing_checks()[0];
            for (first, second, window) in [(d(105), r(108), before), (r(108), d(110), after)] {
                let check_with = |stamp, timecheck| {
                    let events = [
                        gated(Some(stamp), Some(O), first),
                        gated(Some(O), Some(timecheck), second),
                    ];
                    triples(evaluate(&found.design, check, values, &events, 0))
                };
                assert_eq!(check_with(I, I), [(second.time, first.time, window)]);
                assert_eq!(check_with(O, I), []);
                assert_eq!(check_with(I, O), []);
            }
        }
    }
}

/// §31.9.1 can require a delay outside the representable time range even
/// when each individual limit fits.
#[test]
fn solver_rejects_unrepresentable_delays() {
    let found = elaborated(
        "$setuphold(posedge clk, d, 1, 1); $setuphold(posedge en, clk, 1, 1); \
         $setuphold(posedge bus[0], en, 1, 1)",
    );
    let limits = [-(i64::MAX - 2), i64::MAX];
    let (solved, warnings) = solve(
        "$setuphold(posedge clk, d, 1, 1); $setuphold(posedge en, clk, 1, 1)",
        &[limits.as_slice(); 2],
    );
    assert_eq!(solved[1].delays.reference, u64::MAX - 3);
    assert_eq!(warnings, []);

    assert_eq!(
        solve_checks(&found, &[limits.as_slice(); 3]),
        Err(Error::DelayOverflow {
            check: 2,
            port: Port::Reference,
            delay: 3 * (i128::from(i64::MAX) - 1),
        })
    );
}

/// §31.3.1 and §31.9.1 keep the strict upper bound after adjustment, even
/// when it exceeds the full range of representable event gaps.
#[test]
fn adjusted_window_exceeds_event_time_range() {
    for (check, limits) in [(SETUP, &[10][..]), (SETUPHOLD, &[10, 0][..])] {
        let found = elaborated(check);
        let evaluate_with = |reference| {
            let values = Limits {
                limits,
                delays: Delays { reference, data: 0 },
                ..Limits::default()
            };
            triples(evaluate(
                &found.design,
                only(&found),
                values,
                &[d(0), r(u64::MAX)],
                0,
            ))
        };
        assert_eq!(evaluate_with(u64::MAX - 10), []);
        assert_eq!(evaluate_with(u64::MAX - 9), [(u64::MAX, 0, Kind::Setup)]);
    }
}

/// The violations as `(time, timestamp)`, with the flags and the end of the
/// run.
fn skewed(
    check: &str,
    limits: &[i64],
    flags: (bool, bool),
    events: &[Event],
    end: u64,
) -> Vec<(u64, u64)> {
    let found = elaborated(check);
    let values = Limits {
        limits,
        event_based: flags.0,
        remain_active: flags.1,
        ..Limits::default()
    };
    triples(evaluate(&found.design, only(&found), values, events, end))
        .into_iter()
        .map(|(time, timestamp, _)| (time, timestamp))
        .collect()
}

const TIMER: (bool, bool) = (false, false);
const EVENT: (bool, bool) = (true, false);
const BOTH: (bool, bool) = (true, true);
const REMAIN: (bool, bool) = (false, true);

/// §31.9.1 keeps the skew checks on the original signals even when a
/// negative check uses delayed versions of both terminals.
#[test]
fn skew_checks_use_undelayed_signals() {
    let found = elaborated(
        "$setuphold(posedge clk, d, 1, 1); $skew(posedge clk, d, 1); \
         $timeskew(posedge clk, d, 1); $fullskew(posedge clk, d, 1, 1)",
    );
    let (solved, warnings) = solve_checks(&found, &[&[-10, 20], &[10], &[10], &[10, 10]]).unwrap();
    assert_eq!(warnings, []);
    assert_eq!(solved[0].delays.reference, 11);
    for (check, solved) in found.design.timing_checks()[1..].iter().zip(&solved[1..]) {
        let values = Limits {
            limits: &solved.limits,
            delays: solved.delays,
            ..Limits::default()
        };
        let events = [
            r(100 + values.delays.reference),
            d(115 + values.delays.data),
        ];
        let mut expected = vec![(110, 100, check.kind)];
        match check.kind {
            Kind::Skew => expected[0].0 = 115,
            Kind::FullSkew => expected.push((125, 115, Kind::FullSkew)),
            _ => {}
        }
        assert_eq!(
            triples(evaluate(&found.design, check, values, &events, 125)),
            expected
        );
        assert_eq!(values.delays, Delays::default());
    }
}

/// §31.4.2–3: each conditioned edge can arm or cancel a timer in the
/// order it occurs, including successive edges of one signal in a tick.
#[test]
fn skew_preserves_same_port_order_within_a_tick() {
    for (check, limits) in [
        ("$timeskew(posedge clk &&& en, d, 1)", &[10][..]),
        ("$fullskew(posedge clk &&& en, d, 1, 1)", &[10, 10][..]),
    ] {
        let active = |events: &[Event]| skewed(check, limits, TIMER, events, 110);
        let disabled = when(O, r(100));
        let enabled = when(I, r(100));
        let fall = when(O, rf(100));
        assert_eq!(active(&[disabled, fall, enabled]), [(110, 100)]);
        assert_eq!(active(&[enabled, fall, disabled]), []);
        assert_eq!(active(&[disabled, fall, enabled, d(100)]), []);
        assert_eq!(active(&[d(100), disabled, fall, enabled]), []);
    }
}

/// A coincident pair in `$fullskew` leaves later edges of either port in
/// the same tick available to start a new timer.
#[test]
fn fullskew_keeps_edges_after_a_coincident_pair() {
    let hit = |events: &[Event]| {
        skewed(
            "$fullskew(posedge clk, d, 1, 1)",
            &[10, 20],
            TIMER,
            events,
            120,
        )
    };
    let fall = event(100, Port::Data, I, O);
    assert_eq!(hit(&[r(100), d(100), rf(100), r(100)]), [(110, 100)]);
    assert_eq!(hit(&[r(100), rf(100), r(100), d(100)]), [(110, 100)]);
    assert_eq!(hit(&[d(100), r(100), fall]), [(120, 100)]);
    assert_eq!(hit(&[d(100), fall, r(100)]), [(120, 100)]);
}

/// §31.4.1: `c - t > limit`, at each data event, and never without one.
#[test]
fn skew() {
    let hit =
        |limit, events: &[Event]| skewed("$skew(posedge clk, d, 1)", &[limit], TIMER, events, 1000);
    assert_eq!(hit(10, &[r(100), d(110)]), []);
    assert_eq!(hit(10, &[r(100), d(111)]), [(111, 100)]);
    assert_eq!(hit(10, &[r(100)]), []);
    assert_eq!(hit(10, &[d(100)]), []);
    assert_eq!(hit(10, &[r(100), d(111), d(120)]), [(111, 100), (120, 100)]);
    assert_eq!(hit(10, &[r(100), r(105), d(115), d(116)]), [(116, 105)]);
    // Simultaneous transitions, in either order.
    assert_eq!(hit(0, &[r(100), d(100)]), []);
    assert_eq!(hit(0, &[d(100), r(100)]), []);
    assert_eq!(hit(10, &[r(100), d(200), r(200)]), []);
}

/// §31.4.2: the timer reports at `t + limit`.
#[test]
fn timeskew_timer() {
    const CHECK: &str = "$timeskew(posedge clk, d, 1)";
    let hit = |events: &[Event], end| skewed(CHECK, &[10], TIMER, events, end);
    assert_eq!(hit(&[r(100)], 109), []);
    assert_eq!(hit(&[r(100)], 110), [(110, 100)]);
    assert_eq!(hit(&[r(100), d(110)], 500), []);
    assert_eq!(hit(&[r(100), d(111), d(150)], 500), [(110, 100)]);
    // A new timestamp event at the expiry replaces the window.
    assert_eq!(hit(&[r(100), r(110)], 500), [(120, 110)]);
    assert_eq!(hit(&[r(100), r(111)], 500), [(110, 100), (121, 111)]);
    assert_eq!(skewed(CHECK, &[0], TIMER, &[r(1), d(1)], 9), []);
    assert_eq!(skewed(CHECK, &[0], TIMER, &[r(1)], 9), [(1, 1)]);
}

/// §31.4.2, Figures 31-1 and 31-2: the two flags.
#[test]
fn timeskew_flags() {
    const CHECK: &str = "$timeskew(posedge clk &&& en, d, 1, n, 1, 1)";
    let events = [when(I, r(0)), d(60), d(70), when(O, r(90)), d(95), d(99)];
    let hit = |flags| skewed(CHECK, &[50], flags, &events, 500);
    assert_eq!(hit(TIMER), [(50, 0)]);
    assert_eq!(hit(EVENT), [(60, 0)]);
    assert_eq!(hit(BOTH), [(60, 0), (70, 0), (95, 0), (99, 0)]);
    assert_eq!(hit(REMAIN), [(50, 0)]);
    // A false reference condition ends the window unless it remains active.
    let events = [when(I, r(0)), when(O, r(40))];
    assert_eq!(skewed(CHECK, &[50], TIMER, &events, 500), []);
    assert_eq!(skewed(CHECK, &[50], REMAIN, &events, 500), [(50, 0)]);
    let events = [when(I, r(0)), when(O, r(40)), d(60)];
    assert_eq!(skewed(CHECK, &[50], EVENT, &events, 500), []);
}

/// §31.4.3: the first limit after a reference event, the second after a data
/// event.
#[test]
fn fullskew_timer() {
    const CHECK: &str = "$fullskew(posedge clk, d, 1, 1)";
    let hit = |events: &[Event], end| skewed(CHECK, &[50, 70], TIMER, events, end);
    assert_eq!(hit(&[r(0)], 49), []);
    assert_eq!(hit(&[r(0)], 50), [(50, 0)]);
    assert_eq!(hit(&[d(0)], 69), []);
    assert_eq!(hit(&[d(0)], 70), [(70, 0)]);
    assert_eq!(hit(&[r(0), d(50)], 500), []);
    assert_eq!(hit(&[d(0), r(70)], 500), []);
    assert_eq!(hit(&[r(0), d(51)], 500), [(50, 0), (121, 51)]);
    assert_eq!(hit(&[r(0), r(50)], 500), [(100, 50)]);
    assert_eq!(hit(&[r(0), d(0)], 500), []);
    assert_eq!(hit(&[d(0), r(0)], 500), []);
}

/// §31.4.3: the event-based mode and the remain-active flag.
#[test]
fn fullskew_flags() {
    const CHECK: &str = "$fullskew(posedge clk &&& en, d, 1, 1, n, 1, 1)";
    let hit = |flags, events: &[Event]| skewed(CHECK, &[50, 70], flags, events, 500);
    let rise = |time| when(I, r(time));
    assert_eq!(hit(EVENT, &[rise(0)]), []);
    assert_eq!(hit(EVENT, &[rise(0), d(50), d(200), rise(270)]), []);
    // The late event reports and starts the window of the other limit.
    assert_eq!(hit(EVENT, &[rise(0), d(51), rise(121)]), [(51, 0)]);
    assert_eq!(
        hit(EVENT, &[rise(0), d(51), rise(122)]),
        [(51, 0), (122, 51)]
    );
    // A second timestamp event starts over.
    assert_eq!(hit(EVENT, &[d(0), d(100), rise(170)]), []);
    // One whose condition is false ends the window unless it remains active.
    let off = [rise(0), when(O, r(10)), d(60)];
    assert_eq!(hit(EVENT, &off), []);
    assert_eq!(hit(BOTH, &off), [(60, 0)]);
    assert_eq!(hit(TIMER, &off[..2]), []);
    assert_eq!(hit(REMAIN, &off[..2]), [(50, 0)]);
}

/// §31.4.6: `leading - start < data < trailing + end`.
#[test]
fn nochange() {
    const CHECK: &str = "$nochange(posedge clk, d, 0, 0)";
    let at = |offsets: [i64; 2], time: u64| {
        let mut events = [r(100), rf(200), d(time)];
        events.sort_by_key(|event| event.time);
        run(CHECK, &offsets, &events)
    };
    for (offsets, low, high) in [([0, 0], 100, 200), ([5, 3], 95, 203), ([-5, -3], 105, 197)] {
        for time in [low - 1, low, high, high + 1] {
            assert_eq!(at(offsets, time), [], "{offsets:?} {time}");
        }
        for time in [low + 1, high - 1] {
            assert_eq!(at(offsets, time).len(), 1, "{offsets:?} {time}");
        }
    }
    // Reported once the data event and the leading edge have happened.
    assert_eq!(at([5, 0], 96), [(100, 96, Kind::NoChange)]);
    assert_eq!(at([0, 3], 202), [(202, 100, Kind::NoChange)]);
    // With a negative end offset, once the level has lasted past the data.
    assert_eq!(at([0, -3], 150), [(153, 100, Kind::NoChange)]);
    let open = |end| skewed(CHECK, &[0, -3], TIMER, &[r(100), d(110)], end);
    assert_eq!(open(112), []);
    assert_eq!(open(113), [(113, 100)]);
    // A data change at the time of the edge, listed first.
    assert_eq!(run(CHECK, &[0, 0], &[d(100), r(100)]), []);
    assert_eq!(
        run(
            "$nochange(negedge clk, d, 0, 0)",
            &[0, 0],
            &[rf(10), d(15), r(20), d(25)]
        ),
        [(15, 10, Kind::NoChange)]
    );
}

/// §31.4.6 defines the window by the duration of the reference level.
#[test]
fn nochange_ends_a_conditioned_pulse_when_the_level_ends() {
    let events = [
        when(I, r(100)),
        d(105),
        when(O, rf(110)),
        d(120),
        when(O, r(130)),
        d(135),
        when(I, rf(140)),
    ];
    assert_eq!(
        run("$nochange(posedge clk &&& en, d, 0, 0)", &[0, 0], &events),
        [(105, 100, Kind::NoChange)]
    );
}

/// §31.9.1: the offsets of `$nochange` move with the delayed signals.
#[test]
fn nochange_on_delayed_signals() {
    let checks = "$setuphold(posedge clk, d, 1, 1); $nochange(posedge clk, d, 0, 0)";
    let (solved, warnings) = solve(checks, &[&[-10, 20], &[0, 0]]);
    assert_eq!(warnings, []);
    let found = elaborated(checks);
    let values = Limits {
        limits: &solved[1].limits,
        delays: solved[1].delays,
        ..Limits::default()
    };
    // The reference signal is 11 late: it was high from 100 to 200.
    for (time, violated) in [(100, false), (101, true), (199, true), (200, false)] {
        let mut events = [r(111), rf(211), d(time)];
        events.sort_by_key(|event| event.time);
        let check = &found.design.timing_checks()[1];
        let result = evaluate(&found.design, check, values, &events, 500);
        assert_eq!(!triples(result).is_empty(), violated, "{time}");
    }
}
