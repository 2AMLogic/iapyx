//! Differential test of `iapyx::path_delay` against Icarus Verilog and
//! Verilator (IEEE 1800-2017 §30.4, §30.5, §30.7).
//!
//! Each case is one module: its specify block and the changes of its inputs
//! are written from the same table the evaluator is driven by, and the
//! output of the reference is compared, time and value, with what the
//! evaluator schedules.
//!
//! Icarus Verilog runs the specify block with `-gspecify`. Where it differs
//! from the evaluator or ignores a control, the case records what it prints,
//! and the clause tests of `path_delay.rs` are what covers it. Verilator
//! ignores specify blocks, so no case is compared with it by time: the test
//! checks that it says so and changes each output without delay, and fails if
//! it starts to do otherwise.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::fs;
use std::path::Path as FsPath;
use std::process::{Command, Output};

use iapyx::path_delay::{
    schedule, select, Condition, Event, Limits, Path, PulseMode, Time, TransitionDelays,
};
use iapyx_value::Bit;
use scratch::Scratch;

const INPUTS: [&str; 4] = ["a", "b", "m", "n"];
const A: usize = 0;
const B: usize = 1;
const M: usize = 2;
const N: usize = 3;

/// The inputs settle at 0 before this time, from which outputs are compared.
const START: Time = 1000;

#[derive(Clone, Copy)]
enum When {
    Always,
    If(usize),
    Ifnone,
}

struct Decl {
    source: usize,
    when: When,
    delays: &'static [i64],
}

fn plain(source: usize, delays: &'static [i64]) -> Decl {
    Decl {
        source,
        when: When::Always,
        delays,
    }
}

struct Case {
    name: &'static str,
    /// The output is `a | b`; otherwise it is `a`.
    or: bool,
    paths: Vec<Decl>,
    /// `PATHPULSE$`, reject and error.
    pathpulse: Option<(Time, Time)>,
    mode: PulseMode,
    /// Times after [`START`], in order, and no two at one time.
    stimulus: Vec<(Time, usize, Bit)>,
    /// What Icarus Verilog prints where it is not what the evaluator gives,
    /// as `time value` pairs, and why.
    icarus_differs: Option<(&'static str, &'static str)>,
}

fn case(name: &'static str, paths: Vec<Decl>, stimulus: &[(Time, usize, Bit)]) -> Case {
    Case {
        name,
        or: false,
        paths,
        pathpulse: None,
        mode: PulseMode::default(),
        stimulus: stimulus.to_vec(),
        icarus_differs: None,
    }
}

/// A change of `a` to each value in turn.
fn steps(values: &str) -> Vec<(Time, usize, Bit)> {
    values
        .chars()
        .enumerate()
        .map(|(i, c)| (100 * i as Time, A, Bit::from_char(c).expect("a digit")))
        .collect()
}

/// Every one of the twelve changes, starting from 0.
const EVERY_CHANGE: &str = "10z1z0x1x0xzx";

fn pulses(widths: &[Time]) -> Vec<(Time, usize, Bit)> {
    widths
        .iter()
        .enumerate()
        .flat_map(|(i, width)| {
            let at = 100 * i as Time;
            [(at, A, Bit::One), (at + width, A, Bit::Zero)]
        })
        .collect()
}

