//! The immediate assertions of IEEE 1800 §16.4: `assert`, `assume` and
//! `cover` of an expression, simple or deferred by `#0` or by `final`.

use super::*;

/// What an immediate assertion the design holds: its kind, how it is
/// deferred, its expression and its two statements, as text.
type Shown = (
    &'static str,
    Option<&'static str>,
    String,
    Option<String>,
    Option<String>,
);

/// Every immediate assertion the design holds, in the order of its
/// statements.
fn assertions_held(design: &Design) -> Vec<Shown> {
    (0..design.stmts().len())
        .filter_map(
            |at| match &design.stmt(iapyx::design::StmtId::from(at as u32)).kind {
                StmtKind::ImmediateAssertion {
                    kind,
                    deferred,
                    cond,
                    pass,
                    fail,
                } => Some((
                    match kind {
                        iapyx::design::AssertionKind::Assert => "assert",
                        iapyx::design::AssertionKind::Assume => "assume",
                        iapyx::design::AssertionKind::Cover => "cover",
                    },
                    deferred.map(|deferred| match deferred {
                        iapyx::design::Deferred::Zero => "#0",
                        iapyx::design::Deferred::Final => "final",
                    }),
                    design.expr_text(*cond),
                    pass.map(|pass| design.stmt_text(pass)),
                    fail.map(|fail| design.stmt_text(fail)),
                )),
                _ => None,
            },
        )
        .collect()
}

/// Whether the reference `name` is among `references`; `references()` has
/// reported a missing one as skipped.
fn has(references: &[(&str, PathBuf, String)], name: &str) -> bool {
    references
        .iter()
        .any(|(simulator, _, _)| *simulator == name)
}

/// `$display("text");`.
fn display(text: &str) -> Option<String> {
    Some(format!("$display(\"{text}\");"))
}

