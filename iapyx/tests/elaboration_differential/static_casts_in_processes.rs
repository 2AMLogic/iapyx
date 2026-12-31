//! A static cast in a process or a continuous assignment (IEEE 1800-2017
//! §6.24.1).

use super::*;

const HEAD: &str = "module sub; int x = 41; int arr[3:0]; real r = 1.0; endmodule\n\
    module top; parameter W = 4; sub u();\n\
    logic [7:0] a = 8'd200, b = 8'd100; logic signed [7:0] s = -3; real r = 2.5;\n\
    int i, n; int arr[3:0]; logic [15:0] w;\n\
    task t(output int q); q = 1; endtask\n";

/// Both references print these values for the casts iapyx holds. Icarus
/// Verilog 13.0 refuses a `const'` cast, which Verilator 5.054 and iapyx
/// read.
#[test]
fn static_casts_in_processes_are_read_as_the_references_read_them() {
    let work = Scratch::new("iapyx-elab", "static-casts");
    let path = work.path().join("top.sv");
    let run = |simulator: &str| match simulator {
        "iverilog" => run_iverilog(&path, work.path(), 0),
        _ => run_verilator(&path, work.path(), 0),
    };

    let program = format!(
        "{HEAD}wire [15:0] sum = 16'(a + b);\n\
         initial begin #1;\n\
         i = int'(r); $display(\"%0d\", i); w = (W+1)'(a); $display(\"%0d\", w);\n\
         i = signed'(a); $display(\"%0d\", i); i = unsigned'(s); $display(\"%0d\", i);\n\
         i = byte'(a); $display(\"%0d\", i); i = bit'(a); $display(\"%0d\", i);\n\
         i = int'(u.x + 1); $display(\"%0d\", i); w = {{8'(a), byte'(b)}}; $display(\"%h\", w);\n\
         $display(\"%0d %0d\", sum, shortint'(a));\n\
         end\nendmodule\n"
    );
    assert!(errors_without_notes(&program, Language::SystemVerilog)
        .unwrap()
        .is_empty());
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let output = run(simulator).unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(
            lines(&output),
            ["-56", "-56", "0", "253", "3", "300 200", "42", "8", "c864"],
            "{version}: {output}"
        );
    }

    let program =
        format!("{HEAD}initial begin w = const'(a); $display(\"%0d\", w); end\nendmodule\n");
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
}

/// Each of these is refused by iapyx and by both references.
#[test]
fn static_casts_the_references_refuse_are_refused() {
    let work = Scratch::new("iapyx-elab", "static-casts-refused");
    let path = work.path().join("top.sv");
    for statement in [
        "i = 0'(i);",
        "i = n'(i);",
        "i = void'(i);",
        "i = signed'(r);",
        "i = signed'(u.r);",
        "i = int'(arr);",
        "i = int'(u.arr);",
        "if (int'(arr)) ;",
    ] {
        let program = format!("{HEAD}initial begin {statement} end\nendmodule\n");
        assert_eq!(
            errors_without_notes(&program, Language::SystemVerilog)
                .unwrap()
                .len(),
            1,
            "{statement}"
        );
        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in references() {
            let result = match simulator {
                "iverilog" => run_iverilog(&path, work.path(), 0),
                _ => run_verilator(&path, work.path(), 0),
            };
            assert!(result.is_err(), "{version}: {statement}: {result:?}");
        }
    }
}

/// A cast is no lvalue: Verilator 5.054 reads one as the actual of an output
/// argument and Icarus Verilog 13.0 complains of it and compiles the program
/// anyway, where iapyx refuses it.
#[test]
fn a_cast_as_an_output_actual_is_pinned_as_the_references_read_it() {
    let work = Scratch::new("iapyx-elab", "static-cast-output");
    let path = work.path().join("top.sv");
    let program = format!("{HEAD}initial begin t(int'(i)); $display(\"ran\"); end\nendmodule\n");
    assert_eq!(
        errors_without_notes(&program, Language::SystemVerilog)
            .unwrap()
            .len(),
        1
    );
    fs::write(&path, &program).unwrap();
    for (simulator, _, version) in references() {
        let result = match simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        };
        assert!(result.is_ok(), "{version}: {result:?}");
    }
}
