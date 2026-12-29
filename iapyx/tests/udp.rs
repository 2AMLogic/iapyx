//! `iapyx::udp`: what the table of a user-defined primitive gives its
//! output, rule by rule of IEEE 1364-2005 clause 8 (IEEE 1800 clause 29).

#[path = "udp_common/mod.rs"]
mod common;

use common::{elaborated, primitive, DFF, EDGES_ONLY, LATCH, MUX, NOTIFIER};
use iapyx::design::{Const, DefId, Loc, Udp, UdpEdge, UdpEntry, UdpLevel, UdpNext, UdpSymbol};
use iapyx::udp::{evaluate, initial, Error, Instance, Problem};
use iapyx_value::{Bit, Vec4};

use UdpSymbol::{Edge, Level};

/// A primitive of `inputs` inputs with `sequential` making its output a
/// `reg`, `init` its first value and the rows `(symbols, state, next)`.
fn hand(
    sequential: bool,
    inputs: usize,
    init: Option<Bit>,
    rows: &[(&[UdpSymbol], Option<UdpLevel>, UdpNext)],
) -> Udp {
    Udp {
        def: DefId::from(0),
        output: "q".to_owned(),
        sequential,
        inputs: (0..inputs).map(|port| format!("i{port}")).collect(),
        initial: init.map(|bit| match bit {
            Bit::Zero => Const::int(0, 1, false),
            Bit::One => Const::int(1, 1, false),
            Bit::X | Bit::Z => Const::Int {
                value: Vec4::filled(1, Bit::X),
                signed: false,
            },
        }),
        entries: rows
            .iter()
            .map(|(symbols, state, output)| UdpEntry {
                inputs: symbols.to_vec().into_boxed_slice(),
                state: *state,
                output: *output,
                loc: Loc::new(0, 0, 0),
            })
            .collect(),
        loc: Loc::new(0, 0, 0),
    }
}

/// The value a table reads: `z` as `x`.
fn read(bit: Bit) -> Bit {
    if bit == Bit::Z {
        Bit::X
    } else {
        bit
    }
}

/// Each level symbol matches the values Table 8-1 gives it: `0` and `1`
/// the one value, `x` the unknown, `b` 0 or 1 and `?` any of the three; a
/// `z` on an input reads as `x`; and a combination no row matches gives
/// `x` (IEEE 1364-2005 §8.1.5, §8.1.6, §8.2). A second input is held at
/// 1, so that no row is one of unknown inputs alone.
#[test]
fn level_symbols_match_the_values_table_8_1_gives() {
    let one = UdpNext::Level(UdpLevel::One);
    let cases: [(UdpLevel, [Bit; 4]); 5] = [
        (UdpLevel::Zero, [Bit::One, Bit::X, Bit::X, Bit::X]),
        (UdpLevel::One, [Bit::X, Bit::One, Bit::X, Bit::X]),
        (UdpLevel::Unknown, [Bit::X, Bit::X, Bit::One, Bit::One]),
        (UdpLevel::Bit, [Bit::One, Bit::One, Bit::X, Bit::X]),
        (UdpLevel::Any, [Bit::One; 4]),
    ];
    for (symbol, expected) in cases {
        let row = [Level(symbol), Level(UdpLevel::One)];
        let udp = hand(false, 2, None, &[(&row, None, one)]);
        for (value, expected) in Bit::ALL.into_iter().zip(expected) {
            assert_eq!(
                evaluate(&udp, &[value, Bit::One], &[value, Bit::One], Bit::X),
                Ok(expected),
                "{symbol:?} with {value}"
            );
        }
    }
}

/// Inputs that are all unknown give `x`: a table may give no other output
/// for them (IEEE 1364-2005 §8.1.4; IEEE 1800 §29.3.4).
#[test]
fn inputs_that_are_all_unknown_give_x() {
    let mux = primitive(MUX);
    let explicit = primitive(
        "primitive p (y, a, b);\n  output y;\n  input a, b;\n  table x x : x ; 1 1 : 1 ; endtable\nendprimitive\n",
    );
    for unknown in [Bit::X, Bit::Z] {
        assert_eq!(
            evaluate(&mux, &[unknown; 3], &[unknown; 3], Bit::X),
            Ok(Bit::X)
        );
        assert_eq!(
            evaluate(&explicit, &[unknown; 2], &[unknown; 2], Bit::X),
            Ok(Bit::X)
        );
    }
}