fn cases() -> Vec<Case> {
    use Bit::{One as I, Zero as O, X, Z};
    let all = |name, delays| case(name, vec![plain(A, delays)], &steps(EVERY_CHANGE));
    let xor_like = |name, first: usize| {
        let paths = if first == A {
            vec![plain(A, &[6, 9]), plain(B, &[5, 11])]
        } else {
            vec![plain(B, &[5, 11]), plain(A, &[6, 9])]
        };
        // `a` alone, then `b` while `a` is older, then `a` while `b` is.
        let mut case = case(
            name,
            paths,
            &[
                (0, A, I),
                (100, A, O),
                (200, B, I),
                (300, B, O),
                (400, A, I),
            ],
        );
        case.or = true;
        case
    };
    let conditional = vec![
        Decl {
            source: A,
            when: When::If(M),
            delays: &[7],
        },
        Decl {
            source: A,
            when: When::If(N),
            delays: &[4, 9],
        },
        Decl {
            source: A,
            when: When::Ifnone,
            delays: &[15],
        },
    ];
    let toggle = |at: Time| [(at, A, I), (at + 50, A, O)];
    let mut conditions = vec![];
    conditions.extend(toggle(0));
    conditions.push((100, M, I));
    conditions.extend(toggle(200));
    conditions.push((300, N, I));
    conditions.extend(toggle(400));
    conditions.push((500, M, O));
    conditions.extend(toggle(600));

    let mut unknown = case(
        "an x or a z condition is true",
        vec![
            Decl {
                source: A,
                when: When::If(M),
                delays: &[4],
            },
            Decl {
                source: A,
                when: When::Ifnone,
                delays: &[15],
            },
        ],
        &[
            (0, M, X),
            (100, A, I),
            (200, A, O),
            (300, M, Z),
            (400, A, I),
        ],
    );
    unknown.icarus_differs = Some((
        "1115 1 1215 0 1415 1",
        "it takes an x or a z condition as false, against §30.4.4.1",
    ));

    let mut negative = case(
        "a negative delay is zero",
        vec![plain(A, &[-4, 6])],
        &steps("10"),
    );
    negative.icarus_differs = Some(("", "a negative rise delay never arrives, against §30.5.1"));

    let mut third = case(
        "a third value while an edge is pending",
        vec![plain(A, &[11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53])],
        &[(0, A, I), (5, A, X)],
    );
    third.icarus_differs = Some((
        "1011 x",
        "it gives the pending edge the new value and keeps its time",
    ));

    // A rise due at 20 and a fall of delay 10: no pulse of 10, a negative one
    // of 1, and one of 15 that passes.
    let unequal = |name| {
        case(
            name,
            vec![plain(A, &[20, 10])],
            &[
                (0, A, I),
                (10, A, O),
                (100, A, I),
                (109, A, O),
                (200, A, I),
                (225, A, O),
            ],
        )
    };
    let mut cancelled = unequal("showcancelled");
    cancelled.mode.show_cancelled = true;
    cancelled.icarus_differs = Some(("1220 1 1235 0", "it ignores showcancelled"));
    let mut detected = unequal("pulsestyle_ondetect and showcancelled");
    detected.mode = PulseMode {
        on_detect: true,
        show_cancelled: true,
    };
    detected.icarus_differs = Some(("1220 1 1235 0", "it ignores both declarations"));

    let limited = |name| {
        let mut case = case(name, vec![plain(A, &[10])], &pulses(&[2, 3, 7, 8]));
        case.pathpulse = Some((3, 8));
        // None of the four pulses is as wide as the delay.
        case.icarus_differs = Some(("", "it ignores PATHPULSE$"));
        case
    };
    let mut on_detect = limited("PATHPULSE$ on detect");
    on_detect.mode.on_detect = true;

    let mut simultaneous = case(
        "sources that change together",
        vec![plain(A, &[6, 9]), plain(B, &[5, 11])],
        &[(0, A, I), (0, B, I)],
    );
    simultaneous.or = true;

    vec![
        all("one delay", &[3]),
        all("two delays", &[11, 13]),
        all("three delays", &[11, 13, 17]),
        all("six delays", &[11, 13, 17, 19, 23, 29]),
        all(
            "twelve delays",
            &[11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53],
        ),
        xor_like("the most recent source", A),
        xor_like("the most recent source, paths reversed", B),
        case("conditions and ifnone", conditional, &conditions),
        case(
            "pulses around the delay",
            vec![plain(A, &[10])],
            &pulses(&[5, 9, 10, 11]),
        ),
        unequal("unequal delays"),
        negative,
        unknown,
        third,
        cancelled,
        detected,
        limited("PATHPULSE$"),
        on_detect,
        simultaneous,
    ]
}

