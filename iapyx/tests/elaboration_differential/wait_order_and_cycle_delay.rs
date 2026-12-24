//! A `wait_order` (IEEE 1800 §15.5) and a cycle delay (IEEE 1800 §14.13):
//! `wait_order ( event, ... ) statement [else statement]` and
//! `## count statement`.

use super::*;

/// Every `wait_order` the design holds, as text, sorted.
fn wait_orders(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = iapyx::design::StmtId::from(at as u32);
            matches!(design.stmt(id).kind, StmtKind::WaitOrder { .. }).then(|| design.stmt_text(id))
        })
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

/// Neither reference reads a `wait_order`: Icarus Verilog 13.0 refuses the
/// statement with a syntax error, under `-g2012`, and Verilator 5.054
/// with `Unsupported: wait_order`. Elaboration holds it on the statement
/// with its events and its action block, as the standard gives it, and
/// reports nothing; whether the events trigger in their order is the
/// kernel's.
#[test]
fn a_wait_order_is_refused_by_both_references_and_held_as_written() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  event a, b;\n",
        "  int n = 0;\n",
        "  initial begin\n",
        "    fork\n",
        "      begin #1 -> a; #1 -> b; end\n",
        "      wait_order(a, b) n = n + 1; else n = n - 1;\n",
        "    join\n",
        "    #1 $display(\"n=%0d t=%0t\", n, $time);\n",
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
        wait_orders(&found.design),
        ["wait_order (a, b) n = n + 1; else n = n - 1;"],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "wait-order");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} {version} reads a `wait_order`");
        let refused = if *simulator == "verilator" {
            "Unsupported: wait_order"
        } else {
            "syntax error"
        };
        assert!(stderr.contains(refused), "{simulator} {version}: {stderr}");
    }
}

/// Verilator 5.054 runs a cycle delay: the process waits for the count of
/// the occurrences of the event of the default clocking block in scope
/// (IEEE 1800 §14.13), in a process and in a task, with a count that is a
/// number, a name and an expression in parentheses, and `##0` waits for
/// none. Icarus Verilog 13.0 refuses every cycle delay with a syntax
/// error, under `-g2012`. Elaboration holds each statement with its count
/// and its statement, in the scope it stands in; the clocking block the
/// program declares is reported as not elaborated yet, so the event a
/// cycle delay waits for is the kernel's once clocking blocks are read.
#[test]
fn a_cycle_delay_is_run_by_verilator_and_refused_by_icarus() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int x = 0, k = 2;\n",
        "  always #5 clk = ~clk;\n",
        "  default clocking cb @(posedge clk); endclocking\n",
        "  task automatic t;\n",
        "    ##k x = x + 1;\n",
        "  endtask\n",
        "  initial begin\n",
        "    ##3 x = 1;\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
        "    t();\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
        "    ##0 x = 3;\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
        "    ##(k + 1);\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert_eq!(
        problems_at(&found),
        [(
            "5:3".to_owned(),
            "a clocking declaration (IEEE 1800 clause 14) is not elaborated yet".to_owned()
        )],
        "{}",
        found.render()
    );
    assert!(!found.design.is_complete(), "{}", found.render());
    let mut expected = [
        "## 3 x = 1;",
        "## (k + 1);",
        "## 0 x = 3;",
        "## k x = x + 1;",
    ]
    .map(str::to_owned);
    expected.sort();
    assert_eq!(cycle_delays(&found.design), expected, "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        if *simulator == "iverilog" {
            let Err(refused) = run_iverilog_as("-g2012", &source, work.path(), index) else {
                panic!("Icarus Verilog {version} reads a cycle delay");
            };
            assert!(
                refused.contains("syntax error"),
                "{simulator} {version}: {refused}"
            );
            continue;
        }
        let ran = run_verilator_as(Some("1800-2017"), &source, work.path(), index)
            .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        let mut printed = lines(&ran);
        printed.sort();
        assert_eq!(
            printed,
            ["x=1 t=25", "x=2 t=45", "x=3 t=45", "x=3 t=75"],
            "{simulator} {version}: {ran}"
        );
    }
}

/// A cycle delay waits for the event of the default clocking block in
/// scope (IEEE 1800 §14.11): Verilator 5.054 refuses a cycle delay where
/// the module declares none, `Usage of cycle delays requires default
/// clocking`, and Icarus Verilog 13.0 refuses the statement. Elaboration
/// reads the statement and reports nothing: clocking blocks are not read
/// yet, and the check waits for them.
#[test]
fn a_cycle_delay_without_a_default_clocking_is_refused_by_verilator() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int x = 0;\n",
        "  always #5 clk = ~clk;\n",
        "  initial begin\n",
        "    ##2 x = 1;\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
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
        cycle_delays(&found.design),
        ["## 2 x = 1;"],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay-no-default");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let model = work.path().join(format!("case{index}.vvp"));
        let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
        assert!(!accepted, "{simulator} {version} reads it");
        let refused = if *simulator == "verilator" {
            "Usage of cycle delays requires default clocking"
        } else {
            "syntax error"
        };
        assert!(stderr.contains(refused), "{simulator} {version}: {stderr}");
    }
}

