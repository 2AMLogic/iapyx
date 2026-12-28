//! `iapyx::timing` against IEEE 1800 clause 31, by hand: neither pinned
//! reference evaluates a timing check, so there is no differential test.

use std::sync::Arc;

use iapyx::design::{SourceUnit, TimingCheck, TimingCheckArgument, TimingCheckKind as Kind};
use iapyx::elab::{elaborate, Elaborated, SourceFile};
use iapyx::timing::{evaluate, toggle_notifier, Error, Event, Limits, Port, Violation};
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
        Limits { limits, threshold },
        events,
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
                threshold: 0,
            };
            if !evaluate(&found.design, only(&found), limits, &events)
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
                threshold: 0,
            };
            let violations =
                evaluate(&found.design, check, limits, &[when(sample, d(1)), r(2)]).unwrap();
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

#[test]
fn what_is_not_evaluated_is_an_error() {
    let cases = [
        ("$skew(posedge clk, d, 1)", vec![1], Kind::Skew),
        ("$timeskew(posedge clk, d, 1)", vec![1], Kind::TimeSkew),
        (
            "$fullskew(posedge clk, d, 1, 1)",
            vec![1, 1],
            Kind::FullSkew,
        ),
        (
            "$nochange(posedge clk, d, 0, 0)",
            vec![0, 0],
            Kind::NoChange,
        ),
    ];
    for (check, limits, kind) in cases {
        assert_eq!(try_run(check, &limits, 0, &[]), Err(Error::Check(kind)));
    }

    use TimingCheckArgument::{TimecheckCondition, TimestampCondition};
    for name in ["$setuphold", "$recrem"] {
        let stamp = format!("{name}(posedge clk, d, 1, 1, n, en)");
        let check = format!("{name}(posedge clk, d, 1, 1, n, , en)");
        assert_eq!(
            try_run(&stamp, &[1, 1], 0, &[]),
            Err(Error::Argument(TimestampCondition))
        );
        assert_eq!(
            try_run(&check, &[1, 1], 0, &[]),
            Err(Error::Argument(TimecheckCondition))
        );
        // Delayed signals change nothing while no limit is negative (§31.9).
        let delayed = format!("{name}(posedge clk, d, 1, 1, n, , , dclk, dd)");
        assert_eq!(try_run(&delayed, &[1, 1], 0, &[]), Ok(vec![]));
        for limits in [[-1, 2], [2, -1]] {
            assert_eq!(try_run(&delayed, &limits, 0, &[]), Err(Error::Negative(-1)));
        }
    }
    assert_eq!(try_run(SETUP, &[-1], 0, &[]), Err(Error::Negative(-1)));
    let width = "$width(posedge clk, 1)";
    assert_eq!(try_run(width, &[1], -2, &[]), Err(Error::Negative(-2)));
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
