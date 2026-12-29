//! Exercise the writer through the independent reader and waveform rule.

use iapyx::design::{Dim, NetType, Scale};
use iapyx::vcd::{Error, Header, Scope, ScopeKind, Selection, Value, VarKind, Variable, Writer};
use iapyx_value::Vec4;
use result_compare::{value, vcd, waveform};

fn wire<'a>(signal: usize, name: &'a str, width: u32) -> Variable<'a> {
    Variable {
        scope: vec![Scope::module("top")],
        signal,
        name,
        kind: VarKind::Net(NetType::Wire),
        width,
        range: (width > 1).then(|| Dim::new(i64::from(width) - 1, 0)),
    }
}

fn header<'a>(scale: Scale) -> Header<'a> {
    Header {
        date: "Tue Dec 29 2026",
        version: "iapyx test",
        scale,
    }
}

fn bits(digits: &str) -> Value {
    Value::Bits(Vec4::parse(digits).unwrap())
}

fn writer(variables: &[Variable]) -> Writer<Vec<u8>> {
    let header = header(Scale::parse("10ps").unwrap());
    Writer::new(Vec::new(), &header, variables, &[]).unwrap()
}

fn finish(writer: Writer<Vec<u8>>) -> String {
    String::from_utf8(writer.finish().unwrap()).unwrap()
}

// The reader expands aliases, drops ranges and keeps only the distinction
// between bits and reals. Replay exactly that information.
fn replay(dump: &vcd::Dump) -> String {
    let variables: Vec<_> = dump
        .variables
        .iter()
        .enumerate()
        .map(|(signal, var)| {
            let (path, name) = var.path.rsplit_once('.').unwrap();
            Variable {
                scope: path.split('.').map(Scope::module).collect(),
                kind: match var.kind {
                    vcd::VarKind::Real => VarKind::Real,
                    vcd::VarKind::Bits => VarKind::Reg,
                    vcd::VarKind::Text => unreachable!(),
                },
                signal,
                name,
                width: var.width.try_into().unwrap(),
                range: None,
            }
        })
        .collect();
    let scale = Scale::parse(&dump.timescale.display()).unwrap();
    let mut writer = Writer::new(Vec::new(), &header(scale), &variables, &[]).unwrap();
    for step in &dump.steps {
        writer.time(step.time).unwrap();
        for (signal, value) in &step.changes {
            let change = match value {
                value::Value::Bits(_) => bits(&value.display()),
                value::Value::Real(real) => Value::Real(*real),
                value::Value::Text(_) => unreachable!(),
            };
            writer.change(*signal, change).unwrap();
        }
    }
    finish(writer)
}

fn compare(expected: &vcd::Dump, text: &str) -> Result<waveform::Summary, waveform::Divergence> {
    let actual = vcd::parse(text).unwrap();
    assert_eq!(actual.timescale, expected.timescale);
    assert!(actual
        .steps
        .iter()
        .map(|s| s.time)
        .eq(expected.steps.iter().map(|s| s.time)));
    waveform::compare(expected, &actual, waveform::Options::default())
}

// From tests/designs/counter with Icarus 13.0 (tools/oracle/pins.toml):
// iverilog -g2012 -s iapyx_top -o sim.vvp counter.v tb.v top.v
// vvp sim.vvp && mv dump.vcd icarus-13.0.vcd.txt
#[test]
fn pinned_icarus_counter() {
    let dump = vcd::parse(include_str!("designs/counter/icarus-13.0.vcd.txt")).unwrap();
    let text = replay(&dump);
    assert_eq!(compare(&dump, &text).unwrap().signals, 7);
    assert_eq!(text, replay(&dump));
    assert!(!text.contains(env!("CARGO_MANIFEST_DIR")));
}

