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
//! the reader's with `x` and `z` read as 0. Where a reference differs from
//! iapyx, the case records both expected words at each affected address. A
//! case that stops Verilator runs alone and must exit with a failure.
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

use std::collections::BTreeMap;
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
fn module(table: &[Case], indices: &[usize], inputs: &Path, one: bool) -> String {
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
            source.push_str(&table[index].body(index, &format!("m{index}"), inputs, "        "));
            source.push_str("      end\n");
        }
        source.push_str("    endcase\n");
    } else {
        for &index in indices {
            source.push_str(&table[index].body(index, &format!("m{index}"), inputs, "    "));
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
        Command::new(program)
    };
    command.current_dir(dir);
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

/// Write-back paths in the testbench are relative to this fresh directory.
fn simulator_dir(root: &Path, simulator: &str) -> PathBuf {
    let dir = root.join(simulator);
    fs::create_dir(&dir).expect("a fresh simulator directory");
    dir
}

fn compare_case(
    simulator: &str,
    dir: &Path,
    index: usize,
    case: &Case,
    found: &BTreeMap<(usize, i64), Vec4>,
) -> Vec<String> {
    let mut failures = Vec::new();
    let words = case.expected_words(simulator);
    let (low, high) = case.addresses();
    for (address, expected) in (low..=high).zip(&words) {
        match found.get(&(index, address)) {
            Some(actual) if actual == expected => {}
            Some(actual) => failures.push(format!(
                "address {address}: expected {expected}, printed {actual}"
            )),
            None => failures.push(format!("no word printed for address {address}")),
        }
    }

    let path = dir.join(Case::output(index));
    match fs::read_to_string(&path) {
        Ok(text) => {
            // Icarus adds address comments. Keep every byte of the word lines.
            let actual = if simulator == "iverilog" {
                text.split_inclusive('\n')
                    .filter(|line| !line.starts_with("//"))
                    .collect()
            } else {
                text
            };
            let expected = case.written(&words);
            if actual != expected {
                failures.push(format!(
                    "write-back: expected {expected:?}, read {actual:?}"
                ));
            }
        }
        Err(error) => failures.push(format!("could not read {}: {error}", path.display())),
    }
    failures
}

#[test]
fn the_reader_loads_what_the_references_load() {
    let table = cases();
    let work = Scratch::new("iapyx-memfile", "differential");
    let inputs = work.path();
    for (index, case) in table.iter().enumerate() {
        fs::write(case.file(inputs, index), &case.text).expect("the memory file");
    }
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let dir = simulator_dir(work.path(), simulator);
        let stops = |index: usize| table[index].stops.is_some_and(|(s, _)| s == simulator);
        let runs: Vec<usize> = (0..table.len()).filter(|&index| !stops(index)).collect();
        let halted: Vec<usize> = (0..table.len()).filter(|&index| stops(index)).collect();
        let program = build(
            simulator,
            &dir,
            "runs",
            &module(&table, &runs, inputs, false),
        );
        let out = run(simulator, &program, &dir, None);
        assert!(
            out.status.success(),
            "{simulator} stopped in the testbench, on a case the table says it runs:\n{}",
            text(&out)
        );
        let found = printed(&out.stdout);
        for &index in &runs {
            let case = &table[index];
            for error in compare_case(simulator, &dir, index, case, &found) {
                failures.push(format!("{simulator} case {index} `{}`: {error}", case.name));
            }
        }
        if !halted.is_empty() {
            let bench = build(
                simulator,
                &dir,
                "halts",
                &module(&table, &halted, inputs, true),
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
            "{simulator}: {} cases compared, {} cases stop the run",
            runs.len(),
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

#[test]
fn each_simulator_must_write_its_own_file() {
    let case = cases::hex("four words", "11 22 33 44");
    let work = Scratch::new("iapyx-memfile", "missing-writeback");
    let icarus = simulator_dir(work.path(), "iverilog");
    let found = printed(b"R 0 0 00010001\nR 0 1 00100010\nR 0 2 00110011\nR 0 3 01000100\n");
    fs::write(
        icarus.join(Case::output(0)),
        "// 0x00000000\n11\n22\n33\n44\n",
    )
    .unwrap();
    assert!(compare_case("iverilog", &icarus, 0, &case, &found).is_empty());

    let verilator = simulator_dir(work.path(), "verilator");
    let errors = compare_case("verilator", &verilator, 0, &case, &found);
    assert!(
        matches!(&errors[..], [error] if error.contains("out0.dat")),
        "{errors:?}"
    );
}

#[test]
fn a_recorded_difference_checks_printed_words_and_writeback_independently() {
    let case = cases::outside_call_range();
    let work = Scratch::new("iapyx-memfile", "recorded-difference");
    let dir = work.path();
    let path = dir.join(Case::output(0));
    // Verilator writes 11 and 22 at addresses 0 and 3. 1 and 2 keep their preloads.
    let mut found = printed(b"R 0 0 00010001\nR 0 1 01011011\nR 0 2 01011000\nR 0 3 00100010\n");
    fs::write(&path, "11\n5b\n58\n22\n").unwrap();
    assert!(compare_case("verilator", dir, 0, &case, &found).is_empty());

    fs::write(&path, "11\nde\n58\n22\n").unwrap();
    let errors = compare_case("verilator", dir, 0, &case, &found);
    assert!(
        matches!(&errors[..], [error] if error.contains("write-back")),
        "{errors:?}"
    );

    fs::write(&path, "11\n5b\n58\n22\n").unwrap();
    for address in [0, 1] {
        let original = found
            .insert((0, address), Vec4::from_u128(8, 0xde))
            .unwrap();
        let errors = compare_case("verilator", dir, 0, &case, &found);
        assert!(
            matches!(&errors[..], [error] if error.contains(&format!("address {address}"))),
            "{errors:?}"
        );
        found.insert((0, address), original);
    }
}
