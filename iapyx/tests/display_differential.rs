//! Differential test of `iapyx::format` against Icarus Verilog and Verilator.
//!
//! The case table is written as one module, one `$display` a case, which each
//! reference builds and runs. The text of a case is compared byte for byte:
//! none of the normalisations of `docs/comparison.md` applies, so leading and
//! trailing padding count.
//!
//! Where the references part, the case is recorded in [`RECORDS`] or
//! [`not_built`] with what decides it; `docs/display-formatting.md` holds the
//! same list. A record that no case needs fails the test.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set, as the `pinned-oracles` CI job sets it.

#[path = "display_differential/cases.rs"]
mod cases;
mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;

use cases::{calls, Call};
use iapyx::format::{display, Argument, Context, Formatted};
use iapyx_value::{Bit, Sign, Vec4};
use scratch::Scratch;

/// The nets and string variables the cases name.
const DECLARATIONS: &str = "
  wire (pull1, pull0) v_pull = 1'b1;
  wire (weak1, weak0) v_weak = 1'b0;
  wire v_open;
  wire v_x = 1'bx;
  wire (strong0, pull1) v_range = 1'bx;
  wire (supply1, supply0) v_supply = 1'b1;
  string sv_percent = \"x%d\";
";

fn ours(call: &Call) -> Formatted {
    let arguments: Vec<Argument> = call.operands.iter().map(|o| o.value.clone()).collect();
    display(
        &arguments,
        &Context {
            base: call.base,
            scope: Some("top"),
            library: None,
            time_unit: -9,
            time_precision: -12,
            time_format: call.time_format.as_ref(),
        },
    )
}

/// The module that runs the cases whose numbers are in `built`.
fn module(calls: &[Call], built: &BTreeSet<usize>) -> String {
    let mut source = String::from("`timescale 1ns/1ps\nmodule top;\n");
    source.push_str(DECLARATIONS);
    source.push_str("  initial begin\n    #1;\n");
    let mut state = None;
    for (index, call) in calls.iter().enumerate() {
        if !built.contains(&index) {
            continue;
        }
        if call.time_format != state {
            state.clone_from(&call.time_format);
            if let Some(format) = &state {
                source.push_str(&format!(
                    "    $timeformat({}, {}, \"{}\", {});\n",
                    format.units,
                    format.precision,
                    String::from_utf8_lossy(&format.suffix),
                    format.min_width
                ));
            }
        }
        // Verilator joins adjacent display statements into one, and a zero
        // byte then ends them all; the flush keeps them apart.
        source.push_str(&format!(
            "    $write(\"@@{index}@@\"); $fflush; {} $fflush;\n",
            call.source()
        ));
    }
    source.push_str("    $write(\"@@end@@\");\n  end\nendmodule\n");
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
        output(Command::new("vvp").arg("-n").arg(&program))
    } else {
        let objects = dir.join("obj");
        output(
            Command::new("verilator")
                .args(["--binary", "--timing", "-j", "2"])
                .args(["-Wno-fatal", "-Wno-lint", "-Wno-style", "--Mdir"])
                .arg(&objects)
                .args(["-o", "model"])
                .arg(&file)
                .current_dir(dir),
        );
        output(&mut Command::new(objects.join("model")))
    }
}

/// What a reference printed for each case: the bytes after its marker up to
/// the next one, without the newline `$display` ends with.
fn split(printed: &[u8], built: &BTreeSet<usize>) -> Vec<(usize, Vec<u8>)> {
    let find = |from: usize, marker: &str| {
        printed[from..]
            .windows(marker.len())
            .position(|window| window == marker.as_bytes())
            .map(|at| from + at)
    };
    let markers: Vec<String> = built
        .iter()
        .map(|index| format!("@@{index}@@"))
        .chain(["@@end@@".to_owned()])
        .collect();
    let mut at = 0;
    let mut starts = Vec::new();
    for marker in &markers {
        let start = find(at, marker).unwrap_or_else(|| panic!("no {marker} in the output"));
        starts.push(start);
        at = start + marker.len();
    }
    built
        .iter()
        .enumerate()
        .map(|(position, &index)| {
            let from = starts[position] + markers[position].len();
            let text = &printed[from..starts[position + 1]];
            (index, text.strip_suffix(b"\n").unwrap_or(text).to_vec())
        })
        .collect()
}

