//! A drive and a read through a clocking block, `cb.q <= 3;` and `cb.a`,
//! and a clocking block as the event of an event control, `@(cb)` (IEEE
//! 1800 clause 14): the rules of a clockvar, and what Verilator runs.

use super::*;

/// The clockvars the statements of a design use, as the design writes each
/// statement that uses one, sorted.
fn clocking_statements(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = Vec::new();
    for (at, statement) in design.stmts().iter().enumerate() {
        let stmt = iapyx::design::StmtId::from(at as u32);
        let clockvar = statement.exprs().iter().any(|expr| {
            let mut pending = vec![*expr];
            while let Some(at) = pending.pop() {
                if matches!(design.expr(at).kind, ExprKind::Clockvar(_)) {
                    return true;
                }
                pending.extend(design.expr(at).operands());
            }
            false
        });
        let event = match &statement.kind {
            StmtKind::Event { control, .. } => control
                .items
                .iter()
                .any(|item| matches!(design.expr(item.expr).kind, ExprKind::ClockingEvent(_))),
            _ => false,
        };
        if clockvar || event {
            held.push(design.stmt_text(stmt));
        }
    }
    held.sort();
    held
}

/// The statement texts of the first `initial` block of an instance, sorted.
fn initial_statements(design: &Design, instance: InstanceId) -> Vec<String> {
    let mut held: Vec<String> = design
        .processes_of(instance)
        .filter_map(|process| match &design.process(process).kind {
            ProcessKind::Procedural {
                construct: Construct::Initial,
                body,
            } => Some(*body),
            _ => None,
        })
        .flat_map(|body| design.stmt(body).children())
        .map(|stmt| design.stmt_text(stmt))
        .collect();
    held.sort();
    held
}

const DRIVE: &str = concat!(
    "module leaf;\n",
    "  logic clk = 0;\n",
    "  logic [7:0] din = 0;\n",
    "  int dout;\n",
    "  logic [3:0] io;\n",
    "  default clocking cb @(posedge clk);\n",
    "    default input #1step output #2;\n",
    "    input din;\n",
    "    output dout;\n",
    "    inout io;\n",
    "  endclocking\n",
    "  always #5 clk = ~clk;\n",
    "endmodule\n",
    "module top;\n",
    "  logic clk = 0;\n",
    "  logic [7:0] a = 0;\n",
    "  int q;\n",
    "  default clocking cb @(posedge clk);\n",
    "    default input #1step output #1;\n",
    "    input a;\n",
    "    output q;\n",
    "  endclocking\n",
    "  always #5 clk = ~clk;\n",
    "  leaf u();\n",
    "  task automatic drive(input int v);\n",
    "    cb.q <= v;\n",
    "  endtask\n",
    "  initial begin\n",
    "    a = 8'h11;\n",
    "    ##1;\n",
    "    $display(\"t=%0t a=%b\", $time, cb.a);\n",
    "    cb.q <= 3;\n",
    "    ##1;\n",
    "    $display(\"t=%0t q=%0d\", $time, q);\n",
    "    drive(4);\n",
    "    u.cb.dout <= 7;\n",
    "    u.cb.io <= 4'h5;\n",
    "    ##1;\n",
    "    $display(\"t=%0t q=%0d dout=%0d io=%b\", $time, q, u.dout, u.io);\n",
    "    u.cb.io[1:0] <= 2'b11;\n",
    "    #3;\n",
    "    $display(\"t=%0t io=%b\", $time, u.io);\n",
    "    @(cb or negedge clk);\n",
    "    $display(\"t=%0t or\", $time);\n",
    "    @cb;\n",
    "    $display(\"t=%0t bare\", $time);\n",
    "  end\n",
    "  initial #100 $finish;\n",
    "endmodule\n",
);

/// Verilator 5.054 runs a drive through a clocking block as the standard
/// says: the signal takes its value after the output skew of the block,
/// from a process, from a task a call reaches and through an instance,
/// `u.cb.dout <= 7;`, whole and in part; and an event control on a block,
/// `@(cb)`, `@cb` and `@(cb or negedge clk)`, waits for the clocking event
/// of the block. A read of an input clockvar gives Verilator 5.054's
/// sampled value, which the kernel reads by the standard's sampling. Icarus
/// Verilog 13.0 refuses every clocking block with a syntax error, under
/// `-g2012`, so Verilator is the reference. Elaboration holds each drive as
/// the nonblocking assignment it is, with the clockvar on its left, each
/// read as the clockvar in its expression, and each event item with the
/// block it waits for.
#[test]
fn drives_and_events_of_a_clocking_block_run_as_verilator_runs_them() {
    let parsed = Language::SystemVerilog.parse(DRIVE);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let top = found.design.roots()[0];
    assert_eq!(
        clocking_statements(&found.design),
        [
            "$display(\"t=%0t a=%b\", $time, cb.a);",
            "@(cb or negedge clk);",
            "@(cb);",
            "cb.q <= 3;",
            "cb.q <= v;",
            "u.cb.dout <= 7;",
            "u.cb.io <= 4'd5;",
            "u.cb.io[1:0] <= 2'd3;",
        ],
        "{}",
        found.render()
    );
    assert!(initial_statements(&found.design, top).contains(&"## 1;".to_owned()));
    // The drive through the instance names the block of that instance.
    let leaf = found.design.find("top.u").and_then(|found| match found {
        Found::Instance(instance) => Some(instance),
        _ => None,
    });
    let [block] = found
        .design
        .clocking_blocks_of(leaf.expect("`top.u`"))
        .collect::<Vec<_>>()[..]
    else {
        panic!("one clocking block in `top.u`")
    };
    let driven = found.design.stmts().iter().any(|statement| {
        matches!(&statement.kind, StmtKind::Assign { blocking: false, lhs, .. }
            if matches!(found.design.expr(*lhs).kind, ExprKind::Clockvar(var) if var.block == block))
    });
    assert!(driven, "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-drive");
    let source = work.path().join("top.sv");
    fs::write(&source, DRIVE).expect("the source");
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
            [
                "t=15 q=3",
                "t=25 q=4 dout=7 io=0101",
                "t=28 io=0111",
                "t=30 or",
                "t=35 bare",
                "t=5 a=00000000",
            ],
            "{simulator} {version}: {ran}"
        );
    }
}

