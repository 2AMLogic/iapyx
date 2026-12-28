//! Differential test of `iapyx::scan` against Icarus Verilog and Verilator.
//!
//! The case table is written as one module: each case calls `$sscanf`, or
//! `$fscanf` on a file holding its input, with destinations set to a known
//! pattern first, and prints what the call returned, the position of the
//! file after it and every destination. The scanner reads the same input and
//! format into destinations of the same types, and what it assigns, what it
//! returns and where it stops are compared with what each reference prints.
//! A destination that keeps its pattern shows that nothing was written to it.
//!
//! Verilator holds two states in every variable, so its expected values are
//! the scanner's with `x` and `z` read as 0. Where a reference differs from
//! iapyx, the case records what it reads. A case a reference cannot build, or
//! that stops its run, is left out of that reference's module.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

#[path = "scan_differential/cases.rs"]
mod cases;
mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

use cases::{cases, Case, Dest, Expected, Init, Kind};
use iapyx::format::{Context, TimeFormat};
use iapyx::scan::{read, Destination, Value};
use iapyx_value::{Bit, Sign, Vec4};
use scratch::Scratch;

/// What a destination holds at one point of a case.
#[derive(Clone, Debug, PartialEq)]
enum Held {
    Bits(Vec4),
    Real(f64),
}

/// One read of a case, as iapyx makes it: what the call returns, where the
/// file cursor stands after it (`None` for `$sscanf`) and what every
/// destination holds then.
#[derive(Debug, PartialEq)]
struct Step {
    returns: Option<usize>,
    position: Option<usize>,
    held: Vec<Held>,
}

fn destination(dest: &Dest) -> Destination {
    match dest.kind {
        Kind::Int {
            width,
            sign,
            two_state,
        } => Destination::Integral {
            width,
            sign,
            two_state,
        },
        Kind::Real => Destination::Real,
    }
}

fn held(init: &Init) -> Held {
    match init {
        Init::Bits(bits) => Held::Bits(bits.clone()),
        Init::Real(value) => Held::Real(*value),
    }
}

/// The reads of a case as iapyx makes them.
fn ours(case: &Case) -> Vec<Step> {
    let time_format = case
        .time_format
        .as_ref()
        .map(|&(units, precision, suffix, _)| TimeFormat {
            units,
            precision,
            suffix: suffix.as_bytes().to_vec(),
            min_width: 0,
        });
    let context = Context {
        time_unit: -9,
        time_precision: -12,
        time_format: time_format.as_ref(),
        ..Context::default()
    };
    let mut held: Vec<Held> = case.destinations.iter().map(|d| held(&d.init)).collect();
    let input = unescape(case.input);
    let mut cursor = 0;
    let mut steps = Vec::new();
    for read_spec in &case.reads {
        let destinations: Vec<Destination> = read_spec
            .dests
            .iter()
            .map(|&index| destination(&case.destinations[index]))
            .collect();
        let rest = if case.file {
            &input[cursor..]
        } else {
            &input[..]
        };
        let out = read(rest, &unescape(read_spec.format), &destinations, &context);
        for (index, value) in &out.assignments {
            held[read_spec.dests[*index]] = match value {
                Value::Bits(bits) => Held::Bits(bits.clone()),
                Value::Real(value) => Held::Real(*value),
                Value::Str(_) => panic!("no destination of a case is a string"),
            };
        }
        cursor += out.consumed;
        steps.push(Step {
            returns: out.count,
            position: case.file.then_some(cursor),
            held: held.clone(),
        });
    }
    steps
}

/// A case's input or format as the body of a Verilog string literal: a
/// backslash, a quote and the control characters are written with their
/// escapes, as the source of a testbench writes them.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

/// The bytes a Verilog string literal of that body holds.
fn unescape(text: &str) -> Vec<u8> {
    let source = format!("\"{}\"", escape(text));
    iapyx_syntax::string::unescape(&source).bytes
}

/// What a reference should print: the scanner's values with two states only
/// for Verilator, and what a case records for a reference that parts.
fn expected(case: &Case, simulator: &str) -> Vec<Step> {
    let mut steps = ours(case);
    if simulator == "verilator" {
        for step in &mut steps {
            for value in &mut step.held {
                if let Held::Bits(bits) = value {
                    *bits = two_state(bits);
                }
            }
        }
    }
    if let Some(differs) = case.differs.as_ref().filter(|d| d.simulator == simulator) {
        let kept: Vec<Held> = case.destinations.iter().map(|d| held(&d.init)).collect();
        let last = steps.last_mut().expect("a case has a read");
        if let Some(returns) = differs.returns {
            last.returns = usize::try_from(returns).ok();
        }
        for (dest, (value, expected)) in last.held.iter_mut().zip(&differs.values).enumerate() {
            match expected {
                Expected::Bits(bits) => {
                    *value = Held::Bits(Vec4::parse(bits).expect("four-state digits"))
                }
                Expected::Real(real) => *value = Held::Real(*real),
                Expected::Same => {}
                Expected::Kept => *value = kept[dest].clone(),
            }
        }
    }
    steps
}

