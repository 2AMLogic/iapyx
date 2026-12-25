//! The SDF reader: the corpus files, every form of SDF 3.0, printing and
//! reading back, and recovery from bad input. The expected rules are those
//! of the OVI SDF 3.0 specification, chapters 3 and 4; those of `NETDELAY`
//! and `LABEL` are of OVI SDF 2.1 and the IEEE P1497 draft V0.10.

use std::path::PathBuf;

use iapyx::sdf::{
    read, CheckKind, CheckPort, DelayDef, DelayKind, DelayMode, DelayValue, Edge, Instance,
    PathCondition, Position, SdfFile, Segment, Select, TimeUnit, Timescale, Value,
};

const CORPUS: [&str; 4] = [
    "gate-bank/bank_gate.sdf",
    "gate-counter/counter_gate.sdf",
    "gate-johnson/johnson_gate.sdf",
    "gate-shift/shift_gate.sdf",
];

fn corpus(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../corpus/designs")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Uses every form the reader keeps.
const FORMS: &str = r#"/* every form */
(delayfile
  (SDFVERSION "OVI 3.0") (DESIGN "top") (DATE "today") (VENDOR "v")
  (PROGRAM "p") (VERSION "1") (DIVIDER .)
  (VOLTAGE :3.8: ) (PROCESS "worst") (TEMPERATURE -40:25:125)
  (TIMESCALE 100 ps)
  (CELL (CELLTYPE "top") (INSTANCE)
    (DELAY
      (ABSOLUTE
        (INTERCONNECT a.y b\.c.d\[0\] (.6:.7:.9)) // escaped
        (INTERCONNECT u[3].y bus[15:0] (1) (2))
        (PORT r1.a (0.01:0.02:0.03) (-1::2))
        (DEVICE (1) (2) (3))
        (DEVICE q ((1) (2)) ((3) (4) (5)) (() ()) (() (1) ()))
        (NETDELAY u1.w1 (2.5:3:3.5) (2.9:4:5))
      )
    )
  )
  (CELL (CELLTYPE "AND2") (INSTANCE *)
    (DELAY
      (PATHPULSE i1 o1 (13) (21))
      (PATHPULSE (1:2:3))
      (PATHPULSEPERCENT a y (25) (35.5))
      (PATHPULSEPERCENT () (100))
      (ABSOLUTE
        (IOPATH (posedge clk) q (2:3:4) (5:6:7))
        (IOPATH (negedge clk) q (1))
        (IOPATH (01 a) y (1)) (IOPATH (10 a) y (1)) (IOPATH (0z a) y (1))
        (IOPATH (z1 a) y (1)) (IOPATH (1z a) y (1)) (IOPATH (z0 a) y (1))
        (IOPATH i3 o1 () () (2:4:5) (4:5:6) (2:4:5) (4:5:6))
        (IOPATH a y (1) (2) (3) (4) (5) (6) (7) (8) (9) (10) (11) (12))
        (COND b (IOPATH a y (0.21) (0.54)))
        (COND "label" TE == 0 && RB == 1'b1 (IOPATH (posedge CP) Q (2) (3)))
        (COND ~(a) || {b, c} != {2 {d}} ? e : !f (IOPATH a y (1)))
        (CONDELSE (IOPATH a y (1)))
      )
      (INCREMENT
        (IOPATH addr[13:0] do[7:0] (RETAIN (4:5:7) (5:6:9)) (RETAIN (8)) (-4::2) (-7::5))
      )
    )
  )
  (CELL (CELLTYPE "DFF") (INSTANCE a.b.c)
    (TIMINGCHECK
      (SETUP din (posedge clk) (3:4:5.5))
      (HOLD (COND d_en din) (COND "n" ~reset (posedge clk)) (0))
      (SETUPHOLD d clk (-1) (2))
      (SETUPHOLD d clk (5) (7) (SCOND "s" a == 1'b0) (CCOND enb))
      (RECOVERY (posedge clearbar) (posedge clk) (11.5))
      (REMOVAL (posedge clearbar) (posedge clk) (6.3))
      (RECREM (posedge clearbar) (posedge clk) (1.5) (-0.8))
      (RECREM r clk (1) (1) (CCOND !enb))
      (SKEW (posedge clk1) (posedge clk2) (-6))
      (WIDTH (posedge clk) (30))
      (PERIOD (COND en (negedge clk)) (46.5))
      (NOCHANGE (negedge write) addr (4.5) (-3.5))
    )
    (LABEL
      (ABSOLUTE (TCLK_Q (1:2:3) (4)) (t$hold ((5) (6))) (cell (-1)) (a\.b ()))
      (INCREMENT (DELAY (1)))
    )
  )
)
"#;

fn read_clean(text: &str) -> SdfFile {
    let (file, diagnostics) = read(text);
    assert_eq!(diagnostics, [], "{text}");
    file
}

fn without_positions(mut file: SdfFile) -> SdfFile {
    file.clear_positions();
    file
}

/// A port or path as `name[select]` levels joined by `|`.
fn name(path: &iapyx::sdf::Path) -> String {
    path.0
        .iter()
        .map(|Segment { name, select }| match select {
            None => name.clone(),
            Some(Select::Bit(b)) => format!("{name}<{b}>"),
            Some(Select::Range(l, r)) => format!("{name}<{l}:{r}>"),
        })
        .collect::<Vec<_>>()
        .join("|")
}

fn defines(file: &SdfFile, cell: usize) -> Vec<(DelayMode, &DelayDef)> {
    file.cells[cell]
        .delays
        .iter()
        .filter_map(|entry| match &entry.kind {
            DelayKind::Define { mode, delay } => Some((*mode, delay)),
            _ => None,
        })
        .collect()
}

#[test]
fn corpus_files_are_read_whole() {
    // Counted with `grep -oP '\(KEYWORD\b'` over the four files.
    let (mut cells, mut iopath, mut interconnect, mut setup, mut width) = (0, 0, 0, 0, 0);
    for name in CORPUS {
        let file = read_clean(&corpus(name));
        cells += file.cells.len();
        for cell in &file.cells {
            for delay in &cell.delays {
                match &delay.kind {
                    DelayKind::Define {
                        delay: DelayDef::Iopath { .. },
                        ..
                    } => iopath += 1,
                    DelayKind::Define {
                        delay: DelayDef::Interconnect { .. },
                        ..
                    } => interconnect += 1,
                    other => panic!("{name}: {other:?}"),
                }
            }
            for check in &cell.checks {
                match check.kind {
                    CheckKind::Setup { .. } => setup += 1,
                    CheckKind::Width { .. } => width += 1,
                    ref other => panic!("{name}: {other:?}"),
                }
            }
        }
    }
    assert_eq!(
        (cells, iopath, interconnect, setup, width),
        (864, 1596, 1324, 268, 268)
    );
}

#[test]
fn corpus_values_are_femtoseconds() {
    let file = read_clean(&corpus(CORPUS[0]));
    assert_eq!(
        file.header.timescale,
        Some(Timescale {
            magnitude: 1,
            unit: TimeUnit::Ps
        })
    );
    let first = &file.cells[0].delays[0];
    assert_eq!(
        first.position,
        Position {
            line: 13,
            column: 7
        }
    );
    let DelayKind::Define {
        delay: DelayDef::Interconnect { values, .. },
        ..
    } = &first.kind
    else {
        panic!("{first:?}")
    };
    assert_eq!(
        values,
        &[
            DelayValue::Delay(Value::Single(30_000)),
            DelayValue::Delay(Value::Single(35_000))
        ]
    );
}

#[test]
fn header_and_instances() {
    let file = read_clean(FORMS);
    let header = &file.header;
    assert_eq!(header.sdf_version.as_deref(), Some("OVI 3.0"));
    assert_eq!(header.divider, Some('.'));
    assert_eq!(header.voltage.as_deref(), Some(":3.8:"));
    assert_eq!(header.temperature.as_deref(), Some("-40:25:125"));
    assert_eq!(
        header.timescale,
        Some(Timescale {
            magnitude: 100,
            unit: TimeUnit::Ps
        })
    );
    assert_eq!(file.cells[0].instance, Instance::Here);
    assert_eq!(file.cells[1].instance, Instance::Wildcard);
    let Instance::Path(path) = &file.cells[2].instance else {
        panic!()
    };
    assert_eq!(name(path), "a|b|c");
}

#[test]
fn identifiers_and_delay_definitions() {
    let file = read_clean(FORMS);
    let top = defines(&file, 0);
    let DelayDef::Interconnect { load, values, .. } = top[0].1 else {
        panic!()
    };
    // The escaped divider and brackets are part of the name.
    assert_eq!(name(load), "b.c|d[0]");
    // Values are in units of 100 ps.
    assert_eq!(
        values[0],
        DelayValue::Delay(Value::Triple([Some(60_000), Some(70_000), Some(90_000)]))
    );
    let DelayDef::Interconnect { source, load, .. } = top[1].1 else {
        panic!()
    };
    assert_eq!(
        (name(source), name(load)),
        ("u<3>|y".into(), "bus<15:0>".into())
    );
    let DelayDef::Port { values, .. } = top[2].1 else {
        panic!()
    };
    assert_eq!(
        values[1],
        DelayValue::Delay(Value::Triple([Some(-100_000), None, Some(200_000)]))
    );
    assert!(matches!(top[3].1, DelayDef::Device { port: None, values } if values.len() == 3));
    let DelayDef::Device {
        port: Some(port),
        values,
    } = top[4].1
    else {
        panic!()
    };
    assert_eq!(name(port), "q");
    let n = |v: i64| Value::Single(v * 100_000);
    assert_eq!(
        values,
        &[
            DelayValue::Pulse(n(1), n(2)),
            DelayValue::RejectError(n(3), n(4), n(5)),
            DelayValue::Pulse(Value::Empty, Value::Empty),
            DelayValue::RejectError(Value::Empty, n(1), Value::Empty),
        ]
    );
}

#[test]
fn paths_edges_conditions_and_retain() {
    let file = read_clean(FORMS);
    let paths = defines(&file, 1);
    let mut edges = Vec::new();
    let mut conditions = Vec::new();
    let mut counts = Vec::new();
    for (mode, delay) in &paths {
        let DelayDef::Iopath {
            condition,
            input,
            values,
            ignored_retain,
            ..
        } = delay
        else {
            panic!()
        };
        edges.extend(input.edge);
        counts.push(values.len());
        match condition {
            PathCondition::None => {}
            PathCondition::Cond(c) => conditions.push((c.label.as_deref(), c.text.as_str())),
            PathCondition::CondElse => conditions.push((None, "else")),
        }
        assert_eq!(*mode == DelayMode::Increment, !ignored_retain.is_empty());
    }
    use Edge::*;
    assert_eq!(
        edges,
        [Posedge, Negedge, ZeroOne, OneZero, ZeroZ, ZOne, OneZ, ZZero, Posedge]
    );
    assert_eq!(
        conditions,
        [
            (None, "b"),
            (Some("label"), "TE == 0 && RB == 1'b1"),
            (None, "~(a) || {b, c} != {2 {d}} ? e : !f"),
            (None, "else"),
        ]
    );
    for wanted in [1, 2, 6, 12] {
        assert!(counts.contains(&wanted), "{counts:?}");
    }
}

#[test]
fn path_pulse_limits() {
    let file = read_clean(FORMS);
    let kinds: Vec<_> = file.cells[1].delays[..4].iter().map(|d| &d.kind).collect();
    let DelayKind::PathPulse(first) = kinds[0] else {
        panic!()
    };
    assert!(first.path.is_some());
    assert_eq!(first.error, Some(Value::Single(2_100_000)));
    let DelayKind::PathPulse(second) = kinds[1] else {
        panic!()
    };
    assert_eq!((second.path.as_ref(), second.error), (None, None));
    // Percentages take no TIMESCALE.
    let DelayKind::PathPulsePercent(third) = kinds[2] else {
        panic!()
    };
    assert_eq!(third.error, Some(Value::Single(35_500_000_000_000_000)));
    let DelayKind::PathPulsePercent(fourth) = kinds[3] else {
        panic!()
    };
    assert_eq!(fourth.reject, Value::Empty);
}

#[test]
fn every_timing_check() {
    let file = read_clean(FORMS);
    let checks = &file.cells[2].checks;
    let kinds: Vec<_> = checks
        .iter()
        .map(|c| match c.kind {
            CheckKind::Setup { .. } => "setup",
            CheckKind::Hold { .. } => "hold",
            CheckKind::SetupHold { .. } => "setuphold",
            CheckKind::Recovery { .. } => "recovery",
            CheckKind::Removal { .. } => "removal",
            CheckKind::Recrem { .. } => "recrem",
            CheckKind::Skew { .. } => "skew",
            CheckKind::Width { .. } => "width",
            CheckKind::Period { .. } => "period",
            CheckKind::NoChange { .. } => "nochange",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "setup",
            "hold",
            "setuphold",
            "setuphold",
            "recovery",
            "removal",
            "recrem",
            "recrem",
            "skew",
            "width",
            "period",
            "nochange"
        ]
    );
    let CheckKind::Hold {
        data: CheckPort {
            condition: Some(data),
            ..
        },
        reference: CheckPort {
            condition: Some(clock),
            port,
        },
        ..
    } = &checks[1].kind
    else {
        panic!()
    };
    assert_eq!((data.label.as_deref(), data.text.as_str()), (None, "d_en"));
    assert_eq!(
        (clock.label.as_deref(), clock.text.as_str()),
        (Some("n"), "~reset")
    );
    assert_eq!(port.edge, Some(Edge::Posedge));
    let CheckKind::SetupHold { stamp, check, .. } = &checks[3].kind else {
        panic!()
    };
    assert_eq!(stamp.as_ref().map(|c| c.text.as_str()), Some("a == 1'b0"));
    assert_eq!(check.as_ref().map(|c| c.text.as_str()), Some("enb"));
}

#[test]
fn printing_and_reading_back_gives_the_same_tables() {
    let mut texts: Vec<String> = CORPUS.iter().map(|name| corpus(name)).collect();
    texts.push(FORMS.to_string());
    for text in texts {
        let first = read_clean(&text);
        let printed = first.to_sdf();
        let second = read_clean(&printed);
        assert_eq!(without_positions(first), without_positions(second));
    }
}

#[test]
fn values_are_exact() {
    let delay = |scale: &str, number: &str| {
        let text = format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (TIMESCALE {scale})\n\
             (CELL (CELLTYPE \"c\") (INSTANCE) (DELAY (ABSOLUTE (PORT a ({number}))))))"
        );
        let (file, diagnostics) = read(&text);
        match defines(&file, 0).first() {
            Some((_, DelayDef::Port { values, .. })) => match values[0] {
                DelayValue::Delay(Value::Single(v)) => Ok(v),
                other => panic!("{other:?}"),
            },
            _ => Err(diagnostics[0].message.clone()),
        }
    };
    assert_eq!(delay("1ns", "0.1"), Ok(100_000));
    assert_eq!(delay("1us", "2.4e2"), Ok(240_000_000_000));
    assert_eq!(delay("10ps", "-5.3e-1"), Ok(-5_300));
    assert_eq!(delay("100.0ns", "+.7"), Ok(70_000_000));
    assert_eq!(
        delay("1ps", "0.0010000000000000000000000000000000000000000"),
        Ok(1)
    );
    assert_eq!(delay("1ps", "0e999999999999999999999"), Ok(0));
    assert_eq!(delay("1ps", "9223372036854775.807"), Ok(i64::MAX));
    for bad in ["9223372036854775.808", "1e400", "1e99999999999999999999"] {
        assert_eq!(delay("1ps", bad), Err("value does not fit".into()), "{bad}");
    }
    assert!(delay("1ps", "0.0001")
        .unwrap_err()
        .contains("decimal places"));
    let long = "1234567890".repeat(6);
    assert_eq!(
        delay("1ps", &long),
        Err("number has too many digits".into())
    );
    // Without a TIMESCALE the unit is 1 ns.
    let file = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (CELL (CELLTYPE \"c\") (INSTANCE)\n\
         (DELAY (ABSOLUTE (PORT a (1))))))",
    );
    assert!(matches!(
        defines(&file, 0)[0].1,
        DelayDef::Port { values, .. } if values[0] == DelayValue::Delay(Value::Single(1_000_000))
    ));
}

/// A file with `bad` in the named section, on line 3, and one good entry on
/// line 4.
fn around(section: &str, bad: &str) -> String {
    let (open, good) = match section {
        "ABSOLUTE" => ("(DELAY (ABSOLUTE", "(PORT good (7)) ))"),
        "DELAY" => ("(DELAY", "(ABSOLUTE (PORT good (7))) )"),
        "TIMINGCHECK" => ("(TIMINGCHECK", "(WIDTH good (7)) )"),
        "CELL" => ("", "(DELAY (ABSOLUTE (PORT good (7))))"),
        other => panic!("{other}"),
    };
    format!(
        "(DELAYFILE (SDFVERSION \"3.0\")\n(CELL (CELLTYPE \"c\") (INSTANCE) {open}\n{bad}\n{good}\n))\n"
    )
}

/// The names of the ports and loads of the entries that were read.
fn kept(file: &SdfFile) -> Vec<String> {
    let mut names = Vec::new();
    for cell in &file.cells {
        for delay in &cell.delays {
            if let DelayKind::Define { delay, .. } = &delay.kind {
                names.push(match delay {
                    DelayDef::Iopath { output, .. } => name(output),
                    DelayDef::Port { port, .. } => name(port),
                    DelayDef::Interconnect { load, .. } => name(load),
                    DelayDef::NetDelay { net, .. } => name(net),
                    DelayDef::Device { port, .. } => port.as_ref().map(name).unwrap_or_default(),
                });
            }
        }
        names.extend(cell.labels.iter().map(|label| label.name.clone()));
        for check in &cell.checks {
            if let CheckKind::Width { port, .. } = &check.kind {
                names.push(name(&port.port.port));
            }
        }
    }
    names
}

#[track_caller]
fn refused(section: &str, bad: &str, line: usize, message: &str, names: &[&str]) {
    let (file, diagnostics) = read(&around(section, bad));
    assert!(!diagnostics.is_empty(), "{bad}: nothing reported");
    let first = &diagnostics[0];
    assert_eq!(first.position.line, line, "{bad}: {first}");
    assert!(first.message.contains(message), "{bad}: {first}");
    assert_eq!(kept(&file), names, "{bad}: {diagnostics:?}");
}

#[test]
fn negative_controls() {
    // A missing parenthesis. A complete entry is kept.
    refused("ABSOLUTE", "(PORT a (1)", 3, "missing `)`", &["a", "good"]);
    refused("ABSOLUTE", "(PORT a (1 (2))", 3, "expected `)`", &["good"]);
    refused("ABSOLUTE", "(PORT a (1) (2", 3, "expected `)`", &["good"]);
    refused(
        "ABSOLUTE",
        "(IOPATH a y (1) (2)",
        3,
        "missing `)`",
        &["y", "good"],
    );
    refused(
        "TIMINGCHECK",
        "(WIDTH a (1)",
        3,
        "missing `)`",
        &["a", "good"],
    );
    refused("TIMINGCHECK", "(WIDTH a (1", 3, "expected `)`", &["good"]);
    // One too many.
    let (file, diagnostics) = read(
        "(DELAYFILE (SDFVERSION \"3.0\")\n(CELL (CELLTYPE \"c\") (INSTANCE)))\n\
         (CELL (CELLTYPE \"c\") (INSTANCE) (DELAY (ABSOLUTE (PORT good (1))))))\n",
    );
    assert_eq!(diagnostics[0].position.line, 3, "{diagnostics:?}");
    assert_eq!(kept(&file), ["good"]);
    // An unknown keyword.
    refused(
        "ABSOLUTE",
        "(FROB a (1))",
        3,
        "unknown keyword `FROB`",
        &["good"],
    );
    refused(
        "DELAY",
        "(ABSOLUT (PORT a (1)))",
        3,
        "unknown keyword",
        &["good"],
    );
    refused(
        "TIMINGCHECK",
        "(FROB a (1))",
        3,
        "unknown keyword",
        &["good"],
    );
    refused(
        "CELL",
        "(FROB (x (y)) \")\")",
        3,
        "unknown keyword",
        &["good"],
    );
    // A bad number.
    for bad in ["1.2.3", "x", "1e", "--1", "1ns"] {
        let entry = format!("(PORT a ({bad}))");
        refused("ABSOLUTE", &entry, 3, "expected a number", &["good"]);
    }
    refused("ABSOLUTE", "(PORT a (1:2))", 3, "triple", &["good"]);
    refused("ABSOLUTE", "(PORT a (::))", 3, "triple", &["good"]);
    refused("TIMINGCHECK", "(WIDTH a (-1))", 3, "negative", &["good"]);
    refused("DELAY", "(PATHPULSE (-1))", 3, "negative", &["good"]);
    refused(
        "DELAY",
        "(PATHPULSEPERCENT (101))",
        3,
        "above 100",
        &["good"],
    );
    // Thirteen values.
    let thirteen = format!("(PORT a{})", " (1)".repeat(13));
    refused("ABSOLUTE", &thirteen, 3, "more than twelve", &["good"]);
    refused(
        "ABSOLUTE",
        "(PORT a)",
        3,
        "expected a delay value",
        &["good"],
    );
    // Names, edges and conditions.
    refused("ABSOLUTE", "(PORT a$b (1))", 3, "escaped", &["good"]);
    refused("ABSOLUTE", "(IOPATH (rise a) y (1))", 3, "edge", &["good"]);
    refused(
        "ABSOLUTE",
        "(COND a == (IOPATH a y (1)))",
        3,
        "condition",
        &["good"],
    );
    refused(
        "ABSOLUTE",
        "(COND 2'b10 (IOPATH a y (1)))",
        3,
        "scalar constant",
        &["good"],
    );
    refused("ABSOLUTE", "(COND a (PORT y (1)))", 3, "IOPATH", &["good"]);
}

#[test]
fn a_broken_condition_never_leaves_its_path_unconditional() {
    let (file, _) = read(&around("ABSOLUTE", "(PORT a (1\n(COND c (IOPATH a y (1)))"));
    let conditional = defines(&file, 0).iter().any(|(_, d)| {
        matches!(d, DelayDef::Iopath { condition: PathCondition::Cond(c), .. } if c.text == "c")
    });
    assert!(conditional);
    assert_eq!(kept(&file), ["y", "good"]);
}

#[test]
fn net_delays() {
    let file = read_clean(FORMS);
    let nets: Vec<_> = defines(&file, 0)
        .into_iter()
        .filter_map(|(mode, delay)| match delay {
            DelayDef::NetDelay { net, values } => Some((mode, name(net), values.clone())),
            _ => None,
        })
        .collect();
    let triple = |a, b, c| DelayValue::Delay(Value::Triple([Some(a), Some(b), Some(c)]));
    // The unit is 100 ps.
    assert_eq!(
        nets,
        [(
            DelayMode::Absolute,
            "u1|w1".to_string(),
            vec![
                triple(250_000, 300_000, 350_000),
                triple(290_000, 400_000, 500_000)
            ],
        )]
    );
}

#[test]
fn labels() {
    let file = read_clean(FORMS);
    let labels = &file.cells[2].labels;
    let found: Vec<_> = labels
        .iter()
        .map(|l| (l.mode, l.name.as_str(), l.values.len()))
        .collect();
    use DelayMode::{Absolute, Increment};
    assert_eq!(
        found,
        [
            (Absolute, "TCLK_Q", 2),
            (Absolute, "t$hold", 1),
            (Absolute, "cell", 1),
            (Absolute, "a.b", 1),
            (Increment, "DELAY", 1),
        ]
    );
    let single = |v| Value::Single(v);
    assert_eq!(
        labels[1].values,
        [DelayValue::Pulse(single(500_000), single(600_000))]
    );
    assert_eq!(labels[2].values, [DelayValue::Delay(single(-100_000))]);
}

/// A bad `LABEL` definition does not hide the ones after it.
#[test]
fn label_faults() {
    let labels = |bad: &str| format!("(LABEL (ABSOLUTE {bad}");
    let after = "(b (2)) ))";
    for (bad, message, names) in [
        ("(a)", "expected a delay value", &["b"][..]),
        ("(a (x))", "expected a delay value", &["b"]),
        ("(a (1) x)", "expected `)`", &["b"]),
        ("(a.c (1))", "escaped", &["b"]),
        ("(a[0] (1))", "escaped", &["b"]),
        ("(a (1)", "missing `)` to close label `a`", &["a", "b"]),
    ] {
        let entry = labels(&format!("{bad}\n{after}"));
        // `kept` lists delay entries before labels.
        let mut expected = vec!["good"];
        expected.extend(names);
        refused("CELL", &entry, 3, message, &expected);
    }
    // A list that is not closed ends where the next section starts.
    refused(
        "CELL",
        "(LABEL (ABSOLUTE (a (1))",
        3,
        "missing `)`",
        &["good", "a"],
    );
    refused(
        "CELL",
        "(LABEL (a (1)))",
        3,
        "unknown keyword `A` in LABEL",
        &["good"],
    );
    // `NETDELAY` is a delay definition and nothing else.
    refused(
        "CELL",
        "(NETDELAY n (1))",
        3,
        "unknown keyword `NETDELAY`",
        &["good"],
    );
}

#[test]
fn constraints_outside_timingenv_are_refused_by_name() {
    // Constraint entries have their place in TIMINGENV only.
    for keyword in [
        "PATHCONSTRAINT",
        "PERIODCONSTRAINT",
        "SUM",
        "DIFF",
        "SKEWCONSTRAINT",
        "ARRIVAL",
        "DEPARTURE",
        "SLACK",
        "WAVEFORM",
    ] {
        let entry = format!("({keyword} a (1))");
        refused("TIMINGCHECK", &entry, 3, keyword, &["good"]);
    }
}

#[test]
fn timing_environment_is_skipped_whole() {
    let environment = r#"(TIMINGENV
        (PATHCONSTRAINT (NAME "p)") y.z.i3 a.b.o1 (25.1) (15.6))
        (PERIODCONSTRAINT bufa.y (10) (EXCEPTION (INSTANCE dff3)))
        (SUM (a b) (c d) (1)) (DIFF (a b) (c d) (1))
        (SKEWCONSTRAINT (posedge y) (7.5))
        (ARRIVAL (posedge M) D\) (1) (2) (3) (4)) (DEPARTURE A (1) (2) (3) (4))
        (SLACK B (3) (3) (7) (7)) (WAVEFORM clka 15 (posedge 0 2) (negedge 5 7)))"#;
    let file = read_clean(&around("CELL", environment));
    assert_eq!(kept(&file), ["good"]);
    refused(
        "CELL",
        "(TIMINGENV (SLACK B (3))",
        3,
        "missing `)`",
        &["good"],
    );
}

#[test]
fn what_leaves_names_or_values_unknown_keeps_no_cell() {
    let cell = "(CELL (CELLTYPE \"c\") (INSTANCE a) (DELAY (ABSOLUTE (PORT p (1)))))";
    for header in ["(TIMESCALE 2 ns)", "(TIMESCALE 1 fs)", "(DIVIDER |)"] {
        let (file, diagnostics) =
            read(&format!("(DELAYFILE (SDFVERSION \"3.0\") {header} {cell})"));
        assert!(!diagnostics.is_empty());
        assert_eq!(file.cells, [], "{header}");
    }
    for identity in [
        "(INSTANCE a)",
        "(CELLTYPE \"c\")",
        "(CELLTYPE \"c\") (INSTANCE a) (INSTANCE b)",
        "(CELLTYPE \"c\") (INSTANCE (x))",
        "(CELLTYPE \"c\") (INSTANCE a b)",
    ] {
        let (file, diagnostics) = read(&format!(
            "(DELAYFILE (SDFVERSION \"3.0\") (CELL {identity}) {cell})"
        ));
        assert!(!diagnostics.is_empty(), "{identity}");
        assert_eq!(file.cells.len(), 1, "{identity}: {diagnostics:?}");
    }
}

#[test]
fn header_faults() {
    let cell = "(CELL (CELLTYPE \"c\") (INSTANCE) (DELAY (ABSOLUTE (PORT p (1)))))";
    for (header, message) in [
        ("", "no SDFVERSION"),
        (
            "(SDFVERSION \"3.0\") (DATE \"d\") (DESIGN \"x\")",
            "out of order",
        ),
        (
            "(SDFVERSION \"3.0\") (DATE \"d\"\n(VENDOR \"v\")",
            "missing `)`",
        ),
        (
            "(SDFVERSION \"3.0\") (DATE d) (VENDOR \"v\")",
            "quoted string",
        ),
    ] {
        let (file, diagnostics) = read(&format!("(DELAYFILE {header} {cell})"));
        assert!(diagnostics[0].message.contains(message), "{diagnostics:?}");
        assert_eq!(diagnostics.len(), 1, "{header}: {diagnostics:?}");
        assert_eq!(file.cells.len(), 1);
        if header.contains("VENDOR") {
            assert_eq!(file.header.vendor.as_deref(), Some("v"), "{header}");
        }
    }
    let (_, diagnostics) = read("(DELAYFILE (SDFVERSION \"3.0\"))");
    assert!(diagnostics[0].message.contains("no CELL"));
}

#[test]
fn comments_beside_paths() {
    let file = read_clean(
        "(DELAYFILE (SDFVERSION \"3.0\") (DIVIDER /) (CELL (CELLTYPE \"c\")\n\
         (INSTANCE a/b// the instance\n) (DELAY (ABSOLUTE (PORT p/*x*/ (1))))))",
    );
    assert_eq!(kept(&file), ["p"]);
}

#[test]
fn deep_nesting_is_bounded() {
    for open in ["(", "!", "{", "a?"] {
        let entry = format!("(COND {} (IOPATH a y (1)))", open.repeat(100_000));
        let (_, diagnostics) = read(&around("ABSOLUTE", &entry));
        assert!(!diagnostics.is_empty(), "{open}");
    }
    let (_, diagnostics) = read(&"(".repeat(100_000));
    assert!(!diagnostics.is_empty());
    let deep = format!("(FROB {}{})", "(".repeat(100_000), ")".repeat(100_000));
    let (file, _) = read(&around("ABSOLUTE", &deep));
    assert_eq!(kept(&file), ["good"]);
}

/// A small deterministic generator (xorshift).
struct Random(u64);

impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
}

#[test]
fn arbitrary_input_never_panics() {
    const PIECES: &[&str] = &[
        "(",
        ")",
        "(",
        ")",
        " ",
        "\n",
        "\"",
        "\\",
        "/",
        "*",
        "//",
        "/*",
        "*/",
        ":",
        ".",
        "[",
        "]",
        "{",
        "}",
        "?",
        "'",
        "-",
        "+",
        "e",
        "0",
        "1",
        "9",
        "a",
        "_",
        "~",
        "&",
        "!",
        "=",
        "é",
        "\0",
        "DELAYFILE",
        "CELL",
        "CELLTYPE",
        "INSTANCE",
        "DELAY",
        "TIMINGCHECK",
        "TIMINGENV",
        "LABEL",
        "NETDELAY",
        "$",
        "ABSOLUTE",
        "IOPATH",
        "COND",
        "CONDELSE",
        "RETAIN",
        "SETUPHOLD",
        "SCOND",
        "PATHPULSE",
        "DIVIDER",
        "TIMESCALE",
        "VOLTAGE",
        "posedge",
        "99999999999999999999",
    ];
    let seeds = [FORMS.to_string(), corpus(CORPUS[1])];
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    for round in 0..6000 {
        let mut text = if round % 3 == 0 {
            String::from("(DELAYFILE ")
        } else {
            let seed = &seeds[round % seeds.len()];
            seed.chars().take(3000).collect()
        };
        for _ in 0..1 + random.below(if round % 3 == 0 { 200 } else { 8 }) {
            let mut at = random.below(text.len() + 1);
            while !text.is_char_boundary(at) {
                at -= 1;
            }
            match random.below(4) {
                0 if at < text.len() => {
                    text.remove(at);
                }
                1 => text.truncate(at),
                _ => text.insert_str(at, PIECES[random.below(PIECES.len())]),
            }
        }
        let (file, _) = read(&text);
        // What was read survives printing and reading again.
        let printed = file.to_sdf();
        let (again, _) = read(&printed);
        assert_eq!(
            without_positions(file),
            without_positions(again),
            "round {round}: {text:?}\n{printed}"
        );
    }
}