/// A program a rule of a clockvar refuses, with the words Verilator 5.054
/// refuses it by and the error elaboration reports: a code and a message it
/// contains.
struct Refused {
    /// The items after the clocking block of the module `top`, its
    /// `endmodule` included.
    tail: &'static str,
    verilator: &'static str,
    code: Code,
    message: &'static str,
}

/// The module `top`: the declarations of `HEAD`, then its `tail`.
fn program(tail: &str) -> String {
    format!("{HEAD}{tail}")
}

const HEAD: &str = concat!(
    "module top;\n",
    "  logic clk = 0;\n",
    "  logic [7:0] a = 0;\n",
    "  int q;\n",
    "  task t(output int v);\n",
    "  endtask\n",
    "  default clocking cb @(posedge clk);\n",
    "    default input #1step output #0;\n",
    "    input a;\n",
    "    output q;\n",
    "  endclocking\n",
);

const REFUSED: &[Refused] = &[
    Refused {
        tail: "  initial cb.a <= 1;\nendmodule\n",
        verilator: "Cannot write to input clockvar",
        code: Code::Clocking,
        message: "`cb.a` is an input clockvar and cannot be driven",
    },
    Refused {
        tail: "  initial cb.q = 1;\nendmodule\n",
        verilator: "Only non-blocking assignments can write to clockvars",
        code: Code::Clocking,
        message: "which a nonblocking assignment alone writes",
    },
    Refused {
        tail: "  initial cb.q += 1;\nendmodule\n",
        verilator: "Only non-blocking assignments can write to clockvars",
        code: Code::Clocking,
        message: "which a nonblocking assignment alone writes",
    },
    Refused {
        tail: "  initial q = cb.q;\nendmodule\n",
        verilator: "Cannot read from output clockvar",
        code: Code::Clocking,
        message: "`cb.q` is an output clockvar and cannot be read",
    },
    Refused {
        tail: "  initial force cb.q = 1;\nendmodule\n",
        verilator: "Only non-blocking assignments can write to clockvars",
        code: Code::Clocking,
        message: "which a nonblocking assignment alone writes",
    },
    Refused {
        tail: "  assign cb.q = 1;\nendmodule\n",
        verilator: "Only non-blocking assignments can write to clockvars",
        code: Code::Clocking,
        message: "which a nonblocking assignment alone writes",
    },
    Refused {
        tail: "  initial t(cb.q);\nendmodule\n",
        verilator: "Only non-blocking assignments can write to clockvars",
        code: Code::Clocking,
        message: "which a nonblocking assignment alone writes",
    },
    Refused {
        tail: "  initial @(posedge cb) q = 1;\nendmodule\n",
        verilator: "Edge event control not legal on non-integral type",
        code: Code::Undeclared,
        message: "`cb` names a clocking block and cannot be used as a value",
    },
    Refused {
        tail: "  initial cb.nope <= 1;\nendmodule\n",
        verilator: "Can't find definition of variable/method",
        code: Code::Undeclared,
        message: "the clocking block `cb` declares no `nope`",
    },
    Refused {
        tail: "  initial q = cb;\nendmodule\n",
        verilator: "as a CLOCKING but expected a variable",
        code: Code::Undeclared,
        message: "`cb` names a clocking block and cannot be used as a value",
    },
];

/// The rules of a clockvar (IEEE 1800 §14.3, §14.16): an `input` signal is
/// not driven, an `output` signal is not read, and a clockvar is written by
/// a nonblocking assignment alone. Verilator 5.054 refuses each break of
/// them, and so does elaboration, with its own words; Icarus Verilog 13.0
/// refuses each program with a syntax error, the clocking block being of
/// IEEE 1800.
#[test]
fn the_rules_of_a_clockvar_are_refused_as_verilator_refuses_them() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-var-rules");
    for (index, refused) in REFUSED.iter().enumerate() {
        let program = program(refused.tail);
        let parsed = Language::SystemVerilog.parse(&program);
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
        assert!(
            found.unsupported().next().is_none(),
            "case {index}: {}",
            found.render()
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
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

/// A clocking block is neither a block of a statement nor a task, so a
/// `disable` ends nothing of it: elaboration refuses `disable cb;` as it
/// refuses a `disable` of an instance and of a generate block (IEEE 1800
/// §9.6.2). Verilator 5.054 reads the statement and runs it; Icarus
/// Verilog 13.0 refuses the clocking block. A file under
/// `docs/elaboration-coverage/disagreements/` records it.
#[test]
fn a_disable_of_a_clocking_block_is_read_by_verilator_and_refused_here() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int q;\n",
        "  default clocking cb @(posedge clk);\n",
        "    output q;\n",
        "  endclocking\n",
        "  initial begin\n",
        "    disable cb;\n",
        "    q = 1;\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert_eq!(
        found
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        ["`cb` names a clocking block and cannot be disabled"],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "clocking-disable");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        if *simulator == "verilator" {
            assert!(accepted, "{simulator} {version} reads it: {stderr}");
        } else {
            assert!(!accepted, "{simulator} {version} reads a clocking block");
            assert!(
                stderr.contains("syntax error"),
                "{simulator} {version}: {stderr}"
            );
        }
    }
}
