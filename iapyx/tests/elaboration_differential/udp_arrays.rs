//! IEEE 1800 clause 29 and §28.3.6. Icarus Verilog 13.0 cannot elaborate
//! a UDP with a range. Run the individual instances with the connections
//! iapyx built in Icarus and the original arrays in Verilator.

use super::*;

const ARRAYS: &str = "pass_bit u[3:0](y, a, en);
  pass_bit v[4:7](.en(en), .a({a[0],a[1],a[2],a[3]}), .y(z));";

fn program(instances: &str) -> String {
    format!(
        r#"primitive pass_bit(y, a, en);
  output y; input a, en;
  table
    0 1 : 0;
    1 1 : 1;
    ? 0 : 0;
  endtable
endprimitive
module top;
  wire [0:3] y;
  wire [3:0] z;
  reg [3:0] a;
  reg en;
  {instances}
  initial begin
    a = 4'b1011; en = 1; #1 $display("on y=%b z=%b", y, z);
    en = 0; #1 $display("off y=%b z=%b", y, z);
  end
endmodule
"#
    )
}

#[test]
fn udp_arrays_match_their_individual_instances() {
    let work = Scratch::new("iapyx-elab", "udp-arrays");
    let source = work.path().join("arrays.v");
    let scalar = work.path().join("scalar.v");
    let text = program(ARRAYS);
    fs::write(&source, &text).unwrap();
    let found = elaborate(
        vec![SourceFile::new(
            "arrays.v",
            Language::Verilog2005.parse(&text),
        )],
        None,
    );
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());
    let mut instances = String::new();
    for i in 0..4 {
        let u = connections_of(&found, &format!("top.u[{}]", 3 - i));
        let v = connections_of(&found, &format!("top.v[{}]", 4 + i));
        assert_eq!(u, [format!("y[{i}]"), format!("a[{}]", 3 - i), "en".into()]);
        assert_eq!(v, [format!("z[{}]", 3 - i), format!("a[{i}]"), "en".into()]);
        instances.push_str(&format!(
            "pass_bit u{i}({}), v{i}({});\n",
            u.join(", "),
            v.join(", ")
        ));
    }
    fs::write(&scalar, program(&instances)).unwrap();
    for (simulator, _, version) in references() {
        let printed = if simulator == "iverilog" {
            let flags = reference_flags(simulator, Language::Verilog2005);
            let (ok, stderr) =
                reference_stderr(simulator, &flags, &source, &work.path().join("arrays.vvp"));
            assert!(
                !ok && stderr.contains("UDPs with a range"),
                "{version}: {stderr}"
            );
            run_iverilog_as("-g2005", &scalar, work.path(), 0)
        } else {
            run_verilator_as(Some("1364-2005"), &source, work.path(), 0)
        }
        .unwrap_or_else(|error| panic!("{version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["off y=0000 z=0000", "on y=1011 z=1101"],
            "{version}"
        );
    }
}

#[test]
fn udp_array_width_errors_are_reported_at_the_terminal() {
    let work = Scratch::new("iapyx-elab", "udp-array-width");
    let source = work.path().join("width.sv");
    let references = references();
    for (terminals, bad) in [("y, a[1:0], en", "a[1:0]"), ("y[1:2], a, en", "y[1:2]")] {
        let text = program(&format!("pass_bit u[3:0]({terminals});"));
        let language = Language::SystemVerilog;
        let found = elaborate(
            vec![SourceFile::new("width.sv", language.parse(&text))],
            None,
        );
        let [error] = found.diagnostics.as_slice() else {
            panic!("{}", found.render());
        };
        assert_eq!(error.code, Code::Connection);
        assert_eq!(found.design.sources().text(error.loc.unwrap()), Some(bad));
        fs::write(&source, &text).unwrap();
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, language);
            let (ok, stderr) =
                reference_stderr(simulator, &flags, &source, &work.path().join("width.vvp"));
            let reason = if *simulator == "iverilog" {
                "UDPs with a range"
            } else {
                "requires 1 or 4 bits"
            };
            assert!(!ok && stderr.contains(reason), "{version}: {stderr}");
        }
    }
}
