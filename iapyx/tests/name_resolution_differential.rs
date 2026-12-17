//! Differential test of name resolution against Icarus Verilog and Verilator.
//!
//! The references do not say what a name resolves to; what they do say is
//! whether a program elaborates. Each program here is therefore one whose
//! every construct is within the rules `iapyx::names` implements, and what is
//! compared is the verdict: a program both references elaborate must leave
//! name resolution with no diagnostic, and a program both refuse must make it
//! report the name they refuse, in the instance they refuse it in.
//!
//! The programs about declaration order (IEEE 1800 §6.5, §3.12.1) are the
//! other way round: both references accept a use before the declaration of a
//! task or a function, which the standard permits (§13.7), and those are in
//! `ACCEPTED`; Icarus Verilog refuses a net or a variable used before its
//! declaration while Verilator accepts it, so that disagreement has a test
//! of its own, as does the `$unit::` forward reference the standard's own
//! example marks illegal.
//!
//! The programs with an interface port are about what the expression
//! connected to the port denotes (IEEE 1800 §25.3), about a generic
//! interface port, which has the interface its connection names in each
//! instance of the element that declares it (§25.3.3), and about an array
//! of instances that takes one element or subarray of an interface array
//! to each instance (§23.3.3.5). Icarus Verilog 13.0
//! reads no interface port, so Verilator 5.054 is their one reference: it
//! agrees on the programs of `interface_ports_agree_with_verilator`, those
//! connected by position (§23.3.2.1) included, and where it differs from
//! the standard, in
//! `interface_port_disagreements_with_verilator_follow_the_standard`, the
//! resolver follows the standard. Among the programs both refuse is an
//! array of interface ports connected to an actual with another number of
//! dimensions (§23.3.3.5), or with another size in one of them.
//!
//! The programs about an ordered connection past the last port of the
//! header (IEEE 1800 §23.3.2.1) have no interface port, so both references
//! read them: each refuses every connection past the ports, a blank one
//! included, and each accepts a connection at an empty slot of a non-ANSI
//! header, which holds its position.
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

mod differential_common;