/// Why a reference cannot build a case, when it cannot.
fn not_built(simulator: &str, call: &Call) -> Option<&'static str> {
    let z = call
        .operands
        .iter()
        .any(|o| matches!(&o.value, Argument::Vector(bits, _) if bits.to_bits().contains(&Bit::Z)));
    let source = call.source();
    if simulator == "verilator" && source.contains("%10m") {
        return Some("Verilator fails on a width before `%m`");
    }
    (simulator == "verilator" && z && ["%c", "%f", "%t"].iter().any(|c| source.contains(c)))
        .then_some("Verilator builds no `%c`, `%f` or `%t` of a `z` constant")
}

/// What one case is, as the records below ask about it.
struct Case<'a> {
    call: &'a Call,
    /// The format strings, as the source writes them.
    formats: String,
    ours: &'a [u8],
    reference: &'a [u8],
}

impl Case<'_> {
    fn any(&self, test: impl Fn(&Argument) -> bool) -> bool {
        self.call.operands.iter().any(|o| test(&o.value))
    }

    fn vector(&self, test: impl Fn(&Vec4, Sign) -> bool) -> bool {
        self.any(|a| matches!(a, Argument::Vector(bits, sign) if test(bits, *sign)))
    }

    fn real(&self) -> bool {
        self.any(|a| matches!(a, Argument::Real(_)))
    }

    fn unknown(&self) -> bool {
        self.vector(|bits, _| !bits.is_two_state())
    }

    fn negative(&self) -> bool {
        self.vector(|bits, sign| sign == Sign::Signed && bits.to_bits()[0] == Bit::One)
    }

    /// Whether a format has one of the letters, with any flags and width.
    fn converts(&self, letters: &str) -> bool {
        self.formats.split('%').skip(1).any(|after| {
            after
                .trim_start_matches(|c: char| c == '-' || c == '.' || c.is_ascii_digit())
                .starts_with(|c: char| letters.contains(c))
        })
    }

    /// Whether a `%h`, `%o` or `%b` has a width or a `-`.
    fn justified_radix(&self) -> bool {
        self.formats.split('%').skip(1).any(|after| {
            let letter = after.trim_start_matches(|c: char| c == '-' || c.is_ascii_digit());
            let flags = &after[..after.len() - letter.len()];
            letter.starts_with(|c: char| "hHxXoObB".contains(c)) && !matches!(flags, "" | "0")
        })
    }
}

