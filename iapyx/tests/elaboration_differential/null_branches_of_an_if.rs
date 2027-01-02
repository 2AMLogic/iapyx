//! A null statement as a branch of an `if` in a constant function (IEEE
//! 1364-2005 §9.4, Annex A.6.6; IEEE 1800-2017 §12.4): the lone `;` holds
//! the position of its branch, so the statement after `else` runs where the
//! condition does not hold.

use super::*;

/// `f` is the function of #1515, whose values select a generate block;
/// `block` writes `begin end` in place of its `;`. `last` and `alone` tell a
/// null `else` branch from one that is not written, and in `nested` the
/// `else` belongs to the nearest `if`, whose first branch is the `;`.
const PROGRAM: &str = r#"module top;
  function integer f(input integer c);
    begin f = 5; if (c) ; else f = 9; end
  endfunction
  function integer block(input integer c);
    begin block = 5; if (c) begin end else block = 9; end
  endfunction
  function integer last(input integer c);
    begin last = 5; if (c) last = 9; else ; end
  endfunction
  function integer alone(input integer c);
    begin alone = 5; if (c) ; end
  endfunction
  function integer nested(input integer a, input integer b);
    begin nested = 5; if (a) if (b) ; else nested = 9; end
  endfunction
  localparam P1 = f(1), P2 = f(0);
  localparam B1 = block(1), B2 = block(0);
  localparam L1 = last(1), L2 = last(0);
  localparam A1 = alone(1), A2 = alone(0);
  localparam N00 = nested(0, 0), N01 = nested(0, 1);
  localparam N10 = nested(1, 0), N11 = nested(1, 1);
  if (P1 == 5) begin : right wire w; initial $display("%m"); end
  if (P1 == 9) begin : wrong wire w; initial $display("%m"); end
  initial $display("%m P1=%0d P2=%0d", P1, P2);
  initial $display("%m B1=%0d B2=%0d", B1, B2);
  initial $display("%m L1=%0d L2=%0d", L1, L2);
  initial $display("%m A1=%0d A2=%0d", A1, A2);
  initial $display("%m N00=%0d N01=%0d N10=%0d N11=%0d", N00, N01, N10, N11);
endmodule
"#;

/// Both references print both values of each function and the one generate
/// block, in Verilog-2005 and in SystemVerilog, and elaboration answers the
/// same lines.
#[test]
fn a_null_branch_of_an_if_in_a_constant_function_is_read_as_the_references_read_it() {
    let expected = [
        "top A1=5 A2=5",
        "top B1=5 B2=9",
        "top L1=9 L2=5",
        "top N00=5 N01=5 N10=9 N11=5",
        "top P1=5 P2=9",
        "top.right",
    ];
    let work = Scratch::new("iapyx-elab", "null-branches-of-an-if");
    let path = work.path().join("top.v");
    fs::write(&path, PROGRAM).unwrap();
    let references = references();
    for (index, (language, generation, standard)) in [
        (Language::Verilog2005, "-g2005", "1364-2005"),
        (Language::SystemVerilog, "-g2012", "1800-2017"),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(ours(PROGRAM, language).unwrap(), expected, "{standard}");
        for (simulator, _, version) in &references {
            let output = match *simulator {
                "iverilog" => run_iverilog_as(generation, &path, work.path(), index),
                _ => run_verilator_as(Some(standard), &path, work.path(), index),
            }
            .unwrap_or_else(|error| panic!("{version} {standard}: {error}"));
            assert_eq!(lines(&output), expected, "{version} {standard}: {output}");
        }
    }
}
