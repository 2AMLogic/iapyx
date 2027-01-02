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

/// The task's event array supplies the size of the string array. Verilator
/// reads the implicit count as one bit. Icarus refuses the event array.
#[test]
fn a_string_replication_reads_an_array_sized_by_a_local_event_array() {
    let source = r#"module leaf(input var string p); endmodule
module source; string s[4]; endmodule
module wrap;
  task child;
    event e[2];
    string s[$size(e)];
  endtask
  initial child();
  leaf v(.p({m{child.s[0]}}));
  localparam int W = $bits(m);
  initial $display("%m W=%0d", W);
endmodule
module top; source child(); wrap u(); endmodule
"#;
    let expected = ["top.u W=1"];
    assert_eq!(ours(source, Language::SystemVerilog).unwrap(), expected);

    let work = Scratch::new("iapyx-elab", "event-array-count");
    let file = work.path().join("top.sv");
    fs::write(&file, source).unwrap();
    for (simulator, _, version) in references() {
        if simulator == "iverilog" {
            let (accepted, error) = read_by(simulator, Language::SystemVerilog, &file);
            assert!(
                !accepted && error.contains("event arrays are not supported"),
                "{version}: {error}"
            );
        } else {
            let output = run_verilator(&file, work.path(), 0).unwrap();
            assert_eq!(lines(&output), expected, "{version}: {output}");
        }
    }
}

/// A dimension of a local reads the declarators before it in the same
/// declaration, as both references do. Where the local has its name after the
/// dimension, the dimension reads the enclosing array (§23.9), as Icarus
/// Verilog does. Verilator reads the later local.
#[test]
fn a_dimension_of_a_subroutine_local_reads_the_declarators_before_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "subroutine-declarators");
    for (index, (locals, size, verilator)) in [
        ("logic a[2], s[$size(a)];", 2, 2),
        ("logic a[2]; logic s[$size(a)];", 2, 2),
        ("logic s[$size(a)], a[2];", 4, 2),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;\n  logic a[4];\n  task child;\n    {locals}\n    \
             $display(\"%0d\", $size(s));\n  endtask\n  initial child();\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{locals}: {}", found.render());
        let Some(Found::Object(local)) = found.design.find("top.child.s") else {
            panic!("{locals}: `top.child.s` is no object");
        };
        let ty = found.design.r#type(found.design.object(local).ty);
        assert_eq!(ty.unpacked, [Dim::new(0, size - 1)], "{locals}");

        let file = work.path().join(format!("{index}.sv"));
        fs::write(&file, &source).expect("the source");
        for (simulator, _, version) in &references {
            let (printed, size) = if *simulator == "iverilog" {
                (run_iverilog(&file, work.path(), index), size)
            } else {
                (run_verilator(&file, work.path(), index), verilator)
            };
            let printed = printed.expect("the reference runs");
            assert_eq!(
                lines(&printed),
                [size.to_string()],
                "{locals}: {simulator} {version}"
            );
        }
    }
}
