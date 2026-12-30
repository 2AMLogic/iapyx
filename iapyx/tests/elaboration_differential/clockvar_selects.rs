//! Clockvars have the dimensions of their underlying signals (§11.5.1, §14.3).

use super::*;

const DECLARATIONS: &str = "
  logic clk;
  logic [3:0] q, d;
  logic [1:0][3:0] matrix;
  clocking cb @(posedge clk);
    output q, matrix;
    input d;
  endclocking
";

#[test]
fn clockvar_reads_and_drives_select_one_dimension_at_a_time() {
    let work = Scratch::new("iapyx-elab", "clockvar-selects");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for hierarchy in [false, true] {
        for (statement, excess) in [
            ("cb.q[2][1] <= 1;", Some("[1]")),
            ("x = cb.d[2][1];", Some("[1]")),
            ("cb.q[2] <= 1;", None),
            ("cb.q[3:2] <= 1;", None),
            ("cb.matrix[1][2] <= 1;", None),
            ("x = cb.d[2];", None),
        ] {
            let module = if hierarchy {
                format!("module child;{DECLARATIONS}endmodule\nmodule top; child u();")
            } else {
                format!("module top;{DECLARATIONS}")
            };
            let statement = if hierarchy {
                statement.replace("cb.", "u.cb.")
            } else {
                statement.to_owned()
            };
            let program = format!("{module}\n  logic x;\n  initial {statement}\nendmodule\n");
            let parsed = Language::SystemVerilog.parse(&program);
            assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
            if let Some(excess) = excess {
                let [error] = found.diagnostics.as_slice() else {
                    panic!("{statement}: {}", found.render());
                };
                assert_eq!(error.code, Code::Clocking, "{}", found.render());
                let location = error.loc.expect("located select");
                assert_eq!(
                    location.start as usize,
                    program.rfind(excess).unwrap(),
                    "{}",
                    found.render()
                );
                assert_eq!(found.design.sources().text(location), Some(excess));
                assert!(found.has_errors());
            } else {
                assert!(
                    found.design.is_complete() && found.diagnostics.is_empty(),
                    "{statement}: {}",
                    found.render()
                );
            }
            fs::write(&source, &program).unwrap();
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
                if *simulator == "iverilog" {
                    assert!(
                        !accepted && stderr.contains("syntax error"),
                        "{simulator} {version}, {statement}: {stderr}"
                    );
                } else {
                    assert_eq!(
                        accepted,
                        excess.is_none(),
                        "{simulator} {version}, {statement}: {stderr}"
                    );
                    if excess.is_some() {
                        assert!(
                            stderr.contains("select"),
                            "{simulator} {version}, {statement}: {stderr}"
                        );
                    }
                }
            }
        }
    }
}

/// A clockvar written `name = expression` has the dimensions of the
/// expression (§14.5), whatever the object of its own name is declared as.
#[test]
fn explicitly_bound_clockvars_have_the_dimensions_of_their_expression() {
    let work = Scratch::new("iapyx-elab", "clockvar-bound-selects");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for hierarchy in [false, true] {
        for direction in ["input", "output"] {
            for (tap, bound, select, excess, verilator_accepts) in [
                ("", "bus", "[2]", None, true),
                ("", "bus[3:2]", "[0]", None, true),
                ("", "bus[2+:1]", "[0]", Some("[0]"), false),
                ("", "matrix", "[0:0][0][2]", None, true),
                ("", "matrix", "[0:0][0][2][1]", Some("[1]"), false),
                // The indexed form keeps the same two dimensions in iapyx.
                ("", "matrix", "[0+:1][0][2]", None, false),
                ("", "words", "[1:0][0][2]", None, true),
                ("", "words", "[1:0][0][2][1]", Some("[1]"), false),
                ("", "matrix[1]", "[2]", None, true),
                ("", "matrix[0:0]", "[0][2]", None, true),
                ("", "matrix[0:0]", "[0][2][1]", Some("[1]"), false),
                // Verilator refuses the second index on this indexed slice.
                ("", "matrix[0+:1]", "[0][2]", None, false),
                ("", "{bus[1], bus[0]}", "[1]", None, true),
                ("[3:0]", "bus[0]", "[0]", Some("[0]"), false),
                ("[3:0]", "matrix[1]", "[2][0]", Some("[0]"), false),
            ] {
                // A concatenation of nets or variables is driven as well,
                // and is sampled alone here.
                if direction == "output" && bound.starts_with('{') {
                    continue;
                }
                let declarations = format!(
                    "\n  logic clk;\n  logic {tap} tap;\n  logic [3:0] bus;\n  \
                     logic [1:0][3:0] matrix;\n  logic [3:0] words [1:0];\n  \
                     clocking cb @(posedge clk);\n    \
                     {direction} tap = {bound};\n  endclocking\n"
                );
                let (module, path) = if hierarchy {
                    (
                        format!("module child;{declarations}endmodule\nmodule top; child u();"),
                        "u.cb",
                    )
                } else {
                    (format!("module top;{declarations}"), "cb")
                };
                let statement = if direction == "input" {
                    format!("x = {path}.tap{select};")
                } else {
                    format!("{path}.tap{select} <= 1;")
                };
                let program = format!("{module}\n  logic x;\n  initial {statement}\nendmodule\n");
                check_binding(
                    &program,
                    excess,
                    verilator_accepts,
                    &source,
                    &model,
                    &references,
                );
            }
        }
    }
}

