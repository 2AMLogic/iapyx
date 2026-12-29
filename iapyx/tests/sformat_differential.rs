//! Differential test of the destination values of `$swrite`, `$sformat` and
//! `$sformatf`, and of `$sformatf` as a constant, against Icarus Verilog and
//! Verilator.
//!
//! One module writes each destination and prints what it then holds; the
//! value is compared with the one `iapyx::format` gives, and for a constant
//! with the one elaboration gives. Where a reference parts from this crate the
//! case is in [`RECORDS`], with the same list in
//! `docs/display-formatting.md`. A record that no case needs fails the test.
//!
//! A simulator that is not on `PATH` is reported and skipped, unless
//! `IAPYX_REQUIRE_ORACLES` is set.

mod differential_common;
#[path = "../../tools/oracle/scratch.rs"]
mod scratch;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;

use iapyx::design::{Const, Found, ObjKind, SourceUnit};
use iapyx::elab::{elaborate, SourceFile};
use iapyx::format::{display, packed_value, sformat, string_value, Argument, Base, Context};
use iapyx_syntax::Language;
use iapyx_value::{Sign, Vec4};
use scratch::Scratch;

/// What takes the text of a call.
#[derive(Clone, Copy)]
enum Destination {
    String,
    Packed(u32),
}

const DESTINATIONS: [(&str, Destination); 4] = [
    ("s", Destination::String),
    ("w", Destination::Packed(64)),
    ("r", Destination::Packed(20)),
    ("h", Destination::Packed(16)),
];

/// The variables the calls read and write.
const DECLARATIONS: &str = "
  string s, f;
  reg [63:0] w;
  reg [19:0] r;
  reg [15:0] h;
";

/// The text of the format variable `f`.
const VARIABLE: &str = "n=%0d";

struct Arguments {
    name: &'static str,
    source: &'static str,
    values: Vec<Argument>,
}

fn vector(width: u32, value: u64) -> Argument {
    Argument::Vector(Vec4::from_u64(width, value), Sign::Unsigned)
}

fn literal(text: &str) -> Argument {
    Argument::Literal(text.as_bytes().to_vec())
}

fn arguments() -> Vec<Arguments> {
    let case = |name, source, values| Arguments {
        name,
        source,
        values,
    };
    vec![
        case("value", "8'h3f", vec![vector(8, 0x3f)]),
        case("long", "\"abcdefghij\"", vec![literal("abcdefghij")]),
        case("short", "\"a\"", vec![literal("a")]),
        case("c", "\"a%cb\", 8'h0", vec![literal("a%cb"), vector(8, 0)]),
        case(
            "u",
            "\"a%ub\", 32'h41",
            vec![literal("a%ub"), vector(32, 0x41)],
        ),
        case(
            "extra",
            "\"%0d,\", 8'd1, \"%0d\", 8'd2",
            vec![literal("%0d,"), vector(8, 1), literal("%0d"), vector(8, 2)],
        ),
        case(
            "variable",
            "f, 8'd7",
            vec![Argument::Str(VARIABLE.into()), vector(8, 7)],
        ),
    ]
}

/// A call and the value it leaves in its destination, as the module prints it.
struct Call {
    label: String,
    statement: String,
    /// Writes what the destination holds.
    print: String,
    ours: Vec<u8>,
    task: &'static str,
    destination: Destination,
}

/// The value of a packed destination as `%h` writes it.
fn hex(bits: Vec4) -> Vec<u8> {
    let context = Context {
        base: Base::Hex,
        ..Context::default()
    };
    display(&[Argument::Vector(bits, Sign::Unsigned)], &context).text
}

fn string(bytes: &[u8]) -> Vec<u8> {
    let mut printed = format!("{}:", bytes.len()).into_bytes();
    printed.extend_from_slice(bytes);
    printed
}