/// A value as Verilator holds it: `x` and `z` read as 0.
fn two_state(bits: &Vec4) -> Vec4 {
    let mut value = Vec4::zero(bits.width());
    for index in 0..bits.width() {
        value.set_bit(
            index,
            match bits.bit(index) {
                Bit::One => Bit::One,
                _ => Bit::Zero,
            },
        );
    }
    value
}

fn variable(case: usize, dest: usize) -> String {
    format!("c{case}_{dest}")
}

fn declaration(kind: &Kind, name: &str) -> String {
    let Kind::Int {
        width,
        sign,
        two_state,
    } = kind
    else {
        return format!("  real {name};\n");
    };
    if *width == 32 && *sign == Sign::Signed && !*two_state {
        return format!("  integer {name};\n");
    }
    let (base, signed) = match (*two_state, *sign == Sign::Signed) {
        (true, _) => ("bit", ""),
        (false, true) => ("reg", " signed"),
        (false, false) => ("reg", ""),
    };
    format!("  {base}{signed} [{}:0] {name};\n", width - 1)
}

fn initial(init: &Init, name: &str) -> String {
    match init {
        Init::Bits(bits) => format!(
            "{name} = {}'h{:x};",
            bits.width(),
            bits.to_u128().unwrap_or(0)
        ),
        Init::Real(value) => format!("{name} = {value};"),
    }
}

/// The statement that prints a read of a case.
fn display(index: usize, case: &Case) -> String {
    let formats: Vec<&str> = case
        .destinations
        .iter()
        .map(|d| match d.kind {
            Kind::Real => "%f",
            Kind::Int { .. } => "%b",
        })
        .collect();
    let names: Vec<String> = (0..case.destinations.len())
        .map(|dest| format!(", {}", variable(index, dest)))
        .collect();
    format!(
        "$display(\"R {index} %0d %0d {}\", r, pos{});\n",
        formats.join(" "),
        names.join("")
    )
}

fn body(index: usize, case: &Case, simulator: &str) -> String {
    let mut source = String::new();
    let reset = |source: &mut String, dests: &[usize]| {
        for &dest in dests {
            let name = variable(index, dest);
            source.push_str("    ");
            source.push_str(&initial(&case.destinations[dest].init, &name));
            source.push('\n');
        }
    };
    let dummy = simulator == "iverilog" && case.dummy;
    if case.file {
        source.push_str(&format!(
            "    fd = $fopen(\"in{index}.txt\", \"w\"); $fwrite(fd, \"{}\"); $fclose(fd);\n",
            escape(case.input)
        ));
        source.push_str(&format!("    fd = $fopen(\"in{index}.txt\", \"r\");\n"));
    }
    for (number, read_spec) in case.reads.iter().enumerate() {
        let mut arguments: Vec<String> = read_spec
            .dests
            .iter()
            .map(|&dest| variable(index, dest))
            .collect();
        if dummy {
            arguments.push(variable(index, 0));
        }
        let dests: Vec<usize> = if number == 0 {
            (0..case.destinations.len()).collect()
        } else {
            read_spec.dests.clone()
        };
        reset(&mut source, &dests);
        if case.file {
            source.push_str(&format!(
                "    r = $fscanf(fd, \"{}\", {}); pos = $ftell(fd);\n",
                escape(read_spec.format),
                arguments.join(", ")
            ));
        } else {
            source.push_str(&format!(
                "    r = $sscanf(\"{}\", \"{}\", {}); pos = -1;\n",
                escape(case.input),
                escape(read_spec.format),
                arguments.join(", ")
            ));
        }
        source.push_str("    ");
        source.push_str(&display(index, case));
    }
    if case.file {
        source.push_str("    $fclose(fd);\n");
    }
    source
}

/// The module that runs the cases a reference can run.
fn module(table: &[Case], built: &BTreeSet<usize>, simulator: &str) -> String {
    let mut source = String::from("`timescale 1ns/1ps\nmodule top;\n");
    source.push_str("  integer fd, r, pos;\n");
    for &index in built.iter() {
        for (dest, destination) in table[index].destinations.iter().enumerate() {
            source.push_str(&declaration(&destination.kind, &variable(index, dest)));
        }
    }
    source.push_str("  initial begin\n");
    let mut state = None;
    for &index in built.iter() {
        let case = &table[index];
        if case.time_format != state {
            state = case.time_format;
            if let Some((units, precision, suffix, width)) = state {
                source.push_str(&format!(
                    "    $timeformat({units}, {precision}, \"{suffix}\", {width});\n"
                ));
            }
        }
        source.push_str(&body(index, case, simulator));
    }
    source.push_str("    $finish;\n  end\nendmodule\n");
    source
}