#[test]
fn clockvar_selects_follow_the_resolved_result_in_either_declaration_order() {
    let work = Scratch::new("iapyx-elab", "clockvar-result");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for (direction, bound) in [
        ("input", "u.bus"),
        ("output", "u.bus"),
        ("input", "u.matrix[0]"),
        ("input", "sample()"),
        ("input", "bus + bus"),
        ("input", "{2{bus}}"),
    ] {
        let block = format!("clocking cb @(posedge clk); {direction} tap = {bound}; endclocking");
        for (select, excess) in [("[2]", None), ("[2][1]", Some("[1]"))] {
            let usage = if direction == "input" {
                format!("initial x = cb.tap{select};")
            } else {
                format!("initial cb.tap{select} <= 1;")
            };
            for (first, second) in [(&usage, &block), (&block, &usage)] {
                let program = format!(
                    "
module leaf; logic [3:0] bus; logic [1:0][3:0] matrix; endmodule
module top;
  leaf u();
  logic clk, x, tap;
  logic [3:0] bus;
  function automatic logic [3:0] sample(); return bus; endfunction
  {first}
  {second}
endmodule
"
                );
                check_binding(
                    &program,
                    excess,
                    excess.is_none(),
                    &source,
                    &model,
                    &references,
                );
            }
        }
    }
}

#[test]
fn clockvars_can_bind_to_a_bus_slice_through_an_indexed_instance() {
    let work = Scratch::new("iapyx-elab", "clockvar-indexed-instance");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for direction in ["input", "output"] {
        for (select, excess) in [("[0]", None), ("[leaves[1].index][0]", Some("[0]"))] {
            let statement = if direction == "input" {
                format!("x = cb.tap{select};")
            } else {
                format!("cb.tap{select} <= 1;")
            };
            let program = format!(
                "
module leaf; logic [3:0] bus; logic index; endmodule
module top;
  leaf leaves[1:0]();
  logic clk, x, tap;
  clocking cb @(posedge clk); {direction} tap = leaves[0].bus[2+:2]; endclocking
  initial {statement}
endmodule
"
            );
            check_binding(
                &program,
                excess,
                excess.is_none(),
                &source,
                &model,
                &references,
            );
        }
    }
}

