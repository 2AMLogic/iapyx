//! A value parameter of several packed dimensions, `parameter logic
//! [1:0][7:0] P` (IEEE 1800 §6.20.2, §7.4.1): one vector as wide as the
//! product of its dimensions, selected dimension by dimension from the
//! outermost (§7.4.5, §11.5.1). Verilator 5.054 reads it; Icarus Verilog
//! 13.0 does not, so it is no reference here. A two-state parameter with
//! unknown bits is left to the recorded disagreement on `bit [3:0]`.

use super::*;

/// The overrides, by name, by position and by `defparam`, the constant
/// selects, the array queries, a generate condition, a constant function, a
/// type parameter's type, an array of such values and an assignment pattern.
const PROGRAM: &str = r#"module leaf #(parameter logic [1:0][7:0] P = 16'h0102) ();
  localparam logic [7:0] HI = P[1];
  localparam [3:0] N = P[0][7:4];
  initial $display("%m P=%0d HI=%0d LO=%0d N=%0d bits=%0d size=%0d left=%0d dims=%0d",
                   P, HI, P[0], N, $bits(P), $size(P), $left(P, 2), $dimensions(P));
endmodule
module typed #(parameter type T = logic [1:0][3:0], parameter T V = 8'h3c) ();
  initial $display("%m V=%0d V1=%0d bits=%0d", V, V[1], $bits(V));
endmodule
module top;
  localparam bit signed [0:2][1:0][3:0] Q = 24'habcdef;
  localparam logic [1:0][3:0] R = 8'h5a, S = {R[0], R[1]};
  localparam logic [1:0][3:0] PAT = '{4'h9, 4'h6};
  localparam logic [1:0][3:0] X = 8'bx1z0_0011;
  localparam logic [1:0][3:0] A [2] = '{8'h12, 8'h34};
  localparam logic signed [1:0][3:0] NEG = -2;
  function automatic logic [3:0] word(input int i);
    return R[i];
  endfunction
  localparam W = word(1);
  leaf a ();
  leaf #(.P(16'hbeef)) b ();
  leaf #(16'h1234) c ();
  leaf d ();
  defparam d.P = 16'h4321;
  typed t ();
  typed #(.T(logic [3:0][3:0]), .V(16'hcafe)) u ();
  for (genvar g = 0; g < 2; g++) begin : gen
    if (R[g] == 4'ha) begin : hit
      initial $display("%m");
    end
  end
  initial begin
    $display("%m Q=%0d Q1=%0d Q10=%0d bit=%0d", Q, Q[1], Q[1][0], Q[0][1][3]);
    $display("%m R1=%0d S=%0d part=%0d PAT=%0d X=%0d", R[1], S, R[0][2:1], PAT, X);
    $display("%m A0=%0d A11=%0d NEG=%0d NEG1=%0d W=%0d", A[0], A[1][1], NEG, NEG[1], W);
  end
endmodule
"#;

#[test]
fn a_parameter_of_several_packed_dimensions_holds_and_selects_what_verilator_does() {
    let found = ours(PROGRAM, Language::SystemVerilog).unwrap();
    let work = Scratch::new("iapyx-elab", "multidimensional-packed-parameters");
    let source = work.path().join("case0.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (simulator, _, version) in &references() {
        if *simulator == "iverilog" {
            let error = run_iverilog(&source, work.path(), 0)
                .expect_err("Icarus Verilog reads no packed array parameter");
            assert!(
                error.contains("packed array parameters are not supported yet"),
                "{version}: {error}"
            );
            continue;
        }
        let printed = run_verilator(&source, work.path(), 0)
            .unwrap_or_else(|error| panic!("{simulator} {version} reads the program: {error}"));
        assert_eq!(lines(&printed), found, "{simulator} {version}: {printed}");
    }
}