/// A sequential table is given one changed input at a time: a call that
/// changes two is refused, `z` counted as `x`, and the two orders of the
/// events are the caller's to apply (IEEE 1364-2005 §8.4).
#[test]
fn a_sequential_call_that_changes_two_inputs_is_an_error() {
    let udp = primitive(
        "primitive p (q, a, b);\n  output q; reg q;\n  input a, b;\n  initial q = 1'b0;\n  table 0 0 : ? : 0 ; r 1 : 0 : 1 ; 1 r : 0 : 1 ; endtable\nendprimitive\n",
    );
    assert_eq!(
        evaluate(&udp, &[Bit::Zero; 2], &[Bit::One; 2], Bit::Zero),
        Err(Error::Changes { changed: 2 })
    );
    assert_eq!(
        evaluate(&udp, &[Bit::X, Bit::Zero], &[Bit::Z, Bit::One], Bit::Zero),
        Ok(Bit::X),
        "x to z is no change"
    );
    for order in [[0, 1], [1, 0]] {
        let mut instance = Instance::new(&udp);
        instance.event(0, Bit::Zero).expect("a table");
        instance.event(1, Bit::Zero).expect("a table");
        assert_eq!(instance.output(), Bit::Zero);
        assert_eq!(instance.event(order[0], Bit::One), Ok(Bit::X));
        assert_eq!(instance.event(order[1], Bit::One), Ok(Bit::X));
    }
    assert!(!Error::Changes { changed: 2 }.to_string().is_empty());
}

/// Each edge spelling fires on the changes Table 8-1 gives it and on no
/// other: `r` and `f` the one change, `p` and `n` three each, `*` and
/// `(??)` every change, and a pair in parentheses the changes its two
/// level symbols match. A `z` reads as `x` on either side of a change.
/// An input that does not change, `x` for `z` included, fires no edge
/// (IEEE 1364-2005 §8.1.6, §8.4).
#[test]
fn edge_symbols_fire_on_the_changes_table_8_1_gives() {
    let one = UdpNext::Level(UdpLevel::One);
    let changes = ["01", "10", "0x", "x0", "1x", "x1", "0z", "z0", "1z", "z1"];
    let cases = vec![
        (UdpEdge::Rising, vec!["01"]),
        (UdpEdge::Falling, vec!["10"]),
        (UdpEdge::Positive, vec!["01", "0x", "x1", "0z", "z1"]),
        (UdpEdge::Negative, vec!["10", "1x", "x0", "1z", "z0"]),
        (UdpEdge::Any, changes.to_vec()),
        (
            UdpEdge::Transition(UdpLevel::Zero, UdpLevel::One),
            vec!["01"],
        ),
        (
            UdpEdge::Transition(UdpLevel::Zero, UdpLevel::Any),
            vec!["01", "0x", "0z"],
        ),
        (
            UdpEdge::Transition(UdpLevel::Any, UdpLevel::One),
            vec!["01", "x1", "z1"],
        ),
        (
            UdpEdge::Transition(UdpLevel::Bit, UdpLevel::One),
            vec!["01"],
        ),
        (
            UdpEdge::Transition(UdpLevel::Unknown, UdpLevel::Bit),
            vec!["x0", "x1", "z0", "z1"],
        ),
        (
            UdpEdge::Transition(UdpLevel::Any, UdpLevel::Any),
            changes.to_vec(),
        ),
    ];
    for (spelling, fires) in cases {
        let udp = hand(
            true,
            1,
            None,
            &[(&[Edge(spelling)], Some(UdpLevel::Any), one)],
        );
        for before in Bit::ALL {
            for after in Bit::ALL {
                let pair = format!("{before}{after}");
                let expected = if read(before) == read(after) {
                    Bit::Zero
                } else if fires.contains(&pair.as_str()) {
                    Bit::One
                } else {
                    Bit::X
                };
                assert_eq!(
                    evaluate(&udp, &[before], &[after], Bit::Zero),
                    Ok(expected),
                    "{spelling:?} on {pair}"
                );
            }
        }
    }
}

