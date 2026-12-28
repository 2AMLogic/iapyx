//! Differential test of `iapyx::files` against Icarus Verilog and Verilator.
//!
//! The case table is written as one module, in which each case opens its own
//! files and prints what its calls return. The same calls are made on a
//! [`FileTable`](iapyx::files::FileTable) over a directory of its own, and
//! the lines are compared. Where a reference prints something else, the case
//! records the line; `docs/file-io.md` says why.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

#[path = "file_differential/cases.rs"]
mod cases;
mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::fs;
use std::io;
use std::path::Path;
use std::process::{Command, Output};

use cases::{cases, Case, Verilator};
use iapyx::files::{FileTable, Streams};
use scratch::Scratch;

fn file_name(index: usize) -> String {
    format!("c{index}")
}

fn module(table: &[Case], indices: &[usize]) -> String {
    let mut source = String::from(
        "`timescale 1ns/1ps
module top;
  integer fd, r, a, b, c, i, v, m1, m2;
  reg [39:0] s, w40; reg [11:0] s12, w12; reg [3:0] s4;
  reg [8*80-1:0] msg;
  reg [7:0] down[6:1]; reg [7:0] up[1:6]; reg [15:0] m16[0:3];
  initial begin
",
    );
    for &index in indices {
        source.push_str(&format!("    $display(\"C {index}\");\n"));
        source.push_str(&table[index].verilog.replace('@', &file_name(index)));
        source.push('\n');
    }
    source.push_str("    $finish;\n  end\nendmodule\n");
    source
}

fn inputs(table: &[Case], dir: &Path) {
    fs::create_dir(dir).expect("a fresh directory");
    for (index, case) in table.iter().enumerate() {
        fs::write(dir.join(file_name(index)), case.input).expect("an input file");
    }
}

fn check(command: &mut Command) -> Output {
    let out = command.output().expect("run a reference");
    assert!(
        out.status.success(),
        "{command:?} failed ({}):\n{}{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    out
}

/// What the module prints in `simulator`, run in `dir`.
fn simulate(simulator: &str, dir: &Path, source: &str) -> String {
    fs::write(dir.join("top.sv"), source).expect("the source");
    let out = if simulator == "iverilog" {
        check(
            Command::new("iverilog")
                .args(["-g2012", "-o", "top.vvp", "top.sv"])
                .current_dir(dir),
        );
        check(Command::new("vvp").args(["-n", "top.vvp"]).current_dir(dir))
    } else {
        check(
            Command::new("verilator")
                .args(["--binary", "-j", "2", "-Wno-fatal", "-Wno-lint"])
                .args(["-Wno-style", "--Mdir", "obj", "-o", "model", "top.sv"])
                .current_dir(dir),
        );
        check(Command::new(dir.join("obj/model")).current_dir(dir))
    };
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// The result lines of each case.
fn printed(stdout: &str, cases: usize) -> Vec<Vec<String>> {
    let mut found = vec![Vec::new(); cases];
    let mut case = None;
    for line in stdout.lines() {
        if let Some(index) = line.strip_prefix("C ") {
            case = Some(index.parse::<usize>().expect("a case number"));
        } else if let (Some(case), Some(result)) = (case, line.strip_prefix("R ")) {
            found[case].push(result.to_owned());
        }
    }
    found
}

fn ours(table: &[Case], dir: &Path) -> Vec<Vec<String>> {
    inputs(table, dir);
    let mut files = FileTable::new(
        dir,
        Streams {
            input: Box::new(io::empty()),
            output: Box::new(io::sink()),
            error: Box::new(io::sink()),
        },
    );
    table
        .iter()
        .enumerate()
        .map(|(index, case)| {
            let mut lines = Vec::new();
            (case.ours)(&mut files, file_name(index).as_bytes(), &mut lines);
            lines
        })
        .collect()
}

#[test]
fn the_calls_return_what_the_references_return() {
    let table = cases();
    let work = Scratch::new("iapyx-files", "differential");
    let ours = ours(&table, &work.path().join("iapyx"));
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let recorded = |case: &Case| match (simulator, &case.verilator) {
            ("iverilog", _) => Some(case.icarus),
            (_, Verilator::Differs(lines)) => Some(*lines),
            (_, Verilator::LeftOut(why)) => {
                eprintln!("{simulator}: `{}` left out: {why}", case.name);
                None
            }
        };
        let runs: Vec<usize> = (0..table.len())
            .filter(|&index| recorded(&table[index]).is_some())
            .collect();
        let dir = work.path().join(simulator);
        inputs(&table, &dir);
        let stdout = simulate(simulator, &dir, &module(&table, &runs));
        let found = printed(&stdout, table.len());
        for &index in &runs {
            let case = &table[index];
            let differs = recorded(case).expect("a case that runs");
            let mut expected = ours[index].clone();
            for &(line, reference) in differs {
                if expected[line] == reference {
                    failures.push(format!(
                        "{simulator} `{}` line {line}: the record excuses nothing",
                        case.name
                    ));
                }
                expected[line] = reference.to_owned();
            }
            if found[index] != expected {
                failures.push(format!(
                    "{simulator} `{}`:\n  expected {expected:#?}\n  printed {:#?}",
                    case.name, found[index]
                ));
            }
        }
        eprintln!("{simulator}: {} cases compared", runs.len());
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
