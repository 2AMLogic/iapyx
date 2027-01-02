//! Both reference parsers reject a bare concatenation as a statement
//! (IEEE 1800-2017 A.6.9).

use super::*;
use Language::{SystemVerilog, Verilog2005};

#[test]
fn a_standalone_concatenation_is_a_syntax_error() {
    let work = Scratch::new("iapyx-elab", "standalone-concatenations");
    let references = references();
    for (language, expression) in [
        (Verilog2005, "{a, b}"),
        (SystemVerilog, "{a, b}"),
        (SystemVerilog, "{<<{a, b}}"),
        (SystemVerilog, "{>>{a, b}}"),
    ] {
        let program = format!("module top; reg a, b; initial {expression}; endmodule\n");
        assert!(!language.parse(&program).is_ok(), "{language:?} {program}");
        let path = work.path().join(match language {
            Verilog2005 => "top.v",
            SystemVerilog => "top.sv",
        });
        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, stderr) = read_by(simulator, language, &path);
            assert!(
                !accepted && stderr.contains("syntax error"),
                "{version} {language:?} {program}{stderr}"
            );
        }
    }
}
