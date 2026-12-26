//! Differential test of `iapyx::memfile` against Icarus Verilog and Verilator.
//!
//! The case table is written as one testbench. Each case preloads its memory
//! with a pattern, loads the file, prints every word and writes the memory
//! back with `$writememh` or `$writememb`. What a reference prints is
//! compared word for word with what the reader writes into the same pattern,
//! the words the file does not reach included, and what it writes back with
//! the writer's text.
//!
//! Verilator holds two states in every element, so its expected words are
//! the reader's with `x` and `z` read as 0. A case the table says makes
//! Verilator load something else is accepted under that reason alone, and a
//! reason no case needs fails the test. A case the table says ends Verilator's
//! run is left out of the testbench and run alone, where the run has to fail.
//!
//! A range declared `[N:0]` with no address in the call loads from address 0
//! upwards, as IEEE 1364-2005 §17.2.1 decides. Reversed, the cases of a
//! descending range here fail against both references.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

#[path = "memfile_differential/cases.rs"]
mod cases;
mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cases::{cases, Case};
use iapyx_value::Vec4;
use scratch::Scratch;

/// The testbench that runs `indices` of `table`: one memory a case, each
/// loaded, printed and written back. With `one`, a `+case=N` plus argument
/// picks the one case to run, so that a run one case ends takes none of the
/// others with it.
fn module(table: &[Case], indices: &[usize], dir: &Path, one: bool) -> String {
    let mut source = String::from("`timescale 1ns/1ps\nmodule top;\n");
    for &index in indices {
        source.push_str(&table[index].declaration(&format!("m{index}")));
        source.push('\n');
    }
    if one {
        source.push_str("  integer c;\n");
    }
    source.push_str("  initial begin\n");
    if one {
        source.push_str(
            "    if (!$value$plusargs(\"case=%d\", c)) begin $display(\"no case\"); $finish; end\n",
        );
        source.push_str("    case (c)\n");
        for &index in indices {
            source.push_str(&format!("      {index}: begin\n"));
            source.push_str(&table[index].body(index, &format!("m{index}"), dir, "        "));
            source.push_str("      end\n");
        }
        source.push_str("    endcase\n");
    } else {
        for &index in indices {
            source.push_str(&table[index].body(index, &format!("m{index}"), dir, "    "));
        }
    }
    source.push_str("    $finish;\n  end\nendmodule\n");
    source
}

