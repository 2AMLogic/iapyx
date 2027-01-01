use super::*;

/// A `const ref` argument (IEEE 1800 §13.5.2): Verilator reads a program
/// that reads one and passes it on to another, and refuses each write, the
/// pass by `ref` and a parameter as the actual, as elaboration does. Icarus
/// Verilog 13.0 reads no `const ref`.
#[test]
fn a_const_ref_argument_is_read_and_not_written_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "const-ref-writes");
    let cases = [
        ("show(n);", "v", false),
        ("n = 1;", "v", true),
        ("n[0] = 1;", "v", true),
        ("n++;", "v", true),
        ("n <= 1;", "v", true),
        ("r(n);", "v", true),
        ("$sformat(n, \"a\");", "v", true),
        ("$swrite(n, \"a\");", "v", true),
        ("$swrite({v, n}, \"ok\");", "v", true),
        ("$swrite({v[n], b}, \"ok\");", "v", false),
        ("void'($sscanf(\"1\", \"%d\", n));", "v", true),
        ("show(n);", "P", true),
        ("show(n);", "u.v", false),
        ("show(n);", "u.P", true),
        ("show(n);", "b", true),
    ];
    for (index, (statement, actual, refused)) in cases.iter().enumerate() {
        let program = format!(
            "module child;\n  parameter int P = 1;\n  int v;\nendmodule\n\
             module top;\n  parameter P = 1;\n  child u();\n  int v;\n  byte b;\n  \
             task automatic r(ref int a);\n  \
             endtask\n  task automatic show(const ref int a);\n  endtask\n  \
             task automatic t(const ref int n);\n    {statement}\n  endtask\n  \
             initial t({actual});\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&program);
        assert!(
            parsed.is_ok(),
            "{statement}: iapyx, the parser reports: {}",
            parsed.render("top.sv")
        );
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert_eq!(
            !found.diagnostics.is_empty(),
            *refused,
            "{statement} with `{actual}`: iapyx: {}",
            found.render()
        );
        let source = work.path().join(format!("case{index}.sv"));
        check_references(&source, &program, &references, !refused);
    }
}

/// IEEE 1800 §13.5.2 requires a variable even for a read-only reference.
/// Verilator accepts a net for a `const ref` of equivalent type.
#[test]
fn a_net_as_a_ref_actual_is_checked_against_both_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-net-actual");
    for (direction, formal, actual, verilator_accepts) in [
        ("const ref", "logic", "w", true),
        ("const ref", "int", "pi", true),
        ("const ref", "int", "w", false),
        ("ref", "logic", "w", false),
        ("ref", "int", "pi", false),
    ] {
        let program = format!(
            "module top(input int pi);\n  wire w;\n  task automatic t({direction} {formal} x);\n  \
             endtask\n  initial t({actual});\nendmodule\n"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog)
            .expect("the parser reads the program");
        assert_eq!(
            errors,
            [(
                "5:13".to_owned(),
                "the actual of a `ref` argument `x` of the task `t` shall be a variable \
                 (IEEE 1800 §13.5.2)"
                    .to_owned(),
            )],
            "{program}"
        );

        let source = work.path().join("top.sv");
        check_references(&source, &program, &references, verilator_accepts);
    }
}

/// Resolved reference actuals use the event or sampled clockvar type. An
/// unused static subroutine with a reference formal violates §13.5.2 even
/// where Verilator accepts its declaration.
#[test]
fn reference_types_and_static_lifetime_are_checked_against_both_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-types-lifetime");
    let clock = "bit clk; logic [7:0] a; clocking cb @(posedge clk); input a; endclocking";
    for (i, (decl, port, actual, accepts)) in [
        ("event e;", "ref int", "e", false),
        ("event e;", "const ref int", "e", false),
        ("event e;", "ref event", "e", true),
        ("event e;", "const ref event", "e", true),
        (clock, "const ref int", "cb.a", false),
        (clock, "const ref logic [7:0]", "cb.a", true),
    ]
    .into_iter()
    .enumerate()
    {
        let program = format!(
            "module top; {decl} task automatic t({port} n); endtask initial t({actual}); endmodule"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog).unwrap();
        assert_eq!(errors.is_empty(), accepts, "{program}: {errors:?}");
        check_references(
            &work.path().join(format!("case{i}.sv")),
            &program,
            &references,
            accepts,
        );
    }
    for (i, direction) in ["ref", "const ref"].into_iter().enumerate() {
        let program = format!("module top; task static t({direction} int n); endtask endmodule");
        let errors = errors_without_notes(&program, Language::SystemVerilog).unwrap();
        assert_eq!(errors.len(), 1, "{program}: {errors:?}");
        assert!(
            errors[0].1.contains("requires an automatic subroutine"),
            "{errors:?}"
        );
        check_references(
            &work.path().join(format!("static{i}.sv")),
            &program,
            &references,
            true,
        );
    }
}

/// A fork that does not wait for its branches can outlive the call, so §9.3.2
/// forbids them a reference argument. Verilator accepts the use.
#[test]
fn a_reference_in_a_detached_fork_is_recorded_against_both_references() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-detached-fork");
    for join in ["join_any", "join_none"] {
        let program = format!(
            "module top; int v; task automatic t(const ref int n); fork #1 $display(n); {join} \
             endtask initial t(v); endmodule"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog).unwrap();
        assert_eq!(errors.len(), 1, "{program}: {errors:?}");
        assert!(errors[0].1.contains("passed by reference"), "{errors:?}");
        check_references(
            &work.path().join(format!("{join}.sv")),
            &program,
            &references,
            true,
        );
    }
}

/// Icarus 13.0 rejects these reference declarations. Each case records
/// whether Verilator accepts the program.
pub(super) fn check_references(
    source: &Path,
    program: &str,
    references: &[(&str, PathBuf, String)],
    verilator_accepts: bool,
) {
    fs::write(source, program).expect("the source");
    let model = source.with_extension("vvp");
    for (simulator, _, version) in references {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(simulator, &flags, source, &model);
        assert_eq!(
            accepted,
            *simulator == "verilator" && verilator_accepts,
            "{simulator} {version}: {program}\n{printed}"
        );
    }
}