// IEEE 1800-2017 §21.7.2.1 and §21.7.2.3: the header has `$date`,
// `$version` and `$timescale` sections, each closed by `$end`, before
// `$enddefinitions`.
#[test]
fn header_has_the_callers_date_and_version() {
    let header = Header {
        date: "a date\nof two lines",
        version: "iapyx $dumpfile(name)",
        scale: Scale::parse("1ns").unwrap(),
    };
    let write = || finish(Writer::new(Vec::new(), &header, &[wire(0, "flag", 1)], &[]).unwrap());
    let text = write();
    assert!(
        text.starts_with(
            "\
$date
a date
of two lines
$end
$version
iapyx $dumpfile(name)
$end
$timescale 1ns $end
$scope module top $end
"
        ),
        "{text}"
    );
    assert!(text.contains("$enddefinitions $end\n"));
    assert_eq!(text, write());
    let dump = vcd::parse(&text).unwrap();
    assert_eq!(dump.timescale.display(), "1ns");
    assert_eq!(dump.variables[0].path, "top.flag");
}

#[test]
fn refuse_header_text_that_would_end_its_section() {
    let good = header(Scale::parse("1ns").unwrap());
    for (bad, section) in [
        (
            Header {
                date: "today $end",
                ..good
            },
            "$date",
        ),
        (
            Header {
                version: "$end iapyx",
                ..good
            },
            "$version",
        ),
    ] {
        let mut output = Vec::new();
        assert!(matches!(
            Writer::new(&mut output, &bad, &[wire(0, "flag", 1)], &[]),
            Err(Error::Text(named)) if named == section
        ));
        assert!(output.is_empty());
    }
}

#[test]
fn random_hierarchy_and_all_widths_through_129() {
    let mut seed = 0x1204_3ab1_u32;
    let mut random = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    let variables: Vec<_> = (1..=129)
        .map(|width| {
            let mut path = String::from("tb");
            for _ in 0..random() % 5 {
                path.push_str(&format!(".m{}", random() % 4));
            }
            vcd::Variable {
                path: format!("{path}.v{width}"),
                kind: vcd::VarKind::Bits,
                width,
            }
        })
        .collect();
    let mut steps = Vec::new();
    for time in 0..12 {
        let mut changes = Vec::new();
        for (i, var) in variables.iter().enumerate() {
            if time == 0 || random() % 3 == 0 {
                let digits = (0..var.width)
                    .map(|_| {
                        use value::Bit::*;
                        [Zero, One, X, Z][random() % 4]
                    })
                    .collect();
                changes.push((i, value::Value::Bits(digits)));
            }
        }
        steps.push(vcd::Step { time, changes });
    }
    let dump = vcd::Dump {
        timescale: vcd::Timescale {
            number: 100,
            unit: vcd::TimeUnit::Fs,
        },
        variables,
        steps,
    };
    let text = replay(&dump);
    assert_eq!(compare(&dump, &text).unwrap().signals, 129);
    assert_eq!(text, replay(&dump));
}

#[test]
fn round_trip_catches_lost_changes_and_shortened_ones() {
    let dump = vcd::parse(
        "\
$timescale 1ns $end
$scope module a $end
$var reg 4 v bus [3:0] $end
$upscope $end
$enddefinitions $end
#0
b0 v
#1
b1111 v
#2
b0 v
",
    )
    .unwrap();
    let text = replay(&dump);
    compare(&dump, &text).unwrap();
    for replacement in ["", "b1 !\n"] {
        let damaged = text.replace("b1111 !\n", replacement);
        assert!(matches!(
            compare(&dump, &damaged),
            Err(waveform::Divergence::Value {
                time: 1_000_000,
                ..
            })
        ));
    }
}

#[test]
fn compress_only_digits_recovered_by_extension() {
    let mut writer = writer(&[wire(0, "bus", 4)]);
    let cases = [
        ("0000", "0"),
        ("0011", "11"),
        ("000x", "0x"),
        ("000z", "0z"),
        ("1111", "1111"),
        ("xxx1", "x1"),
        ("zzzx", "zx"),
        ("zzzz", "z"),
    ];
    for (time, (input, _)) in cases.iter().enumerate() {
        writer.time(time as u64).unwrap();
        writer.change(0, bits(input)).unwrap();
    }
    let text = finish(writer);
    let dump = vcd::parse(&text).unwrap();
    assert_eq!(dump.steps.len(), cases.len());
    let mut lines = text.lines().filter(|line| line.starts_with('b'));
    for (step, (input, compressed)) in dump.steps.iter().zip(cases) {
        assert_eq!(lines.next().unwrap(), format!("b{compressed} !"));
        assert_eq!(step.changes.len(), 1);
        assert_eq!(step.changes[0].1.display(), input);
    }
    assert_eq!(lines.next(), None);
}

