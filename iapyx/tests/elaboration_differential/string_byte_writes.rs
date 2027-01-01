use super::*;

/// The character selected from a string is a byte (IEEE 1800-2017 §6.16).
/// Check bit and part-select writes separately so one refusal cannot mask the other.
#[test]
fn bit_and_part_select_writes_to_a_string_byte() {
    let work = Scratch::new("iapyx-elab", "string-byte-writes");
    let source = work.path().join("top.sv");
    let references = references();
    for (write, icarus_error) in [
        ("s[0][0] = 0;", "number of indices"),
        ("s[1][3:0] += 3;", "Cannot part select assign to a string"),
    ] {
        let program = format!("module top; string s = \"AB\"; initial {write} endmodule\n");
        ours(&program, Language::SystemVerilog).unwrap_or_else(|error| panic!("{write}: {error}"));
        fs::write(&source, &program).expect("write the source");
        for (simulator, _, version) in &references {
            let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &source);
            if *simulator == "iverilog" {
                assert!(
                    !accepted && stderr.contains(icarus_error),
                    "{simulator} {version}, {write}: {stderr}"
                );
            } else {
                assert!(accepted, "{simulator} {version}, {write}: {stderr}");
            }
        }
    }
}
