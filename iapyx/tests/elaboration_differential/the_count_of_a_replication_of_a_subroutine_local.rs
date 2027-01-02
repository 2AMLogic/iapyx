//! The undeclared count of a replication that repeats a local of a task, of
//! a function or of a named block of a task, in a port connection (#1552).
//! For an accessible string the count declares an implicit net (IEEE
//! 1800-2017 §6.10, §6.16). For a packed operand the count is a constant
//! expression (§11.4.12.1), which declares none.

use super::*;

/// The static task's automatic local has no hierarchical name (§6.21).
/// Icarus Verilog rejects the lifetime override. Verilator issues an
/// implicit-net warning before stopping with an internal fault.
#[test]
fn a_replication_cannot_reach_an_automatic_string_of_a_static_task() {
    let source = concat!(
        "module leaf(input var string p); endmodule\n",
        "module top;\n",
        "  task static child; automatic string s; begin end endtask\n",
        "  leaf v(.p({m{child.s}}));\n",
        "  localparam int W = $bits(m);\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.design.find("top.m").is_none());
    assert!(
        found
            .render()
            .contains("`s` is an automatic variable of a task"),
        "{}",
        found.render()
    );

    let work = Scratch::new("iapyx-elab", "automatic-string-count");
    let file = work.path().join("top.sv");
    fs::write(&file, source).expect("the source");
    for (simulator, _, version) in references() {
        let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &file);
        let at = format!("{simulator} {version} accepted {accepted}: {printed}");
        assert!(!accepted, "{at}");
        if simulator == "iverilog" {
            assert!(
                printed.contains("Overriding the default variable lifetime"),
                "{at}"
            );
        } else {
            assert!(
                printed.contains("IMPLICIT") && printed.contains("'m'"),
                "{at}"
            );
            assert!(printed.contains("internal fault"), "{at}");
        }
    }
}

/// Verilator declares a net for the count of a string and of a packed
/// local of a task or a function alike, and does not find a named block of
/// a task through a hierarchical name. Icarus Verilog refuses each: it
/// reads no string port, and binds the count as a parameter. Elaboration
/// finds all three scopes (§23.6), declares the net for the string, whose
/// `$bits` is then 1, and reports the count of the packed local and the
/// query after it.
#[test]
fn an_undeclared_count_of_a_subroutine_local_is_a_net_for_a_string_alone() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "subroutine-local-count");
    for (name, path, local) in [
        ("task", "child.s", "task child; TYPE s; begin end endtask"),
        (
            "function",
            "child.s",
            "function void child; TYPE s; begin end endfunction",
        ),
        (
            "block",
            "t.child.s",
            "task t; begin : child TYPE s; end endtask\n  initial t();",
        ),
    ] {
        for (ty, string) in [("string", true), ("logic", false)] {
            let at = format!("{name} {ty}");
            let source = format!(
                "module leaf(input var string p); endmodule\n\
                 module top;\n\
                 \x20 {}\n\
                 \x20 leaf v(.p({{m{{{path}}}}}));\n\
                 \x20 localparam int W = $bits(m);\n\
                 endmodule\n",
                local.replace("TYPE", ty)
            );
            let parsed = Language::SystemVerilog.parse(&source);
            let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
            if string {
                assert!(found.diagnostics.is_empty(), "{at}: {}", found.render());
                let Some(Found::Object(count)) = found.design.find("top.m") else {
                    panic!("{at}: `top.m` is no object");
                };
                assert!(found.design.object(count).implicit, "{at}");
                let Some(Found::Object(width)) = found.design.find("top.W") else {
                    panic!("{at}: `top.W` is no object");
                };
                let ObjKind::Param { value, .. } = &found.design.object(width).kind else {
                    panic!("{at}: `top.W` is no parameter");
                };
                assert_eq!(*value, Some(Const::int(1, 32, true)), "{at}");
            } else {
                let mut messages: Vec<_> = found
                    .diagnostics
                    .iter()
                    .map(|error| error.message.as_str())
                    .collect();
                messages.sort_unstable();
                assert_eq!(
                    messages,
                    ["`m` is not a name this scope knows", "nothing declares `m`"],
                    "{at}"
                );
                assert!(found.design.find("top.m").is_none(), "{at}");
            }
            let file = work.path().join(format!("{name}-{ty}.sv"));
            fs::write(&file, &source).expect("the source");
            for (simulator, _, version) in &references {
                let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &file);
                let at = format!("{at}: {simulator} {version} accepted {accepted}: {printed}");
                if *simulator == "iverilog" {
                    assert!(!accepted, "{at}");
                    assert!(printed.contains("type `string` is not supported"), "{at}");
                    assert!(printed.contains("Unable to bind parameter `m'"), "{at}");
                } else {
                    assert_eq!(accepted, name != "block", "{at}");
                    assert!(
                        printed.contains("IMPLICIT") && printed.contains("'m'"),
                        "{at}"
                    );
                    if name == "block" {
                        assert!(printed.contains("Can't find definition of 'child'"), "{at}");
                    }
                }
            }
        }
    }
}
