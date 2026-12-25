//! A clocking block (IEEE 1800 clause 14): `clocking cb @(posedge clk);
//! ... endclocking`, `default clocking` and `global clocking`.

use super::*;

/// The clocking blocks an instance holds, as text, sorted.
fn clocking_blocks(design: &Design, instance: InstanceId) -> Vec<String> {
    let mut held: Vec<String> = design
        .clocking_blocks_of(instance)
        .map(|id| design.clocking_text(id))
        .collect();
    held.sort();
    held
}

/// Every cycle delay the design holds, as text, sorted.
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

const RUN: &str = concat!(
    "module top;\n",
    "  logic clk = 0;\n",
    "  logic [7:0] a = 0;\n",
    "  int q;\n",
    "  parameter K = 2;\n",
    "  default clocking cb @(posedge clk);\n",
    "    default input #1step output #0;\n",
    "    input a;\n",
    "    output #K q;\n",
    "  endclocking\n",
    "  always #5 clk = ~clk;\n",
    "  initial begin\n",
    "    ##2;\n",
    "    cb.q <= 3;\n",
    "    ##1;\n",
    "    $display(\"q=%0d a=%b t=%0t\", q, cb.a, $time);\n",
    "    ##1;\n",
    "    $finish;\n",
    "  end\n",
    "endmodule\n",
);

/// Verilator 5.054 reads a clocking block: a cycle delay waits for the
/// event of the default clocking block, a clocking drive through the block
/// is seen after the skew, and the block samples the signal on its event.
/// Icarus Verilog 13.0 refuses every clocking block with a syntax error,
/// under `-g2012`, so Verilator is the reference. Elaboration holds the
/// block with its event, its default skews and its signals, and the cycle
/// delays with it as the default clocking block of the instance, and the
/// drive and the read through the block, `cb.q <= 3` and `cb.a`, as a
/// clockvar of it; what Verilator prints is pinned here.
#[test]
fn clocking_blocks_are_run_by_verilator_and_refused_by_icarus() {
    let parsed = Language::SystemVerilog.parse(RUN);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let top = found.design.roots()[0];
    let blocks: Vec<_> = found.design.clocking_blocks_of(top).collect();
    let [block] = blocks[..] else {
        panic!("one clocking block: {blocks:?}")
    };
    assert_eq!(found.design.default_clocking_of(top), Some(block));
    assert_eq!(
        clocking_blocks(&found.design, top),
        [concat!(
            "clocking cb @(posedge clk);\n",
            "  default input #1step output #0;\n",
            "  input a;\n",
            "  output #K q;\n",
            "endclocking",
        )]
    );
    let mut expected = ["## 2;", "## 1;", "## 1;"].map(str::to_owned);
    expected.sort();
    assert_eq!(cycle_delays(&found.design), expected, "{}", found.render());
    // The drive and the read name the signals of the block.
    let mut clockvars: Vec<String> = Vec::new();
    for statement in found.design.stmts() {
        let mut pending = statement.exprs();
        while let Some(expr) = pending.pop() {
            pending.extend(found.design.expr(expr).operands());
            let ExprKind::Clockvar(var) = found.design.expr(expr).kind else {
                continue;
            };
            let direction = found.design.clocking_signal(var).direction;
            clockvars.push(if var.block == block {
                format!("the block {direction:?}")
            } else {
                "another block".to_owned()
            });
        }
    }
    clockvars.sort();
    assert_eq!(
        clockvars,
        ["the block Input", "the block Output"],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-block");
    let source = work.path().join("top.sv");
    fs::write(&source, RUN).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        if *simulator == "iverilog" {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert!(!accepted, "Icarus Verilog {version} reads a clocking block");
            assert!(
                stderr.contains("syntax error"),
                "{simulator} {version}: {stderr}"
            );
            continue;
        }
        let ran = run_verilator_as(Some("1800-2017"), &source, work.path(), index)
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&ran),
            ["q=3 a=00000000 t=25"],
            "{simulator} {version}: {ran}"
        );
    }
}

/// A program a rule of a clocking block refuses, with the words Verilator
/// 5.054 refuses it by and the errors elaboration reports: a code and a
/// message it contains.
struct Refused {
    program: &'static str,
    verilator: &'static str,
    code: Code,
    message: &'static str,
}

