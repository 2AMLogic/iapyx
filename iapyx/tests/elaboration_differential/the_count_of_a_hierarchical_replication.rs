//! The undeclared count of a replication whose repeated value a
//! hierarchical name holds, in a port connection (#1483). Where the name
//! holds a string the count is a runtime operand (IEEE 1800-2017 §6.16),
//! which declares an implicit net (§6.10); where it holds a bit the count
//! is a constant expression (§11.4.12.1), which declares none.

use super::*;

use iapyx::design::NetType;

/// A module `top` that connects `{m{value}}` to a string input and holds
/// `rest` after it, beside the `source` whose string `s` and bit `b` the
/// value reaches through the instance `child`.
fn program(value: &str, rest: &str) -> String {
    format!(
        "module source; string s; wire b; endmodule\n\
         module leaf(input var string p); endmodule\n\
         module top;\n\
         \x20 source child();\n\
         \x20 leaf v(.p({{m{{{value}}}}}));\n\
         {rest}endmodule\n"
    )
}

/// `source` written under `name` in the scratch directory.
fn written(work: &Scratch, name: &str, source: &str) -> PathBuf {
    let path = work.path().join(format!("{name}.sv"));
    fs::write(&path, source).expect("the source");
    path
}

/// What iapyx elaborates `source` to.
fn elaborated(source: &str) -> Elaborated {
    let parsed = Language::SystemVerilog.parse(source);
    elaborate(vec![SourceFile::new("top.sv", parsed)], None)
}

/// Whether `top.m` is an implicit scalar `wire`.
fn declares_the_count(found: &Elaborated) -> bool {
    let Some(Found::Object(id)) = found.design.find("top.m") else {
        return false;
    };
    let net = found.design.object(id);
    net.implicit
        && net.kind == ObjKind::Net(NetType::Wire)
        && found.design.r#type(net.ty).width() == Some(1)
}

/// The isolated cases: `{m{child.s}}` repeats a string and `{m{child.b}}`
/// a bit, and nothing declares `m`. Verilator declares an implicit net for
/// the count of both. Icarus Verilog refuses both: it reads no string port,
/// and binds the count as a parameter. Elaboration declares the net for the
/// string, as Verilator does, and reports the count of the bit at `m`.
#[test]
fn an_undeclared_count_of_a_hierarchical_replication_is_a_net_for_a_string_alone() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-replication-count");
    for (name, value, string) in [("string", "child.s", true), ("packed", "child.b", false)] {
        let source = program(value, "");
        let found = elaborated(&source);
        if string {
            assert!(found.diagnostics.is_empty(), "{value}: {}", found.render());
            assert!(declares_the_count(&found), "{value}");
        } else {
            let [error] = &found.diagnostics[..] else {
                panic!("{value}: {}", found.render())
            };
            assert_eq!(error.code, Code::Undeclared, "{value}");
            assert_eq!(error.message, "nothing declares `m`", "{value}");
            let at = source.find("{m{").expect("the count") + 1;
            assert_eq!(error.loc.expect("a location").start as usize, at, "{value}");
            assert!(found.design.find("top.m").is_none(), "{value}");
        }
        let path = written(&work, name, &source);
        for (simulator, _, version) in &references {
            let (accepted, printed) = read_by(simulator, Language::SystemVerilog, &path);
            let at = format!("{value}: {simulator} {version} accepted {accepted}: {printed}");
            if *simulator == "iverilog" {
                assert!(!accepted, "{at}");
                assert!(printed.contains("type `string` is not supported"), "{at}");
                assert!(printed.contains("Unable to bind parameter `m'"), "{at}");
            } else {
                assert!(accepted, "{at}");
                assert!(
                    printed.contains("IMPLICIT") && printed.contains("'m'"),
                    "{at}"
                );
            }
        }
    }
}

/// The net the count of the string replication declares stands where the
/// count is written, so a parameter and a generate condition after it read
/// its type, also where a later assignment drives the net: Verilator prints
/// one bit for `$bits(m)` and builds the block the condition selects, and
/// so does elaboration. Icarus Verilog refuses the string port.
#[test]
fn a_type_query_reads_the_count_of_a_hierarchical_string_replication_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "hierarchical-replication-query");
    for (name, later) in [("query", ""), ("driven", "  assign m = 1'b1;\n")] {
        let source = program(
            "child.s",
            &format!(
                "  localparam int W = $bits(m);\n\
                 \x20 if ($bits(m) == 1) begin : one wire y; initial $display(\"%m\"); end\n\
                 \x20 initial $display(\"W=%0d\", W);\n\
                 {later}"
            ),
        );
        let path = written(&work, name, &source);
        let found = elaborated(&source);
        assert!(found.diagnostics.is_empty(), "{name}: {}", found.render());
        assert!(declares_the_count(&found), "{name}");
        let Some(Found::Object(width)) = found.design.find("top.W") else {
            panic!("{name}: `top.W` is no object");
        };
        let ObjKind::Param { value, .. } = &found.design.object(width).kind else {
            panic!("{name}: `top.W` is no parameter");
        };
        assert_eq!(*value, Some(Const::int(1, 32, true)), "{name}");
        assert!(found.design.find("top.one.y").is_some(), "{name}");
        for (simulator, _, _) in &references {
            if *simulator == "iverilog" {
                let error = build_iverilog_as("-g2012", &path, work.path(), 0).unwrap_err();
                assert!(error.contains("type `string` is not supported"), "{error}");
            } else {
                let output = run_verilator_as(Some("1800-2017"), &path, work.path(), 0).unwrap();
                assert_eq!(lines(&output), ["W=1", "top.one"], "{name}");
            }
        }
    }
}
