//! Differential test of name resolution against Icarus Verilog and Verilator.
//!
//! The references do not say what a name resolves to; what they do say is
//! whether a program elaborates. Each program here is therefore one whose
//! every construct is within the rules `iapyx::names` implements, and what is
//! compared is the verdict: a program both references elaborate must leave
//! name resolution with no diagnostic, and a program both refuse must make it
//! report the name they refuse, in the instance they refuse it in.
//!
//! The programs are about upward name referencing from an element that is
//! instantiated more than once (IEEE 1800 §23.8): each instance of `child`
//! resolves `l.q` through the instances that enclose it, so one name may
//! denote a different declaration in each instance, and a name that resolves
//! in one instance is still an error in another. Icarus Verilog reports each
//! instance by its path, `Unable to bind ... in `top.b.c'`; the diagnostic
//! here names the same instances. Every program has the one top `top`, so
//! both references elaborate the whole hierarchy and neither can accept a
//! program by never reaching the instance that fails.
//!
//! Either simulator that is not on `PATH` is reported and skipped. The
//! `pinned-oracles` CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a
//! missing simulator fail the test there, and the version each simulator
//! reports must equal the one `tools/oracle/pins.toml` pins.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use iapyx::names::Design;
use iapyx_syntax::Language;

#[path = "../../tools/oracle/pin.rs"]
mod oracle_pin;

/// Programs both references elaborate, so name resolution reports nothing.
const ACCEPTED: &[(&str, &str)] = &[
    (
        "two_parents",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; leaf l(); child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "two_elements",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module leaf2; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; leaf2 l(); child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "two_levels_up",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module mid; child c(); endmodule\n",
            "module top; leaf l(); mid m1(); mid m2(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "generate_blocks",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module top; leaf l();\n",
            "  if (1) begin : g1 child c(); end\n",
            "  if (1) begin : g2 child c(); end\n",
            "endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "only_instantiation_in_an_inactive_block",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module child; wire z = l.q; endmodule\n",
            "module top; if (0) begin : gone leaf l(); child c(); end endmodule\n",
        ),
    ),
    (
        "instance_array",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module top; leaf l(); child c[1:0](); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "enclosing_by_name",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module top; leaf l(); child c(); endmodule\n",
            "module child; wire z; assign z = top.l.q; endmodule\n",
        ),
    ),
    (
        "nested_twice",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module mid; leaf l(); child c(); endmodule\n",
            "module top; mid m1(); mid m2(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "string_generate_condition",
        concat!(
            "module top; wire w;\n",
            "  if (\"abc\") begin : g wire y; end\n",
            "  assign w = g.y;\n",
            "endmodule\n",
        ),
    ),
];

/// Programs both references refuse, and what name resolution says of each.
const REJECTED: &[(&str, &str, &[&str])] = &[
    (
        "case_equality_selects_the_missing_name",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module child; wire z = l.q; endmodule\n",
            "module top; case (4'shf)\n",
            "  4'hf: begin : bad child c(); end\n",
            "  default: begin : unused leaf l(); child c(); end\n",
            "endcase endmodule\n",
        ),
        &["`l` is not declared", "(l.q)"],
    ),
    (
        "wire_in_one_parent",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; wire l; child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
        &["`l` is a net and has no member `q` (l.q in the instance `top.b.c`)"],
    ),
    (
        "nowhere",
        concat!(
            "module p1; child c(); endmodule\n",
            "module p2; child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = nowhere.q; endmodule\n",
        ),
        &["`nowhere` is not declared: no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance (nowhere.q)"],
    ),
    (
        "member_missing_in_one_parent",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module leaf2; wire r; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; leaf2 l(); child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
        &["`q` is not declared in `l` (l.q in the instance `top.b.c`)"],
    ),
    (
        "three_parents",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; wire l; child c(); endmodule\n",
            "module p3; child c(); endmodule\n",
            "module top; p1 a(); p2 b(); p3 d(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
        &[
            "`l` is a net and has no member `q` (l.q in the instance `top.b.c`)",
            "`l` is not declared in the instance `top.d.c`: ",
        ],
    ),
];

fn simulator(name: &str, flag: &str) -> Option<(PathBuf, String)> {
    let output = Command::new(name).arg(flag).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let version = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned();
    Some((PathBuf::from(name), version))
}

fn references() -> Vec<(&'static str, PathBuf, String)> {
    let required = env::var_os("IAPYX_REQUIRE_ORACLES").is_some();
    [("iverilog", "-V"), ("verilator", "--version")]
        .into_iter()
        .filter_map(|(name, flag)| match simulator(name, flag) {
            Some((path, version)) => {
                oracle_pin::require_pin(name);
                Some((name, path, version))
            }
            None => {
                assert!(
                    !required,
                    "{name} is not installed; the pinned wrappers should be on PATH"
                );
                eprintln!("SKIP {name}: not installed");
                None
            }
        })
        .collect()
}

