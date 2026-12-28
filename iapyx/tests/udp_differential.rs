//! Differential test of `iapyx::udp` against Icarus Verilog and Verilator.
//!
//! The fixtures of `udp_common/mod.rs` are each read three ways. The Rust
//! matrix gives every input vector of the combinational fixture and, for
//! each sequential fixture, every single-port transition over `0 1 x z` at
//! every other input vector over `0 1 x z` and every prior state over
//! `0 1 x`, and compares the evaluator with a statement of each table's
//! rules written from the clause. The states no sequence of events
//! reaches are listed by the test and pinned.
//!
//! The same fixtures are then written once more into one testbench a
//! reference builds and runs: every case over `0 1 x` (`z` too for the
//! combinational fixture), each on an instance of its own, set up by a
//! shortest sequence of events that reaches the intended inputs and
//! state, then the one event. The testbench prints the inputs and the
//! output before and after, so a reference that did not reach the
//! intended state is seen to have missed the case rather than compared on
//! another one; those cases are counted per reference.
//!
//! Verilator 5.054 is two-state: an `x` reads `0` there, on an input and
//! on the output, so it exercises the cases over `0 1` alone, whose
//! output is known. It also refuses a
//! sequential table with a level-sensitive row beside an edge-sensitive
//! one (`BLKANDNBLK` under `--binary --timing`), so `dff` and `dominant`
//! are compared with Icarus Verilog alone. `docs/user-defined-primitives.md`
//! records both.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

#[path = "udp_common/mod.rs"]
mod common;
mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::{priority, DFF, LATCH, MUX, NOTIFIER};
use iapyx::design::Udp;
use iapyx::udp::{evaluate, Instance};
use iapyx_value::Bit;
use scratch::Scratch;