#[test]
fn aliases_share_a_code_and_one_final_change_even_across_equal_times() {
    let mut port = wire(42, "port", 4);
    port.scope.push(Scope {
        kind: ScopeKind::Begin,
        name: "blk",
    });
    port.range = Some(Dim::new(-2, 1));
    let mut writer = writer(&[wire(42, "bus", 4), port]);
    writer.time(3).unwrap();
    writer.change(42, bits("0101")).unwrap();
    writer.time(3).unwrap();
    writer.change(42, bits("1111")).unwrap();
    writer.time(4).unwrap();
    writer.change(42, bits("0000")).unwrap();
    writer.change(42, bits("000x")).unwrap();
    let text = finish(writer);
    assert_eq!(
        text,
        "\
$date
Tue Dec 29 2026
$end
$version
iapyx test
$end
$timescale 10ps $end
$scope module top $end
$var wire 4 ! bus [3:0] $end
$scope begin blk $end
$var wire 4 ! port [-2:1] $end
$upscope $end
$upscope $end
$enddefinitions $end
#3
$dumpvars
b1111 !
$end
#4
b0x !
"
    );
    let dump = vcd::parse(&text).unwrap();
    assert_eq!(dump.variables[1].path, "top.blk.port");
    assert_eq!(dump.steps[1].changes.len(), 2);
    for (_, change) in &dump.steps[1].changes {
        assert_eq!(change.display(), "000x");
    }
}

#[test]
fn dumpvars_levels_count_from_the_selected_scope() {
    let mut vars = Vec::new();
    let mut scope = Vec::new();
    for (i, name) in ["top", "unit", "child", "leaf"].into_iter().enumerate() {
        scope.push(Scope::module(name));
        let mut var = wire(i, name, 1);
        var.scope = scope.clone();
        vars.push(var);
    }
    vars.push(Variable {
        scope: vec![Scope::module("other")],
        ..wire(4, "outside", 1)
    });
    // The selected alias must be usable even when the first name is filtered out.
    vars.push(Variable {
        scope: vars[1].scope.clone(),
        ..wire(0, "alias", 1)
    });
    for (levels, count) in [(1, 2), (2, 3), (0, 4)] {
        let selected = Selection {
            scope: &["top", "unit"],
            levels,
        };
        let mut writer = Writer::new(
            Vec::new(),
            &header(Scale::parse("1ns").unwrap()),
            &vars,
            &[selected],
        )
        .unwrap();
        writer.time(0).unwrap();
        writer.time(1).unwrap();
        for signal in 0..=4 {
            writer.change(signal, bits("1")).unwrap();
        }
        let text = finish(writer);
        let dump = vcd::parse(&text).unwrap();
        assert_eq!(dump.variables.len(), count);
        assert_eq!(dump.steps[0].changes.len(), count);
        assert_eq!(dump.steps[1].changes.len(), count);
        assert!(dump.index_of("top.unit.alias").is_some());
        assert!(dump.index_of("top.unit.unit").is_some());
        assert_eq!(dump.index_of("top.unit.child.child").is_some(), count >= 3);
        assert_eq!(
            dump.index_of("top.unit.child.leaf.leaf").is_some(),
            count == 4
        );
        assert!(!text.contains("other"));
    }
}