#[test]
fn clockvar_selects_use_the_types_of_fixed_unpacked_slices() {
    let work = Scratch::new("iapyx-elab", "clockvar-unpacked-slices");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for direction in ["input", "output"] {
        for (binding, name, selects, extra) in [
            ("q", "q", "[$size(words[0:1])]", "[1]"),
            ("q", "q", "[2+:$size(words[1+:2])-1]", "[0]"),
            ("q", "q", "[$size(u.words[2-:2])]", "[1]"),
            ("tap = words[0:1][0][2]", "tap", "", "[0]"),
            ("tap = u.words[0:1][0][2]", "tap", "", "[0]"),
        ] {
            for excess in [None, Some(extra)] {
                let clockvar = format!("cb.{name}{selects}{}", excess.unwrap_or_default());
                let statement = if direction == "input" {
                    format!("x = {clockvar};")
                } else {
                    format!("{clockvar} <= 1'b1;")
                };
                let program = format!(
                    "
module leaf; logic [3:0] words [0:3]; endmodule
module top;
  leaf u();
  logic clk, x, tap;
  logic [3:0] q, words [0:3];
  clocking cb @(posedge clk); {direction} {binding}; endclocking
  initial {statement}
endmodule
"
                );
                check_binding(
                    &program,
                    excess,
                    excess.is_none(),
                    &source,
                    &model,
                    &references,
                );
            }
        }
    }
}

#[test]
fn clockvars_computed_from_hierarchical_names_have_their_result_type() {
    let work = Scratch::new("iapyx-elab", "clockvar-hierarchical-result");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for bound in [
        "u.bus + u.bus",
        "{2{u.bus}}",
        "{u.bus, u.bus}",
        "u.matrix[0] + u.bus",
        "u.bus[1:0]",
        "clk ? u.bus : u.bus",
        "u.sample() + u.bus",
        "u.sample()",
        "$root.top.u.bus & u.bus",
    ] {
        for (select, excess) in [("[1]", None), ("[1][0]", Some("[0]"))] {
            let program = format!(
                "
module leaf;
  logic [3:0] bus;
  logic [1:0][3:0] matrix;
  function automatic logic [3:0] sample(); return bus; endfunction
endmodule
module top;
  leaf u();
  logic clk, x, tap;
  clocking cb @(posedge clk); input tap = {bound}; endclocking
  initial x = cb.tap{select};
endmodule
"
            );
            check_binding(
                &program,
                excess,
                excess.is_none(),
                &source,
                &model,
                &references,
            );
        }
    }
}

