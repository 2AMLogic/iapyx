//! Implicit scalar nets in a streaming concatenation on the left of a
//! continuous assignment (IEEE 1800-2017 §6.10, §11.4.14.3).

use super::*;

#[test]
fn a_streaming_target_declares_implicit_nets_as_verilator_reports() {
    for target in ["{>>{a, b, d}}", "{>>{(a), b, d}}"] {
        check_target(&format!(
            "module top;
               wire [2:0] c;
               assign {target} = c;
               wire z = a & b;
             endmodule"
        ));
    }
}

fn check_target(source: &str) {
    let language = Language::SystemVerilog;
    let work = Scratch::new("iapyx-elab", "streaming-target");
    let path = work.path().join("top.sv");
    fs::write(&path, source).unwrap();
    let names = ["a", "b", "d"];
    for (simulator, _, version) in references() {
        let (accepted, stderr) = read_by(simulator, language, &path);
        if simulator == "iverilog" {
            assert!(
                !accepted && stderr.contains("Streaming concatenation not supported in l-values"),
                "{version}: {stderr}"
            );
        } else {
            assert!(accepted, "{version}: {stderr}");
            for name in names {
                assert!(
                    stderr.contains(&format!("creating implicitly: '{name}'")),
                    "{version}: {stderr}"
                );
            }
        }
    }

    let (_, found) = errors(source, language).unwrap();
    let [error] = &found.diagnostics[..] else {
        panic!("{}", found.render());
    };
    assert_eq!(error.code, Code::Unsupported);
    assert_eq!(error.section, Some(Section::SvExpressions));
    let declared: Vec<_> = found
        .design
        .objects()
        .iter()
        .filter(|object| object.implicit)
        .map(|object| object.name.as_str())
        .collect();
    assert_eq!(declared, names);
}
