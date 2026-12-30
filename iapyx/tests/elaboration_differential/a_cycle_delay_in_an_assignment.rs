//! A cycle delay (IEEE 1800 §14.13) inside a nonblocking assignment: the
//! drive of a signal of a clocking block takes one (§14.16), `cb.q <= ##2
//! y;`, and any other assignment does not.

use super::*;
use iapyx::design::TimingControl;

/// Every assignment whose timing control is a cycle delay, as text, sorted.
fn cycle_drives(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = iapyx::design::StmtId::from(at as u32);
            matches!(
                &design.stmt(id).kind,
                StmtKind::Assign {
                    control: Some(TimingControl::Cycle(_)),
                    ..
                }
            )
            .then(|| design.stmt_text(id))
        })
        .collect();
    held.sort();
    held
}

/// Every cycle delay that is a statement, as text, sorted.
fn cycle_delays(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = iapyx::design::StmtId::from(at as u32);
            matches!(design.stmt(id).kind, StmtKind::CycleDelay { .. })
                .then(|| design.stmt_text(id))
        })
        .collect();
    held.sort();
    held
}

/// Verilator 5.054 reads a cycle delay inside the nonblocking assignment
/// that drives a signal of a clocking block (IEEE 1800 §14.16), `cb.q <=
/// ##2 1;`, and runs it: the drive is made after the count of cycles of
/// the clocking event, with a count that is a number and one in
/// parentheses, where the drive without the delay is made after the next
/// one. Icarus Verilog 13.0 refuses the assignment with a syntax error,
/// under `-g2012`, as it refuses every cycle delay. Elaboration holds the
/// cycle delay as the timing control of the drive, with its count lowered
/// in the scope the assignment stands in; when the drive is made is the
/// kernel's.
#[test]
fn a_cycle_delay_of_a_clocking_drive_is_run_by_verilator_and_refused_by_icarus() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  logic q, r;\n",
        "  default clocking cb @(posedge clk);\n",
        "    output q, r;\n",
        "  endclocking\n",
        "  initial begin\n",
        "    cb.q <= ##2 1;\n",
        "    cb.r <= ##(1 + 1) 1;\n",
        "    ##2;\n",
        "    $display(\"q=%b r=%b t=%0t\", q, r, $time);\n",
        "    ##1;\n",
        "    $display(\"q=%b r=%b t=%0t\", q, r, $time);\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(
        cycle_drives(&found.design),
        ["cb.q <= ## 2 1;", "cb.r <= ## (1 + 1) 1;"],
        "{}",
        found.render()
    );
    assert_eq!(
        cycle_delays(&found.design),
        ["## 1;", "## 2;"],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay-drive");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        if *simulator == "iverilog" {
            let Err(refused) = run_iverilog_as("-g2012", &source, work.path(), index) else {
                panic!("Icarus Verilog {version} reads a cycle delay in an assignment");
            };
            assert!(
                refused.contains("syntax error"),
                "{simulator} {version}: {refused}"
            );
            continue;
        }
        let ran = run_verilator_as(Some("1800-2017"), &source, work.path(), index)
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&ran),
            ["q=0 r=0 t=15", "q=1 r=1 t=25"],
            "{simulator} {version}: {ran}"
        );
    }
}

/// A cycle delay inside any other assignment is an error at the `##` with
/// the code `clocking` (IEEE 1800 §14.16), and so is one on the drive of a
/// concatenation. Verilator 5.054 refuses the assignment to a variable with
/// `Cycle delays not allowed as intra-assignment delays` and the
/// concatenation with `Cycle delays cannot be used in synchronous drives to
/// a concatenation`; Icarus Verilog 13.0 refuses each with a syntax error.
/// Elaboration refuses each at the `##` and holds the assignment.
#[test]
fn a_cycle_delay_in_any_other_assignment_is_refused_as_the_references_refuse_it() {
    const VARIABLE: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  logic q;\n",
        "  int x, y = 7;\n",
        "  default clocking cb @(posedge clk);\n",
        "    output q;\n",
        "  endclocking\n",
        "  initial begin\n",
        "    x <= ##2 y;\n",
        "    $display(\"x=%0d\", x);\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    const CONCATENATION: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  logic q, r;\n",
        "  default clocking cb @(posedge clk);\n",
        "    output q, r;\n",
        "  endclocking\n",
        "  initial begin\n",
        "    ##1;\n",
        "    {cb.q, cb.r} <= ##2 2'b11;\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    let cases = [
        (
            VARIABLE,
            "a cycle delay inside an assignment is of the drive of a signal of a clocking \
             block alone",
            "Cycle delays not allowed as intra-assignment delays",
            ("top.sv:10:10", "x <= ## 2 y;"),
        ),
        (
            CONCATENATION,
            "a drive with a cycle delay writes one signal of a clocking block",
            "Cycle delays cannot be used in synchronous drives to a concatenation",
            ("top.sv:10:21", "{cb.q, cb.r} <= ## 2 2'd3;"),
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay-in-assignment");
    for (case, (program, refused_here, verilator_refusal, (at, held))) in cases.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let refused = found
            .diagnostics
            .iter()
            .find(|diagnostic| {
                diagnostic.code == Code::Clocking && diagnostic.message.contains(refused_here)
            })
            .unwrap_or_else(|| panic!("the cycle delay is not refused: {}", found.render()));
        assert_eq!(
            found
                .design
                .position(refused.loc.expect("a location"))
                .expect("a position")
                .to_string(),
            *at,
            "{}",
            found.render()
        );
        assert!(found.unsupported().next().is_none(), "{}", found.render());
        assert_eq!(cycle_drives(&found.design), [*held], "{}", found.render());

        let source = work.path().join(format!("case{case}.sv"));
        fs::write(&source, program).expect("the source");
        for (index, (simulator, _, version)) in references.iter().enumerate() {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{case}-{index}.vvp"));
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert!(!accepted, "{simulator} {version} reads it");
            let refused = if *simulator == "verilator" {
                *verilator_refusal
            } else {
                "syntax error"
            };
            assert!(stderr.contains(refused), "{simulator} {version}: {stderr}");
        }
    }
}

