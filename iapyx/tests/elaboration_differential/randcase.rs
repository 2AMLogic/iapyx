//! The `randcase` of IEEE 1800 §18.16: `randcase weight : statement ...
//! endcase`, one item of which is taken by its weight.

use super::*;

/// Every `randcase` the design holds, as text, sorted.
fn randcases(design: &Design) -> Vec<String> {
    let mut held: Vec<String> = (0..design.stmts().len())
        .filter_map(|at| {
            let id = iapyx::design::StmtId::from(at as u32);
            matches!(design.stmt(id).kind, StmtKind::RandCase { .. }).then(|| design.stmt_text(id))
        })
        .collect();
    held.sort();
    held
}

/// Verilator 5.054 reads a `randcase` and takes the item a weight that is
/// not zero gives: a zero weight is never taken, in a process, in a task
/// and in a function, with a constant weight and with one read from a
/// variable or an argument. Icarus Verilog 13.0 refuses every `randcase`
/// with a syntax error, under `-g2012`. A `randcase` whose weights are all
/// zero takes no item (§18.16): Verilator 5.054 reports
/// `All randcase items had 0 weights` and goes on, where the standard lets
/// a tool warn; what the kernel does is its own. Elaboration holds each
/// item with its weight and its statement, in the scope it stands in.
#[test]
fn a_randcase_is_run_by_verilator_and_refused_by_icarus() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  int x = 0, y = 0;\n",
        "  function automatic int pick(int w);\n",
        "    int r = 0;\n",
        "    randcase\n",
        "      0 : r = 1;\n",
        "      w : r = 2;\n",
        "    endcase\n",
        "    return r;\n",
        "  endfunction\n",
        "  task automatic t;\n",
        "    int w = 1;\n",
        "    randcase\n",
        "      0 : x = 1;\n",
        "      w : begin x = 2; end\n",
        "    endcase\n",
        "  endtask\n",
        "  initial begin : run\n",
        "    int k = 1;\n",
        "    randcase\n",
        "      0 : y = 1;\n",
        "      k : y = 2;\n",
        "      0 : ;\n",
        "    endcase\n",
        "    t();\n",
        "    y = y + pick(1);\n",
        "    $display(\"y=%0d x=%0d\", y, x);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let mut expected = [
        "randcase 0: y = 1; k: y = 2; 0: ; endcase",
        "randcase 0: r = 1; w: r = 2; endcase",
        "randcase 0: x = 1; w: begin x = 2; end endcase",
    ]
    .map(str::to_owned);
    expected.sort();
    assert_eq!(randcases(&found.design), expected, "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "randcase");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let ran = if *simulator == "iverilog" {
            let Err(refused) = run_iverilog_as("-g2012", &source, work.path(), index) else {
                panic!("Icarus Verilog {version} reads a `randcase`");
            };
            assert!(
                refused.contains("syntax error"),
                "{simulator} {version}: {refused}"
            );
            continue;
        } else {
            run_verilator_as(Some("1800-2017"), &source, work.path(), index)
        };
        let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&ran), ["y=4 x=2"], "{simulator} {version}: {ran}");
    }
}

/// A `randcase` whose weights are all zero takes no item (IEEE 1800
/// §18.16). Verilator 5.054 reports `All randcase items had 0 weights` and
/// goes on; Icarus Verilog 13.0 refuses the statement. Elaboration holds
/// the items and reports nothing: what the kernel does is its own.
#[test]
fn a_randcase_of_zero_weights_is_verilator_s_report_and_elaboration_s_statement() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  initial begin\n",
        "    randcase\n",
        "      0 : x = 1;\n",
        "      0 : x = 2;\n",
        "    endcase\n",
        "    $display(\"x=%0d\", x);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    assert_eq!(
        randcases(&found.design),
        ["randcase 0: x = 1; 0: x = 2; endcase"],
        "{}",
        found.render()
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "randcase-zero-weights");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    if has(&references, "verilator") {
        let read = run_verilator_as(Some("1800-2017"), &source, work.path(), 1)
            .unwrap_or_else(|error| error);
        assert!(
            read.contains("All randcase items had 0 weights"),
            "Verilator: {read}"
        );
        assert!(
            lines(&read).iter().any(|line| line == "x=0"),
            "Verilator: {read}"
        );
    }
}

/// Whether the reference `name` is among `references`; `references()` has
/// reported a missing one as skipped.
fn has(references: &[(&str, PathBuf, String)], name: &str) -> bool {
    references
        .iter()
        .any(|(simulator, _, _)| *simulator == name)
}