#[test]
fn checkpoints_follow_updates_while_disabled() {
    let real = Variable {
        kind: VarKind::Real,
        ..wire(2, "r", 1)
    };
    let mut writer = writer(&[wire(0, "flag", 1), wire(1, "data", 8), real]);
    writer.change(0, bits("z")).unwrap();
    writer.change(1, bits("11111111")).unwrap();
    writer.change(2, Value::Real(1.25)).unwrap();
    writer.time(1).unwrap();
    writer.change(0, bits("1")).unwrap();
    writer.dump_off();
    writer.time(2).unwrap();
    writer.change(0, bits("0")).unwrap();
    writer.change(1, bits("0000000z")).unwrap();
    writer.change(2, Value::Real(-9.5)).unwrap();
    writer.dump_all();
    writer.time(3).unwrap();
    writer.dump_on();
    writer.change(0, bits("1")).unwrap();
    writer.time(4).unwrap();
    writer.dump_all();
    writer.time(5).unwrap();
    writer.dump_off();
    writer.dump_on();
    let text = finish(writer);
    assert!(text.contains("$var real 1 # r $end"));
    assert!(text.ends_with(
        r#"#0
$dumpvars
z!
b11111111 "
r1.25 #
$end
#1
$dumpoff
x!
bx "
rNaN #
$end
#2
#3
$dumpon
1!
b0z "
r-9.5 #
$end
#4
$dumpall
1!
b0z "
r-9.5 #
$end
#5
$dumpon
1!
b0z "
r-9.5 #
$end
"#
    ));
    let dump = vcd::parse(&text).unwrap();
    assert_eq!(dump.steps[1].changes[1].1.display(), "xxxxxxxx");
    assert_eq!(dump.steps[3].changes[1].1.display(), "0000000z");
}

#[test]
fn dump_all_before_first_time_keeps_the_initial_checkpoint_at_zero() {
    let mut writer = writer(&[wire(0, "flag", 1)]);
    writer.dump_all();
    writer.time(10).unwrap();
    writer.change(0, bits("1")).unwrap();
    let text = finish(writer);
    assert!(
        text.ends_with("#0\n$dumpvars\nx!\n$end\n#10\n1!\n"),
        "{text}"
    );
}

// From tests/designs/checkpoints with Icarus 13.0 (tools/oracle/pins.toml):
// iverilog -g2012 -s top -o sim.vvp tb.v
// vvp sim.vvp && sed '1,3d' checkpoints.vcd > icarus-13.0.vcd.txt
#[test]
fn pinned_icarus_dump_off_leaves_event_and_parameter_values_alone() {
    let reference = vcd::parse(include_str!("designs/checkpoints/icarus-13.0.vcd.txt")).unwrap();
    let variables = [
        Variable {
            kind: VarKind::Event,
            ..wire(0, "pulse", 1)
        },
        Variable {
            kind: VarKind::Parameter,
            range: None,
            ..wire(1, "W", 4)
        },
        Variable {
            kind: VarKind::Reg,
            ..wire(2, "flag", 1)
        },
    ];
    let mut writer = Writer::new(
        Vec::new(),
        &header(Scale::parse("1ns").unwrap()),
        &variables,
        &[],
    )
    .unwrap();
    // Icarus includes a 1 for the named event in its initial snapshot.
    writer.change(0, bits("1")).unwrap();
    writer.change(1, bits("1010")).unwrap();
    writer.change(2, bits("0")).unwrap();
    writer.time(1).unwrap();
    writer.change(0, bits("1")).unwrap();
    writer.time(2).unwrap();
    writer.dump_off();
    writer.change(2, bits("1")).unwrap();
    writer.time(4).unwrap();
    writer.dump_on();
    writer.time(5).unwrap();
    writer.dump_all();
    writer.time(6).unwrap();
    writer.change(0, bits("1")).unwrap();
    writer.time(7).unwrap();

    let text = finish(writer);
    assert_eq!(compare(&reference, &text).unwrap().signals, 3);
    assert!(text.contains("#2\n$dumpoff\nx#\n$end\n"));
}