/// The text of the program whose count is a real written without
/// parentheses.
const BARE_REAL: &str = concat!(
    "module top;\n",
    "  logic clk = 0;\n",
    "  always #5 clk = ~clk;\n",
    "  default clocking cb @(posedge clk); endclocking\n",
    "  initial begin\n",
    "    ## 1.5 $display(\"t=%0t\", $time);\n",
    "    $finish;\n",
    "  end\n",
    "endmodule\n",
);

/// The count of a cycle delay is a number, a name or an expression in
/// parentheses (IEEE 1800 A.6.2). Verilator 5.054 refuses a real written
/// without parentheses with a syntax error, reads a real, a negative count
/// in parentheses and a string, and stops with an internal error on the
/// string; the model it builds of a real or a negative count does not
/// end. Icarus Verilog 13.0 refuses each with a syntax error. Elaboration
/// holds each count as it is written and reads its type nowhere.
#[test]
fn a_count_of_a_cycle_delay_is_held_as_written_where_verilator_reads_it() {
    const REAL: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int x = 0;\n",
        "  real r = 1.0;\n",
        "  always #5 clk = ~clk;\n",
        "  default clocking cb @(posedge clk); endclocking\n",
        "  initial begin\n",
        "    ##r x = x + 1;\n",
        "    ##(-1) x = x + 1;\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    const STRING: &str = concat!(
        "module top;\n",
        "  logic clk = 0;\n",
        "  int x = 0;\n",
        "  string s = \"a\";\n",
        "  always #5 clk = ~clk;\n",
        "  default clocking cb @(posedge clk); endclocking\n",
        "  initial begin\n",
        "    ##s x = x + 1;\n",
        "    $display(\"x=%0d t=%0t\", x, $time);\n",
        "    $finish;\n",
        "  end\n",
        "endmodule\n",
    );
    for (program, held) in [
        (REAL, vec!["## r x = x + 1;", "## (-1) x = x + 1;"]),
        (STRING, vec!["## s x = x + 1;"]),
    ] {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert_eq!(
            problems_at(&found),
            [(
                "6:3".to_owned(),
                "a clocking declaration (IEEE 1800 clause 14) is not elaborated yet".to_owned()
            )],
            "{}",
            found.render()
        );
        let mut expected = held.into_iter().map(str::to_owned).collect::<Vec<_>>();
        expected.sort();
        assert_eq!(cycle_delays(&found.design), expected, "{}", found.render());
    }
    // A real written without parentheses is a syntax error here too.
    let parsed = Language::SystemVerilog.parse(BARE_REAL);
    assert!(!parsed.is_ok(), "{}", parsed.render("top.sv"));

    let references = references();
    let work = Scratch::new("iapyx-elab", "cycle-delay-counts");
    let real = work.path().join("real.sv");
    let string = work.path().join("string.sv");
    let bare = work.path().join("bare.sv");
    fs::write(&real, REAL).expect("the source");
    fs::write(&string, STRING).expect("the source");
    fs::write(&bare, BARE_REAL).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let read = |source: &Path| {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            reference_stderr(simulator, &flags, source, &model)
        };
        let (accepted, stderr) = read(&real);
        if *simulator == "verilator" {
            assert!(accepted, "Verilator {version}: {stderr}");
        } else {
            assert!(
                !accepted && stderr.contains("syntax error"),
                "{simulator} {version}: {stderr}"
            );
        }
        let (accepted, stderr) = read(&string);
        let reported: &[&str] = if *simulator == "verilator" {
            assert!(!accepted, "Verilator {version} reads a string count");
            &[
                "Internal Error",
                "Number operation called with non-logic (double or string) argument",
            ]
        } else {
            assert!(
                !accepted && stderr.contains("syntax error"),
                "{simulator} {version}: {stderr}"
            );
            &[]
        };
        assert!(
            reported.iter().all(|text| stderr.contains(text)),
            "{simulator} {version}: {stderr}"
        );
        let (accepted, stderr) = read(&bare);
        assert!(!accepted, "{simulator} {version} reads `## 1.5`");
        assert!(
            stderr.contains("syntax error"),
            "{simulator} {version}: {stderr}"
        );
    }
}

/// A `wait_order` and a cycle delay are of IEEE 1800. Read as Verilog-2005,
/// `wait_order` is an identifier and `##` no token the grammar has, and
/// each statement is a syntax error of the parser, as both references
/// refuse each read as 1364-2005.
#[test]
fn a_wait_order_and_a_cycle_delay_require_systemverilog_as_the_references_do() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  reg r; integer n;\n",
        "  initial begin\n",
        "    wait_order(r, r) n = 1;\n",
        "    ##3 n = 2;\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(PROGRAM);
    assert!(!parsed.is_ok(), "{}", parsed.render("top.v"));
    let references = references();
    let work = Scratch::new("iapyx-elab", "wait-order-cycle-delay-1364");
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

/// The errors elaboration reports, each as `line:column` and message.
fn problems_at(found: &Elaborated) -> Vec<(String, String)> {
    found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let position = diagnostic
                .loc
                .and_then(|loc| found.design.position(loc))
                .expect("an error stands somewhere");
            (
                format!("{}:{}", position.line, position.column),
                diagnostic.message.clone(),
            )
        })
        .collect()
}
