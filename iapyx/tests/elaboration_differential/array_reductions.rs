//! The reduction methods of an unpacked array in the declaration ranges and
//! the generate conditions of a design (IEEE 1800-2017 §7.12.3, §7.12.4,
//! §11.2.1, §13.4.3): of a local parameter and inside a constant function.
//! Verilator 5.054 folds a plain reduction of a fixed-size array and refuses
//! the others where a constant is needed; Icarus Verilog 13.0 reads no
//! unpacked array parameter and has none of the methods.

use super::*;

/// The plain reductions, each the width of a variable, which a local
/// parameter reads back.
const PLAIN: &str = r#"module top;
  localparam byte A[3] = '{2, 3, 5};
  localparam bit [3:0] B[2] = '{4'd15, 4'd2};
  localparam N = A.sum();
  function automatic int total();
    byte a[3]; a = '{2, 3, 5}; return a.sum();
  endfunction
  function automatic int done_without();
    int a[2]; a = '{4, 5}; a.sum(); void'(a.sum()); return 6;
  endfunction
  logic [A.sum()-1:0] s; logic [A.product-1:0] p; logic [A.and():0] n;
  logic [A.or()-1:0] o; logic [A.xor-1:0] x; logic [B.sum():0] wrapped;
  logic [total()-1:0] t; logic [done_without()-1:0] d;
  localparam S = $bits(s), P = $bits(p), C = $bits(n), O = $bits(o), X = $bits(x);
  localparam W = $bits(wrapped), T = $bits(t), D = $bits(d), M = $bits(N);
  initial $display("%m N=%0d:%0d s=%0d p=%0d n=%0d o=%0d x=%0d wrapped=%0d t=%0d d=%0d",
                   N, M, S, P, C, O, X, W, T, D);
  if (N == 10) begin : ten
    initial $display("%m");
  end
endmodule
"#;

#[test]
fn reductions_give_the_widths_of_a_design_as_verilator_does() {
    let expected = [
        "top N=10:8 s=10 p=30 n=1 o=7 x=4 wrapped=2 t=10 d=6",
        "top.ten",
    ];
    assert_eq!(ours(PLAIN, Language::SystemVerilog).unwrap(), expected);

    let work = Scratch::new("iapyx-elab", "array-reductions");
    let source = work.path().join("plain.sv");
    fs::write(&source, PLAIN).expect("the source");
    for (simulator, _, version) in &references() {
        if *simulator == "iverilog" {
            let error = run_iverilog(&source, work.path(), 0)
                .expect_err("Icarus Verilog reads no unpacked array parameter");
            assert!(
                error.contains("unpacked array parameters are not supported yet"),
                "{version}: {error}"
            );
            continue;
        }
        let printed = run_verilator(&source, work.path(), 0)
            .unwrap_or_else(|error| panic!("{version} reads the program: {error}"));
        assert_eq!(lines(&printed), expected, "{version}: {printed}");
    }
}

/// A reduction with a `with` clause, and one of a queue or of an associative
/// array, is a constant here (§7.12.3, §13.4.3). Verilator, which gives the
/// same values at run time, refuses each in a declaration range.
#[test]
fn reductions_verilator_does_not_fold_give_the_width_here() {
    let work = Scratch::new("iapyx-elab", "array-reductions-folded-here");
    let source = work.path().join("folded.sv");
    for (declarations, range, width, said) in [
        (
            "localparam bit [3:0] A[2] = '{4'd15, 4'd2}; localparam W = A.sum with (int'(item));",
            "W",
            17,
            "Expecting expression to be constant",
        ),
        (
            "localparam bit [3:0] A[2] = '{4'd15, 4'd2}; \
             localparam W = A.sum(v) with (int'(v));",
            "W",
            17,
            "Expecting expression to be constant",
        ),
        (
            "function automatic int f(); int q[$]; q = '{3, 4}; return q.sum() + q.product(); \
             endfunction",
            "f()",
            19,
            "Expecting expression to be constant",
        ),
        (
            "function automatic int f(); int a[int]; a[3] = 4; a[7] = 1; \
             return a.sum(v) with (v * v.index); endfunction",
            "f()",
            19,
            "Expecting expression to be constant",
        ),
    ] {
        let program = format!(
            "module top; {declarations} logic [{range}-1:0] w; \
             localparam B = $bits(w); initial $display(\"%m %0d\", B); endmodule\n"
        );
        assert_eq!(
            ours(&program, Language::SystemVerilog).unwrap(),
            [format!("top {width}")],
            "{declarations}"
        );
        fs::write(&source, &program).unwrap();
        for (simulator, _, version) in &references() {
            let (accepted, stderr) = reference_stderr(
                simulator,
                &reference_flags(simulator, Language::SystemVerilog),
                &source,
                &work.path().join("folded.vvp"),
            );
            assert!(!accepted, "{version} reads {declarations}");
            if *simulator == "verilator" {
                assert!(stderr.contains(said), "{declarations}: {version}: {stderr}");
            }
        }
    }
}
