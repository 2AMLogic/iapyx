//! Parameter port lists inherit the last parameter keyword independently of
//! the declared data type (IEEE 1800-2017 §6.20.1, §6.20.4, §23.10).

use super::*;

const LEAF: &str = r#"module leaf #(
  parameter int P = 1, localparam int A = P+1, byte B = A+1, D = B+1,
  type T = logic [2:0], parameter int C = D+1, byte E = C+1
) ();
  initial $display("%m P=%0d B=%0d D=%0d bits=%0d C=%0d E=%0d", P, B, D, $bits(T), C, E);
  if (D == 7) begin : selected
    initial $display("%m");
  end
endmodule
"#;

#[test]
fn positional_overrides_skip_inherited_localparams() {
    let program = format!("{LEAF}module top; leaf #(4, 9, 12) u(); endmodule\n");
    let expected = ["top.u P=4 B=6 D=7 bits=3 C=9 E=12", "top.u.selected"];
    assert_eq!(ours(&program, Language::SystemVerilog).unwrap(), expected);

    let work = Scratch::new("iapyx-elab", "header-localparams");
    let path = work.path().join("leaf.sv");
    fs::write(&path, program).unwrap();
    for (simulator, _, version) in references() {
        let output = match simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(lines(&output), expected, "{version}: {output}");
    }
}

#[test]
fn inherited_localparams_reject_named_overrides_and_defparam() {
    let work = Scratch::new("iapyx-elab", "override-header-localparams");
    let path = work.path().join("leaf.sv");
    let references = references();
    for (item, at, name) in [
        ("leaf #(.B(99)) u();", ".B(99)", "B"),
        ("leaf #(.D(99)) u();", ".D(99)", "D"),
        ("leaf #(.T(bit)) u();", ".T(bit)", "T"),
        ("leaf u(); defparam u.B = 99;", "u.B = 99", "B"),
    ] {
        let program = format!("{LEAF}module top; {item} endmodule\n");
        let mut message = format!("`{name}` is a localparam of `leaf` and cannot be overridden");
        if item.contains("defparam") {
            message.push_str(" by a defparam");
        }
        assert_eq!(
            errors_without_notes(&program, Language::SystemVerilog).unwrap(),
            [(place(&program, at), message)],
            "{item}"
        );

        fs::write(&path, &program).unwrap();
        for (simulator, _, version) in &references {
            let (accepted, stderr) = reference_stderr(
                simulator,
                &reference_flags(simulator, Language::SystemVerilog),
                &path,
                &work.path().join("leaf.vvp"),
            );
            let reason = if *simulator == "iverilog" {
                format!("Cannot override localparam `{name}`")
            } else {
                format!("attempts to override '{name}' as a parameter, but it is a local")
            };
            assert!(
                !accepted && stderr.contains(&reason),
                "{item}: {version}: {stderr}"
            );
        }
    }
}
