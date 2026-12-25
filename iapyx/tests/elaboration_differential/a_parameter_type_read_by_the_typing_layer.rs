//! A parameter's declared type is read as the type of a variable is (#805).

use super::*;

/// The signing of a data type is the keyword after its type keyword (IEEE
/// 1800-2017 §6.8, Annex A.2.2.1). A signing cast inside a range bound
/// (§6.24.1) signs the bound alone, so none of these parameters, nor the type
/// parameter's type, is signed, and all three simulators print each as the
/// unsigned number of its bits.
#[test]
fn a_signing_cast_in_a_range_does_not_sign_a_parameter() {
    let source = "module top;\n  \
        parameter logic [signed'(7):0] P = -1;\n  \
        parameter bit [signed'(3):0] B = -1;\n  \
        parameter reg [signed'(3):0] R = -1;\n  \
        parameter [signed'(3):0] U = -1;\n  \
        parameter type T = logic [signed'(3):0];\n  \
        localparam T TV = -1;\n  \
        initial $display(\"%m P=%0d B=%0d R=%0d U=%0d TV=%0d\", P, B, R, U, TV);\n\
        endmodule\n";
    let expected = vec!["top P=255 B=15 R=15 U=15 TV=15".to_owned()];
    assert_eq!(
        ours(source, Language::SystemVerilog),
        Ok(expected.clone()),
        "iapyx"
    );
    let work = Scratch::new("iapyx-elab", "signing-cast-in-a-range");
    let path = work.path().join("cast.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references() {
        let printed = if *simulator == "iverilog" {
            run_iverilog(&path, work.path(), 0)
        } else {
            run_verilator(&path, work.path(), 0)
        };
        assert_eq!(
            printed.map(|output| lines(&output)),
            Ok(expected.clone()),
            "{simulator} {version}"
        );
    }
}

/// An integer atom type, a real and a string take no packed dimension (IEEE
/// 1800-2017 §7.4.1, Annex A.2.2.1). Both references refuse each at the
/// syntax, and elaboration reports it.
#[test]
fn a_range_on_a_parameter_type_that_takes_none_is_refused() {
    let work = Scratch::new("iapyx-elab", "parameter-takes-no-range");
    let references = references();
    for (index, (keyword, value)) in [
        ("byte", "1"),
        ("shortint", "1"),
        ("int", "1"),
        ("longint", "1"),
        ("integer", "1"),
        ("time", "1"),
        ("real", "1.5"),
        ("string", "\"a\""),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("module top;\n  parameter {keyword} [3:0] P = {value};\nendmodule\n");
        let messages: Vec<String> = errors_without_notes(&source, Language::SystemVerilog)
            .expect("the program parses")
            .into_iter()
            .map(|(_, message)| message)
            .collect();
        assert_eq!(
            messages,
            [format!("`{keyword}` takes no range")],
            "{keyword}"
        );
        let path = work.path().join(format!("range{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join(format!("range{index}.vvp")),
            );
            assert!(
                !accepted && printed.contains("syntax error"),
                "{keyword}: {simulator} {version}: {printed}"
            );
        }
    }
}