/// A simple immediate assertion is run alike by Icarus Verilog 13.0 and
/// Verilator 5.054: the statement before `else` runs when the expression is
/// true, and the one after it when the expression is false or holds an
/// unknown bit, in a process, in a function, in a task, in a named block,
/// in a loop, in each branch of an `if` and in a block an action block
/// declares. An `else` after the pass statement
/// of an assertion is the `else` of its action block, and not of an `if`
/// the assertion stands in (A.6.15): neither runs it there. Neither
/// reference runs the statement of an immediate `cover`, `cover (x)
/// $display(...)`: whether the standard has it run is for the kernel to
/// check. Elaboration holds each assertion with its expression and its
/// statements, in the instance and the scope it stands in.
#[test]
fn immediate_assertions_run_as_the_references_run_them() {
    const PROGRAM: &str = concat!(
        "module leaf;\n",
        "  int x = 1, y = 0;\n",
        "  logic u = 'x;\n",
        "  function automatic int f(int a);\n",
        "    assert (a > 0) $display(\"%m f pass\"); else $display(\"%m f fail\");\n",
        "    return a;\n",
        "  endfunction\n",
        "  task automatic t;\n",
        "    assume (y == 0) $display(\"%m t pass\"); else $display(\"%m t fail\");\n",
        "  endtask\n",
        "  initial begin : run\n",
        "    assert (x == 1) $display(\"%m pass only\");\n",
        "    assert (y != 0) else $display(\"%m fail only\");\n",
        "    assert (x == 1) $display(\"%m both pass\"); else $display(\"%m both fail\");\n",
        "    assert (y != 0) $display(\"%m both pass\"); else $display(\"%m both fail\");\n",
        "    assume (y == 0) $display(\"%m assume pass\"); else $display(\"%m assume fail\");\n",
        "    assert (u) else $display(\"%m unknown is false\");\n",
        "    assert (f(2) == 2) $display(\"%m f ok\");\n",
        "    t();\n",
        "    begin : inner assert (x) $display(\"%m inner\"); end\n",
        "    for (int i = 0; i < 2; i++) assert (i >= 0) $display(\"loop i=%0d\", i);\n",
        "    if (y) begin assert (x) $display(\"%m in then\"); end\n",
        "    else begin assert (x) $display(\"%m in else\"); end\n",
        "    if (y) assert (x) $display(\"%m dangling pass\");\n",
        "    else assert (x) $display(\"%m dangling fail\");\n",
        "    assert (x) begin : act int c = 3; assert (c == 3) $display(\"%m act c=%0d\", c); end\n",
        "    cover (x) $display(\"%m covered\");\n",
        "    $display(\"%m done\");\n",
        "  end\n",
        "endmodule\n",
        "module top;\n",
        "  for (genvar g = 0; g < 2; g++) begin : gen\n",
        "    leaf u();\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    for scope in [
        "top.gen[0].u.run",
        "top.gen[0].u.run.inner",
        "top.gen[0].u.run.act",
        "top.gen[1].u.run",
        "top.gen[1].u.run.act",
        "top.gen[1].u.f",
        "top.gen[1].u.t",
    ] {
        assert!(
            matches!(found.design.find(scope), Some(Found::Scope(_))),
            "`{scope}` is a scope of the design: {:?}",
            found.design.find(scope)
        );
    }
    // The assertions one instance holds: in its process, in its function
    // and in its task. The `else` after the pass statement of an assertion
    // is the `else` of its action block (A.6.15), so the second `if` holds
    // one assertion whose fail statement is another.
    let one: [Shown; 18] = [
        (
            "assert",
            None,
            "a > 0".to_owned(),
            display("%m f pass"),
            display("%m f fail"),
        ),
        (
            "assume",
            None,
            "y == 0".to_owned(),
            display("%m t pass"),
            display("%m t fail"),
        ),
        (
            "assert",
            None,
            "x == 1".to_owned(),
            display("%m pass only"),
            None,
        ),
        (
            "assert",
            None,
            "y != 0".to_owned(),
            None,
            display("%m fail only"),
        ),
        (
            "assert",
            None,
            "x == 1".to_owned(),
            display("%m both pass"),
            display("%m both fail"),
        ),
        (
            "assert",
            None,
            "y != 0".to_owned(),
            display("%m both pass"),
            display("%m both fail"),
        ),
        (
            "assume",
            None,
            "y == 0".to_owned(),
            display("%m assume pass"),
            display("%m assume fail"),
        ),
        (
            "assert",
            None,
            "u".to_owned(),
            None,
            display("%m unknown is false"),
        ),
        (
            "assert",
            None,
            "f(2) == 2".to_owned(),
            display("%m f ok"),
            None,
        ),
        ("assert", None, "x".to_owned(), display("%m inner"), None),
        (
            "assert",
            None,
            "i >= 0".to_owned(),
            Some("$display(\"loop i=%0d\", i);".to_owned()),
            None,
        ),
        ("assert", None, "x".to_owned(), display("%m in then"), None),
        ("assert", None, "x".to_owned(), display("%m in else"), None),
        (
            "assert",
            None,
            "x".to_owned(),
            display("%m dangling fail"),
            None,
        ),
        (
            "assert",
            None,
            "x".to_owned(),
            display("%m dangling pass"),
            Some("assert (x) $display(\"%m dangling fail\");".to_owned()),
        ),
        (
            "assert",
            None,
            "x".to_owned(),
            Some("begin : act assert (c == 3) $display(\"%m act c=%0d\", c); end".to_owned()),
            None,
        ),
        (
            "assert",
            None,
            "c == 3".to_owned(),
            Some("$display(\"%m act c=%0d\", c);".to_owned()),
            None,
        ),
        ("cover", None, "x".to_owned(), display("%m covered"), None),
    ];
    let mut held: Vec<Shown> = Vec::new();
    for _ in 0..2 {
        held.extend(one.iter().cloned());
    }
    // What the design holds, apart from the order the bodies are lowered in.
    let mut design_held = assertions_held(&found.design);
    design_held.sort();
    held.sort();
    assert_eq!(design_held, held, "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "immediate-assertions");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    let mut printed: Vec<(String, Vec<String>)> = Vec::new();
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let ran = if *simulator == "iverilog" {
            run_iverilog_as("-g2012", &source, work.path(), index)
        } else {
            run_verilator_as(Some("1800-2017"), &source, work.path(), index)
        };
        let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        printed.push((simulator.to_string(), lines(&ran)));
    }
    // Neither `if` runs its pass statement, `y` being 0, and the `else` of
    // the second is the `else` of the action block of an assertion that
    // never runs: neither `dangling` line is printed.
    let mut expected: Vec<String> = Vec::new();
    for instance in 0..2 {
        let path = format!("top.gen[{instance}].u");
        for line in [
            "run pass only",
            "run fail only",
            "run both pass",
            "run both fail",
            "run assume pass",
            "run unknown is false",
            "f f pass",
            "run f ok",
            "t t pass",
            "run.inner inner",
            "run in else",
            "run.act act c=3",
            "run done",
        ] {
            expected.push(format!("{path}.{line}"));
        }
    }
    // The loop runs once in each instance.
    expected.extend(["loop i=0", "loop i=1", "loop i=0", "loop i=1"].map(str::to_owned));
    expected.sort();
    for (simulator, printed) in printed {
        assert_eq!(printed, expected, "{simulator}");
    }
}

