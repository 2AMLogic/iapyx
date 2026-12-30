//! A cast to `void` as a statement is the call it holds (IEEE 1800-2017
//! §13.4.1, A.6.10).

use super::*;

/// Both references run each function a cast to `void` calls. Icarus Verilog
/// 13.0 refuses the cast of a `void` function, which Verilator 5.054 and
/// iapyx read; both run a task under the cast, which iapyx refuses; and both
/// refuse a system task and an operator expression.
#[test]
fn a_cast_to_void_calls_the_function_and_refuses_what_the_references_refuse() {
    const HEAD: &str = "module m; int calls; function int g(); calls = calls + 1; return calls; endfunction endmodule\n\
        module top; m u[0:1](); int n;\n\
        function int f(int a); n = a; return a; endfunction\n\
        function void v(); n = 9; endfunction\n\
        function int \\read] (); n = n + 1; return n; endfunction\n\
        function int k(); n = 7; return 1; endfunction\n";
    let work = Scratch::new("iapyx-elab", "void-casts");
    let path = work.path().join("top.sv");
    let run = |simulator: &str| match simulator {
        "iverilog" => run_iverilog(&path, work.path(), 0),
        _ => run_verilator(&path, work.path(), 0),
    };

    let program = format!(
        "{HEAD}initial begin void'(f(3)); $display(n); void'(k); $display(n);\n\
         void'(\\read] ); void'(\\read] ());\n\
         void'(u[1].g); void'(u[1].g()); $display(\"%0d %0d\", n, u[1].calls);\n\
         void'($urandom()); void'($urandom(n));\n\
         void'($value$plusargs(\"A=%d\", n)); end\nendmodule\n"
    );
    assert!(errors_without_notes(&program, Language::SystemVerilog)
        .unwrap()
        .is_empty());
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let output = run(simulator).unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(lines(&output), ["3", "7", "9 2"], "{version}: {output}");
    }

    let program = format!("{HEAD}initial begin void'(v()); $display(n); end\nendmodule\n");
    assert!(errors_without_notes(&program, Language::SystemVerilog)
        .unwrap()
        .is_empty());
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let result = run(simulator);
        assert_eq!(
            result.is_ok(),
            simulator != "iverilog",
            "{version}: {result:?}"
        );
    }

    // A task: both references run it, and iapyx refuses it at the call.
    let program =
        format!("{HEAD}task t; $display(\"ran\"); endtask\ninitial void'(t());\nendmodule\n");
    assert_eq!(
        errors_without_notes(&program, Language::SystemVerilog)
            .unwrap()
            .len(),
        1
    );
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let output = run(simulator).unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(lines(&output), ["ran"], "{version}: {output}");
    }

    let program = format!(
        "{HEAD}initial begin void'(k() with (1)); void'(u[1].g() with (1)); \
         $display(\"%0d %0d\", n, u[1].calls); end\nendmodule\n"
    );
    assert_eq!(
        errors_without_notes(&program, Language::SystemVerilog)
            .unwrap()
            .len(),
        2
    );
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let result = run(simulator);
        if simulator == "iverilog" {
            assert!(result.is_err(), "{version}: {result:?}");
        } else {
            assert_eq!(lines(&result.unwrap()), ["7 1"], "{version}");
        }
    }

    for statement in [
        "void'($display(1));",
        "void'(n + 1);",
        "void'(k[0]());",
        "void'($urandom[0]());",
        "void'($urandom(n, n));",
        "void'($clog2(2) with (1));",
        "void'($display.foo());",
        "void'($value$plusargs(\"A\"));",
        "void'($clog2());",
        "void'($sqrt());",
        "void'($countones());",
        "void'($root[2].top.k());",
    ] {
        let program = format!("{HEAD}initial {statement}\nendmodule\n");
        assert_eq!(
            errors_without_notes(&program, Language::SystemVerilog)
                .unwrap()
                .len(),
            1,
            "{statement}"
        );
        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in references() {
            let result = run(simulator);
            assert!(result.is_err(), "{statement}: {version}: {result:?}");
        }
    }
}

#[test]
fn a_cast_to_void_of_value_plusargs_keeps_a_part_select_destination() {
    let source = "module top;
        int n = 'hf0;
        initial begin
            void'($value$plusargs(\"X=%d\", n[3:0]));
            $display(\"%08h\", n);
        end
    endmodule";
    let (errors, found) = errors(source, Language::SystemVerilog).unwrap();
    assert!(errors.is_empty(), "{errors:?}");
    let destination = found.design.exprs().iter().find_map(|expr| {
        let ExprKind::Call {
            callee: Callee::System(name),
            args,
        } = &expr.kind
        else {
            return None;
        };
        (name == "value$plusargs").then(|| found.design.expr_text(args[1]))
    });
    assert_eq!(destination.as_deref(), Some("n[3:0]"));

    let work = Scratch::new("iapyx-elab", "void-cast-plusargs-part-select");
    let path = work.path().join("top.sv");
    fs::write(&path, source).unwrap();
    for (simulator, _, version) in references() {
        if simulator == "iverilog" {
            let program = build_iverilog_as("-g2012", &path, work.path(), 0).unwrap();
            let output = Command::new("vvp")
                .arg(program)
                .arg("+X=6")
                .output()
                .unwrap();
            assert!(!output.status.success(), "{version}: {output:?}");
            let error = String::from_utf8_lossy(&output.stdout);
            assert!(error.contains("vpiPartSelect"), "{version}: {error}");
        } else {
            let model = build_verilator_as(None, &path, work.path(), 0).unwrap();
            let output = Command::new(model).arg("+X=6").output().unwrap();
            assert!(output.status.success(), "{version}: {output:?}");
            assert_eq!(
                lines(&String::from_utf8_lossy(&output.stdout)),
                ["00000006"],
                "{version}"
            );
        }
    }
}

#[test]
fn a_cast_to_void_of_value_plusargs_rejects_a_nonvariable_destination() {
    let work = Scratch::new("iapyx-elab", "void-cast-plusargs-destination");
    let path = work.path().join("top.sv");
    for (index, destination) in ["42", "n + 1"].into_iter().enumerate() {
        let program = format!(
            "module top; int n;
             initial void'($value$plusargs(\"X=%d\", {destination}));
             endmodule"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog).unwrap();
        assert_eq!(errors.len(), 1, "{destination}: {errors:?}");
        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in references() {
            let result = match simulator {
                "iverilog" => run_iverilog(&path, work.path(), index),
                _ => run_verilator(&path, work.path(), index),
            };
            assert_eq!(
                result.is_ok(),
                simulator == "verilator",
                "{version}: {result:?}"
            );
        }
    }
}