use differential_common::references;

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
    (
        "declared_before_the_use",
        "module top; wire a = 1; wire y = a; initial $display(y); endmodule\n",
    ),
    (
        "function_declared_after_its_call",
        concat!(
            "module top; int r; initial r = f(1);\n",
            "  function int f(int y); return y + 1; endfunction\n",
            "endmodule\n",
        ),
    ),
    (
        "task_declared_after_its_call",
        concat!(
            "module top; initial t;\n",
            "  task t; $display(\"t\"); endtask\n",
            "endmodule\n",
        ),
    ),
    (
        "unit_function_declared_after_its_call",
        concat!(
            "task t; int x; x = f(1); endtask\n",
            "function int f(int y); return y + 1; endfunction\n",
            "module top; initial t; endmodule\n",
        ),
    ),
    (
        "instance_declared_after_the_hierarchical_name",
        concat!(
            "module leaf; wire q = 1; endmodule\n",
            "module top; wire z; assign z = u.q; leaf u(); endmodule\n",
        ),
    ),
    (
        "later_declaration_leaves_the_earlier_one_visible",
        concat!(
            "int x = 1;\n",
            "module top; initial $display(x); int x = 2; endmodule\n",
        ),
    ),
    // An empty slot of a non-ANSI header holds its position (§23.2.2.1), so
    // a connection there is not past the ports (§23.3.2.1), and fewer
    // connections than ports leave the rest unconnected.
    (
        "empty_header_slot_keeps_its_position",
        concat!(
            "module leaf(, p); input p; endmodule\n",
            "module top; logic x, y; leaf u(x, y); endmodule\n",
        ),
    ),
    (
        "fewer_ordered_connections_than_ports",
        concat!(
            "module leaf(input logic a, input logic b); endmodule\n",
            "module top; logic x; leaf u(x); endmodule\n",
        ),
    ),
    (
        "no_connection_to_an_element_without_ports",
        concat!(
            "module leaf; endmodule\n",
            "module top; leaf u(); leaf v( ); endmodule\n",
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
    // "The port expressions listed for the module instance shall be in the
    // same order as the ports listed in the module declaration" (§23.3.2.1):
    // an ordered connection past the last position of the header, an
    // expression or a blank, has no port to connect to.
    (
        "ordered_connection_past_the_ports",
        concat!(
            "module leaf(input logic a, input logic b); endmodule\n",
            "module top; logic x, y; leaf u(x, y, x); endmodule\n",
        ),
        &["`leaf` declares 2 ports; ordered connection 3 (`x`) has no port"],
    ),
    (
        "blank_ordered_connection_past_the_ports",
        concat!(
            "module leaf(input logic a, input logic b); endmodule\n",
            "module top; logic x, y; leaf u(x, y, ); endmodule\n",
        ),
        &["`leaf` declares 2 ports; ordered connection 3 (blank) has no port"],
    ),
    (
        "ordered_connection_to_an_element_without_ports",
        concat!(
            "module leaf; endmodule\n",
            "module top; logic x; leaf u(x); endmodule\n",
        ),
        &["`leaf` declares no ports; ordered connection 1 (`x`) has no port"],
    ),
    (
        "ordered_connection_past_an_empty_header_slot",
        concat!(
            "module leaf(, p); input p; endmodule\n",
            "module top; logic x, y, z; leaf u(x, y, z); endmodule\n",
        ),
        &["`leaf` declares 2 ports; ordered connection 3 (`z`) has no port"],
    ),
];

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

/// A net or a variable is declared before it is used, wherever the use is
/// (§6.5). Icarus Verilog follows the clause and refuses each program.
/// Verilator 5.054 reads a name as visible in its whole scope and accepts
/// them, so none of them can be in `REJECTED`.
#[test]
fn use_before_declaration_matches_icarus_and_the_standard() {
    let programs = [
        "module top;\n  assign z = 1;\n  wire z;\nendmodule\n",
        "module top;\n  initial v = 1;\n  int v;\nendmodule\n",
        concat!(
            "task t;\n  int x;\n  x = 5 + b;\nendtask\n",
            "bit b;\n",
            "module top; initial t; endmodule\n",
        ),
    ];
    let work = scratch_directory("declaration-order");
    for (index, program) in programs.iter().enumerate() {
        let ours = ours(program).unwrap();
        assert_eq!(ours.len(), 1, "case {index}: {ours:?}");
        assert!(
            ours[0].contains("is used before its declaration"),
            "case {index}: {ours:?}"
        );
        let source = work.join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in references() {
            if name == "iverilog" {
                let error = iverilog(&source, &work, index)
                    .expect_err("Icarus Verilog refuses the use before the declaration");
                assert!(error.contains("error:"), "{version}: {error}");
            } else {
                verilator(&source).unwrap_or_else(|error| {
                    panic!("Verilator {version} refuses the program, as §6.5 requires; update docs/name-resolution-coverage.md: {error}")
                });
            }
        }
    }
    fs::remove_dir_all(work).unwrap();
}

/// `$unit::` does not reach a name the compilation unit defines later
/// (§3.12.1). Both references accept the program, against the clause: Icarus
/// Verilog reads `$unit::` over the whole compilation unit, and Verilator
/// reads every name that way.
#[test]
fn unit_qualification_forward_reference_matches_the_standard_not_the_references() {
    let program = concat!(
        "task t;\n  int x;\n  x = 5 + $unit::b;\nendtask\n",
        "bit b;\n",
        "module top; initial t; endmodule\n",
    );
    let ours = ours(program).unwrap();
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert!(
        ours[0].contains("is used before its declaration"),
        "{ours:?}"
    );
    let work = scratch_directory("unit-order");
    let source = work.join("top.sv");
    fs::write(&source, program).unwrap();
    for (name, _, version) in references() {
        let accepted = match name {
            "iverilog" => iverilog(&source, &work, 0),
            _ => verilator(&source),
        };
        accepted.unwrap_or_else(|error| {
            panic!("{name} {version} refuses the program, as §3.12.1 requires; update docs/name-resolution-coverage.md: {error}")
        });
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

/// A program with an interface port, and what Verilator 5.054 says of it
/// against what name resolution says: a fragment of the diagnostic of each,
/// or nothing when it elaborates the program.
struct Port<'a> {
    name: &'a str,
    program: &'a str,
    verilator: &'a str,
    ours: &'a [&'a str],
}

/// Runs each program through name resolution and both references, and holds
/// each to what the program says of it. Icarus Verilog 13.0 reads no
/// interface port: `module leaf(bus_a p)` and `module leaf(interface ib)`
/// are syntax errors to it, so it is no oracle for these programs and only
/// that refusal is checked.
fn check_ports(scratch: &str, programs: &[Port<'_>]) {
    let references = references();
    let work = scratch_directory(scratch);
    let mut failures = Vec::new();
    for (index, port) in programs.iter().enumerate() {
        let source = work.join(format!("case{index}.sv"));
        fs::write(&source, port.program).expect("the source");
        let ours = ours(port.program);
        eprintln!("case {index} ({}): {ours:?}", port.name);
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({}): iapyx: {error}", port.name));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, &work, index),
                _ => verilator(&source),
            };
            let as_expected = match (*simulator, &reference) {
                ("iverilog", Err(error)) => error.contains("syntax error"),
                (_, Ok(())) => port.verilator.is_empty(),
                (_, Err(error)) => error.contains(port.verilator) && !port.verilator.is_empty(),
            };
            if !as_expected {
                failures.push(format!(
                    "case {index} ({}): {simulator} {version} {reference:?}",
                    port.name
                ));
            }
        }
        let Ok(diagnostics) = &ours else {
            continue;
        };
        let as_expected = diagnostics.len() == port.ours.len()
            && port
                .ours
                .iter()
                .all(|fragment| diagnostics.iter().any(|line| line.contains(fragment)));
        if !as_expected {
            failures.push(format!(
                "case {index} ({}): iapyx {diagnostics:?}",
                port.name
            ));
        }
    }
    fs::remove_dir_all(&work).ok();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Verilator 5.054 reads a generic interface port and resolves it through
/// its connection in each instance of the element that declares it (IEEE
/// 1800 §25.3.3), as the resolver does, by name as by position (§23.3.2.1).
/// It also refuses a hierarchical reference that resolves through an
/// arrayed instance or a generate block, as §25.3 requires, and an ordered
/// connection past the last port of the header, which has no port to
/// connect to (§23.3.2.1). It compares the dimensions of an array of
/// interface ports with those of its actual as the resolver does (§25.3),
/// and the size of each of them, which is the value of a dimension
/// expression in the instance (§23.3.3.5). An array of instances takes one
/// element or subarray of an interface array to each instance, or the whole
/// actual to each where it has the dimensions of the port, and Verilator
/// 5.054 refuses a dimension count or size that fits neither, as the
/// resolver does (§23.3.3.5). These are the programs it elaborates and the
/// resolver reports nothing about, and the programs both refuse.
#[test]
fn interface_ports_agree_with_verilator() {
    check_ports(
        "interface-ports-agree",
        &[
        Port {
            name: "two_instances_wired_to_distinct_interfaces",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; logic y; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "passed_through_a_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); leaf u(.ib(ib)); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); mid m(.ib(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_named_by_the_connection",
            program: concat!(
                "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); leaf u(.ib(a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "element_of_an_instance_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr[1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "array_of_interface_ports_takes_an_instance_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib[2]); wire w = ib[1].x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_of_an_array_element",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module top; bus a[2](); leaf u(a[0].m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_of_a_whole_array_by_position",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(a.m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_of_a_whole_array_by_name",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "row_modport_by_position",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(a[0].m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "row_modport_by_name",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0].m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // An array of instances takes one element or subarray of an
        // interface array to each of its instances, or the whole actual to
        // each where it has the dimensions of the port (§23.3.3.5, §25.3).
        Port {
            name: "instance_array_takes_an_interface_array_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_an_interface_array_by_name",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_dimensional_instance_array_takes_a_two_dimensional_interface_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2][2](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_one_interface_each",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a(); leaf u[2](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_an_element_each",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2](.p(a[0])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_a_slice",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2](.p(a[0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_a_subarray",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](.p(a[0])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_dimensional_instance_array_takes_a_two_dimensional_slice",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2][2](.p(a[0:1][0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // An array of interface ports takes one subarray to each instance,
        // or the whole array where the port alone has its dimensions.
        Port {
            name: "instance_array_takes_subarrays_to_an_array_port_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_subarrays_to_an_array_port_by_name",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_a_modport_of_an_interface_array",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(bus.m p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](a.m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_of_a_port_forwarded_through_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module mid(bus q[2]); leaf u[2](q); endmodule\n",
                "module top; bus a[2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_with_an_implicit_name_connection",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p, input logic c); wire w = p.x & c; endmodule\n",
                "module top; bus p[2](); logic c; leaf u[2](.p, .c(c)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // The dimensions the instance array takes match it in count and in
        // size (§23.3.3.5). Verilator 5.054 reports each at the actual, as
        // the resolver does.
        Port {
            name: "instance_array_takes_dimensions_neither_it_nor_the_port_takes",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 2 dimensions; the instance array `u` of `leaf` takes 1 dimension and the port `p` of `leaf` takes none (a)"],
        },
        Port {
            name: "instance_array_with_more_dimensions_than_the_actual",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2][2](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 1 dimension; the instance array `u` of `leaf` takes 2 dimensions and the port `p` of `leaf` takes none (a)"],
        },
        Port {
            name: "instance_array_leaves_a_dimension_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2][2](); leaf u[2](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 3 dimensions; the instance array `u` of `leaf` takes 1 dimension and the port `p` of `leaf` takes 1 dimension (a)"],
        },
        Port {
            name: "two_dimensional_instance_array_at_a_two_dimensional_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2][2]); wire w = p[0][0].x; endmodule\n",
                "module top; bus a[2][2][2](); leaf u[2][2](.p(a)); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 3 dimensions; the instance array `u` of `leaf` takes 2 dimensions and the port `p` of `leaf` takes 2 dimensions (a)"],
        },
        Port {
            name: "two_dimensional_instance_array_at_a_one_dimensional_interface_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[2][2](.p(a)); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 1 dimension; the instance array `u` of `leaf` takes 2 dimensions and the port `p` of `leaf` takes none (a)"],
        },
        Port {
            name: "instance_array_with_fewer_instances_than_interfaces",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[3](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a)"],
        },
        Port {
            name: "instance_array_with_more_instances_than_interfaces",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[4](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 2 elements; the instance array `u` of `leaf` has 4 instances (a)"],
        },
        Port {
            name: "instance_array_with_another_size_than_a_modport_of_an_interface_array",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[3](a.m); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a.m` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a.m)"],
        },
        Port {
            name: "instance_array_with_another_size_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4][2](); leaf u[2](.p(a)); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 2 instances (a)"],
        },
        Port {
            name: "instance_array_sized_by_a_parameter",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; parameter N = 3; bus a[4](); leaf u[N](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a)"],
        },
        Port {
            name: "interface_array_sized_by_a_parameter_at_an_instance_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; parameter M = 4; bus a[M](); leaf u[3](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a)"],
        },
        // An index needs a dimension of the actual, at an array of
        // instances as elsewhere.
        Port {
            name: "excess_index_on_an_interface_array_at_an_instance_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2](.p(a[0][1])); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["instance array `a` requires 1 index, found 2 (a[0][1])"],
        },
        // An array of interface ports takes an actual with as many
        // dimensions as it declares (§25.3): a whole array, a subarray its
        // leading indices select, or a range that keeps its dimension.
        // Verilator 5.054 compares the dimensions as the resolver does.
        Port {
            name: "range_at_a_port_with_as_many_dimensions",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][2]); wire w = p[0][1].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "implicit_connection_of_an_array_with_as_many_dimensions",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus p[2](); leaf u(.p); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "width_select_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[0+:2])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // A single index consumes a dimension; a range keeps it.
        Port {
            name: "range_then_index_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0:1][0])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "index_then_range_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[1][0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "typed_array_port_forwarded_from_a_typed_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire y = p[0].x; endmodule\n",
                "module mid(bus q[2]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // Each dimension of the port has the size of the dimension of the
        // actual it corresponds to (§23.3.3.5): the value of a dimension
        // expression, a parameter's included, read in each instance.
        Port {
            name: "parameterized_port_with_the_size_of_its_actual",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter N = 2)(interface p[N]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf #(.N(3)) u(.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "indexed_range_with_the_size_of_the_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[3]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[1+:3])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "a_dimension_written_as_a_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[1:0]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_dimensional_array_at_a_one_dimensional_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)"],
        },
        Port {
            name: "two_dimensional_array_at_a_one_dimensional_port_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(a); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)"],
        },
        Port {
            name: "one_dimensional_array_at_a_two_dimensional_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][2]); wire w = p[0][1].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2x2, and expression which is an interface array of size 2",
            ours: &["`a` is an array of 1 dimension; the port `p` of `leaf` is an array of 2 dimensions of interface ports (a)"],
        },
        Port {
            name: "subarray_with_more_dimensions_than_the_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2][2](); leaf u(.p(a[0])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a[0]` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a[0])"],
        },
        Port {
            name: "element_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a[0])); endmodule\n",
            ),
            verilator: "mismatch between port which is an array, and expression which is not an array",
            ours: &["`a[0]` is not an array; the port `p` of `leaf` is an array of 1 dimension of interface ports (a[0])"],
        },
        Port {
            name: "modport_of_a_two_dimensional_array_at_a_one_dimensional_port",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a.m)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a.m` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a.m)"],
        },
        Port {
            name: "range_with_more_dimensions_than_the_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0:1])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a[0:1]` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a[0:1])"],
        },
        Port {
            name: "implicit_connection_of_an_array_with_more_dimensions",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus p[2][2](); leaf u(.p); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`p` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (p)"],
        },
        Port {
            name: "two_dimensional_array_at_a_typed_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)"],
        },
        Port {
            name: "typed_array_port_forwarded_from_a_port_with_another_rank",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire y = p[0].x; endmodule\n",
                "module mid(bus q[2][2]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[2][2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`q` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (q)"],
        },
        Port {
            name: "index_on_a_scalar_interface_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a(); leaf u(a[0]); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["`a` is not an array and cannot be indexed (a[0])"],
        },
        Port {
            name: "excess_index_on_an_interface_array_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a[0][0])); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["instance array `a` requires 1 index, found 2 (a[0][0])"],
        },
        // A dimension of the actual with another size than the dimension of
        // the port it corresponds to (§23.3.3.5), by position, through a
        // modport, as an implicit connection, a range, a subarray and in one
        // dimension of two; Verilator 5.054 names the two sizes.
        Port {
            name: "instance_array_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "instance_array_with_another_size_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(a); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "modport_of_an_array_with_another_size",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a.m)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a.m` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a.m)"],
        },
        Port {
            name: "implicit_connection_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus p[3](); leaf u(.p); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`p` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (p)"],
        },
        Port {
            name: "range_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a[0:1])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 4, and expression which is an interface array of size 2",
            ours: &["`a[0:1]` is an array of 2 elements; the port `p` of `leaf` is an array of interface ports with 4 elements (a[0:1])"],
        },
        Port {
            name: "indexed_range_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[3]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[1+:2])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 3, and expression which is an interface array of size 2",
            ours: &["`a[1+:2]` is an array of 2 elements; the port `p` of `leaf` is an array of interface ports with 3 elements (a[1+:2])"],
        },
        Port {
            name: "subarray_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[3]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 3, and expression which is an interface array of size 2",
            ours: &["`a[0]` is an array of 2 elements; the port `p` of `leaf` is an array of interface ports with 3 elements (a[0])"],
        },
        Port {
            name: "one_dimension_of_two_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][3]); wire w = p[0][0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2x3, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2x2 elements; the port `p` of `leaf` is an array of interface ports with 2x3 elements (a)"],
        },
        // The size is the value of the dimension expression in the instance.
        Port {
            name: "a_parameterized_port_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter N = 2)(interface p[N]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "an_actual_whose_size_is_a_localparam",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; localparam N = 3; bus a[N](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "another_size_in_one_instance",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module mid; parameter N = 2; bus a[N](); leaf u(.p(a)); endmodule\n",
                "module top; mid m1(); mid #(.N(3)) m2(); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a in the instance `top.m2.u`)"],
        },
        // An array forwarded through a port, a port of an interface and a
        // hierarchical actual are compared where they are connected.
        Port {
            name: "forwarded_through_a_port_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire y = p[0].x; endmodule\n",
                "module mid(bus q[3]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[3](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`q` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (q)"],
        },
        Port {
            name: "a_port_of_an_interface_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "interface outer(bus p[2]); wire w = p[0].x; endinterface\n",
                "module top; bus a[3](); outer o(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `outer` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "a_hierarchical_actual_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module holder; bus a[3](); endmodule\n",
                "module top; holder h(); leaf u(.p(h.a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`h.a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (h.a)"],
        },
        Port {
            name: "index_on_a_modport",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module top; bus a(); leaf u(a.m[0]); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &["`m` is not an array and cannot be indexed (a.m[0])"],
        },
        Port {
            name: "range_on_a_modport",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(bus p); wire y = p.x; endmodule\n",
                "module top; bus a(); leaf u(.p(a.m[3:0])); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["`m` is not an array and cannot be indexed (a.m[3:0])"],
        },
        Port {
            name: "index_on_the_modport_of_an_array_element",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module top; bus a[2](); leaf u(a[0].m[0]); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &["`m` is not an array and cannot be indexed (a[0].m[0])"],
        },
        Port {
            name: "index_on_the_modport_of_a_whole_array",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(a.m[0]); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &["`m` is not an array and cannot be indexed (a.m[0])"],
        },
        Port {
            name: "instance_in_a_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); leaf u(.ib(a)); end endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "wildcard_for_the_other_ports",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a b(); leaf u(.*, .ib(b)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "typed_port_takes_an_instance_a_modport_and_a_port",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "module leaf(bus_a p, bus_a q); wire w = p.x & q.x; endmodule\n",
                "module mid(bus_a r); leaf u(.p(r), .q(r.m)); endmodule\n",
                "module top; bus_a a(); mid m(.r(a)); leaf v(.p(a), .q(a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "typed_port_through_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); leaf u(.q(ib)); endmodule\n",
                "module leaf(bus_a q); wire w = q.x; endmodule\n",
                "module top; bus_a a(); mid m(.ib(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "member_of_one_interface_only",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; logic y; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; assign ib.y = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule\n",
            ),
            verilator: "Can't find definition of 'y'",
            ours: &["`y` is not declared in interface `bus_a` (ib.y in the instance `top.u`)"],
        },
        Port {
            name: "a_net_connected_to_a_generic_port",
            program: concat!(
                "module leaf(interface ib); endmodule\n",
                "module top; wire w; leaf u(.ib(w)); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface",
            ours: &["`w` is a net; the port `ib` of `leaf` is an interface port (w)"],
        },
        Port {
            name: "a_net_connected_to_a_typed_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(bus_a p); endmodule\n",
                "module top; wire w; leaf u(.p(w)); endmodule\n",
            ),
            verilator: "Interface 'bus_a' not connected",
            ours: &["`w` is a net; the port `p` of `leaf` is an interface port (w)"],
        },
        Port {
            name: "modport_the_connected_interface_lacks",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(interface.m ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule\n",
            ),
            verilator: "Modport not found under interface 'bus_b'",
            ours: &["interface `bus_b` has no modport `m`, which the port `ib` of `leaf` names (b)"],
        },
        Port {
            name: "member_outside_the_modport_a_generic_port_names",
            program: concat!(
                "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
                "module leaf(interface.m ib); wire w = ib.y; endmodule\n",
                "module top; bus_a a(); leaf u(.ib(a)); endmodule\n",
            ),
            verilator: "Can't find definition of 'y'",
            ours: &["`y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y)"],
        },
        Port {
            name: "member_missing_through_a_passed_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic y; endinterface\n",
                "module mid(interface ib); leaf u(.ib(ib)); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule\n",
            ),
            verilator: "Can't find definition of 'x'",
            ours: &["`x` is not declared in interface `bus_b` (ib.x in the instance `top.m2.u`)"],
        },
        Port {
            name: "top_level_port_nothing_connects",
            program: "module top(interface ib); assign ib.x = 1; endmodule\n",
            verilator: "Parameter type without default value is never given value",
            ours: &["`ib` is a generic interface port, and nothing is connected to it (ib.x)"],
        },
        Port {
            name: "open_port_a_member_is_read_through",
            program: concat!(
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; leaf u(.ib()); endmodule\n",
            ),
            verilator: "Interface port 'ib' is not connected",
            ours: &["`ib` is a generic interface port, and nothing is connected to it (ib.x)"],
        },
        Port {
            name: "typed_port_wired_to_another_interface",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(bus_a p); endmodule\n",
                "module top; bus_b b(); leaf u(.p(b)); endmodule\n",
            ),
            verilator: "Interface 'bus_a' not connected",
            ours: &["`b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
        },
        Port {
            name: "typed_port_through_a_generic_port_of_another_interface",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic y; endinterface\n",
                "module mid(interface ib); leaf u(.q(ib)); endmodule\n",
                "module leaf(bus_a q); wire w = q.x; endmodule\n",
                "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule\n",
            ),
            verilator: "Port 'q' expects 'bus_a' interface but pin connects 'bus_b'",
            ours: &[
                "`ib` is an interface port of interface `bus_b`; the port `q` of `leaf` is an instance of interface `bus_a` (ib in the instance `top.m2.u`)",
            ],
        },
        Port {
            name: "instance_array_connected_without_an_index",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr)); endmodule\n",
            ),
            verilator: "Illegal port connection 'ib'",
            ours: &["instance array `arr` requires an index (arr)"],
        },
        // A connection by position gives the port at that position in the
        // header what a connection by name gives it (§23.3.2.1).
        Port {
            name: "instance_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); leaf u(a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u(a.m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "parenthesized_interface_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u((a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "parenthesized_modport_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u((a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "parenthesized_interface_connected_by_name",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u(.ib((a))); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "position_after_a_data_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(a, c); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "position_before_a_data_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(input logic c, interface ib); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(c, a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "passed_through_a_port_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); leaf u(ib); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); mid m(a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "element_of_an_instance_array_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a arr[2](); leaf u(arr[1]); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "array_of_interface_ports_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib[2]); wire w = ib[1].x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(arr); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_instances_connected_by_position_to_distinct_interfaces",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(a); leaf v(b); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "non_ansi_interface_port_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(p, c);\n",
                "  bus_a p;\n",
                "  input c;\n",
                "  wire w = p.x & c;\n",
                "endmodule\n",
                "module top; logic c; bus_a a(); leaf u(a, c); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_in_a_generate_block_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); leaf u(a); end endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // The example of §25.5.3.
        Port {
            name: "modports_of_the_2553_example_connected_by_position",
            program: concat!(
                "interface simple_bus (input logic clk);\n",
                "logic req, gnt;\n",
                "modport slave (input req, clk, output gnt);\n",
                "modport master (input gnt, clk, output req);\n",
                "endinterface: simple_bus\n",
                "module memMod(interface a);\n",
                "always @(posedge a.clk) a.gnt <= a.req;\n",
                "endmodule\n",
                "module cpuMod(interface b);\n",
                "wire w = b.req & b.clk;\n",
                "endmodule\n",
                "module top;\n",
                "logic clk = 0;\n",
                "simple_bus sb_intf(clk);\n",
                "memMod mem(sb_intf.slave);\n",
                "cpuMod cpu(sb_intf.master);\n",
                "endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // What reaches an interface port by position is what reaches it by
        // name (§25.3), and an interface port cannot be left unconnected
        // (§23.3.3.4).
        Port {
            name: "blank_connection_to_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(, c); endmodule\n",
            ),
            verilator: "Interface port 'ib' is not connected to interface/modport pin expression",
            ours: &["`ib` is a generic interface port, and nothing is connected to it (ib.x)"],
        },
        Port {
            name: "typed_port_wired_by_position_to_another_interface",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(bus_a p); wire w = p.x; endmodule\n",
                "module top; bus_b b(); leaf u(b); endmodule\n",
            ),
            verilator: "Interface 'bus_a' not connected",
            ours: &["`b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
        },
        Port {
            name: "a_net_connected_by_position_to_a_generic_port",
            program: concat!(
                "module leaf(interface ib); endmodule\n",
                "module top; wire w; leaf u(w); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface",
            ours: &["`w` is a net; the port `ib` of `leaf` is an interface port (w)"],
        },
        Port {
            name: "a_module_instance_connected_by_position",
            program: concat!(
                "module other; endmodule\n",
                "module leaf(interface ib); endmodule\n",
                "module top; other o(); leaf u(o); endmodule\n",
            ),
            verilator: "Expected an interface but 'o' is not an interface",
            ours: &["`o` is an instance of module `other`; the port `ib` of `leaf` is an interface port (o)"],
        },
        Port {
            name: "a_concatenation_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); endmodule\n",
                "module top; bus_a a(); leaf u({a}); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`{a}` is not an interface instance, a modport or an interface port; the port `ib` of `leaf` is an interface port ({a})"],
        },
        Port {
            name: "a_modport_the_interface_lacks_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(interface.m ib); assign ib.x = 1; endmodule\n",
                "module top; bus_b b(); leaf u(b); endmodule\n",
            ),
            verilator: "Modport not found under interface 'bus_b'",
            ours: &["interface `bus_b` has no modport `m`, which the port `ib` of `leaf` names (b)"],
        },
        Port {
            name: "one_of_two_instances_left_unconnected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); leaf u(a); leaf v(); endmodule\n",
            ),
            verilator: "Interface port 'ib' is not connected to interface/modport pin expression",
            ours: &["`ib` is a generic interface port, and nothing is connected to it in the instance `top.v` (ib.x)"],
        },
        // A hierarchical reference connected to an interface port "shall
        // refer to an interface instance and shall not resolve through an
        // arrayed instance or a generate block" (§25.3). Verilator 5.054
        // refuses every hierarchical reference to an interface; these are
        // refused as the resolver refuses them.
        Port {
            name: "hierarchical_actual_through_an_arrayed_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(.ib(h[0].a)); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`h[0].a` resolves through the arrayed instance `h`"],
        },
        Port {
            name: "hierarchical_actual_through_an_arrayed_instance_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(h[0].a); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`h[0].a` resolves through the arrayed instance `h`"],
        },
        Port {
            name: "hierarchical_actual_through_an_unindexed_arrayed_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(.ib(h.a)); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &["`h.a` resolves through the arrayed instance `h`"],
        },
        Port {
            name: "gate_connected_to_an_unused_interface_port",
            program: concat!(
                "module holder; wire y, x; buf b(y,x); endmodule\n",
                "module leaf(interface p); endmodule\n",
                "module top; holder h[2](); leaf u(h.b); endmodule\n",
            ),
            verilator: "Can't find definition of 'b'",
            ours: &["`h.b` is a gate instance; the port `p` of `leaf` is an interface port"],
        },
        Port {
            name: "nested_generate_in_an_array_of_interfaces",
            program: concat!(
                "interface bus; endinterface\n",
                "interface wrapper; if (1) begin : inner bus a(); end endinterface\n",
                "module leaf(interface q); endmodule\n",
                "module top; if (1) begin : outer wrapper h[2](); end\n",
                "leaf u(outer.h.inner.a); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &["`outer.h.inner.a` resolves through the generate block `outer`"],
        },
        Port {
            name: "hierarchical_actual_through_a_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); end\n",
                "leaf u(.ib(g.a)); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &["`g.a` resolves through the generate block `g`"],
        },
        Port {
            name: "hierarchical_actual_through_a_loop_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; for (genvar i = 0; i < 2; i++) begin : blk bus_a a(); end\n",
                "leaf u(.ib(blk[0].a)); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`blk[0].a` resolves through the loop generate block `blk`"],
        },
        Port {
            name: "member_missing_in_one_of_two_instances_wired_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; logic y; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; assign ib.y = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(a); leaf v(b); endmodule\n",
            ),
            verilator: "Can't find definition of 'y'",
            ours: &["`y` is not declared in interface `bus_a` (ib.y in the instance `top.u`)"],
        },
        // "Positional and named module port connections shall not be mixed
        // in the same module instantiation" (§23.3.2).
        Port {
            name: "circular_interface_actual",
            program: concat!(
                "module leaf(interface p); wire w=p.x; endmodule\n",
                "module top; leaf u(u.p); endmodule\n",
            ),
            verilator: "Expected an interface but 'p' is not an interface",
            ours: &["circular interface connection for port `p` of `leaf` (u.p)"],
        },
        Port {
            name: "positional_and_named_connections_mixed",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(c, .ib(a)); endmodule\n",
            ),
            verilator: "Mixing positional and .*/named instantiation connection",
            ours: &["positional and named port connections shall not be mixed in one instantiation of `leaf`"],
        },
        // "The port expressions listed for the module instance shall be in
        // the same order as the ports listed in the module declaration"
        // (§23.3.2.1): past the last port of the header, a connection has
        // no port to connect to.
        Port {
            name: "ordered_connection_past_the_ports",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(a, c, c); endmodule\n",
            ),
            verilator: "Pin not found",
            ours: &["`leaf` declares 2 ports; ordered connection 3 (`c`) has no port"],
        },
    ]);
}