fn calls() -> Vec<Call> {
    let tasks = [
        ("swrite", Some(Base::Decimal)),
        ("swriteb", Some(Base::Binary)),
        ("swriteo", Some(Base::Octal)),
        ("swriteh", Some(Base::Hex)),
        ("sformat", None),
        ("sformatf", None),
    ];
    let mut calls = Vec::new();
    for (task, base) in tasks {
        for list in arguments() {
            // `$sformat` and `$sformatf` take a format first.
            if base.is_none() && list.name == "value" {
                continue;
            }
            let context = Context {
                base: base.unwrap_or_default(),
                ..Context::default()
            };
            let formatted = match base {
                Some(_) => display(&list.values, &context),
                None => sformat(&list.values, &context),
            };
            assert_eq!(formatted.diagnostics, [], "{task} {}", list.name);
            for (name, destination) in DESTINATIONS {
                let source = list.source;
                let statement = match task {
                    "sformatf" => format!("{name} = $sformatf({source});"),
                    _ => format!("${task}({name}, {source});"),
                };
                // The result of `$sformatf` is a string, which has lost its
                // zero bytes before a packed destination takes it.
                let text = match task {
                    "sformatf" => string_value(&formatted.text),
                    _ => formatted.text.clone(),
                };
                let (print, ours) = match destination {
                    Destination::String => (
                        format!("$write(\"%0d:%s\", {name}.len(), {name});"),
                        string(&string_value(&text)),
                    ),
                    Destination::Packed(width) => (
                        format!("$write(\"%h\", {name});"),
                        hex(packed_value(&text, width)),
                    ),
                };
                calls.push(Call {
                    label: format!("{task} {} {name}", list.name),
                    statement,
                    print,
                    ours,
                    task,
                    destination,
                });
            }
        }
    }
    calls
}

/// A constant: the name of its `localparam`, the type written and the call,
/// and whether Verilator builds it.
struct Constant {
    name: &'static str,
    ty: &'static str,
    call: &'static str,
    verilator_builds: bool,
}

const fn constant(
    name: &'static str,
    ty: &'static str,
    call: &'static str,
    verilator_builds: bool,
) -> Constant {
    Constant {
        name,
        ty,
        call,
        verilator_builds,
    }
}

const CONSTANTS: [Constant; 12] = [
    constant("number", "string", "$sformatf(\"%0d\", 42)", true),
    constant(
        "mixed",
        "string",
        "$sformatf(\"%h|%s\", 8'h5a, \"ab\")",
        true,
    ),
    constant("nul_c", "string", "$sformatf(\"a%cb\", 8'h0)", true),
    constant("nul_u", "string", "$sformatf(\"a%ub\", 32'h41)", true),
    constant(
        "extra",
        "string",
        "$sformatf(\"%0d,\", 1, \"%0d\", 2)",
        true,
    ),
    constant("timed", "string", "$sformatf(\"%0.1f\", 1.5us)", true),
    constant("trailing", "string", "$sformatf(\"ab%\")", true),
    constant("wide", "string", "$sformatf(\"%70000d\", 1)", true),
    constant("variable", "string", "$sformatf(F, 7)", false),
    constant("cut", "logic [19:0]", "$sformatf(\"abcd\")", false),
    constant("filled", "logic [63:0]", "$sformatf(\"ab\")", true),
    constant(
        "packed_nul",
        "logic [31:0]",
        "$sformatf(\"a%cb\", 8'h0)",
        false,
    ),
];