/// The spellings a table writes for one edge evaluate alike: `R` as
/// `(01)`, `(B1)` as `(01)` once an unchanged input fires nothing, and
/// `X` as `x` (IEEE 1364-2005 §8.1.6).
#[test]
fn the_spellings_of_one_edge_evaluate_alike() {
    let text = |row: &str| {
        primitive(&format!(
            "primitive p (q, a, b);\n  output q; reg q;\n  input a, b;\n  table {row} 1 : ? : 1 ; endtable\nendprimitive\n"
        ))
    };
    let spellings = ["r", "R", "(01)", "(b1)", "(B1)"];
    let reference = text("(01)");
    for spelling in spellings {
        let udp = text(spelling);
        for before in Bit::ALL {
            for after in Bit::ALL {
                assert_eq!(
                    evaluate(&udp, &[before, Bit::One], &[after, Bit::One], Bit::Zero),
                    evaluate(
                        &reference,
                        &[before, Bit::One],
                        &[after, Bit::One],
                        Bit::Zero
                    ),
                    "{spelling} on {before}{after}"
                );
            }
        }
    }
    let unknown = text("x");
    assert_eq!(
        evaluate(
            &unknown,
            &[Bit::Zero, Bit::One],
            &[Bit::X, Bit::One],
            Bit::Zero
        ),
        Ok(Bit::One),
        "`x` as a level symbol matches an input that becomes x"
    );
    for before in Bit::ALL {
        for after in Bit::ALL {
            assert_eq!(
                evaluate(
                    &text("X"),
                    &[before, Bit::One],
                    &[after, Bit::One],
                    Bit::Zero
                ),
                evaluate(&unknown, &[before, Bit::One], &[after, Bit::One], Bit::Zero),
                "`X` on {before}{after}"
            );
        }
    }
}

/// A change that matches no row gives `x`, in a combinational table and
/// in a sequential one: the flip-flop of edge-sensitive rows alone goes to
/// `x` when `d` changes under a standing clock, and keeps `x` over a row
/// that holds (IEEE 1364-2005 §8.2, §8.4).
#[test]
fn a_change_no_row_matches_gives_x() {
    let udp = primitive(EDGES_ONLY);
    let mut instance = Instance::new(&udp);
    assert_eq!(instance.event(0, Bit::Zero), Ok(Bit::X));
    assert_eq!(
        instance.event(1, Bit::One),
        Ok(Bit::X),
        "d under a clock at 0"
    );
    assert_eq!(
        instance.event(0, Bit::One),
        Ok(Bit::One),
        "the clock takes d"
    );
    assert_eq!(
        instance.event(1, Bit::Zero),
        Ok(Bit::X),
        "d under a clock at 1"
    );
    assert_eq!(
        instance.event(0, Bit::Zero),
        Ok(Bit::X),
        "the falling clock holds x"
    );
    let mux = primitive(MUX);
    assert_eq!(
        evaluate(
            &mux,
            &[Bit::One, Bit::Zero, Bit::Zero],
            &[Bit::One, Bit::Zero, Bit::X],
            Bit::Zero
        ),
        Ok(Bit::X)
    );
}

/// The `initial` statement gives the output its first value, `1'b0`,
/// `1'b1` or `1'bx`, in either letter case, and a primitive without one
/// starts from `x`, as a combinational primitive does (IEEE 1364-2005
/// §8.1.3, §8.5). No later event applies it again.
#[test]
fn the_initial_statement_gives_the_first_value_once() {
    let text = |initial: &str| {
        primitive(&format!(
            "primitive p (q, a);\n  output q; reg q;\n  input a;\n{initial}  table (01) : ? : 1 ; 0 : 1 : - ; endtable\nendprimitive\n"
        ))
    };
    let cases = [
        ("  initial q = 1'b0;\n", Some(Bit::Zero)),
        ("  initial q = 1'B1;\n", Some(Bit::One)),
        ("  initial q = 1'bx;\n", Some(Bit::X)),
        ("", None),
    ];
    for (statement, expected) in cases {
        assert_eq!(
            initial(&text(statement)),
            expected.unwrap_or(Bit::X),
            "{statement:?}"
        );
    }
    assert_eq!(initial(&primitive(MUX)), Bit::X);

    let udp = primitive(DFF);
    assert_eq!(initial(&udp), Bit::One);
    let mut instance = Instance::new(&udp);
    assert_eq!(instance.event(2, Bit::One), Ok(Bit::Zero), "the reset");
    assert_eq!(instance.event(0, Bit::Zero), Ok(Bit::Zero));
    assert_eq!(instance.event(2, Bit::Zero), Ok(Bit::Zero));
    assert_eq!(
        instance.event(2, Bit::X),
        Ok(Bit::X),
        "the reset to x matches no row"
    );
    assert_eq!(
        instance.event(0, Bit::Zero),
        Ok(Bit::X),
        "nothing re-applies 1"
    );
    assert_eq!(
        instance.event(1, Bit::One),
        Ok(Bit::X),
        "x on the reset still matches no row"
    );
    assert_eq!(
        instance.event(2, Bit::Zero),
        Ok(Bit::X),
        "the reset released holds x"
    );
    assert_eq!(
        instance.event(0, Bit::One),
        Ok(Bit::One),
        "a row gives 1, not the initializer"
    );
}

