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
        fs::write(&source, &program).expect("the source");
        for (simulator, _path, version) in &references {
            let model = work.path().join(format!("case{index}.vvp"));
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert_eq!(
                accepted,
                *simulator != "iverilog" && !*refused,
                "{statement} with `{actual}`: {simulator} {version}: {printed}"
            );
        }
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
        fs::write(&source, &program).expect("the source");
        let model = work.path().join("top.vvp");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            assert_eq!(
                accepted,
                *simulator == "verilator" && verilator_accepts,
                "{simulator} {version}: {program}{printed}"
            );
        }
    }
}
