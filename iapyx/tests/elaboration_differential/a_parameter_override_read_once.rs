//! A parameter override is read once, as the constant expression it is
//! (IEEE 1800-2017 §11.2.1, §23.10; #966).

use super::*;

/// `$bits` of a data type written as an override is a constant expression
/// as it is in a `localparam` (IEEE 1800-2017 §20.6.2): elaboration and
/// both references give the parameter the same width.
#[test]
fn bits_of_a_data_type_is_read_in_an_override() {
    const PROGRAM: &str = concat!(
        "module leaf #(parameter W = 1); initial $display(\"%m W=%0d\", W); endmodule\n",
        "module top;\n",
        "  leaf #(.W($bits(int))) a();\n",
        "  leaf #($bits(logic [6:0])) b();\n",
        "endmodule\n",
    );
    let references = references();
    let work = Scratch::new("iapyx-elab", "override-bits");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    let ours = ours(PROGRAM, Language::SystemVerilog).expect("elaboration reads the program");
    assert_eq!(ours, ["top.a W=32", "top.b W=7"]);
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let reference = if *simulator == "iverilog" {
            run_iverilog(&source, work.path(), index)
        } else {
            run_verilator(&source, work.path(), index)
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&reference), ours, "{simulator} {version}");
    }
}

/// An override that a `defparam` displaces is still an expression of the
/// instantiation, and elaboration reports one that is not constant or that
/// names nothing (§11.2.1, §23.10.2). Icarus Verilog 13.0 reads past it.
/// Verilator 5.054 refuses every parameter given both ways, so it says
/// nothing about the expression. `elaboration-coverage.md` records this.
#[test]
fn a_displaced_override_is_reported_where_icarus_reads_past_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "override-displaced");
    for (index, written) in ["nope", "x"].into_iter().enumerate() {
        let program = format!(
            "module leaf #(parameter W = 1); endmodule\n\
             module top;\n\
             \x20 logic x;\n\
             \x20 leaf #(.W({written})) u();\n\
             \x20 defparam u.W = 3;\n\
             endmodule\n"
        );
        let error = ours(&program, Language::SystemVerilog).expect_err("iapyx reports it");
        assert!(error.contains("top.sv:4:"), "`{written}`: {error}");
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, &program).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = if *simulator == "iverilog" {
                accepted
            } else {
                !accepted && printed.contains("Duplicate parameter connection")
            };
            assert!(
                as_recorded,
                "`{written}`: {simulator} {version} reads the program otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
}