/// Compiles the program, which is where Icarus Verilog elaborates it and
/// binds its names.
fn iverilog(source: &Path, work: &Path, index: usize) -> Result<(), String> {
    let compiled = Command::new("iverilog")
        .args(["-g2012", "-s", "top", "-o"])
        .arg(work.join(format!("case{index}.vvp")))
        .arg(source)
        .output()
        .map_err(|error| format!("iverilog: {error}"))?;
    if !compiled.status.success() {
        return Err(format!(
            "iverilog refused the program: {}",
            String::from_utf8_lossy(&compiled.stderr)
        ));
    }
    Ok(())
}

fn verilator(source: &Path) -> Result<(), String> {
    let linted = Command::new("verilator")
        .args([
            "--lint-only",
            "--timing",
            "-Wno-fatal",
            "--top-module",
            "top",
        ])
        .arg(source)
        .output()
        .map_err(|error| format!("verilator: {error}"))?;
    if !linted.status.success() {
        return Err(format!(
            "verilator refused the program: {}",
            String::from_utf8_lossy(&linted.stderr)
        ));
    }
    Ok(())
}

/// The diagnostics of name resolution, one per line.
fn ours(program: &str) -> Result<Vec<String>, String> {
    let parsed = Language::SystemVerilog.parse(program);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    Ok(Design::resolve_one("top.sv", program)
        .render()
        .lines()
        .map(str::to_owned)
        .collect())
}

fn scratch_directory(name: &str) -> PathBuf {
    let work = env::temp_dir().join(format!("iapyx-names-{name}-{}", std::process::id()));
    fs::create_dir_all(&work).expect("a scratch directory");
    work
}

#[test]
fn the_references_and_iapyx_accept_the_same_names() {
    let references = references();
    let work = scratch_directory("accepted");
    let mut failures = Vec::new();
    for (index, (name, program)) in ACCEPTED.iter().enumerate() {
        let source = work.join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("case {index} ({name}): {ours:?}");
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({name}): iapyx: {error}"));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, &work, index),
                _ => verilator(&source),
            };
            match (&reference, &ours) {
                (Ok(()), Ok(diagnostics)) if diagnostics.is_empty() => {}
                (Ok(()), Ok(diagnostics)) => failures.push(format!(
                    "case {index} ({name}) against {simulator} {version}: iapyx reports {diagnostics:?}"
                )),
                (Err(error), _) => failures.push(format!(
                    "case {index} ({name}): {simulator} {version} refused the program: {error}"
                )),
                (Ok(()), Err(_)) => {}
            }
        }
    }
    fs::remove_dir_all(&work).ok();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Only top.live.c exists (§27.4–§27.5). Its upward search finds top.live.l
/// (§23.8). Icarus accepts this design and Verilator diagnoses the name.
#[test]
fn upward_lookup_from_a_live_generate_block_matches_icarus() {
    let program = concat!(
        "module leaf; wire q; endmodule\n",
        "module child; wire z = l.q; endmodule\n",
        "module top; localparam OFF = 0;\n",
        "  if (1) begin : live leaf l(); child c(); end\n",
        "  if (OFF) begin : dead child c(); end\n",
        "  for (genvar i=0; i<OFF; ++i) begin : empty_loop child c(); end\n",
        "endmodule\n",
    );
    assert_eq!(ours(program).unwrap(), Vec::<String>::new());
    let work = scratch_directory("active-generate");
    let source = work.join("top.sv");
    fs::write(&source, program).unwrap();
    for (name, _, version) in references() {
        if name == "iverilog" {
            iverilog(&source, &work, 0).unwrap();
        } else {
            let error = verilator(&source).expect_err("Verilator rejects the upward reference");
            assert!(error.contains("scope/variable: 'l'"), "{version}: {error}");
        }
    }
    fs::remove_dir_all(work).unwrap();
}

#[test]
fn the_references_and_iapyx_refuse_the_same_names() {
    let references = references();
    let work = scratch_directory("refused");
    let mut failures = Vec::new();
    for (index, (name, program, expected)) in REJECTED.iter().enumerate() {
        let source = work.join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("refused case {index} ({name}): {ours:?}");
        match &ours {
            Ok(diagnostics) => {
                for fragment in *expected {
                    if !diagnostics.iter().any(|line| line.contains(fragment)) {
                        failures.push(format!(
                            "refused case {index} ({name}): iapyx does not report {fragment:?}: {diagnostics:?}"
                        ));
                    }
                }
            }
            Err(error) => failures.push(format!("refused case {index} ({name}): iapyx: {error}")),
        }
        for (simulator, _path, version) in &references {
            let refused = match *simulator {
                "iverilog" => iverilog(&source, &work, index),
                _ => verilator(&source),
            };
            if refused.is_ok() {
                failures.push(format!(
                    "refused case {index} ({name}) against {simulator} {version}: the reference accepted the program"
                ));
            }
        }
    }
    fs::remove_dir_all(&work).ok();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