/// What the evaluator has the output of `case` do from [`START`].
fn evaluate(case: &Case) -> Vec<Event> {
    let mut inputs = [Bit::Zero; 4];
    let mut changed = [0; 4];
    let driver = |inputs: &[Bit; 4]| {
        if !case.or {
            inputs[A]
        } else if inputs[A] == Bit::One || inputs[B] == Bit::One {
            Bit::One
        } else {
            Bit::Zero
        }
    };
    let mut current = Bit::Zero;
    let mut pending: Vec<Event> = Vec::new();
    let mut seen = Vec::new();
    let mut next = 0;
    while next < case.stimulus.len() {
        let now = START + case.stimulus[next].0;
        while pending.first().is_some_and(|event| event.time <= now) {
            let event = pending.remove(0);
            current = event.value;
            seen.push(event);
        }
        while let Some(&(at, input, value)) = case.stimulus.get(next) {
            if START + at != now {
                break;
            }
            inputs[input] = value;
            changed[input] = now;
            next += 1;
        }
        let value = driver(&inputs);
        let from = pending.last().map_or(current, |event| event.value);
        if value == from {
            continue;
        }
        let paths: Vec<Path> = case
            .paths
            .iter()
            .map(|decl| Path {
                source: decl.source,
                condition: match decl.when {
                    When::Always => Condition::Unconditional,
                    When::If(input) => Condition::If(inputs[input]),
                    When::Ifnone => Condition::Ifnone,
                },
                changed_at: Some(changed[decl.source]),
                delays: TransitionDelays::new(decl.delays).expect("a legal count"),
                limits: case
                    .pathpulse
                    .map(|(reject, error)| Limits { reject, error }),
            })
            .collect();
        let timing = select(&paths, from, value).expect("an active path");
        pending = schedule(current, &pending, now, value, timing, case.mode);
    }
    seen.extend(pending);
    seen
}

fn module(index: usize, case: &Case) -> String {
    let inputs = INPUTS.join(", ");
    let body = if case.or { "a | b" } else { "a" };
    let mut text =
        format!("module c{index}(input {inputs}, output o);\n  assign o = {body};\n  specify\n");
    if let Some((reject, error)) = case.pathpulse {
        text.push_str(&format!(
            "    specparam PATHPULSE$ = ({reject}, {error});\n"
        ));
    }
    if case.mode.on_detect {
        text.push_str("    pulsestyle_ondetect o;\n");
    }
    if case.mode.show_cancelled {
        text.push_str("    showcancelled o;\n");
    }
    for decl in &case.paths {
        let guard = match decl.when {
            When::Always => String::new(),
            When::If(input) => format!("if ({}) ", INPUTS[input]),
            When::Ifnone => "ifnone ".to_owned(),
        };
        let delays: Vec<String> = decl.delays.iter().map(i64::to_string).collect();
        text.push_str(&format!(
            "    {guard}({} => o) = ({});\n",
            INPUTS[decl.source],
            delays.join(", ")
        ));
    }
    text.push_str("  endspecify\nendmodule\n");
    text
}

/// One testbench that runs every case at once.
fn testbench(table: &[Case]) -> String {
    let mut text = String::from("`timescale 1ns/1ns\n");
    for (index, case) in table.iter().enumerate() {
        text.push_str(&module(index, case));
    }
    text.push_str("module top;\n");
    for (index, case) in table.iter().enumerate() {
        for name in INPUTS {
            text.push_str(&format!("  reg {name}{index};\n"));
        }
        text.push_str(&format!(
            "  wire o{index};\n  c{index} u{index}(a{index}, b{index}, m{index}, n{index}, \
             o{index});\n  initial begin\n    #1;\n"
        ));
        for name in INPUTS {
            text.push_str(&format!("    {name}{index} = 0;\n"));
        }
        let mut now = 1;
        for &(at, input, value) in &case.stimulus {
            let delay = START + at - now;
            now = START + at;
            if delay > 0 {
                text.push_str(&format!("    #{delay};\n"));
            }
            text.push_str(&format!("    {}{index} = 1'b{value};\n", INPUTS[input]));
        }
        text.push_str(&format!(
            "  end\n  always @(o{index}) $display(\"R {index} %0t %b\", $time, o{index});\n"
        ));
    }
    text.push_str("  initial #5000 $finish;\nendmodule\n");
    text
}