/// A deferred immediate assertion (IEEE 1800 §16.4.3), `assert #0`,
/// `assert final` and the `assume` forms, is read by Verilator 5.054 and
/// refused by Icarus Verilog 13.0, `Deferred assertions are not supported`.
/// Elaboration holds each as written, with how it is deferred; when in the
/// time step the expression is read is for the kernel to decide.
#[test]
fn deferred_immediate_assertions_are_read_by_verilator_and_refused_by_icarus() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  function automatic void f(int a);\n",
        "    assert final (a == 1) else $display(\"%m in f\");\n",
        "  endfunction\n",
        "  initial begin\n",
        "    #1;\n",
        "    assert #0 (x == 0) else $display(\"%m zero\");\n",
        "    assert final (x == 1) else $display(\"%m final\");\n",
        "    assume #0 (x == 0) $display(\"%m assume zero\");\n",
        "    assume final (x == 0) else $display(\"%m assume final\");\n",
        "    assert #0 (x == 1) $display(\"%m zero pass\"); else $display(\"%m zero fail\");\n",
        "    f(1);\n",
        "    x = 1;\n",
        "    #1 $display(\"%m end\");\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let shown =
        |kind: &'static str,
         deferred: &'static str,
         cond: &str,
         pass: Option<String>,
         fail: Option<String>| { (kind, Some(deferred), cond.to_owned(), pass, fail) };
    let mut expected = [
        shown("assert", "final", "a == 1", None, display("%m in f")),
        shown("assert", "#0", "x == 0", None, display("%m zero")),
        shown("assert", "final", "x == 1", None, display("%m final")),
        shown("assume", "#0", "x == 0", display("%m assume zero"), None),
        shown(
            "assume",
            "final",
            "x == 0",
            None,
            display("%m assume final"),
        ),
        shown(
            "assert",
            "#0",
            "x == 1",
            display("%m zero pass"),
            display("%m zero fail"),
        ),
    ];
    let mut design_held = assertions_held(&found.design);
    design_held.sort();
    expected.sort();
    assert_eq!(design_held, expected, "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "deferred-immediate-assertions");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    if has(&references, "iverilog") {
        let icarus = run_iverilog_as("-g2012", &source, work.path(), 0);
        let Err(refused) = icarus else {
            panic!("Icarus Verilog refuses a deferred immediate assertion");
        };
        assert!(
            refused.contains("Deferred assertions are not supported"),
            "{refused}"
        );
    }
    if has(&references, "verilator") {
        let read = run_verilator_as(Some("1800-2017"), &source, work.path(), 1)
            .expect("Verilator reads a deferred immediate assertion");
        assert!(
            lines(&read).contains(&"top end".to_owned()),
            "Verilator runs the program to its end: {read}"
        );
    }
}

/// An immediate assertion is of IEEE 1800. Read as Verilog-2005, `assert`,
/// `assume` and `cover` are identifiers and the statement is a syntax error
/// of the parser, as Icarus Verilog 13.0 and Verilator 5.054 refuse it read
/// as 1364-2005.
#[test]
fn an_immediate_assertion_requires_systemverilog_as_the_references_do() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  integer x;\n",
        "  initial begin\n",
        "    x = 1;\n",
        "    assert (x) $display(\"p\"); else $display(\"f\");\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(PROGRAM);
    assert!(!parsed.is_ok(), "{}", parsed.render("top.v"));
    assert!(
        parsed.render("top.v").contains("expected `;`"),
        "{}",
        parsed.render("top.v")
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "immediate-assertion-1364");
    let source = work.path().join("top.v");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, _)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::Verilog2005);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} reads it as 1364-2005");
        assert!(stderr.contains("syntax error"), "{simulator}: {stderr}");
    }
}