fn output(command: &mut Command) -> Vec<u8> {
    let out = command.output().expect("run a reference");
    assert!(
        out.status.success(),
        "{command:?} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out.stdout
}

fn run(simulator: &str, dir: &Path, source: &str) -> Vec<u8> {
    let file = dir.join(format!("{simulator}.sv"));
    fs::write(&file, source).expect("the source");
    if simulator == "iverilog" {
        let program = dir.join("cases.vvp");
        output(
            Command::new("iverilog")
                .arg("-g2012")
                .arg("-o")
                .arg(&program)
                .arg(&file),
        );
        output(Command::new("vvp").arg("-n").arg(&program).current_dir(dir))
    } else {
        let objects = dir.join("obj");
        output(
            Command::new("verilator")
                .args([
                    "--binary",
                    "-j",
                    "2",
                    "-Wno-fatal",
                    "-Wno-lint",
                    "-Wno-style",
                ])
                .arg("--Mdir")
                .arg(&objects)
                .args(["-o", "model"])
                .arg(&file)
                .current_dir(dir),
        );
        output(Command::new(objects.join("model")).current_dir(dir))
    }
}

/// What a reference printed: for each case, a line a read, in order.
fn printed(stdout: &[u8]) -> Vec<Vec<Vec<String>>> {
    let mut lines: Vec<Vec<Vec<String>>> = Vec::new();
    for line in String::from_utf8_lossy(stdout).lines() {
        let mut fields = line.split_whitespace();
        if fields.next() != Some("R") {
            continue;
        }
        let index: usize = fields.next().expect("a case").parse().expect("a number");
        let fields: Vec<String> = fields.map(str::to_owned).collect();
        while lines.len() <= index {
            lines.push(Vec::new());
        }
        lines[index].push(fields);
    }
    lines
}

fn check(simulator: &str, table: &[Case], built: &BTreeSet<usize>, stdout: &[u8]) -> Vec<String> {
    let lines = printed(stdout);
    let mut failures = Vec::new();
    let mut compared = 0;
    for &index in built.iter() {
        let case = &table[index];
        let expected = expected(case, simulator);
        let Some(found) = lines.get(index).filter(|found| !found.is_empty()) else {
            failures.push(format!(
                "{simulator} case {index} `{}`: nothing printed",
                case.name
            ));
            continue;
        };
        if found.len() != expected.len() {
            failures.push(format!(
                "{simulator} case {index} `{}`: {} lines printed, {} expected",
                case.name,
                found.len(),
                expected.len()
            ));
            continue;
        }
        for (step, fields) in expected.iter().zip(found) {
            let mut problems = Vec::new();
            let returns = match fields.first().map(String::as_str) {
                Some("-1") => None,
                Some(text) => Some(text.parse::<usize>().expect("a count")),
                None => panic!("no return value in `{fields:?}`"),
            };
            if returns != step.returns {
                problems.push(format!("returns {returns:?}, expected {:?}", step.returns));
            }
            if let Some(position) = step.position {
                let found: usize = fields[1].parse().expect("a position");
                if found != position {
                    problems.push(format!("position {found}, expected {position}"));
                }
            }
            for (dest, (held, text)) in step.held.iter().zip(&fields[2..]).enumerate() {
                let same = match held {
                    Held::Bits(bits) => Vec4::parse(text).is_ok_and(|found| &found == bits),
                    Held::Real(value) => text.parse::<f64>().is_ok_and(|found| &found == value),
                };
                if !same {
                    problems.push(format!("destination {dest} is {text}, expected {held:?}"));
                }
            }
            if problems.is_empty() {
                compared += 1;
            } else {
                failures.push(format!(
                    "{simulator} case {index} `{}`: {}",
                    case.name,
                    problems.join("; ")
                ));
            }
        }
    }
    failures.extend(
        lines
            .iter()
            .enumerate()
            .filter(|(index, found)| !found.is_empty() && !built.contains(index))
            .map(|(index, _)| format!("{simulator} case {index} printed but not built")),
    );
    eprintln!(
        "{simulator}: {} cases built, {compared} reads the same",
        built.len()
    );
    failures
}

#[test]
fn the_scanner_reads_what_the_references_read() {
    let table = cases();
    let work = Scratch::new("iapyx-scan", "differential");
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let built: BTreeSet<usize> = (0..table.len())
            .filter(|&index| {
                !table[index]
                    .skips
                    .iter()
                    .any(|(skipped, _)| *skipped == simulator)
            })
            .collect();
        let dir = work.path().join(simulator);
        fs::create_dir(&dir).expect("a directory for the reference");
        let stdout = run(simulator, &dir, &module(&table, &built, simulator));
        failures.extend(check(simulator, &table, &built, &stdout));
    }
    // Every record excuses a case that does differ, for its reference alone.
    let table = cases();
    for (index, case) in table.iter().enumerate() {
        let Some(differs) = &case.differs else {
            continue;
        };
        let plain = ours(case);
        let with_record = expected(case, differs.simulator);
        if plain == with_record {
            failures.push(format!(
                "case {index} `{}`: no difference needs the record of {}",
                case.name, differs.reason
            ));
        }
        if case
            .skips
            .iter()
            .any(|(skipped, _)| *skipped == differs.simulator)
        {
            failures.push(format!(
                "case {index} `{}`: records what {} reads and skips it",
                case.name, differs.simulator
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
