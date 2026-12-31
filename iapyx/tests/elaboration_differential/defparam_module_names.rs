//! Upward module names in defparam targets (IEEE 1364-2005 §12.2.1,
//! §12.5; IEEE 1800-2017 §23.8, §23.10.2.1).

use super::*;

#[test]
fn a_defparam_through_a_module_name_uses_its_enclosing_instance() {
    let per_instance = r#"module leaf #(parameter N=1)();
  if (N > 1) begin : selected
    initial $display("%m N=%0d", N);
  end
endmodule
module setter #(parameter V=3)();
  defparam \middle .u.N = V;
endmodule
module middle #(parameter K=2)();
  leaf u();
  setter #(K) s();
endmodule
module top;
  middle #(4) a();
  middle #(9) b[1:0]();
endmodule
"#;
    let partial_path = r#"module leaf #(parameter N=1)();
  initial $display("%m N=%0d", N);
endmodule
module rack; leaf u(); endmodule
module empty_scope; endmodule
module setter; defparam middle.u.N=7; endmodule
module branch; empty_scope middle(); setter s(); endmodule
module local_setter; rack middle(); defparam middle.u.N=5; endmodule
module middle; leaf u(); branch x(); local_setter y(); endmodule
module top; middle a(); rack middle(); endmodule
"#;
    let work = Scratch::new("iapyx-elab", "defparam-module-name");
    let path = work.path().join("top.v");
    let refs = references();
    for (source, expected, reason) in [
        (
            per_instance,
            [
                "top.a.u.selected N=4",
                "top.b[0].u.selected N=9",
                "top.b[1].u.selected N=9",
            ],
            "Can't find definition of variable: 'V'",
        ),
        (
            partial_path,
            ["top.a.u N=7", "top.a.y.middle.u N=5", "top.middle.u N=1"],
            "instance middle.u never declared",
        ),
    ] {
        fs::write(&path, source).unwrap();
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let actual = ours(source, language).unwrap();
            assert_eq!(actual, expected);
            check_references(&refs, work.path(), language, &actual, reason);
        }
    }
}

#[test]
fn a_module_name_in_a_defparam_is_unindexed_and_only_searched_upward() {
    let work = Scratch::new("iapyx-elab", "defparam-module-name-boundaries");
    let path = work.path().join("top.v");
    let refs = references();
    for (declaration, target, icarus_value, verilator_reason) in [
        (
            "",
            "middle[0].u.N",
            7,
            "Unsupported: defparam with arrayed instance",
        ),
        (
            "",
            "top.middle.u.N",
            1,
            "instance top.middle.u never declared",
        ),
        (
            "wire \\middle ; ",
            "middle.u.N",
            7,
            "instance middle.u never declared",
        ),
        (
            "empty_scope middle[1:0](); ",
            "middle.u.N",
            7,
            "instance middle.u never declared",
        ),
    ] {
        let source = format!(
            r#"module leaf #(parameter N=1)(); initial $display("%m N=%0d", N); endmodule
module middle; leaf u(); setter s(); endmodule
module empty_scope; endmodule
module setter; {declaration}defparam {target}=7; endmodule
module top; middle a[1:0](); endmodule
"#
        );
        fs::write(&path, &source).unwrap();
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let at = place(&source, target);
            let (diagnostics, found) = errors(&source, language).unwrap();
            assert_eq!(
                without_notes(diagnostics),
                [0, 1].map(|i| (
                    at.clone(),
                    format!("no instance named `{target}` in the scope `top.a[{i}].s`"),
                ))
            );
            for i in [0, 1] {
                let name = format!("top.a[{i}].u.N");
                let Some(Found::Object(id)) = found.design.find(&name) else {
                    panic!("missing {name}");
                };
                assert!(matches!(&found.design.object(id).kind,
                    ObjKind::Param { value: Some(n), .. } if n == &Const::int(1, 32, true)));
            }
            let expected = [0, 1].map(|i| format!("top.a[{i}].u N={icarus_value}"));
            check_references(&refs, work.path(), language, &expected, verilator_reason);
        }
    }
}

fn check_references(
    references: &[(&str, PathBuf, String)],
    work: &Path,
    language: Language,
    icarus_lines: &[String],
    verilator_reason: &str,
) {
    let path = work.join("top.v");
    for (simulator, _, version) in references {
        if *simulator == "iverilog" {
            let generation = if language.is_systemverilog() {
                "-g2012"
            } else {
                "-g2005"
            };
            let output = run_iverilog_as(generation, &path, work, 0).unwrap();
            assert_eq!(lines(&output), icarus_lines, "{version}");
        } else {
            let (ok, diagnostic) = reference_stderr(
                simulator,
                &reference_flags(simulator, language),
                &path,
                &work.join("top.vvp"),
            );
            assert!(
                !ok && diagnostic.contains(verilator_reason),
                "{version}: {diagnostic}"
            );
        }
    }
}