/// A level-sensitive row decides the output where an edge-sensitive row
/// matches too, whichever is written first: the clock of `priority` rising
/// under `d` at 1 matches a row that gives 1 and a row that gives 0, and
/// the output is 0; the reset of `dff` holds 0 over a clock edge. Reversed,
/// the edge over the level, each gives the other value (IEEE 1364-2005
/// §8.7, §8.8).
#[test]
fn a_level_sensitive_row_dominates_an_edge_sensitive_one() {
    for reversed in [false, true] {
        let udp = primitive(&common::priority(reversed));
        let mut instance = Instance::new(&udp);
        assert_eq!(instance.event(0, Bit::Zero), Ok(Bit::Zero));
        assert_eq!(
            instance.event(1, Bit::One),
            Ok(Bit::Zero),
            "d under a clock at 0 holds"
        );
        assert_eq!(
            instance.event(0, Bit::One),
            Ok(Bit::Zero),
            "reversed = {reversed}"
        );
        assert_eq!(
            instance.event(1, Bit::Zero),
            Ok(Bit::X),
            "d alone under a clock at 1 matches no row"
        );
        assert_eq!(
            instance.event(0, Bit::Zero),
            Ok(Bit::X),
            "a row that holds keeps x"
        );
    }

    let udp = primitive(DFF);
    let mut instance = Instance::new(&udp);
    assert_eq!(instance.event(2, Bit::One), Ok(Bit::Zero));
    assert_eq!(instance.event(0, Bit::Zero), Ok(Bit::Zero));
    assert_eq!(instance.event(1, Bit::One), Ok(Bit::Zero));
    assert_eq!(
        instance.event(0, Bit::One),
        Ok(Bit::Zero),
        "the reset holds 0 over the edge"
    );
}

/// Events on several inputs are applied one at a time, and their order
/// can decide the output: a latch that closes while `d` changes takes the
/// new `d` when `d` moves first and keeps the old output when `en` moves
/// first (IEEE 1364-2005 §8.3; clause 4 gives no order).
#[test]
fn events_one_at_a_time_depend_on_their_order() {
    let udp = primitive(LATCH);
    let open = || {
        let mut instance = Instance::new(&udp);
        assert_eq!(instance.event(1, Bit::One), Ok(Bit::X));
        assert_eq!(instance.event(0, Bit::Zero), Ok(Bit::Zero));
        assert_eq!(instance.event(0, Bit::One), Ok(Bit::One));
        instance
    };
    let mut data_first = open();
    assert_eq!(data_first.event(0, Bit::Zero), Ok(Bit::Zero));
    assert_eq!(data_first.event(1, Bit::Zero), Ok(Bit::Zero));
    let mut enable_first = open();
    assert_eq!(enable_first.event(1, Bit::Zero), Ok(Bit::One));
    assert_eq!(enable_first.event(0, Bit::Zero), Ok(Bit::One));
}

/// An instance starts from the first value of the output with every input
/// `x`, gives its events back, and refuses a port it has not (IEEE
/// 1364-2005 §8.5).
#[test]
fn an_instance_holds_its_inputs_and_output() {
    let udp = primitive(NOTIFIER);
    let mut instance = Instance::new(&udp);
    assert_eq!(instance.inputs(), [Bit::X, Bit::X, Bit::X]);
    assert_eq!(instance.output(), Bit::Zero);
    assert_eq!(
        instance.event(3, Bit::One),
        Err(Error::Port { port: 3, inputs: 3 })
    );
    assert_eq!(
        instance.event(1, Bit::Zero),
        Ok(Bit::Zero),
        "the clock falls: hold"
    );
    assert_eq!(instance.inputs(), [Bit::X, Bit::Zero, Bit::X]);
    assert_eq!(instance.event(0, Bit::One), Ok(Bit::Zero));
    assert_eq!(
        instance.event(1, Bit::One),
        Ok(Bit::One),
        "the clock takes d"
    );
    assert_eq!(
        instance.event(2, Bit::One),
        Ok(Bit::X),
        "the notifier drives the output to x"
    );
}

