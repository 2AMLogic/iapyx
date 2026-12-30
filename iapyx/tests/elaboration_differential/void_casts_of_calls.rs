//! A cast to `void` as a statement is the call it holds (IEEE 1800-2017
//! §13.4.1, A.6.10).

use super::*;

/// Both references run each function a cast to `void` calls. Icarus Verilog
/// 13.0 refuses the cast of a `void` function, which Verilator 5.054 and
/// iapyx read; both run a task under the cast, which iapyx refuses; and both
/// refuse a system task and an operator expression.
#[test]
fn a_cast_to_void_calls_the_function_and_refuses_what_the_references_refuse() {
    const HEAD: &str = "module m; function void g(); $display(\"%m\"); endfunction endmodule\n\
        module top; m u(); int n;\n\
        function int f(int a); n = a; return a; endfunction\n\
        function void v(); n = 9; endfunction\n\
        function int k(); n = 7; return 1; endfunction\n";
    let work = Scratch::new("iapyx-elab", "void-casts");
    let path = work.path().join("top.sv");
    let run = |simulator: &str| match simulator {
        "iverilog" => run_iverilog(&path, work.path(), 0),
        _ => run_verilator(&path, work.path(), 0),
    };

    let program = format!(
        "{HEAD}initial begin void'(f(3)); $display(n); void'(k); $display(n); end\nendmodule\n"
    );
    assert!(errors_without_notes(&program, Language::SystemVerilog)
        .unwrap()
        .is_empty());
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let output = run(simulator).unwrap_or_else(|error| panic!("{version}: {error}"));
        let values: Vec<_> = lines(&output).iter().map(|l| l.trim().to_owned()).collect();
        assert_eq!(values, ["3", "7"], "{version}: {output}");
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

    for statement in ["void'($display(1));", "void'(n + 1);"] {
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
