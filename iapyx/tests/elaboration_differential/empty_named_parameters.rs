//! Empty named parameter assignments (IEEE 1364-2005 §12.2 and
//! IEEE 1800-2017 §23.10.2) still name a parameter of the instance.

use super::*;

#[test]
fn empty_named_assignments_check_the_parameter_and_its_uniqueness() {
    let work = Scratch::new("iapyx-elab", "empty-named-parameters");
    let path = work.path().join("top.v");
    let references = references();
    let duplicate = "the parameter `P` is overridden twice";
    for (assignments, at, message, verilator_reason) in [
        (
            ".MISSING()",
            ".MISSING",
            "no parameter named `MISSING` in `leaf`",
            "Parameter not found",
        ),
        (
            ".L()",
            ".L",
            "`L` is a localparam of `leaf` and cannot be overridden",
            "local parameter",
        ),
        (".P(), .P()", ".P()", duplicate, "Duplicate parameter"),
        (".P(8), .P()", ".P()", duplicate, "Duplicate parameter"),
        (".P(), .P(8)", ".P(8)", duplicate, "Duplicate parameter"),
    ] {
        let source = format!(
            "module leaf #(parameter P=3); localparam L=1; endmodule\n\
             module top; leaf #({assignments}) u(); endmodule\n"
        );
        fs::write(&path, &source).unwrap();
        let location = line_column(&source, source.rfind(at).unwrap());
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            assert_eq!(
                errors_without_notes(&source, language).unwrap(),
                [(location.clone(), message.to_owned())],
                "{assignments}"
            );
            for (simulator, _, version) in &references {
                let (accepted, stderr) = reference_stderr(
                    simulator,
                    &reference_flags(simulator, language),
                    &path,
                    &work.path().join("top.vvp"),
                );
                if *simulator == "iverilog" {
                    assert!(accepted, "{version}: {assignments}: {stderr}");
                } else {
                    assert!(
                        !accepted && stderr.contains(verilator_reason),
                        "{version}: {assignments}: {stderr}"
                    );
                }
            }
        }
    }
}

#[test]
fn empty_assignments_keep_value_and_type_defaults_per_instance() {
    let source = r#"module leaf #(parameter W=3, parameter type T=logic [W-1:0], parameter N=W+1) ();
  if ($bits(T) == W && N == W+1) begin : chosen
    initial $display("%m bits=%0d N=%0d", $bits(T), N);
  end
endmodule
module top;
  leaf #(.T(), .N()) a();
  leaf #(.T(), .W(5), .N()) b();
endmodule
"#;
    let expected = ["top.a.chosen bits=3 N=4", "top.b.chosen bits=5 N=6"];
    assert_eq!(ours(source, Language::SystemVerilog).unwrap(), expected);

    let work = Scratch::new("iapyx-elab", "empty-parameter-defaults");
    let path = work.path().join("top.sv");
    fs::write(&path, source).unwrap();
    for (simulator, _, version) in references() {
        let output = match simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(lines(&output), expected, "{version}: {output}");
    }
}