const REFUSED: &[Refused] = &[
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  default clocking cb @(posedge clk);\n",
            "    input nope;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "Corresponding variable 'nope' does not exist",
        code: Code::Undeclared,
        message: "nothing declares `nope`",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  default clocking cb @(posedge clk);\n",
            "    input n;\n",
            "    output n;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "Multiple clockvars with the same name not allowed",
        code: Code::Clocking,
        message: "`n` is declared twice in one clocking block",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk); input n; endclocking\n",
            "  clocking cb @(posedge clk); input n; endclocking\n",
            "endmodule\n",
        ),
        verilator: "Duplicate declaration of CLOCKING",
        code: Code::Duplicate,
        message: "`cb` is declared twice in one scope",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n, cb;\n",
            "  clocking cb @(posedge clk); input n; endclocking\n",
            "endmodule\n",
        ),
        verilator: "has the same name as variable",
        code: Code::Duplicate,
        message: "`cb` is declared twice in one scope",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  default clocking cb @(posedge clk); input n; endclocking\n",
            "  default clocking db @(posedge clk); input n; endclocking\n",
            "endmodule\n",
        ),
        verilator: "Only one default clocking block allowed per module",
        code: Code::Clocking,
        message: "only one default clocking block may be declared in a module",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk); input n; endclocking\n",
            "  default clocking nope;\n",
            "endmodule\n",
        ),
        verilator: "Can't find definition of clocking: 'nope'",
        code: Code::Clocking,
        message: "`nope` names no clocking block of the module",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "    input #2step n;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "syntax error, unexpected IDENTIFIER",
        code: Code::Clocking,
        message: "the time unit of a clocking skew is `1step` alone",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  initial ##2 n = 1;\n",
            "endmodule\n",
        ),
        verilator: "Usage of cycle delays requires default clocking",
        code: Code::Clocking,
        message: "a cycle delay waits for the default clocking block of its module",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "  input n;\n",
            "  input \\n ;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "Multiple clockvars with the same name not allowed",
        code: Code::Clocking,
        message: "is declared twice in one clocking block",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "  default input output #3;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "syntax error, unexpected output",
        code: Code::Clocking,
        message: "a `default` clocking item gives `input`, `output` or both",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "  default input;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "syntax error, unexpected ';'",
        code: Code::Clocking,
        message: "a `default` clocking item gives `input`, `output` or both",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "  default input #1 n;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "syntax error, unexpected IDENTIFIER",
        code: Code::Clocking,
        message: "a `default` clocking item gives `input`, `output` or both",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "  input #1;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "syntax error, unexpected ';'",
        code: Code::Clocking,
        message: "a clocking item without `default` names its signals",
    },
    Refused {
        program: concat!(
            "module top;\n",
            "  logic clk = 0;\n",
            "  int n;\n",
            "  clocking cb @(posedge clk);\n",
            "  inout #1 n;\n",
            "  endclocking\n",
            "endmodule\n",
        ),
        verilator: "syntax error, unexpected '#'",
        code: Code::Clocking,
        message: "an `inout` clocking signal takes no skew",
    },
];

/// The rules of a clocking block: a signal that names no signal of the
/// scope, a signal declared twice in one block, a block whose name another
/// declaration has, a second default clocking block, a `default clocking`
/// that names no block, a skew written `#2step`, a cycle delay with no
/// default clocking block to wait for and an item the grammar refuses. A block without its event is a
/// syntax error of the parser, as Verilator 5.054 refuses it. Verilator
/// 5.054 refuses each, and so does elaboration, with its own words; Icarus
/// Verilog 13.0 refuses each program with a syntax error, the clocking
/// block being of IEEE 1800.
#[test]
fn the_rules_of_a_clocking_block_are_refused_as_verilator_refuses_them() {
    let parsed = Language::SystemVerilog
        .parse("module top;\n  logic clk = 0;\n  clocking cb; input n; endclocking\nendmodule\n");
    assert!(!parsed.is_ok(), "{}", parsed.render("top.sv"));
    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-rules");
    for (index, refused) in REFUSED.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(refused.program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.iter().any(|diagnostic| {
                diagnostic.severity == Severity::Error
                    && diagnostic.code == refused.code
                    && diagnostic.message.contains(refused.message)
            }),
            "case {index}: {}\n{}",
            refused.message,
            found.render()
        );
        assert!(found.has_errors());
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, refused.program).expect("the source");
        for (simulator, _, version) in references.iter() {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}-{simulator}.vvp"));
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert!(!accepted, "{simulator} {version} reads case {index}");
            let expected = if *simulator == "verilator" {
                refused.verilator
            } else {
                "syntax error"
            };
            assert!(
                stderr.contains(expected),
                "{simulator} {version}, case {index}: {stderr}"
            );
        }
    }
}

