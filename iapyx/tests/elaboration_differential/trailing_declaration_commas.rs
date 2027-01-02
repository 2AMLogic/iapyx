//! A declaration list needs another name after a comma (IEEE 1364-2005
//! and IEEE 1800-2017 A.2, also IEEE 1800-2017 A.6.8 for a loop header).

use super::*;
use Language::{SystemVerilog, Verilog2005};

#[test]
fn a_trailing_declaration_comma_is_a_syntax_error() {
    let work = Scratch::new("iapyx-elab", "trailing-declaration-commas");
    let references = references();
    for (language, body) in [
        (SystemVerilog, "int a, ;"),
        (SystemVerilog, "int b = 1, ;"),
        (SystemVerilog, "wire w, ;"),
        (SystemVerilog, "initial begin int c, ; c = 1; end"),
        (
            SystemVerilog,
            "int a; initial for (int i = 0, ; i < 2; i++) a = i;",
        ),
        (Verilog2005, "reg a, ;"),
        (Verilog2005, "wire w, ;"),
        (Verilog2005, "integer i, ;"),
        (Verilog2005, "initial begin : blk reg c, ; c = 1; end"),
    ] {
        let path = work.path().join(match language {
            SystemVerilog => "top.sv",
            Verilog2005 => "top.v",
        });
        let source = format!("module top; {body} endmodule\n");
        let control = source.replace(',', "");
        for (program, valid) in [(&source, false), (&control, true)] {
            let parsed = language.parse(program);
            assert_eq!(parsed.is_ok(), valid, "{program}{}", parsed.render("top"));
            fs::write(&path, program).unwrap();
            for (simulator, _, version) in &references {
                let (accepted, stderr) = read_by(simulator, language, &path);
                assert_eq!(accepted, valid, "{version}: {program}{stderr}");
                if !valid {
                    assert!(
                        stderr.contains("syntax error"),
                        "{version}: {program}{stderr}"
                    );
                }
            }
        }
    }
}