/// An immediate assertion is a statement alone (IEEE 1800 A.1.4, A.6.5):
/// one written among the items of a module is an error at its keyword with
/// the code `assertion`, and both references refuse it with a syntax error.
#[test]
fn an_immediate_assertion_among_the_items_of_a_module_is_refused_as_the_references_refuse_it() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  int x;\n",
        "  assert (x) else $display(\"a\");\n",
        "  initial $display(\"done\");\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert_eq!(
        found
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let position = diagnostic
                    .loc
                    .and_then(|loc| found.design.position(loc))
                    .map(|position| position.to_string())
                    .unwrap_or_default();
                (position, diagnostic.code, diagnostic.message.clone())
            })
            .collect::<Vec<_>>(),
        [(
            "top.sv:3:3".to_owned(),
            Code::Assertion,
            "an immediate assertion is a statement of a process, of a task or of a function, \
             and no item of a module (IEEE 1800 A.1.4, A.6.5)"
                .to_owned()
        )],
        "{}",
        found.render()
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "immediate-assertion-module-item");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, _)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} reads it");
        assert!(stderr.contains("syntax error"), "{simulator}: {stderr}");
        if *simulator == "iverilog" {
            // What Icarus Verilog 13.0, the pinned reference, prints; the
            // words Verilator refuses it with are its own.
            assert!(stderr.contains("Invalid module item."), "{stderr}");
        }
    }
}

/// What a failed immediate assertion without an `else` does is left to the
/// default action of §16.4: Icarus Verilog 13.0 reports the failure on its
/// output and goes on, and the model Verilator 5.054 builds stops there.
/// Elaboration holds the assertion with no fail statement; what the kernel
/// does is for the kernel to decide.
#[test]
fn a_failed_assertion_without_an_action_stops_verilator_and_icarus_goes_on() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  initial begin\n",
        "    assert (x == 1);\n",
        "    $display(\"after\");\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert_eq!(
        assertions_held(&found.design),
        [(
            "assert",
            None,
            "x == 1".to_owned(),
            Some(";".to_owned()),
            None
        )],
        "{}",
        found.render()
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "failed-immediate-assertion");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    if has(&references, "iverilog") {
        let icarus = run_iverilog_as("-g2012", &source, work.path(), 0);
        let icarus = icarus.unwrap_or_else(|error| panic!("Icarus Verilog reads it: {error}"));
        assert!(
            lines(&icarus).contains(&"after".to_owned()),
            "Icarus Verilog goes on: {icarus}"
        );
        assert!(
            icarus.contains("ERROR: ") && icarus.contains("top.sv:4:"),
            "Icarus Verilog reports the failure where it stands: {icarus}"
        );
    }
    if has(&references, "verilator") {
        // The model Verilator builds stops on the failed assertion, and
        // prints its report on its output: the test runs it to read that.
        let model = build_verilator_as(Some("1800-2017"), &source, work.path(), 1)
            .expect("Verilator builds the program");
        let run = Command::new(&model).output().expect("run the model");
        let out = String::from_utf8_lossy(&run.stdout).into_owned();
        assert!(
            !run.status.success(),
            "the model stops on the failed assertion: {out}"
        );
        assert!(out.contains("Assertion failed"), "{out}");
        assert!(!out.contains("after"), "{out}");
    }
}

/// An immediate assertion written as a branch of a `fork` block, directly
/// or in a block without a name, is read by Icarus Verilog 13.0, and
/// Verilator 5.054 stops on it with an internal fault of the tool.
/// Elaboration holds the assertion in the branch as it is written; a
/// reference value for what the branch prints compares with Icarus Verilog
/// alone.
#[test]
fn an_immediate_assertion_as_a_branch_of_a_fork_is_read_by_icarus_and_faults_verilator() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  int x = 1;\n",
        "  initial begin : run\n",
        "    fork : branch\n",
        "      assert (x) $display(\"%m assertion\");\n",
        "      begin #1 $display(\"%m other\"); end\n",
        "    join\n",
        "    $display(\"%m done\");\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert!(matches!(
        found.design.find("top.run.branch"),
        Some(Found::Scope(_))
    ));
    assert_eq!(
        assertions_held(&found.design),
        [(
            "assert",
            None,
            "x".to_owned(),
            display("%m assertion"),
            None
        )],
        "{}",
        found.render()
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "assertion-in-a-fork-branch");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    if has(&references, "iverilog") {
        let icarus = run_iverilog_as("-g2012", &source, work.path(), 0);
        let icarus = icarus.unwrap_or_else(|error| panic!("Icarus Verilog reads it: {error}"));
        let mut expected = [
            "top.run done",
            "top.run.branch assertion",
            "top.run.branch other",
        ];
        expected.sort();
        assert_eq!(lines(&icarus), expected, "{icarus}");
    }
    if has(&references, "verilator") {
        let verilator = run_verilator_as(Some("1800-2017"), &source, work.path(), 1);
        let Err(faulted) = verilator else {
            panic!("Verilator stops on an assertion in a branch of a `fork` block");
        };
        assert!(faulted.contains("internal fault"), "{faulted}");
    }
}