/// A `final` procedure takes no cycle delay on a drive (IEEE 1800 §9.2.3):
/// elaboration refuses it at the `##`, and both references refuse the
/// program.
#[test]
fn a_cycle_delayed_drive_in_a_final_procedure_is_refused_as_the_references_refuse_it() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  logic q;\n",
        "  default clocking cb @(posedge clk);\n",
        "    output q;\n",
        "  endclocking\n",
        "  final cb.q <= ##2 1;\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let refused = found
        .diagnostics
        .iter()
        .find(|diagnostic| {
            diagnostic.code == Code::Timing
                && diagnostic.message.contains("a `final` procedure")
        })
        .unwrap_or_else(|| panic!("the cycle delay is not refused: {}", found.render()));
    assert_eq!(
        found
            .design
            .position(refused.loc.expect("a location"))
            .expect("a position")
            .to_string(),
        "top.sv:7:17",
        "{}",
        found.render()
    );

    let work = Scratch::new("iapyx-elab", "cycle-delay-in-final");
    let source = work.path().join("final.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references().iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("final-{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} {version} reads it");
        let refused = if *simulator == "verilator" {
            "Delays are not legal in final blocks"
        } else {
            "syntax error"
        };
        assert!(stderr.contains(refused), "{simulator} {version}: {stderr}");
    }
}

/// A drive counts cycles of the clocking block of its clockvar (IEEE 1800
/// §14.16): Verilator 5.054 runs it in a module with no default clocking
/// block, and where the default is a block of a faster clock the drive is
/// still made after two cycles of its own. It reads a count that is a name.
/// Elaboration holds each.
#[test]
fn a_cycle_delay_of_a_drive_counts_cycles_of_the_block_of_its_clockvar() {
    const NO_DEFAULT: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  logic q;\n",
        "  int k = 2;\n",
        "  clocking cb @(posedge clk);\n",
        "    output q;\n",
        "  endclocking\n",
        "  initial begin\n",
        "    cb.q <= ##k 1;\n",
        "    repeat (2) begin @(negedge clk); $display(\"q=%b t=%0t\", q, $time); end\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    let other_default = NO_DEFAULT.replace(
        "  int k = 2;\n",
        "  int k = 2;\n  logic fast = 0;\n  always #1 fast = ~fast;\n  \
         default clocking d @(posedge fast); endclocking\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay-own-block");
    for (case, program) in [NO_DEFAULT, other_default.as_str()].iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());
        assert_eq!(
            cycle_drives(&found.design),
            ["cb.q <= ## k 1;"],
            "{}",
            found.render()
        );

        let source = work.path().join(format!("case{case}.sv"));
        fs::write(&source, program).expect("the source");
        for (index, (simulator, _, version)) in references.iter().enumerate() {
            if *simulator == "iverilog" {
                continue;
            }
            let ran = run_verilator_as(Some("1800-2017"), &source, work.path(), 2 * case + index)
                .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(
                lines(&ran),
                ["q=0 t=10", "q=1 t=20"],
                "{simulator} {version}: {ran}"
            );
        }
    }
}

/// A cycle delay inside an assignment is of IEEE 1800. Read as
/// Verilog-2005, `##` is no token the grammar has and the assignment is a
/// syntax error of the parser, as both references refuse it read as
/// 1364-2005.
#[test]
fn a_cycle_delay_in_an_assignment_requires_systemverilog_as_the_references_do() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  integer x, y;\n",
        "  initial x <= ##2 y;\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(PROGRAM);
    assert!(!parsed.is_ok(), "{}", parsed.render("top.v"));
    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay-in-assignment-1364");
    let source = work.path().join("top.v");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::Verilog2005);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} {version} reads it as 1364-2005");
        assert!(
            stderr.contains("syntax error"),
            "{simulator} {version}: {stderr}"
        );
    }
}