/// The changes from [`START`] on that a reference printed for case `index`.
fn printed(stdout: &[u8], index: usize) -> Vec<Event> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter_map(|line| {
            let mut fields = line.strip_prefix("R ")?.split_whitespace();
            let case: usize = fields.next()?.parse().ok()?;
            let time: Time = fields.next()?.parse().ok()?;
            let value = Bit::from_char(fields.next()?.chars().next()?)?;
            (case == index && time >= START).then_some(Event { time, value })
        })
        .collect()
}

fn shown(events: &[Event]) -> String {
    let pairs: Vec<String> = events
        .iter()
        .map(|event| format!("{} {}", event.time, event.value))
        .collect();
    pairs.join(" ")
}

fn run(command: &mut Command) -> Output {
    let out = command.output().expect("run a reference");
    assert!(
        out.status.success(),
        "a reference failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

fn icarus(dir: &FsPath, source: &FsPath, table: &[Case]) -> Vec<String> {
    let program = dir.join("paths.vvp");
    run(Command::new("iverilog")
        .args(["-g2012", "-gspecify", "-o"])
        .arg(&program)
        .arg(source));
    let out = run(Command::new("vvp").arg("-n").arg(&program));
    let mut failures = Vec::new();
    for (index, case) in table.iter().enumerate() {
        let actual = shown(&printed(&out.stdout, index));
        let ours = shown(&evaluate(case));
        let failure = match case.icarus_differs {
            None => (actual != ours).then(|| format!("expected `{ours}`, printed `{actual}`")),
            Some((recorded, why)) => (actual != recorded || actual == ours).then(|| {
                format!(
                    "recorded as differing ({why}): record `{recorded}`, evaluator `{ours}`, \
                     printed `{actual}`"
                )
            }),
        };
        if let Some(failure) = failure {
            failures.push(format!("iverilog `{}`: {failure}", case.name));
        }
    }
    let compared = table.iter().filter(|c| c.icarus_differs.is_none()).count();
    eprintln!(
        "iverilog: {compared} cases agree, {} unsupported",
        table.len() - compared
    );
    failures
}

fn verilator(dir: &FsPath, source: &FsPath, table: &[Case]) -> Vec<String> {
    let objects = dir.join("obj");
    let built = run(Command::new("verilator")
        .args(["--binary", "-j", "2", "--timing", "-Wno-fatal"])
        .arg("--Mdir")
        .arg(&objects)
        .args(["-o", "model"])
        .arg(source)
        .current_dir(dir));
    let out = run(&mut Command::new(objects.join("model")));
    let mut failures = Vec::new();
    if !String::from_utf8_lossy(&built.stderr).contains("SPECIFYIGN") {
        failures.push("verilator no longer says it ignores specify blocks".to_owned());
    }
    for (index, case) in table.iter().enumerate() {
        let changes: Vec<Time> = case.stimulus.iter().map(|s| START + s.0).collect();
        let delayed: Vec<Event> = printed(&out.stdout, index)
            .into_iter()
            .filter(|event| !changes.contains(&event.time))
            .collect();
        if !delayed.is_empty() {
            failures.push(format!(
                "verilator `{}` delayed an output, so compare it: `{}`",
                case.name,
                shown(&delayed)
            ));
        }
    }
    eprintln!(
        "verilator: ignores specify blocks, {} cases unsupported",
        table.len()
    );
    failures
}

#[test]
fn the_evaluator_times_outputs_as_the_references_do() {
    let table = cases();
    // Without a reference, this still runs the evaluator on every case.
    for case in &table {
        evaluate(case);
    }
    let work = Scratch::new("iapyx-path-delay", "differential");
    let source = work.path().join("paths.sv");
    fs::write(&source, testbench(&table)).expect("the source");
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let found = if simulator == "iverilog" {
            icarus(work.path(), &source, &table)
        } else {
            verilator(work.path(), &source, &table)
        };
        failures.extend(found);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