#[test]
fn escaped_references_keep_bracketed_suffixes_in_their_names() {
    let upper = Variable {
        range: Some(Dim::new(7, 4)),
        ..wire(1, r"\q[7:4]", 4)
    };
    let mut writer = writer(&[wire(0, r"\q[3:0]", 4), upper]);
    writer.change(0, bits("0101")).unwrap();
    writer.change(1, bits("1010")).unwrap();
    let dump = vcd::parse(&finish(writer)).unwrap();
    let changes: Vec<_> = dump.steps[0]
        .changes
        .iter()
        .map(|(signal, change)| (dump.variables[*signal].path.as_str(), change.display()))
        .collect();
    assert_eq!(
        changes,
        [
            (r"top.\q[3:0]", String::from("0101")),
            (r"top.\q[7:4]", String::from("1010")),
        ]
    );
}

#[test]
fn refuse_conflicting_declarations_and_invalid_scales() {
    let mut scale = Scale::parse("1ns").unwrap();
    let bus = wire(0, "bus", 4);
    let conflicting_scope = Scope {
        name: "top",
        kind: ScopeKind::Task,
    };
    for other in [
        wire(1, "bus", 4),
        wire(0, "alias", 3),
        Variable {
            kind: VarKind::Parameter,
            ..wire(0, "alias", 4)
        },
        wire(1, "bad name", 1),
        Variable {
            range: Some(Dim::new(3, 1)),
            ..wire(1, "q", 4)
        },
        Variable {
            scope: vec![conflicting_scope],
            ..wire(1, "bus", 4)
        },
    ] {
        assert!(matches!(
            Writer::new(Vec::new(), &header(scale), &[bus.clone(), other], &[]),
            Err(Error::Declaration(_))
        ));
    }
    scale.magnitude = 2;
    assert!(matches!(
        Writer::new(Vec::new(), &header(scale), &[bus], &[]),
        Err(Error::Scale(2))
    ));
}

#[test]
fn invalid_changes_do_not_replace_a_good_value() {
    let mut writer = writer(&[wire(7, "bit", 1)]);
    writer.time(8).unwrap();
    writer.change(7, bits("1")).unwrap();
    assert!(matches!(writer.time(6), Err(Error::Backwards { .. })));
    assert!(matches!(
        writer.change(6, bits("1")),
        Err(Error::Undeclared(6))
    ));
    assert!(matches!(
        writer.change(7, bits("00")),
        Err(Error::Width { .. })
    ));
    assert!(matches!(
        writer.change(7, Value::Real(1.0)),
        Err(Error::Kind(7))
    ));
    assert!(finish(writer).ends_with("#8\n$dumpvars\n1!\n$end\n"));
}

#[test]
fn write_and_final_flush_failures_reach_the_caller() {
    use std::io::{self, ErrorKind, Write};

    // Fail once after the given byte count, or only on the final flush.
    struct Sink(Option<usize>);
    impl Write for Sink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            match &mut self.0 {
                Some(0) => {
                    self.0 = Some(usize::MAX);
                    Err(ErrorKind::BrokenPipe.into())
                }
                Some(remaining) => {
                    let n = bytes.len().min(*remaining);
                    *remaining -= n;
                    Ok(n)
                }
                None => Ok(bytes.len()),
            }
        }
        fn flush(&mut self) -> io::Result<()> {
            if self.0.is_none() {
                return Err(ErrorKind::StorageFull.into());
            }
            Ok(())
        }
    }

    let scale = Scale::parse("10ps").unwrap();
    let vars = [wire(0, "arg", 4)];
    let open = |limit| Writer::new(Sink(limit), &header(scale), &vars, &[]);
    assert!(matches!(open(Some(5)), Err(Error::Io(e)) if e.kind() == ErrorKind::BrokenPipe));
    assert!(
        matches!(open(None).unwrap().finish(), Err(Error::Io(e)) if e.kind() == ErrorKind::StorageFull)
    );

    // A partial step cannot be retried, even if the sink then recovers.
    let limit = finish(writer(&vars)).find("#0").unwrap() + 1;
    let mut partial = open(Some(limit)).unwrap();
    partial.time(0).unwrap();
    assert!(matches!(partial.time(1), Err(Error::Io(e)) if e.kind() == ErrorKind::BrokenPipe));
    assert!(partial.finish().is_err());
}