/// The values a case moves an input through, and the values every other
/// input takes: with `z`, or over `0 1 x` alone for a testbench.
fn values(with_z: bool) -> Vec<Bit> {
    if with_z {
        Bit::ALL.to_vec()
    } else {
        vec![Bit::Zero, Bit::One, Bit::X]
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

/// Whether a value is `0` or `1`.
fn known(bit: Bit) -> bool {
    bit.is_known()
}

/// The inputs and the output of an instance.
type State = (Vec<Bit>, Bit);

/// What a reference printed for each case: the inputs and the output of
/// each line, in order.
type Printed = BTreeMap<usize, Vec<(Vec<Bit>, Bit)>>;

/// Every vector of `width` values, the first port the outermost.
fn vectors(values: &[Bit], width: usize) -> Vec<Vec<Bit>> {
    let mut vectors = vec![Vec::new()];
    for _ in 0..width {
        vectors = vectors
            .iter()
            .flat_map(|vector| {
                values.iter().map(move |value| {
                    let mut vector = vector.clone();
                    vector.push(*value);
                    vector
                })
            })
            .collect();
    }
    vectors
}

/// A sequence of events on an instance, and the state it reaches.
fn replay(udp: &Udp, path: &[(usize, Bit)]) -> State {
    let mut instance = Instance::new(udp);
    for (port, value) in path {
        instance.event(*port, *value).expect("a table");
    }
    (instance.inputs().to_vec(), instance.output())
}

/// The shortest sequence of events that takes a new instance of `udp` to
/// the inputs `inputs` and the output `state`, over `0 1 x`; `None` when
/// no sequence reaches it.
fn path(udp: &Udp, inputs: &[Bit], state: Bit) -> Option<Vec<(usize, Bit)>> {
    let ports = udp.inputs.len();
    let goal = (inputs.iter().map(|bit| read(*bit)).collect(), read(state));
    let mut seen: HashSet<State> = HashSet::new();
    let mut queue = VecDeque::from([Vec::new()]);
    while let Some(path) = queue.pop_front() {
        let (current, output) = replay(udp, &path);
        let reached = (current.iter().map(|bit| read(*bit)).collect(), read(output));
        if reached == goal {
            return Some(path);
        }
        if !seen.insert(reached.clone()) {
            continue;
        }
        for port in 0..ports {
            for value in [Bit::Zero, Bit::One, Bit::X] {
                let mut next = path.clone();
                next.push((port, value));
                queue.push_back(next);
            }
        }
    }
    None
}

/// One case of a fixture: the inputs and the output before the event, the
/// inputs after it and the output the evaluator gives.
#[derive(Clone, Debug, PartialEq)]
struct Case {
    before: Vec<Bit>,
    state: Bit,
    after: Vec<Bit>,
    output: Bit,
}

impl Case {
    /// The ports the event changes, with the values they take.
    fn changes(&self) -> Vec<(usize, Bit)> {
        self.before
            .iter()
            .zip(&self.after)
            .enumerate()
            .filter(|(_, (before, after))| before != after)
            .map(|(port, (_, after))| (port, *after))
            .collect()
    }
}

/// Every case of `udp` over `values`: all input vectors of a combinational
/// primitive, evaluated from `x`; for a sequential one, every change of
/// one port over `values` at every vector of the other ports over
/// `values` and every prior state over `0 1 x`.
fn cases(udp: &Udp, values: &[Bit]) -> Vec<Case> {
    let ports = udp.inputs.len();
    let mut cases = Vec::new();
    if !udp.sequential {
        for vector in vectors(values, ports) {
            let output = evaluate(udp, &vector, &vector, Bit::X).expect("a table");
            cases.push(Case {
                before: vec![Bit::X; ports],
                state: Bit::X,
                after: vector,
                output,
            });
        }
        return cases;
    }
    for port in 0..ports {
        for others in vectors(values, ports - 1) {
            for before in values {
                let mut inputs = others.clone();
                inputs.insert(port, *before);
                for state in [Bit::Zero, Bit::One, Bit::X] {
                    for after in values {
                        let mut next = inputs.clone();
                        next[port] = *after;
                        let output = evaluate(udp, &inputs, &next, state).expect("a table");
                        cases.push(Case {
                            before: inputs.clone(),
                            state,
                            after: next,
                            output,
                        });
                    }
                }
            }
        }
    }
    cases
}

/// The output each fixture's table gives, written from its rows and the
/// rules of the clause: the first row that matches, a level-sensitive row
/// before an edge-sensitive one, `x` when none matches, `-` holding, and
/// no event changing nothing (IEEE 1364-2005 §8.2 to §8.4, §8.7).
fn clause(fixture: usize, case: &Case) -> Bit {
    let before: Vec<Bit> = case.before.iter().map(|bit| read(*bit)).collect();
    let after: Vec<Bit> = case.after.iter().map(|bit| read(*bit)).collect();
    let state = read(case.state);
    if fixture > 0 && before == after {
        return state;
    }
    match fixture {
        0 => match after[2] {
            Bit::Zero => after[0],
            Bit::One => after[1],
            _ if after[0] == after[1] && known(after[0]) => after[0],
            _ => Bit::X,
        },
        1 => match after[1] {
            Bit::Zero => state,
            Bit::One => after[0],
            _ if after[0] == state && known(after[0]) => after[0],
            _ => Bit::X,
        },
        2 => {
            if after[2] == Bit::One {
                return Bit::Zero;
            }
            if before[0] != after[0] {
                if (before[0], after[0]) == (Bit::Zero, Bit::One) && known(after[1]) {
                    return after[1];
                }
                return if after[2] == Bit::Zero { state } else { Bit::X };
            }
            if after[2] != Bit::Zero || !known(after[0]) {
                Bit::X
            } else {
                state
            }
        }
        3 => {
            if before[2] != after[2] {
                return Bit::X;
            }
            if before[1] != after[1] {
                if (before[1], after[1]) == (Bit::Zero, Bit::One) && known(after[0]) {
                    return after[0];
                }
                return state;
            }
            if known(after[1]) {
                state
            } else {
                Bit::X
            }
        }
        _ => {
            if after[0] == Bit::One && after[1] == Bit::One {
                return Bit::Zero;
            }
            if (before[0], after[0]) == (Bit::Zero, Bit::One) {
                return Bit::One;
            }
            if after[0] == Bit::Zero {
                state
            } else {
                Bit::X
            }
        }
    }
}

/// The texts of the fixtures: the combinational one, then the sequential
/// ones in the order [`clause`] reads them.
fn fixtures() -> Vec<String> {
    vec![
        MUX.to_owned(),
        LATCH.to_owned(),
        DFF.to_owned(),
        NOTIFIER.to_owned(),
        priority(false),
    ]
}

/// The name of the primitive `text` declares.
fn udp_name(text: &str) -> &str {
    text.split_whitespace().nth(1).expect("a primitive")
}

/// The testbench that runs the `cases` of `udp`, each on an instance of
/// its own that `paths` sets up: it prints `R <case> <inputs> <output>`
/// before and after the event of each case.
fn module(udp: &Udp, text: &str, cases: &[Case], paths: &[Option<Vec<(usize, Bit)>>]) -> String {
    let ports = udp.inputs.len();
    let mut source = String::from("`timescale 1ns/1ps\nmodule top;\n");
    for index in 0..cases.len() {
        source.push_str(&format!("  reg i{index}_0"));
        for port in 1..ports {
            source.push_str(&format!(", i{index}_{port}"));
        }
        source.push_str(&format!(
            "; wire q{index};\n  {} u{index} (q{index}",
            udp_name(text)
        ));
        for port in 0..ports {
            source.push_str(&format!(", i{index}_{port}"));
        }
        source.push_str(");\n");
    }
    source.push_str("  initial begin\n");
    for ((index, case), path) in cases.iter().enumerate().zip(paths) {
        let Some(path) = path else { continue };
        let assigned = case
            .changes()
            .iter()
            .map(|(port, value)| format!("i{index}_{port} = 1'b{value}; "))
            .collect::<String>();
        let shown = (0..ports)
            .map(|port| format!("i{index}_{port}"))
            .collect::<Vec<_>>()
            .join(", ");
        let display = format!(
            "    $display(\"R {index} {} %b\", {shown}, q{index});\n",
            "%b".repeat(ports)
        );
        for (port, value) in path {
            source.push_str(&format!("    i{index}_{port} = 1'b{value}; #1;\n"));
        }
        source.push_str(&display);
        source.push_str(&format!("    {assigned}#1;\n"));
        source.push_str(&display);
    }
    source.push_str("    $finish;\n  end\nendmodule\n");
    source.push_str(text);
    source
}

/// What a reference printed for each case, line by line.
fn printed(stdout: &str) -> Printed {
    let bits = |text: &str| {
        text.chars()
            .map(|c| Bit::from_char(c).expect("four-state digits"))
            .collect::<Vec<_>>()
    };
    let mut found = Printed::new();
    for line in stdout.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() != Some("R") {
            continue;
        }
        let index: usize = fields.next().expect("a case").parse().expect("a number");
        let inputs = bits(fields.next().expect("the inputs"));
        let output = bits(fields.next().expect("the output"))[0];
        found.entry(index).or_default().push((inputs, output));
    }
    found
}

/// Builds `source` with `simulator` and runs it: the standard output, or
/// the diagnostics of a build that fails.
fn run(simulator: &str, dir: &Path, source: &str) -> Result<String, String> {
    let file = dir.join("top.v");
    fs::write(&file, source).expect("the source");
    let text = |out: Output| {
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    };
    let mut build = Command::new("iverilog");
    let mut program = Command::new("vvp");
    if simulator == "iverilog" {
        let compiled = dir.join("top.vvp");
        build.args(["-g2012", "-o"]).arg(&compiled).arg(&file);
        program.arg("-n").arg(&compiled);
    } else {
        let objects = dir.join("obj");
        build = Command::new("verilator");
        build
            .args([
                "--binary",
                "--timing",
                "-j",
                "2",
                "-Wno-fatal",
                "-Wno-lint",
                "-Wno-style",
                "--Mdir",
            ])
            .arg(&objects)
            .args(["-o", "model"])
            .arg(&file)
            .current_dir(dir);
        program = Command::new(dir.join("obj").join("model"));
    }
    let built = build.output().expect("run the reference");
    if !built.status.success() {
        return Err(text(built));
    }
    let ran = program.output().expect("run the model");
    if !ran.status.success() {
        return Err(text(ran));
    }
    Ok(String::from_utf8_lossy(&ran.stdout).into_owned())
}

/// The states no sequence of events reaches, for a sequential fixture over
/// `0 1 x`, as the inputs followed by `=` and the state.
fn unreachable(udp: &Udp) -> Vec<String> {
    let mut found = Vec::new();
    for inputs in vectors(&[Bit::Zero, Bit::One, Bit::X], udp.inputs.len()) {
        for state in [Bit::Zero, Bit::One, Bit::X] {
            if path(udp, &inputs, state).is_none() {
                let shown: String = inputs.iter().map(|bit| bit.to_string()).collect();
                found.push(format!("{shown}={state}"));
            }
        }
    }
    found
}

/// The states of each sequential fixture that no sequence of events
/// reaches, read as `d en` for the latch, `clk d rst` for `dff`, `d clk
/// notifier` for `dff_n` and `c d` for `dominant`, each with the output
/// after `=`: the latch holds the value its open row gives and goes to `x`
/// on a row it has none for; the reset of `dff` at 1 forces 0 and at `x`
/// leaves only `x` but for a clock edge that captures a known `d`; the
/// table of `dominant` gives 1 on its clock edge and 0 under `d` at 1.
const UNREACHABLE: [&[&str]; 4] = [
    &[
        "01=1", "01=x", "0x=1", "11=0", "11=x", "1x=0", "x1=0", "x1=1", "xx=0", "xx=1",
    ],
    &[
        "001=1", "001=x", "00x=0", "00x=1", "011=1", "011=x", "01x=0", "01x=1", "0x1=1", "0x1=x",
        "0xx=0", "0xx=1", "101=1", "101=x", "10x=1", "111=1", "111=x", "11x=0", "1x1=1", "1x1=x",
        "1xx=0", "1xx=1", "x01=1", "x01=x", "x0x=0", "x0x=1", "x11=1", "x11=x", "x1x=0", "x1x=1",
        "xx1=1", "xx1=x", "xxx=0",
    ],
    &[],
    &[
        "10=0", "11=1", "11=x", "1x=0", "x0=0", "x0=1", "x1=0", "x1=1", "xx=1",
    ],
];

/// The fixtures' cases over `0 1 x z` agree with the clause, and the
/// states no sequence of events reaches are the ones recorded (IEEE
/// 1364-2005 §8.2 to §8.4). Each table gives the same outputs with its
/// rows reversed, so none leans on which of two rows is written first.
#[test]
fn the_matrix_matches_the_clause() {
    for (fixture, text) in fixtures().iter().enumerate() {
        let udp = common::primitive(text);
        let cases = cases(&udp, &values(true));
        for case in &cases {
            assert_eq!(
                case.output,
                clause(fixture, case),
                "fixture {fixture}: {case:?}"
            );
        }
        let mut reversed = udp.clone();
        let mut entries = reversed.entries.to_vec();
        entries.reverse();
        reversed.entries = entries.into();
        for case in &cases {
            assert_eq!(
                evaluate(&reversed, &case.before, &case.after, case.state),
                Ok(if udp.sequential {
                    case.output
                } else {
                    clause(fixture, case)
                }),
                "fixture {fixture}, rows reversed: {case:?}"
            );
        }
        let count = if udp.sequential {
            udp.inputs.len() * 4_usize.pow(udp.inputs.len() as u32 - 1) * 4 * 3 * 4
        } else {
            4_usize.pow(udp.inputs.len() as u32)
        };
        assert_eq!(cases.len(), count, "fixture {fixture}");
        if udp.sequential {
            let unreachable = unreachable(&udp);
            assert_eq!(unreachable, UNREACHABLE[fixture - 1], "fixture {fixture}");
            eprintln!(
                "{fixture}: {} cases over 0 1 x z, {} of {} states unreached",
                cases.len(),
                unreachable.len(),
                3_usize.pow(udp.inputs.len() as u32 + 1)
            );
        } else {
            eprintln!("{fixture}: {} cases over 0 1 x z", cases.len());
        }
    }
}

/// What a reference did with the cases of one fixture.
struct Reached {
    /// The cases whose intended inputs and state it printed before the event, and agreed on the output.
    agreed: usize,
    /// The cases whose intended inputs and state it did not print: `(case, what it printed)`.
    missed: Vec<(usize, Vec<Bit>, Bit)>,
    /// The cases it reached and gave another output: `(case, expected, printed)`.
    differed: Vec<(usize, Bit, Bit)>,
}

/// Compares what a reference printed for the `exercised` cases of `cases`
/// with the evaluator. A case is observed when it printed one line before
/// its event and one after. A sequential one is reached when the inputs
/// and the output before and the inputs after are the intended ones; a
/// combinational one when the inputs after are, as its output is a
/// function of them alone.
fn compare(
    sequential: bool,
    cases: &[Case],
    paths: &[Option<Vec<(usize, Bit)>>],
    exercised: &[bool],
    printed: &Printed,
) -> Reached {
    let mut reached = Reached {
        agreed: 0,
        missed: Vec::new(),
        differed: Vec::new(),
    };
    for (index, case) in cases.iter().enumerate() {
        if paths[index].is_none() {
            assert!(
                !printed.contains_key(&index),
                "case {index} was not written and {printed:?} printed it"
            );
            continue;
        }
        if !exercised[index] {
            continue;
        }
        let Some([(before, state), (after, output)]) = printed.get(&index).map(Vec::as_slice)
        else {
            reached
                .missed
                .push((index, case.before.clone(), case.state));
            continue;
        };
        let reached_now = *after == case.after
            && (!sequential || (*before == case.before && *state == case.state));
        if !reached_now {
            reached.missed.push((index, before.clone(), *state));
        } else if *output != case.output {
            reached.differed.push((index, case.output, *output));
        } else {
            reached.agreed += 1;
        }
    }
    reached
}

/// A transition is credited only when it is observed: one missing its line
/// after the event, and one whose inputs were not driven, are both missed.
#[test]
fn a_missing_sample_or_drive_is_not_agreement() {
    let cases = [Case {
        before: vec![Bit::Zero, Bit::Zero],
        state: Bit::Zero,
        after: vec![Bit::One, Bit::Zero],
        output: Bit::Zero,
    }];
    for (stdout, agreed) in [
        ("R 0 00 0\nR 0 10 0\n", 1),
        ("R 0 00 0\n", 0),
        ("R 0 00 0\nR 0 00 0\n", 0),
        ("R 0 00 0\nR 0 10 0\nR 0 10 0\n", 0),
    ] {
        for sequential in [true, false] {
            let paths = [Some(Vec::new())];
            let reached = compare(sequential, &cases, &paths, &[true], &printed(stdout));
            assert_eq!(
                (reached.agreed, reached.missed.len()),
                (agreed, 1 - agreed),
                "{stdout:?}, sequential = {sequential}"
            );
        }
    }
}

/// The cases each reference exercised on 2026-12-28, by fixture: Icarus
/// Verilog 13.0 every case a sequence of events reaches, `z` on the
/// inputs of the combinational fixture included; Verilator 5.054 the cases
/// over `0 1` whose output is known, and no case of the two tables it
/// refuses.
const ICARUS: [usize; 5] = [64, 102, 432, 729, 108];
const VERILATOR: [Option<usize>; 5] = [Some(8), Some(24), None, Some(80), None];

/// Every case a reference can reach, it gives the evaluator's output: the
/// combinational fixture with `z` on its inputs too, and the sequential
/// ones over `0 1 x`, each set up by the shortest sequence of events that
/// reaches its inputs and state. Icarus Verilog reaches every case whose
/// state a sequence reaches. Verilator is two-state, so it exercises the
/// cases over `0 1` whose output is known, all of them, and refuses the
/// two tables that mix a level-sensitive row with an edge-sensitive one.
#[test]
fn the_references_agree_on_every_case_they_reach() {
    let work = Scratch::new("iapyx-udp", "differential");
    for (name, _, version) in differential_common::references() {
        for (fixture, text) in fixtures().iter().enumerate() {
            let udp = common::primitive(text);
            let cases = cases(&udp, &values(!udp.sequential));
            let paths: Vec<Option<Vec<(usize, Bit)>>> = cases
                .iter()
                .map(|case| {
                    if udp.sequential {
                        path(&udp, &case.before, case.state)
                    } else {
                        Some(Vec::new())
                    }
                })
                .collect();
            let source = module(&udp, text, &cases, &paths);
            let dir = work.path().join(format!("{name}-{fixture}"));
            fs::create_dir_all(&dir).expect("a fresh directory");
            let stdout = match run(name, &dir, &source) {
                Ok(stdout) => stdout,
                Err(error) => {
                    assert!(
                        name == "verilator"
                            && matches!(fixture, 2 | 4)
                            && error.contains("BLKANDNBLK"),
                        "{name} {version} did not build fixture {fixture}:\n{}",
                        error.lines().take(20).collect::<Vec<_>>().join("\n")
                    );
                    let diagnostic = error
                        .lines()
                        .find(|line| line.contains("BLKANDNBLK"))
                        .unwrap_or_default()
                        .trim_start()
                        .to_owned();
                    eprintln!("{name} {version}, fixture {fixture}: not built, {diagnostic}");
                    continue;
                }
            };
            let known = |bits: &[Bit]| bits.iter().all(|bit| bit.is_known());
            let exercised: Vec<bool> = cases
                .iter()
                .zip(&paths)
                .map(|(case, path)| {
                    path.is_some()
                        && (name == "iverilog"
                            || (known(&case.after)
                                && case.output.is_known()
                                && (!udp.sequential
                                    || (known(&case.before) && case.state.is_known()))))
                })
                .collect();
            let reached = compare(
                udp.sequential,
                &cases,
                &paths,
                &exercised,
                &printed(&stdout),
            );
            let exercised_cases = exercised.iter().filter(|exercised| **exercised).count();
            eprintln!(
                "{name} {version}, fixture {fixture}: {exercised_cases} of {} cases exercised, {} agreed, {} missed, {} differed",
                cases.len(),
                reached.agreed,
                reached.missed.len(),
                reached.differed.len()
            );
            for (index, before, state) in &reached.missed {
                eprintln!("  missed {index}: printed {before:?} {state}");
            }
            for (index, expected, printed) in &reached.differed {
                eprintln!("  differed {index}: expected {expected}, printed {printed}");
            }
            assert!(
                reached.missed.is_empty(),
                "{name} {version}, fixture {fixture}: {:?}",
                reached.missed
            );
            assert!(
                reached.differed.is_empty(),
                "{name} {version}, fixture {fixture}"
            );
            assert_eq!(
                reached.agreed, exercised_cases,
                "{name} {version}, fixture {fixture}"
            );
            let recorded = if name == "iverilog" {
                Some(ICARUS[fixture])
            } else {
                VERILATOR[fixture]
            };
            assert_eq!(
                Some(exercised_cases),
                recorded,
                "{name} {version}, fixture {fixture}: the cases exercised"
            );
        }
    }
}