fn output(command: &mut Command) -> Output {
    command.output().expect("run a reference")
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A reference built to run `source`: the program to run.
fn build(simulator: &str, dir: &Path, stem: &str, source: &str) -> PathBuf {
    let file = dir.join(format!("{stem}.sv"));
    fs::write(&file, source).expect("the source");
    if simulator == "iverilog" {
        let program = dir.join(format!("{stem}.vvp"));
        let compiled = output(
            Command::new("iverilog")
                .arg("-g2012")
                .arg("-o")
                .arg(&program)
                .arg(&file),
        );
        assert!(
            compiled.status.success(),
            "iverilog failed:\n{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        program
    } else {
        let objects = dir.join(format!("obj_{stem}"));
        let built = output(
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
        assert!(
            built.status.success(),
            "verilator failed:\n{}",
            text(&built)
        );
        objects.join("model")
    }
}

/// Runs `program`, with a `+case=N` argument for one case of a testbench
/// built to run one case at a time.
fn run(simulator: &str, program: &Path, dir: &Path, case: Option<usize>) -> Output {
    let mut command = if simulator == "iverilog" {
        let mut command = Command::new("vvp");
        command.arg("-n").arg(program);
        command
    } else {
        let mut command = Command::new(program);
        command.current_dir(dir);
        command
    };
    if let Some(case) = case {
        command.arg(format!("+case={case}"));
    }
    output(&mut command)
}

/// What a reference printed: the word at each address of each case.
fn printed(stdout: &[u8]) -> BTreeMap<(usize, i64), Vec4> {
    let mut found = BTreeMap::new();
    for line in String::from_utf8_lossy(stdout).lines() {
        let mut fields = line.split_whitespace();
        if fields.next() != Some("R") {
            continue;
        }
        let case: usize = fields.next().expect("a case").parse().expect("a number");
        let address: i64 = fields
            .next()
            .expect("an address")
            .parse()
            .expect("a number");
        let bits = fields.next().expect("the bits of a word");
        found.insert(
            (case, address),
            Vec4::parse(bits).expect("four-state digits"),
        );
    }
    found
}

/// The file a reference wrote, its comment lines dropped: Icarus Verilog
/// opens the file with the address of its first word as a comment.
fn written(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    Some(
        text.lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .map(|line| line.trim_end().to_owned())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[test]
fn the_reader_loads_what_the_references_load() {
    let table = cases();
    let work = Scratch::new("iapyx-memfile", "differential");
    let dir = work.path().to_path_buf();
    for (index, case) in table.iter().enumerate() {
        fs::write(case.file(&dir, index), &case.text).expect("the memory file");
    }
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let stops = |index: usize| table[index].stops.is_some_and(|(s, _)| s == simulator);
        let runs: Vec<usize> = (0..table.len()).filter(|&index| !stops(index)).collect();
        let halted: Vec<usize> = (0..table.len()).filter(|&index| stops(index)).collect();
        let program = build(simulator, &dir, "runs", &module(&table, &runs, &dir, false));
        let out = run(simulator, &program, &dir, None);
        assert!(
            out.status.success(),
            "{simulator} stopped in the testbench, on a case the table says it runs:\n{}",
            text(&out)
        );
        let found = printed(&out.stdout);
        let mut used: BTreeSet<&'static str> = BTreeSet::new();
        let (mut compared, mut differed) = (0, 0);
        for &index in &runs {
            let case = &table[index];
            let low = case.addresses().0;
            let (ours, _) = case.loaded(&case.memory(simulator));
            let mut difference = Vec::new();
            for (offset, value) in ours.iter().enumerate() {
                let address = low + offset as i64;
                match found.get(&(index, address)) {
                    None => failures.push(format!(
                        "{simulator} case {index} `{}` prints nothing for the address {address}",
                        case.name
                    )),
                    Some(theirs) if theirs == value => compared += 1,
                    Some(theirs) => {
                        difference.push(format!("{address}: iapyx {value}, {simulator} {theirs}"))
                    }
                }
            }
            let expected = case.written(&ours);
            match written(&case.output(&dir, index)) {
                Some(back) if back == expected => {}
                Some(back) => difference.push(format!(
                    "written back: iapyx {expected:?}, {simulator} {back:?}"
                )),
                None => difference.push(format!("{simulator} wrote the memory to no file")),
            }
            if difference.is_empty() {
                continue;
            }
            match case.differs.filter(|(s, _)| *s == simulator) {
                Some((_, why)) => {
                    used.insert(why);
                    differed += 1;
                    eprintln!("{simulator} case {index} `{}` differs: {why}", case.name);
                }
                None => failures.push(format!(
                    "{simulator} case {index} `{}`: {}",
                    case.name,
                    difference.join("; ")
                )),
            }
        }
        let reasons: BTreeSet<&'static str> = table
            .iter()
            .filter_map(|case| case.differs)
            .filter(|(s, _)| *s == simulator)
            .map(|(_, why)| why)
            .collect();
        for stale in reasons.difference(&used) {
            failures.push(format!("{simulator}: no case needs the record of {stale}"));
        }
        if !halted.is_empty() {
            let bench = build(
                simulator,
                &dir,
                "halts",
                &module(&table, &halted, &dir, true),
            );
            for &index in &halted {
                let out = run(simulator, &bench, &dir, Some(index));
                let why = table[index].stops.expect("a stopping case").1;
                if out.status.success() {
                    failures.push(format!(
                        "{simulator} ran case {index} `{}` to its end, though the table says \
                         it stops the run on {why}",
                        table[index].name
                    ));
                }
            }
        }
        eprintln!(
            "{simulator}: {} cases run, {compared} words the same, {differed} cases under {} \
             records, {} cases stop the run",
            runs.len(),
            used.len(),
            halted.len()
        );
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
