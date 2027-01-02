//! IEEE 1800-2017 §3.13, §23.4 and §25.3. Compare the selected child
//! with the hierarchy Icarus prints and pin both tools' refusals.

use super::*;

#[test]
fn nested_modules_and_interfaces_select_the_local_body() {
    let work = Scratch::new("iapyx-elab", "nested-declarations");
    let references = references();
    for (index, (kind, ports, local, explicit, child, output)) in [
        ("module", "", "", false, Some("inner"), "top.inner 1\n"),
        (
            "module",
            "",
            "wire outer = 0;",
            false,
            Some("inner"),
            "top.inner 0\n",
        ),
        ("module", "(input wire a)", "", false, None, ""),
        ("module", "", "", true, Some("i"), ""),
        ("interface", "", "", false, None, "top.inner\n"),
        ("interface", "", "", true, Some("i"), ""),
    ]
    .into_iter()
    .enumerate()
    {
        let (outer, process) = if kind == "module" {
            ("wire outer = 1;", r#"initial #1 $display("%m %b", outer);"#)
        } else {
            ("", r#"initial $display("%m");"#)
        };
        let site = if explicit { "inner i();" } else { "" };
        let program = format!(
            "module top; {outer}\n  {kind} inner{ports}; {local} {process} end{kind}\n  {site}\nendmodule\n"
        );
        let found = elaborate(
            vec![SourceFile::new(
                "top.sv",
                Language::SystemVerilog.parse(&program),
            )],
            None,
        );
        if kind == "interface" {
            assert_eq!(found.diagnostics.len(), 1, "{}", found.render());
            assert_eq!(found.diagnostics[0].section, Some(Section::Interfaces));
            assert!(found.diagnostics[0]
                .message
                .contains("full semantics of an interface"));
        } else {
            assert!(found.diagnostics.is_empty(), "{}", found.render());
        }
        let top = instance_of(&found, "top");
        assert_eq!(found.design.roots(), [top]);
        let children: Vec<_> = found
            .design
            .children(top)
            .iter()
            .map(|&id| found.design.instance(id).name.as_str())
            .collect();
        assert_eq!(children, child.as_slice(), "{program}");

        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).unwrap();
        for (name, _, version) in &references {
            let (accepted, error) = read_by(name, Language::SystemVerilog, &source);
            if *name == "verilator" {
                assert!(
                    !accepted && error.contains(&format!("{kind} decls within module decls")),
                    "{version}: {program}\n{error}"
                );
            } else if explicit {
                assert!(
                    !accepted && error.contains("Unknown module type: inner"),
                    "{version}: {program}\n{error}"
                );
            } else {
                assert!(accepted, "{version}: {program}\n{error}");
                let run = Command::new("vvp")
                    .arg("-n")
                    .arg(source.with_extension("vvp"))
                    .output()
                    .unwrap();
                assert!(run.status.success(), "{version}: {program}\n{run:?}");
                assert_eq!(
                    String::from_utf8_lossy(&run.stdout),
                    output,
                    "{version}: {program}"
                );
            }
        }
    }
}