/// A wrong number of values and a row the clause does not give are errors
/// and not panics: a row of another width, an edge in the row of a
/// combinational primitive or two in one row, a current state where none
/// belongs, and a next state of `b`, `?` or `-` in a combinational row. A
/// first value that is not one bit reads as `x`.
#[test]
fn wrong_widths_and_malformed_rows_are_errors() {
    let one = UdpNext::Level(UdpLevel::One);
    let any = Some(UdpLevel::Any);
    let mux = primitive(MUX);
    assert_eq!(
        evaluate(&mux, &[Bit::Zero], &[Bit::Zero], Bit::X),
        Err(Error::Inputs {
            previous: 1,
            inputs: 1,
            expected: 3
        })
    );
    assert_eq!(
        evaluate(&mux, &[Bit::Zero; 4], &[Bit::Zero; 3], Bit::X),
        Err(Error::Inputs {
            previous: 4,
            inputs: 3,
            expected: 3
        })
    );

    let malformed = [
        (
            hand(false, 2, None, &[(&[Level(UdpLevel::Zero)], None, one)]),
            Problem::Width,
        ),
        (
            hand(false, 1, None, &[(&[Edge(UdpEdge::Rising)], None, one)]),
            Problem::Edge,
        ),
        (
            hand(
                true,
                2,
                None,
                &[(&[Edge(UdpEdge::Rising), Edge(UdpEdge::Falling)], any, one)],
            ),
            Problem::Edge,
        ),
        (
            hand(false, 1, None, &[(&[Level(UdpLevel::Zero)], any, one)]),
            Problem::State,
        ),
        (
            hand(true, 1, None, &[(&[Level(UdpLevel::Zero)], None, one)]),
            Problem::State,
        ),
        (
            hand(
                false,
                1,
                None,
                &[(&[Level(UdpLevel::Zero)], None, UdpNext::Hold)],
            ),
            Problem::Output,
        ),
        (
            hand(
                false,
                1,
                None,
                &[(
                    &[Level(UdpLevel::Zero)],
                    None,
                    UdpNext::Level(UdpLevel::Bit),
                )],
            ),
            Problem::Output,
        ),
        (
            hand(
                false,
                1,
                None,
                &[(
                    &[Level(UdpLevel::Zero)],
                    None,
                    UdpNext::Level(UdpLevel::Any),
                )],
            ),
            Problem::Output,
        ),
    ];
    for (udp, problem) in malformed {
        let before = vec![Bit::Zero; udp.inputs.len()];
        let after = vec![Bit::One; udp.inputs.len()];
        let output = if udp.sequential { Bit::Zero } else { Bit::X };
        assert_eq!(
            evaluate(&udp, &before, &after, output),
            Err(Error::Row { row: 0, problem }),
            "{problem:?}"
        );
        assert_eq!(
            evaluate(&udp, &before, &before, output),
            Err(Error::Row { row: 0, problem }),
            "{problem:?}, an event that changes no input"
        );
    }
    let mut wide = hand(true, 1, None, &[(&[Level(UdpLevel::Zero)], any, one)]);
    wide.initial = Some(Const::int(1, 2, false));
    assert_eq!(initial(&wide), Bit::X);
    assert!(!Error::Inputs {
        previous: 0,
        inputs: 0,
        expected: 1
    }
    .to_string()
    .is_empty());
    assert!(!Problem::Edge.to_string().is_empty());
}

/// The fixtures elaborate into the tables their tests read: the ports in
/// order, whether the output is a `reg`, the first value and the rows.
#[test]
fn the_fixtures_elaborate_into_the_tables_their_tests_read() {
    let mux = primitive(MUX);
    assert_eq!(
        (mux.sequential, mux.initial.as_ref(), mux.inputs.to_vec()),
        (
            false,
            None,
            vec!["a".to_owned(), "b".to_owned(), "sel".to_owned()]
        )
    );
    assert_eq!(mux.entries.len(), 6);
    let latch = primitive(LATCH);
    assert_eq!(
        (
            latch.sequential,
            latch.initial.as_ref(),
            latch.inputs.to_vec()
        ),
        (true, None, vec!["d".to_owned(), "en".to_owned()])
    );
    assert_eq!(latch.entries.len(), 5);
    let dff = primitive(DFF);
    assert_eq!(
        (dff.sequential, dff.initial.as_ref(), dff.inputs.to_vec()),
        (
            true,
            Some(&Const::int(1, 1, false)),
            vec!["clk".to_owned(), "d".to_owned(), "rst".to_owned()]
        )
    );
    assert_eq!(dff.entries.len(), 10);
    let notifier = primitive(NOTIFIER);
    assert_eq!(
        (
            notifier.sequential,
            notifier.initial.as_ref(),
            notifier.inputs.to_vec()
        ),
        (
            true,
            Some(&Const::int(0, 1, false)),
            vec!["d".to_owned(), "clk".to_owned(), "notifier".to_owned()]
        )
    );
    assert_eq!(notifier.entries.len(), 9);
    assert_eq!(primitive(&common::priority(false)).entries.len(), 3);
    assert_eq!(primitive(EDGES_ONLY).entries.len(), 7);
    assert_eq!(elaborated(DFF).design.udps().len(), 1);
}