/// A default clocking block declared after the process that waits for it is
/// read by elaboration: the default of a module is known once its whole
/// body is, whatever the order of its items (IEEE 1800 §14.11). Verilator
/// 5.054 reads the items in their order and refuses the cycle delay,
/// `Usage of cycle delays requires default clocking`; a file under
/// `docs/elaboration-coverage/disagreements/` records it.
#[test]
fn a_default_clocking_declared_after_its_cycle_delay_is_read_where_verilator_refuses_it() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int n;\n",
        "  always #5 clk = ~clk;\n",
        "  initial begin\n",
        "    ##2 n = 1;\n",
        "    $display(\"n=%0d t=%0t\", n, $time);\n",
        "    $finish;\n",
        "  end\n",
        "  default clocking cb @(posedge clk); input n; endclocking\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let top = found.design.roots()[0];
    assert_eq!(
        cycle_delays(&found.design),
        ["## 2 n = 1;"],
        "{}",
        found.render()
    );
    assert!(found.design.default_clocking_of(top).is_some());

    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-order");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} {version} reads it");
        let expected = if *simulator == "verilator" {
            "Usage of cycle delays requires default clocking"
        } else {
            "syntax error"
        };
        assert!(stderr.contains(expected), "{simulator} {version}: {stderr}");
    }
}

/// An edge written in a skew, `input posedge #1 n;`, is of the grammar
/// (IEEE 1800 A.1.4) and is held as written. Verilator 5.054 refuses it,
/// `Unsupported: clocking event edge override`, and Icarus Verilog 13.0
/// refuses the block; a file under
/// `docs/elaboration-coverage/disagreements/` records it.
#[test]
fn an_edge_skew_is_held_where_verilator_refuses_it() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int n, q;\n",
        "  clocking cb @(posedge clk);\n",
        "    input posedge #1 n;\n",
        "    output negedge q;\n",
        "  endclocking\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let top = found.design.roots()[0];
    assert_eq!(
        clocking_blocks(&found.design, top),
        [concat!(
            "clocking cb @(posedge clk);\n",
            "  input posedge #1 n;\n",
            "  output negedge q;\n",
            "endclocking",
        )],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-edge-skew");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} {version} reads an edge in a skew");
        let expected = if *simulator == "verilator" {
            "Unsupported: clocking event edge override"
        } else {
            "syntax error"
        };
        assert!(stderr.contains(expected), "{simulator} {version}: {stderr}");
    }
}

/// A skew is that of the keyword it follows, however many the item writes:
/// Verilator 5.054 reads each of these, and reads the block as elaboration
/// writes it back, where it refuses a skew after `inout`.
#[test]
fn a_skew_belongs_to_the_keyword_it_follows_and_is_written_back() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int a, b, c, d;\n",
        "  clocking cb @(posedge clk);\n",
        "    default output #3;\n",
        "    input output #2 a;\n",
        "    input #1 output b;\n",
        "    input #2 output #2 c;\n",
        "    input output d;\n",
        "  endclocking\n",
        "  default clocking \\cb ;\n",
        "endmodule\n",
    );
    const WRITTEN: &str = concat!(
        "clocking cb @(posedge clk);\n",
        "  default output #3;\n",
        "  input output #2 a;\n",
        "  input #1 output b;\n",
        "  input #2 output #2 c;\n",
        "  inout d;\n",
        "endclocking",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    let top = found.design.roots()[0];
    assert_eq!(clocking_blocks(&found.design, top), [WRITTEN]);
    assert!(found.design.default_clocking_of(top).is_some());
    let block = found.design.default_clocking_of(top).expect("a default");
    let held = found.design.clocking_block(block);
    assert!(held.default_input.is_none() && held.default_output.is_some());
    let skews: Vec<_> = held
        .signals
        .iter()
        .map(|signal| (signal.input_skew.is_some(), signal.output_skew.is_some()))
        .collect();
    assert_eq!(
        skews,
        [(false, true), (true, false), (true, true), (false, false)]
    );

    let written_back =
        format!("module top;\n  logic clk = 0;\n  int a, b, c, d;\n{WRITTEN}\nendmodule\n");
    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-skews");
    for (case, program) in [PROGRAM, &written_back].into_iter().enumerate() {
        let source = work.path().join(format!("case{case}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in references.iter() {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{case}-{simulator}.vvp"));
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert_eq!(
                accepted,
                *simulator == "verilator",
                "{simulator} {version}, case {case}: {stderr}"
            );
        }
    }
}

/// A clocking block is of IEEE 1800: read as Verilog-2005, `clocking` is
/// an identifier and the declaration is a syntax error of the parser, as
/// both references refuse it.
#[test]
fn a_clocking_block_requires_systemverilog_as_the_references_do() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  reg x;\n",
        "  clocking cb @(posedge x); endclocking\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(PROGRAM);
    assert!(!parsed.is_ok(), "{}", parsed.render("top.v"));
    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-1364");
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