#[test]
fn a_clockvar_bound_to_an_element_of_a_hierarchical_array_is_that_array() {
    let work = Scratch::new("iapyx-elab", "clockvar-array-element");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for (direction, statement, accepted) in [
        ("input", "x = cb.row;", false),
        ("input", "destination = cb.row;", true),
        ("output", "cb.row <= x;", false),
        ("output", "cb.row <= destination;", true),
    ] {
        let program = format!(
            "
module leaf; logic data [3:0][1:0]; endmodule
module top;
  leaf u();
  logic clk, x;
  logic row [1:0], destination [1:0];
  clocking cb @(posedge clk); {direction} row = u.data[0]; endclocking
  initial {statement}
endmodule
"
        );
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
        if accepted {
            assert!(
                found.design.is_complete() && found.diagnostics.is_empty(),
                "{program}{}",
                found.render()
            );
        } else {
            let [error] = found.diagnostics.as_slice() else {
                panic!("{program}{}", found.render());
            };
            assert_eq!(error.code, Code::Assignment, "{}", found.render());
        }
        fs::write(&source, &program).unwrap();
        for (simulator, _, version) in &references {
            // Icarus Verilog refuses every clocking block.
            if *simulator == "iverilog" {
                continue;
            }
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (found, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert_eq!(found, accepted, "{simulator} {version}, {program}{stderr}");
        }
    }
}

/// A binding that reads its own clockvar has no type (§14.5). Verilator
/// stops with an internal error on it, and Icarus Verilog refuses the block.
#[test]
fn a_clockvar_binding_that_reads_itself_stops_both_references() {
    let work = Scratch::new("iapyx-elab", "clockvar-binding-cycle");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for blocks in [
        "clocking cb @(posedge clk); input p = cb.p; endclocking",
        "clocking cb @(posedge clk); input p = cb.q; input q = cb.p; endclocking",
        "clocking cb @(posedge clk); input p = cc.q; endclocking\n  \
         clocking cc @(posedge clk); input q = cd.r; endclocking\n  \
         clocking cd @(posedge clk); input r = cb.p; endclocking",
    ] {
        let program = format!(
            "module top;\n  logic clk, x, p, q, r;\n  {blocks}\n  initial x = cb.p;\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
        let [error] = found.diagnostics.as_slice() else {
            panic!("{program}{}", found.render());
        };
        assert_eq!(error.code, Code::Clocking, "{}", found.render());
        fs::write(&source, &program).unwrap();
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            let reason = if *simulator == "iverilog" {
                "syntax error"
            } else {
                "circular, but without value"
            };
            assert!(
                !accepted && stderr.contains(reason),
                "{simulator} {version}, {program}{stderr}"
            );
        }
    }
}

/// Each bracket selects from the preceding result. A one-bit result of a
/// vector slice has no further dimension (§7.4.6, §11.5.1).
#[test]
fn a_clockvar_part_select_has_the_dimensions_of_its_result() {
    let work = Scratch::new("iapyx-elab", "clockvar-part-selects");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for statement in ["x = cb.d", "cb.q"] {
        for (select, excess) in [
            ("[3:1][1]", None),
            ("[3:1][2:1][1]", None),
            ("[1+:2][1]", None),
            ("[2+:1]", None),
            ("[2+:1][0]", Some("[0]")),
            ("[2+:WIDTH][0]", Some("[0]")),
            ("[2-:1][0]", Some("[0]")),
            ("[2:2][0]", Some("[0]")),
            ("[3:1][1][1]", Some("[1]")),
        ] {
            let assignment = if statement.starts_with('x') {
                format!("{statement}{select};")
            } else {
                format!("{statement}{select} <= 1;")
            };
            let program = format!(
                "module top;{DECLARATIONS}\n  logic x;\n  initial begin\n    \
                 localparam int WIDTH = 1;\n    {assignment}\n  end\nendmodule\n"
            );
            check_binding(
                &program,
                excess,
                excess.is_none(),
                &source,
                &model,
                &references,
            );
        }
    }
}

/// The type of a hierarchical name holds where a replication count reads it
/// with `$bits` (§11.4.12.1, §20.6.2).
#[test]
fn a_replication_count_of_a_binding_reads_a_hierarchical_type() {
    let work = Scratch::new("iapyx-elab", "clockvar-replication-count");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for (select, excess) in [("[2]", None), ("[2][1]", Some("[1]"))] {
        let program = format!(
            "
module leaf; logic [3:0] bus; endmodule
module top;
  leaf u();
  logic clk, tap, x;
  clocking cb @(posedge clk); input tap = {{$bits(u.bus){{1'b1}}}}; endclocking
  initial x = cb.tap{select};
endmodule
"
        );
        check_binding(
            &program,
            excess,
            excess.is_none(),
            &source,
            &model,
            &references,
        );
    }
}

/// A bit select leaves one bit whatever type its integer index has, a file
/// position included (§11.5.1, §21.3.5), across a binding too.
#[test]
fn a_runtime_file_position_index_still_takes_one_dimension() {
    let work = Scratch::new("iapyx-elab", "clockvar-file-position-index");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for (item, statement, excess) in [
        ("input q;", "x = cb.q[$ftell(fd)];", None),
        ("input q;", "x = cb.q[$ftell(fd)][1];", Some("[1]")),
        ("output q;", "cb.q[$ftell(fd)] <= x;", None),
        ("output q;", "cb.q[$ftell(fd)][1] <= x;", Some("[1]")),
        ("input tap = q[$ftell(fd)];", "x = cb.tap;", None),
        ("input tap = q[$ftell(fd)];", "x = cb.tap[1];", Some("[1]")),
        ("output tap = q[$ftell(fd)];", "cb.tap <= x;", None),
        (
            "output tap = q[$ftell(fd)];",
            "cb.tap[1] <= x;",
            Some("[1]"),
        ),
    ] {
        let program = format!(
            "
module top;
  logic clk, x, tap;
  logic [3:0] q;
  int fd;
  clocking cb @(posedge clk); {item} endclocking
  initial {statement}
endmodule
"
        );
        check_binding(
            &program,
            excess,
            excess.is_none(),
            &source,
            &model,
            &references,
        );
    }
}

/// The result of one index is the element type, even when the index is
/// sampled at runtime (§7.4.6, §11.5.1). A binding keeps that type too.
#[test]
fn a_sampled_index_keeps_the_element_type_of_a_clockvar() {
    let work = Scratch::new("iapyx-elab", "clockvar-sampled-index");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for direction in ["input", "output"] {
        for (binding, selected) in [
            ("matrix", "cb.matrix[$sampled(idx)][2]"),
            ("tap = q[$sampled(idx)]", "cb.tap"),
            ("tap = matrix[$sampled(idx)]", "cb.tap[2]"),
            ("tap = matrix[$sampled(idx)][2]", "cb.tap"),
            ("tap = {matrix[$sampled(idx)]}", "cb.tap[2]"),
        ] {
            for excess in [None, Some("[1]")] {
                let path = format!("{selected}{}", excess.unwrap_or_default());
                let statement = if direction == "input" {
                    format!("x = {path};")
                } else {
                    format!("{path} <= x;")
                };
                let program = format!(
                    "
module top;
  logic clk, x, tap;
  int idx;
  logic [3:0] q;
  logic [1:0][3:0] matrix;
  default clocking cb @(posedge clk); {direction} {binding}; endclocking
  always @(posedge clk) {statement}
endmodule
"
                );
                // Verilator refuses the sampled index in an output binding
                // even when the drive uses exactly the available dimensions.
                let verilator_accepts =
                    excess.is_none() && (direction == "input" || binding == "matrix");
                check_binding(
                    &program,
                    excess,
                    verilator_accepts,
                    &source,
                    &model,
                    &references,
                );
            }
        }
    }
}

/// An index that is not integral is an error where it stands, in a read, a
/// drive and a binding (§11.5.1).
#[test]
fn a_real_index_of_a_clockvar_or_its_binding_is_reported_at_the_index() {
    let work = Scratch::new("iapyx-elab", "clockvar-real-index");
    let source = work.path().join("top.sv");
    let model = work.path().join("top.vvp");
    let references = references();
    for (item, statement) in [
        ("input q;", "x = cb.q[1.5];"),
        ("output q;", "cb.q[1.5] <= x;"),
        ("input tap = q[1.5];", "x = cb.tap;"),
        ("output tap = q[1.5];", "cb.tap <= x;"),
        ("input tap = words[0:1][0][1.5];", "x = cb.tap;"),
        ("output tap = words[0:1][0][1.5];", "cb.tap <= x;"),
    ] {
        let program = format!(
            "
module top;
  logic clk, x, tap;
  logic [3:0] q, words [0:3];
  clocking cb @(posedge clk); {item} endclocking
  initial {statement}
endmodule
"
        );
        check_binding(&program, Some("1.5"), false, &source, &model, &references);
        check_binding(
            &program.replace("1.5", "2"),
            None,
            true,
            &source,
            &model,
            &references,
        );
    }
}

fn check_binding(
    program: &str,
    excess: Option<&str>,
    verilator_accepts: bool,
    source: &std::path::Path,
    model: &std::path::Path,
    references: &[(&str, std::path::PathBuf, String)],
) {
    let parsed = Language::SystemVerilog.parse(program);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], Some("top"));
    if let Some(excess) = excess {
        let [error] = found.diagnostics.as_slice() else {
            panic!("{program}{}", found.render());
        };
        assert_eq!(error.code, Code::Clocking, "{}", found.render());
        let location = error.loc.expect("located select");
        assert_eq!(
            location.start as usize,
            program.rfind(excess).unwrap(),
            "{program}{}",
            found.render()
        );
        assert_eq!(found.design.sources().text(location), Some(excess));
    } else {
        assert!(
            found.design.is_complete() && found.diagnostics.is_empty(),
            "{program}{}",
            found.render()
        );
    }
    fs::write(source, program).unwrap();
    for (simulator, _, version) in references {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, stderr) = reference_stderr(simulator, &flags, source, model);
        if *simulator == "iverilog" {
            assert!(
                !accepted && stderr.contains("syntax error"),
                "{simulator} {version}, {program}{stderr}"
            );
        } else {
            assert_eq!(
                accepted, verilator_accepts,
                "{simulator} {version}, {program}{stderr}"
            );
        }
    }
}