/// The grammar gives `randcase` one item or more, each `weight : statement`
/// (IEEE 1800 A.6.7): Verilator 5.054 refuses a `randcase` with no item and
/// an item written with `default`, each with a syntax error, and so does
/// Icarus Verilog 13.0 for every `randcase`. Elaboration refuses each at
/// its keyword, and holds the items a statement has.
#[test]
fn a_randcase_with_no_item_or_a_default_item_is_refused_as_the_references_refuse_it() {
    const EMPTY: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  initial begin\n",
        "    randcase endcase\n",
        "    $display(\"x=%0d\", x);\n",
        "  end\n",
        "endmodule\n",
    );
    const DEFAULT: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  initial begin\n",
        "    randcase\n",
        "      default : x = 1;\n",
        "      1 : x = 2;\n",
        "    endcase\n",
        "    $display(\"x=%0d\", x);\n",
        "  end\n",
        "endmodule\n",
    );
    assert_eq!(
        errors_without_notes(EMPTY, Language::SystemVerilog).expect("elaborated"),
        [(
            "4:5".to_owned(),
            "a `randcase` names one item or more, each `weight : statement` (IEEE 1800 A.6.7, \
             §18.16)"
                .to_owned()
        )]
    );
    assert_eq!(
        errors_without_notes(DEFAULT, Language::SystemVerilog).expect("elaborated"),
        [(
            "5:7".to_owned(),
            "a `randcase` takes no `default` item: each item is `weight : statement` (IEEE 1800 \
             A.6.7, §18.16)"
                .to_owned()
        )]
    );

    let references = references();
    let work = Scratch::new("iapyx-elab", "randcase-forms");
    for (name, program) in [("empty", EMPTY), ("default", DEFAULT)] {
        let source = work.path().join(format!("{name}.sv"));
        fs::write(&source, program).expect("the source");
        for (at, (simulator, _, _)) in references.iter().enumerate() {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("{name}{at}.vvp"));
            let (accepted, stderr) = reference_stderr(simulator, &flags, &source, &model);
            assert!(!accepted, "{simulator} reads `{name}`");
            assert!(
                stderr.contains("syntax error"),
                "{simulator}, `{name}`: {stderr}"
            );
        }
    }
}

/// A weight of a `randcase` is an integral value (IEEE 1800 §18.16).
/// Verilator 5.054 reads a real weight and stops with an internal error on
/// a string; Icarus Verilog 13.0 refuses the statement. Elaboration refuses
/// each at the weight and holds the statement.
#[test]
fn a_weight_of_another_type_is_refused_where_verilator_reads_a_real() {
    const REAL: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  initial begin\n",
        "    randcase\n",
        "      1.5 : x = 1;\n",
        "      1 : x = 2;\n",
        "    endcase\n",
        "    $display(\"x=%0d\", x);\n",
        "  end\n",
        "endmodule\n",
    );
    const STRING: &str = concat!(
        "module top;\n",
        "  int x = 0;\n",
        "  string s = \"a\";\n",
        "  initial begin\n",
        "    randcase\n",
        "      s : x = 1;\n",
        "      1 : x = 2;\n",
        "    endcase\n",
        "    $display(\"x=%0d\", x);\n",
        "  end\n",
        "endmodule\n",
    );
    for (program, at, ty) in [(REAL, "5:7", "real"), (STRING, "6:7", "string")] {
        assert_eq!(
            errors_without_notes(program, Language::SystemVerilog).expect("elaborated"),
            [(
                at.to_owned(),
                format!("a weight of a `randcase` is an integral value, found `{ty}`")
            )]
        );
    }

    let references = references();
    let work = Scratch::new("iapyx-elab", "randcase-weights");
    let real = work.path().join("real.sv");
    let string = work.path().join("string.sv");
    fs::write(&real, REAL).expect("the source");
    fs::write(&string, STRING).expect("the source");
    for (index, (simulator, _, _)) in references.iter().enumerate() {
        let ran = |source: &Path| {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let model = work.path().join(format!("case{index}.vvp"));
            reference_stderr(simulator, &flags, source, &model)
        };
        let (accepted, stderr) = ran(&real);
        if *simulator == "verilator" {
            assert!(accepted, "Verilator reads a real weight: {stderr}");
            let ran = run_verilator_as(Some("1800-2017"), &real, work.path(), index)
                .unwrap_or_else(|error| panic!("Verilator runs a real weight: {error}"));
            assert!(
                ran.contains("x=1") || ran.contains("x=2"),
                "Verilator runs a real weight: {ran}"
            );
        } else {
            assert!(
                !accepted && stderr.contains("syntax error"),
                "{simulator}: {stderr}"
            );
        }
        let (accepted, stderr) = ran(&string);
        assert!(!accepted, "{simulator} reads a weight of a string");
        let reported: &[&str] = if *simulator == "verilator" {
            &[
                "Internal Error",
                "Number operation called with non-logic (double or string) argument",
            ]
        } else {
            &["syntax error"]
        };
        assert!(
            reported.iter().all(|text| stderr.contains(text)),
            "{simulator}: {stderr}"
        );
    }
}

/// A `randcase` is of IEEE 1800. Read as Verilog-2005, `randcase` is an
/// identifier and the statement is a syntax error of the parser, as both
/// references refuse it read as 1364-2005.
#[test]
fn a_randcase_requires_systemverilog_as_the_references_do() {
    const PROGRAM: &str = concat!(
        "module top;\n",
        "  integer x = 0;\n",
        "  initial begin\n",
        "    randcase\n",
        "      3 : x = 1;\n",
        "    endcase\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::Verilog2005.parse(PROGRAM);
    assert!(!parsed.is_ok(), "{}", parsed.render("top.v"));
    let references = references();
    let work = Scratch::new("iapyx-elab", "randcase-1364");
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