/// Where Verilator 5.054 differs from IEEE 1800-2017 on a generic interface
/// port, the resolver follows the standard. §25.3.3: "An implicit port
/// cannot be used to reference a generic interface. A named port shall be
/// used"; Verilator accepts `.ib` and `.*`. §23.8 and §25.3.3: an upward name
/// reaches a generic interface port of an enclosing instance, and §25.3
/// lets the actual of an interface port be a hierarchical reference to an
/// interface instance; Verilator refuses both. §25.3: a hierarchical
/// reference connected to an interface port "shall not resolve through an
/// arrayed instance or a generate block"; Verilator accepts it for a port
/// that declares its interface. §25.5.3 connects a modport to a generic
/// interface port, by name as by position, to restrict the members the port
/// reaches; Verilator accepts a member outside the modport. §25.3 lets the
/// actual of an interface port be an interface port of the instantiating
/// element; Verilator reads no array of generic interface ports forwarded
/// through a port.
#[test]
fn interface_port_disagreements_with_verilator_follow_the_standard() {
    check_ports(
        "interface-ports-differ",
        &[
        Port {
            name: "implicit_dot_name_connection",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a ib(); leaf u(.ib); endmodule\n",
            ),
            verilator: "",
            ours: &["an implicit connection cannot give the generic interface port `ib` of `leaf` an interface; connect it by name, `.ib(expr)` (.ib)"],
        },
        Port {
            name: "wildcard_connection",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a ib(); leaf u(.*); endmodule\n",
            ),
            verilator: "",
            ours: &["an implicit connection cannot give the generic interface port `ib` of `leaf` an interface; connect it by name, `.ib(expr)` (.*)"],
        },
        Port {
            name: "upward_reference_to_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); child c(); endmodule\n",
                "module child; wire z; assign z = ib.x; endmodule\n",
                "module top; bus_a a(); mid m(.ib(a)); endmodule\n",
            ),
            verilator: "Can't find definition of scope/variable: 'ib'",
            ours: &[],
        },
        Port {
            name: "hierarchical_reference_to_an_interface_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u(.ib(top.a)); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &[],
        },
        // §25.3: a hierarchical reference connected to an interface port
        // "shall not resolve through an arrayed instance or a generate
        // block". Verilator 5.054 accepts the reference for a port that
        // declares its interface; the resolver refuses it as for a generic
        // port.
        Port {
            name: "typed_port_through_an_arrayed_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(.p(h[0].a)); endmodule\n",
            ),
            verilator: "",
            ours: &["`h[0].a` resolves through the arrayed instance `h`; the actual of the interface port `p` of `leaf`"],
        },
        Port {
            name: "typed_port_through_an_arrayed_instance_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(h[0].a); endmodule\n",
            ),
            verilator: "",
            ours: &["`h[0].a` resolves through the arrayed instance `h`; the actual of the interface port `p` of `leaf`"],
        },
        // The same at an array of instances: taking one element of an
        // interface array to each instance does not let the actual resolve
        // through an arrayed instance (§25.3, §23.3.3.5).
        Port {
            name: "typed_port_through_an_arrayed_instance_at_an_instance_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u[4](.p(h[0].a)); endmodule\n",
            ),
            verilator: "",
            ours: &["`h[0].a` resolves through the arrayed instance `h`; the actual of the interface port `p` of `leaf`"],
        },
        Port {
            name: "typed_port_through_a_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); end\n",
                "leaf u(.p(g.a)); endmodule\n",
            ),
            verilator: "",
            ours: &["`g.a` resolves through the generate block `g`; the actual of the interface port `p` of `leaf`"],
        },
        Port {
            name: "member_outside_the_modport_a_positional_connection_names",
            program: concat!(
                "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
                "module leaf(interface ib); wire w = ib.y; endmodule\n",
                "module top; bus_a a(); leaf u(a.m); endmodule\n",
            ),
            verilator: "",
            ours: &["`y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y)"],
        },
        Port {
            name: "modport_forwarded_from_a_generic_interface_port",
            program: concat!(
                "interface bus_a; wire x; modport m(input x); endinterface\n",
                "module leaf(interface q); wire w = q.x; endmodule\n",
                "module mid(interface p); leaf u(p.m); endmodule\n",
                "module top; bus_a a(); mid first(a); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &[],
        },
        Port {
            name: "modport_forwarded_from_a_local_holders_port",
            program: concat!(
                "interface good; wire x; modport m(input x); endinterface\n",
                "module holder(interface p); endmodule\n",
                "module leaf(interface q); wire w=q.x; endmodule\n",
                "module mid(interface p); holder h(p); leaf u(h.p.m); endmodule\n",
                "module top; good a(); mid first(a); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &[],
        },
        Port {
            name: "interface_actual_forwarded_through_an_interfaces_own_port",
            program: concat!(
                "interface inner; wire x; endinterface\n",
                "interface outer(interface pp); endinterface\n",
                "module leaf(interface q); wire w=q.x; endmodule\n",
                "module mid(interface p); leaf u(p.pp); endmodule\n",
                "module top; inner a(); outer b(a); mid m(b); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &[],
        },
        Port {
            name: "renamed_non_ansi_interface_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(.external(p)); bus p; wire y=p.x; endmodule\n",
                "module top; bus b(); leaf u(b); endmodule\n",
            ),
            verilator: "Unsupported: complex ports",
            ours: &[],
        },
        Port {
            name: "modport_alias_forwarded_through_a_typed_port",
            program: concat!(
                "interface bus; wire x; modport m(input .sense(x)); endinterface\n",
                "module leaf(interface q); wire w=q.sense; endmodule\n",
                "module mid(bus p); leaf u(p); endmodule\n",
                "module top; bus a(); mid child(a.m); endmodule\n",
            ),
            verilator: "internal fault",
            ours: &[],
        },
        // §25.3: the actual of an interface port can be an interface port
        // of the instantiating element, an array of them included, which
        // has the dimensions its declaration gives it. Verilator 5.054
        // reads no array of generic interface ports forwarded through a
        // port, with the dimensions matched or not; the resolver reads it.
        Port {
            name: "generic_array_port_forwarded_from_a_generic_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module mid(interface q[2]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface and 'q' is of type 'BRACKETARRAYDTYPE'",
            ours: &[],
        },
        Port {
            name: "element_of_a_generic_array_port_forwarded_to_a_generic_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module mid(interface q[2]); leaf u(q[0]); endmodule\n",
                "module top; bus a[2](); mid v(a); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface and 'q' is of type 'BRACKETARRAYDTYPE'",
            ours: &[],
        },
    ]);
}