/// Constants in generate scopes that name their scope, which Verilator does
/// not build.
const SCOPED: &str = "  if ($sformatf(\"%0d\", 3) == \"3\") begin : g
    localparam string scope = $sformatf(\"%m\");
  end
  for (genvar i = 1; i < 2; i++) begin : loop
    localparam string scope = $sformatf(\"%m\");
  end
";

const HEADER: &str = "`timescale 1ns/1ps\nmodule top;\n  localparam string F = \"n=%0d\";\n";

fn declaration(constant: &Constant) -> String {
    let Constant { name, ty, call, .. } = constant;
    format!("  localparam {ty} {name} = {call};\n")
}

fn print(constant: &Constant) -> String {
    let name = constant.name;
    if constant.ty == "string" {
        format!("    $write(\"{name}=%0d:%s\", {name}.len(), {name}); $fflush; $write(\"\\n\");\n")
    } else {
        format!("    $write(\"{name}=%h\\n\", {name});\n")
    }
}

/// The module Verilator runs: the constants it builds.
fn constants() -> String {
    let built = || CONSTANTS.iter().filter(|c| c.verilator_builds);
    let mut source = String::from(HEADER);
    source.extend(built().map(declaration));
    source.push_str("  initial begin\n");
    source.extend(built().map(print));
    source.push_str("  end\nendmodule\n");
    source
}

/// What elaboration gives each constant of [`constants`].
fn our_constants() -> Vec<(String, Vec<u8>)> {
    let mut source = String::from(HEADER);
    source.extend(CONSTANTS.iter().map(declaration));
    source.push_str(SCOPED);
    source.push_str("endmodule\n");
    let unit = SourceUnit::file("top.sv", Arc::from(source.as_str()));
    let found = elaborate(
        vec![SourceFile::with_source(
            Language::SystemVerilog.parse(&source),
            unit,
        )],
        None,
    );
    assert!(!found.has_errors(), "{}", found.render());
    let value = |path: &str| {
        let Some(Found::Object(object)) = found.design.find(&format!("top.{path}")) else {
            panic!("no object `{path}`");
        };
        let ObjKind::Param {
            value: Some(value), ..
        } = &found.design.object(object).kind
        else {
            panic!("`{path}` has no value");
        };
        match value {
            Const::Str(bytes) => string(bytes),
            Const::Int { value, .. } => hex(value.clone()),
            other => panic!("`{path}` is {other:?}"),
        }
    };
    CONSTANTS
        .iter()
        .map(|c| (c.name.to_owned(), value(c.name)))
        .chain(["g.scope", "loop[1].scope"].map(|path| (path.to_owned(), value(path))))
        .collect()
}

fn build(simulator: &str, dir: &Path, name: &str, source: &str) -> Result<Command, Output> {
    let file = dir.join(format!("{name}.sv"));
    fs::write(&file, source).expect("the source");
    let (mut compile, run) = if simulator == "iverilog" {
        let program = dir.join(format!("{name}.vvp"));
        let mut compile = Command::new("iverilog");
        compile.arg("-g2012").arg("-o").arg(&program).arg(&file);
        let mut run = Command::new("vvp");
        run.arg("-n").arg(program);
        (compile, run)
    } else {
        let objects = dir.join(format!("{name}-obj"));
        let mut compile = Command::new("verilator");
        compile
            .args(["--binary", "--timing", "-j", "2"])
            .args(["-Wno-fatal", "-Wno-lint", "-Wno-style", "--Mdir"])
            .arg(&objects)
            .args(["-o", "model"])
            .arg(&file)
            .current_dir(dir);
        (compile, Command::new(objects.join("model")))
    };
    let built = compile.output().expect("run a reference");
    if built.status.success() {
        Ok(run)
    } else {
        Err(built)
    }
}

/// The `label=value` lines a reference prints for a module.
fn printed(simulator: &str, dir: &Path, name: &str, source: &str) -> BTreeMap<String, Vec<u8>> {
    let mut run = build(simulator, dir, name, source).unwrap_or_else(|out| {
        panic!(
            "{simulator} failed to build:\n{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    });
    let out = run.output().expect("run the model");
    assert!(out.status.success(), "{simulator}: {name} failed");
    out.stdout
        .split(|&byte| byte == b'\n')
        .filter_map(|line| {
            let at = line.iter().position(|&byte| byte == b'=')?;
            let label = String::from_utf8_lossy(&line[..at]).into_owned();
            Some((label, line[at + 1..].to_vec()))
        })
        .collect()
}

/// Where a reference parts from this crate: it, the labels of the cases and
/// what it does there.
const RECORDS: &[(&str, &str, &str)] = &[
    ("iverilog", "* c *", "ends the value at a zero byte"),
    ("iverilog", "* u *", "ends the value at a zero byte"),
    (
        "iverilog",
        "swrite* variable *",
        "reads a string variable in a `$swrite` list as a format",
    ),
    (
        "iverilog",
        "sformat extra *",
        "drops the arguments left over",
    ),
    (
        "iverilog",
        "sformatf extra *",
        "reads a literal left over as a format",
    ),
    (
        "verilator",
        "* c *",
        "keeps a zero byte in a string, or cuts a packed value on the right",
    ),
    (
        "verilator",
        "* u *",
        "keeps a zero byte in a string, or cuts a packed value on the right",
    ),
    ("verilator", "* long *", "cuts a packed value on the right"),
    (
        "verilator",
        "swrite* value *",
        "cuts a packed value on the right",
    ),
    (
        "verilator",
        "swrite* variable *",
        "cuts a packed value on the right",
    ),
    (
        "verilator",
        "sformat variable *",
        "cuts a packed value on the right",
    ),
    (
        "verilator",
        "sformatf short w",
        "writes `%h` of the packed variable without its leading zeros",
    ),
    (
        "verilator",
        "* extra *",
        "reads a literal left over as a format",
    ),
    (
        "verilator",
        "filled",
        "gives zero for a text shorter than the packed type",
    ),
    ("verilator", "trailing", "drops a `%` that ends the format"),
    ("verilator", "wide", "applies a width past the limit"),
    ("verilator", "nul_c", "keeps a zero byte in a string"),
    ("verilator", "nul_u", "keeps a zero byte in a string"),
    (
        "verilator",
        "extra",
        "reads a literal left over as a format",
    ),
];

#[test]
fn destinations_and_constants_hold_what_the_references_hold() {
    let calls = calls();
    let module = |simulator: &str| {
        let mut module =
            format!("module top;\n{DECLARATIONS}  initial begin\n    f = \"{VARIABLE}\";\n");
        for call in calls
            .iter()
            .filter(|call| built(simulator, call.task, call.destination))
        {
            module.push_str(&format!(
                "    {} $write(\"{}=\"); {} $fflush; $write(\"\\n\"); $fflush;\n",
                call.statement, call.label, call.print
            ));
        }
        module.push_str("  end\nendmodule\n");
        module
    };
    let our_constants = our_constants();

    let work = Scratch::new("iapyx-sformat", "differential");
    let mut failures = Vec::new();
    for (simulator, _, version) in differential_common::references() {
        eprintln!("{simulator}: {version}");
        let mut references = printed(simulator, work.path(), "destinations", &module(simulator));
        let mut expected: Vec<(&String, &Vec<u8>)> = calls
            .iter()
            .filter(|call| built(simulator, call.task, call.destination))
            .map(|call| (&call.label, &call.ours))
            .collect();
        // What it does not build, so that a release that does is seen.
        for (name, destination) in DESTINATIONS {
            if built(simulator, "sformatf", destination) {
                continue;
            }
            let source = format!(
                "module top;\n{DECLARATIONS}  initial {name} = $sformatf(\"%0d\", 42);\nendmodule\n"
            );
            if build(simulator, work.path(), "refused", &source).is_ok() {
                failures.push(format!("{simulator} builds now; compare it:\n{source}"));
            }
        }
        if simulator == "iverilog" {
            // Icarus Verilog does not take `$sformatf` as a constant.
            let source =
                "module top;\n  localparam [31:0] P = $sformatf(\"%0d\", 42);\nendmodule\n";
            assert!(
                build(simulator, work.path(), "constant", source).is_err(),
                "Icarus Verilog took a constant `$sformatf`; compare the constants with it"
            );
        } else {
            references.extend(printed(simulator, work.path(), "constants", &constants()));
            expected.extend(
                our_constants
                    .iter()
                    .filter(|(label, _)| {
                        CONSTANTS
                            .iter()
                            .any(|c| c.name == label && c.verilator_builds)
                    })
                    .map(|(label, ours)| (label, ours)),
            );
            // What it does not build, so that a release that does is seen.
            let refused = CONSTANTS
                .iter()
                .filter(|c| !c.verilator_builds)
                .map(|c| format!("{HEADER}{}endmodule\n", declaration(c)))
                .chain([format!("{HEADER}{SCOPED}endmodule\n")]);
            for source in refused {
                if build(simulator, work.path(), "refused", &source).is_ok() {
                    failures.push(format!("{simulator} builds now; compare it:\n{source}"));
                }
            }
        }
        let mut used = BTreeSet::new();
        for (label, ours) in &expected {
            let reference = references.get(*label);
            if reference == Some(*ours) {
                continue;
            }
            let record = RECORDS
                .iter()
                .position(|(on, pattern, _)| *on == simulator && matches(pattern, label));
            match record {
                Some(record) => {
                    used.insert(record);
                }
                None => failures.push(format!(
                    "{simulator}: {label}: ours {:?}, reference {:?}",
                    String::from_utf8_lossy(ours),
                    reference.map(|text| String::from_utf8_lossy(text))
                )),
            }
        }
        for (index, (on, pattern, why)) in RECORDS.iter().enumerate() {
            if *on == simulator && !used.contains(&index) {
                failures.push(format!("{on}: no case needs `{pattern}`: {why}"));
            }
        }
        eprintln!("{simulator}: {} cases", expected.len());
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Whether a reference takes the call of a task into a destination. Without
/// a cast, Icarus Verilog assigns the string of `$sformatf` to no packed
/// destination, and Verilator only to one wider than 32 bits.
fn built(simulator: &str, task: &str, destination: Destination) -> bool {
    match destination {
        Destination::Packed(width) if task == "sformatf" => simulator == "verilator" && width > 32,
        _ => true,
    }
}

/// Whether a label matches a pattern of as many words, a `*` ending a word
/// standing for any rest of it.
fn matches(pattern: &str, label: &str) -> bool {
    pattern.split(' ').count() == label.split(' ').count()
        && pattern
            .split(' ')
            .zip(label.split(' '))
            .all(|(pattern, word)| match pattern.strip_suffix('*') {
                Some(start) => word.starts_with(start),
                None => pattern == word,
            })
}
