//! An input assignment pattern under `default_nettype none` (IEEE 1800
//! §6.10, §10.9, §22.8). Icarus Verilog rejects the syntax of the connection.

use super::*;

#[test]
fn an_input_pattern_reports_undeclared_operands_where_verilator_does() {
    let source = "`default_nettype none
module sub(input wire logic [1:0] i); endmodule
module top;
  typedef logic [1:0] pair_t;
  sub patterned(.i(pair_t'{n1, n2}));
  sub plain(.i({n3, n4}));
endmodule";
    let language = Language::SystemVerilog;
    let work = Scratch::new("iapyx-elab", "input-pattern");
    let path = work.path().join("top.sv");
    fs::write(&path, source).unwrap();
    let (_, found) = errors(source, language).unwrap();
    let positions: Vec<_> = found
        .diagnostics
        .iter()
        .filter(|error| error.code == Code::Undeclared)
        .map(|error| {
            found
                .design
                .position(error.loc.unwrap())
                .unwrap()
                .to_string()
        })
        .collect();
    assert_eq!(
        positions,
        ["top.sv:5:28", "top.sv:5:32", "top.sv:6:17", "top.sv:6:21"]
    );
    for (simulator, _, version) in references() {
        let (accepted, stderr) = read_by(simulator, language, &path);
        assert!(!accepted, "{version}: {stderr}");
        if simulator == "iverilog" {
            assert!(
                stderr.contains("top.sv:5: syntax error"),
                "{version}: {stderr}"
            );
        } else {
            for at in &positions {
                let message = format!("{at}: Signal definition not found, and implicit disabled");
                assert!(stderr.contains(&message), "{version}: {stderr}");
            }
        }
    }
}