/// A place where a reference writes something else than this crate.
struct Record {
    simulator: &'static str,
    what: &'static str,
    applies: fn(&Case<'_>) -> bool,
}

const fn record(
    simulator: &'static str,
    what: &'static str,
    applies: fn(&Case<'_>) -> bool,
) -> Record {
    Record {
        simulator,
        what,
        applies,
    }
}

/// Where the references part from this crate. A record excuses only a case
/// that does differ, and only for its reference.
const RECORDS: &[Record] = &[
    record("iverilog", "`%v` of a value that is not a net", |c| {
        c.converts("v") && c.vector(|_, _| true)
    }),
    record("iverilog", "the width of a signed 1-bit value", |c| {
        c.vector(|bits, sign| bits.width() == 1 && sign == Sign::Signed)
            && (c.formats.contains("%d") || c.formats.is_empty())
    }),
    record("iverilog", "a string variable after a format string", |c| {
        c.call.operands[0].source == "\"[\"" && c.call.operands[1].source == "sv_percent"
    }),
    record("iverilog", "`%h` of `$time`", |c| {
        c.converts("h") && c.any(|a| matches!(a, Argument::Time(_)))
    }),
    record("iverilog", "`%t` of a negative time", |c| {
        c.converts("t") && c.negative()
    }),
    record("verilator", "a zero byte ends the text", |c| {
        c.ours
            .iter()
            .position(|&byte| byte == 0)
            .is_some_and(|at| c.reference == &c.ours[..at])
    }),
    record("verilator", "`%u` and `%z` of unknown bits", |c| {
        c.converts("uz") && c.unknown()
    }),
    record("verilator", "`%v`", |c| c.converts("v")),
    record("verilator", "`%c` of a negative value", |c| {
        c.converts("c") && c.negative()
    }),
    record("verilator", "`%t` of a negative or unknown value", |c| {
        c.converts("t") && (c.negative() || c.unknown())
    }),
    record("verilator", "`%t` of a value wider than 64 bits", |c| {
        c.converts("t") && c.vector(|bits, _| bits.width() > 64)
    }),
    record("verilator", "`%012t`", |c| c.formats.contains("%012t")),
    record(
        "verilator",
        "a `%t` width under that of `$timeformat`",
        |c| c.formats.contains("%5t"),
    ),
    record("verilator", "a width on `%c`", |c| {
        c.formats.contains("%3c")
    }),
    record("verilator", "`%-d` without a width", |c| {
        c.formats.contains("%-d")
    }),
    record("verilator", "a width or `-` on `%h`, `%o` and `%b`", |c| {
        c.justified_radix()
    }),
    record("verilator", "a real under `%d`, `%h`, `%o` or `%b`", |c| {
        c.real() && c.converts("dhob")
    }),
    record("verilator", "a real without a format", |c| {
        c.real() && c.formats.is_empty()
    }),
    record("verilator", "the capitals of `%E`", |c| {
        c.formats.contains("%E")
    }),
    record("verilator", "a zero flag on a negative `%d`", |c| {
        c.converts("d") && c.negative() && c.formats.contains("%0")
    }),
    record("verilator", "`$realtime` without a format", |c| {
        c.any(|a| matches!(a, Argument::Realtime(_)))
    }),
    record("verilator", "an empty first argument", |c| {
        matches!(c.call.operands[0].value, Argument::Empty)
    }),
];

#[test]
fn the_formatter_writes_what_the_references_write() {
    let calls = calls();
    let work = Scratch::new("iapyx-display", "differential");
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let built: BTreeSet<usize> = (0..calls.len())
            .filter(|&index| not_built(simulator, &calls[index]).is_none())
            .collect();
        let printed = run(simulator, work.path(), &module(&calls, &built));
        let mut used = BTreeSet::new();
        let mut compared = 0;
        for (index, reference) in split(&printed, &built) {
            let call = &calls[index];
            let ours = ours(call);
            if ours.text == reference {
                compared += 1;
                continue;
            }
            let case = Case {
                call,
                formats: call
                    .operands
                    .iter()
                    .filter(|o| matches!(o.value, Argument::Literal(_)))
                    .map(|o| o.source.as_str())
                    .collect(),
                ours: &ours.text,
                reference: &reference,
            };
            match RECORDS
                .iter()
                .find(|r| r.simulator == simulator && (r.applies)(&case))
            {
                Some(found) => {
                    used.insert(found.what);
                }
                None => failures.push(format!(
                    "{simulator} case {index} `{}`: iapyx \"{}\", reference \"{}\"",
                    call.source(),
                    ours.text.escape_ascii(),
                    reference.escape_ascii()
                )),
            }
        }
        for stale in RECORDS
            .iter()
            .filter(|r| r.simulator == simulator && !used.contains(r.what))
        {
            failures.push(format!(
                "{simulator}: no case needs the record of {}",
                stale.what
            ));
        }
        eprintln!(
            "{simulator}: {} cases built, {compared} the same, {} under {} records",
            built.len(),
            built.len() - compared,
            used.len()
        );
    }
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures
            .iter()
            .take(150)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
