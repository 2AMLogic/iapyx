//! IEEE 1800-2017 §20.7 gives 'x when the selector is out of range or
//! the operand has no dimensions. The two references agree on the counts
//! and valid sizes but differ on both missing-dimension cases.

use super::*;

#[test]
fn missing_dimensions_match_icarus() {
    let program = r#"module top;
  int q[3][4];
  real r;
  bit b;
  integer x;
  initial begin
    x = $size(q, 7);
    $display("%m missing %0d %0d %0d %0d %0d %0d", $size(q, 7), $left(q, 0),
             $right(q, -1), $low(q, 7), $high(q, 0), $increment(q, -1));
    $display("%m scalar %0d %0d %0d %0d", $size(r), $size(r, 1), $size(b), $size(b, 1));
    $display("%m valid %0d %0d %0d %0d %0d %0d %0d", $dimensions(q), $unpacked_dimensions(q),
             $dimensions(r), $dimensions(b), $size(q, 1), $size(q, 2), $size(q, 3));
  end
endmodule
"#;
    let valid = "top valid 3 2 0 0 3 4 32";
    let expected = ["top missing x x x x x x", "top scalar x x x x", valid];
    assert_eq!(ours(program, Language::SystemVerilog).unwrap(), expected);

    let work = Scratch::new("iapyx-elab", "missing-dimension");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for (simulator, _, version) in &references() {
        let (printed, expected) = if *simulator == "iverilog" {
            (run_iverilog(&source, work.path(), 0), expected)
        } else {
            (
                run_verilator(&source, work.path(), 0),
                ["top missing 32 0 0 0 0 1", "top scalar 0 0 0 0", valid],
            )
        };
        let printed = printed.unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(lines(&printed), expected, "{version}: {printed}");
    }
}
