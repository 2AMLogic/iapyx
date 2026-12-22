//! Name resolution: each rule of IEEE 1800 that `iapyx::names` implements,
//! with the diagnostic a violation gets. The rules are tracked by language
//! section in `docs/name-resolution-coverage.md`.

#[path = "common/nested_type_actual.rs"]
mod nested_type_actual;

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use iapyx::names::{
    Design, Direction, ElementKind, ScopeKind, Site, SourceFile, SymbolId, SymbolKind, Target, ROOT,
};

/// The design of one file read as IEEE 1800 SystemVerilog.
fn resolve(text: &str) -> Design {
    Design::resolve_one("t.sv", text)
}

/// Every diagnostic rendered as `file:line:column: error: message`.
fn rendered(design: &Design) -> Vec<String> {
    design
        .diagnostics()
        .iter()
        .map(|diagnostic| design.render_diagnostic(diagnostic))
        .collect()
}

/// Fails when any name of the design did not resolve.
fn clean(design: &Design) {
    assert!(
        design.diagnostics().is_empty(),
        "unexpected diagnostics:\n{}",
        design.render()
    );
}

/// Fails unless exactly one diagnostic is reported and its rendering
/// contains each fragment of `expected`.
fn one_error(design: &Design, expected: &[&str]) {
    let rendered = rendered(design);
    assert_eq!(rendered.len(), 1, "{}", rendered.join("\n"));
    for fragment in expected {
        assert!(
            rendered[0].contains(fragment),
            "{} does not contain {fragment:?}",
            rendered[0]
        );
    }
}

/// Fails unless the only diagnostic of the design is at line `line`, at
/// the first character of `at` in that line, and contains each fragment of
/// `expected`.
fn one_error_at(program: &str, line: usize, at: &str, expected: &[String]) {
    let column = program.lines().nth(line - 1).unwrap().find(at).unwrap() + 1;
    let mut fragments = vec![format!("t.sv:{line}:{column}: error:")];
    fragments.extend_from_slice(expected);
    let fragments: Vec<&str> = fragments.iter().map(String::as_str).collect();
    one_error(&resolve(program), &fragments);
}

/// The diagnostic of an instance select that selects nothing (IEEE 1800
/// §23.6): the index `index` of `what`, whose legal index values are
/// `values`, in the hierarchical name `text`.
fn selects_nothing(index: &str, what: &str, values: &str, text: &str) -> String {
    format!("index {index} of {what} is out of range: {values} ({text})")
}

/// The first name of the design written as `text`.
fn reference<'a>(design: &'a Design, text: &str) -> &'a iapyx::names::Reference {
    design
        .references()
        .iter()
        .find(|reference| reference.node.text() == text)
        .unwrap_or_else(|| panic!("no name {text:?} in {}", design))
}

/// What the name `text` resolved to, when it resolved.
fn target(design: &Design, text: &str) -> Target {
    reference(design, text)
        .target
        .unwrap_or_else(|| panic!("{text:?} did not resolve:\n{}", design.render()))
}

/// The element named `name` at the compilation unit.
fn element(design: &Design, name: &str) -> usize {
    design
        .elements()
        .iter()
        .position(|element| {
            design.scopes()[element.scope].parent == Some(design.unit()) && element.name == name
        })
        .unwrap_or_else(|| panic!("no element {name:?}"))
}

/// The scope of the body of the element named `name`.
fn body(design: &Design, name: &str) -> usize {
    design.element_by_id(element(design, name)).scope
}

/// The name of what `name` in the scope of `element` declares.
fn declared(design: &Design, element: usize, name: &str) -> SymbolKind {
    let scope = design.element_by_id(element).scope;
    let _ = scope;
    let symbol = design
        .symbols_of(scope)
        .get(name)
        .copied()
        .or_else(|| design.lookup(scope, name))
        .unwrap_or_else(|| {
            panic!(
                "{name:?} is not declared in {}",
                design.element_by_id(element).name
            )
        });
    design.symbol(symbol).kind.clone()
}

/// The instance at `path`, written `a.b.c` from `$root`.
fn instance_at(design: &Design, path: &str) -> usize {
    design
        .instances()
        .iter()
        .enumerate()
        .find(|(id, _)| design.instance_path(*id).join(".") == path)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no instance {path:?}"))
}

/// The only instance under `$root`, and its only child.
fn top_and_child(design: &Design) -> (usize, usize) {
    let tops: Vec<_> = design.children(ROOT).collect();
    assert_eq!(tops.len(), 1, "expected one top-level instance");
    let children: Vec<_> = design.children(tops[0]).collect();
    assert_eq!(children.len(), 1, "expected one instance under the top");
    (tops[0], children[0])
}

// ---- scopes (§23.8, §23.9)

#[test]
fn a_name_is_found_in_its_own_scope_before_an_enclosing_one() {
    let design = resolve(
        "module top; integer x; initial begin : blk integer x; x = 1; end x = 2; endmodule",
    );
    clean(&design);
    let top = body(&design, "top");
    let outer = *design.symbols_of(top).get("x").unwrap();
    let inner = design
        .scopes()
        .iter()
        .position(|scope| scope.name.as_deref() == Some("blk"))
        .unwrap();
    let inner_x = *design.symbols_of(inner).get("x").unwrap();
    let in_scope = |scope, text: &str| {
        design
            .references()
            .iter()
            .find(|reference| reference.scope == scope && reference.node.text() == text)
            .unwrap()
            .target
    };
    assert_eq!(in_scope(inner, "x"), Some(Target::Symbol(inner_x)));
    assert_eq!(in_scope(top, "x"), Some(Target::Symbol(outer)));
}

#[test]
fn a_name_is_found_in_each_enclosing_scope_up_to_the_unit() {
    let design = resolve(concat!(
        "parameter P = 1; localparam L = 2; wire uw; int uv; ",
        "module top; wire w; initial begin int i; i = P + L + uv; end endmodule",
    ));
    clean(&design);
    let unit = design.unit();
    for name in ["P", "L", "uw", "uv"] {
        let symbol = design
            .lookup(unit, name)
            .unwrap_or_else(|| panic!("{name}"));
        assert_eq!(design.symbol(symbol).scope, unit);
    }
    assert_eq!(
        declared(&design, element(&design, "top"), "w"),
        SymbolKind::Net
    );
    assert!(design.lookup(body(&design, "top"), "i").is_none());
}

#[test]
fn a_name_no_scope_declares_is_reported_with_its_position() {
    let design = resolve("module top;\n  initial $display(nope);\nendmodule");
    one_error(
        &design,
        &["t.sv:2:20: error: `nope` is not declared: no declaration in this scope"],
    );
    assert_eq!(reference(&design, "nope").target, None);
}

#[test]
fn a_declaration_is_found_whatever_the_file_it_is_declared_in() {
    let design = Design::resolve(vec![
        SourceFile::systemverilog("a.sv", "module top; child u(); wire w; endmodule"),
        SourceFile::systemverilog("b.sv", "module child; initial $display(top.w); endmodule"),
    ]);
    clean(&design);
    assert!(matches!(target(&design, "top.w"), Target::Symbol(_)));
}

#[test]
fn a_name_declared_twice_in_a_scope_is_reported() {
    let design = resolve("module top; integer i;\n integer i; endmodule");
    one_error(
        &design,
        &[
            "t.sv:2:10: error: `i` is already declared in this scope as a variable; the first declaration is at 1:21",
        ],
    );
}

#[test]
fn an_escaped_identifier_is_the_identifier_it_escapes() {
    let design = resolve("module top; wire \\a+b ; assign \\a+b = 1; endmodule");
    clean(&design);
    let top = element(&design, "top");
    assert_eq!(declared(&design, top, "a+b"), SymbolKind::Net);
}

#[test]
fn a_named_block_is_a_scope_and_a_name() {
    let design = resolve(
        "module top; initial begin : blk integer i; i = 1; end initial $display(blk.i, i); endmodule",
    );
    one_error(&design, &["`i` is not declared"]);
    assert!(matches!(target(&design, "blk.i"), Target::Symbol(_)));
}

#[test]
fn a_for_loop_header_declares_its_variables_for_its_body() {
    let design = resolve(
        "module top; initial for (int i = 0, j = 1; i < 2; i++) begin automatic int k; k = i + j; end endmodule",
    );
    clean(&design);
    assert!(design.lookup(body(&design, "top"), "i").is_none());
}

#[test]
fn a_function_declares_its_ports_and_its_locals() {
    let design =
        resolve("module top; function int f(int a); int b; return a + b; endfunction endmodule");
    clean(&design);
    let top = element(&design, "top");
    assert_eq!(declared(&design, top, "f"), SymbolKind::Function);
    assert!(design.lookup(body(&design, "top"), "a").is_none());
    assert!(design.lookup(body(&design, "top"), "b").is_none());
}

#[test]
fn a_label_of_a_statement_is_a_name_a_disable_uses() {
    let design = resolve(
        "module top; initial begin step: for (int i = 0; i < 2; i++) disable step; end endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "step"), Target::Symbol(_)));
}

#[test]
fn a_prefix_block_label_exposes_the_variables_of_the_block() {
    for (open, close) in [("begin", "end"), ("fork", "join")] {
        let design = resolve(&format!(
            "module top; initial x: {open} int v; {close} initial $display(top.x.v); endmodule"
        ));
        clean(&design);
        let Target::Symbol(symbol) = target(&design, "top.x.v") else {
            panic!("expected a variable")
        };
        assert_eq!(design.symbols()[symbol].kind, SymbolKind::Var);
    }
}

#[test]
fn a_labeled_for_declares_the_enclosing_scope() {
    for header in ["int i = 0", "i = 0"] {
        let design = resolve(&format!(
            "module top; int i; initial loop_label: for ({header}; i < 2; i++) begin : body
                int v; disable loop_label;
            end endmodule"
        ));
        clean(&design);
        let Target::Symbol(label) = target(&design, "loop_label") else {
            panic!("expected the scope enclosing the for loop")
        };
        assert_eq!(design.symbols()[label].kind, SymbolKind::Scope);
    }

    for (open, close) in [
        ("", ""),
        ("begin", "end"),
        ("fork", "join"),
        ("begin fork", "join end"),
    ] {
        let design = resolve(&format!(
            "module top; int i;
             initial {open} loop_label: for (i = 0; i < 1; i++) begin : body int v; end {close}
             initial $display(top.loop_label.body.v);
             endmodule"
        ));
        clean(&design);
        let Target::Symbol(v) = target(&design, "top.loop_label.body.v") else {
            panic!("expected the variable in the loop body")
        };
        assert_eq!(design.symbols()[v].kind, SymbolKind::Var);
    }
}

#[test]
fn labeled_control_statements_expose_their_body_scopes() {
    let design = resolve(
        "module top;
         initial begin
             left: if (1) begin : body int v; end
             right: repeat (1) begin : body byte v; end
         end
         initial $display(top.left.body.v, top.right.body.v);
         endmodule",
    );
    clean(&design);
    let Target::Symbol(left) = target(&design, "top.left.body.v") else {
        panic!("expected the variable in the conditional body")
    };
    let Target::Symbol(right) = target(&design, "top.right.body.v") else {
        panic!("expected the variable in the repeat body")
    };
    assert_eq!(design.symbols()[left].kind, SymbolKind::Var);
    assert_eq!(design.symbols()[right].kind, SymbolKind::Var);
    assert_ne!(left, right);
}

// ---- declaration order (§6.5, §3.12.1, §13.7, §23.8.1)

#[test]
fn a_net_used_before_its_declaration_is_reported_at_the_use() {
    let design = resolve("module top;\n  assign z = 1;\n  wire z;\nendmodule");
    one_error(
        &design,
        &["t.sv:2:10: error: `z` is used before its declaration: the net is declared at 3:8"],
    );
    assert_eq!(reference(&design, "z").target, None);
}

#[test]
fn a_variable_used_before_its_declaration_is_reported_at_the_use() {
    let design = resolve("module top;\n  initial v = 1;\n  int v;\nendmodule");
    one_error(
        &design,
        &["t.sv:2:11: error: `v` is used before its declaration: the variable is declared at 3:7"],
    );
    assert_eq!(reference(&design, "v").target, None);
}

#[test]
fn a_port_used_before_its_declaration_is_reported_at_the_use() {
    let design = resolve("module top(a);\n  wire w = a;\n  input a;\nendmodule");
    one_error(
        &design,
        &["t.sv:2:12: error: `a` is used before its declaration: the input port is declared at 3:9"],
    );
}

#[test]
fn a_name_is_used_after_its_declaration_only_from_a_nested_scope() {
    let design = resolve("module top;\n  initial begin\n    x = 1;\n  end\n  int x;\nendmodule");
    one_error(
        &design,
        &["t.sv:3:5: error: `x` is used before its declaration: the variable is declared at 5:7"],
    );
    assert_eq!(reference(&design, "x").target, None);
}

#[test]
fn a_use_after_the_declaration_resolves() {
    let design =
        resolve("module top;\n  wire a = 1;\n  wire y = a;\n  initial begin y = a; end\nendmodule");
    clean(&design);
    assert!(matches!(target(&design, "a"), Target::Symbol(_)));
}

#[test]
fn a_declaration_after_the_use_does_not_hide_one_an_enclosing_scope_declares() {
    let design =
        resolve("int x = 1;\nmodule top;\n  initial $display(x);\n  int x = 2;\nendmodule");
    clean(&design);
    assert_eq!(
        target(&design, "x"),
        Target::Symbol(design.symbols_of(design.unit())["x"])
    );
}

#[test]
fn a_first_name_declared_later_is_searched_in_the_enclosing_instances() {
    let design = resolve(concat!(
        "module leaf; wire q = 1; endmodule ",
        "module top; leaf l(); child c(); endmodule ",
        "module child; wire z; assign z = l.q; wire l; endmodule",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "l.q"),
        Target::Symbol(design.symbols_of(body(&design, "leaf"))["q"])
    );
}

#[test]
fn a_task_or_a_function_may_be_referenced_before_its_declaration() {
    let design = resolve(
        "module top; int r; initial r = f(1); function int f(int y); return y + 1; endfunction endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "f"), Target::Symbol(_)));

    let design = resolve("module top; initial t; task t; $display(\"t\"); endtask endmodule");
    clean(&design);
    assert!(matches!(target(&design, "t"), Target::Symbol(_)));

    let design = resolve(
        "module top; int r; initial begin r = f(1); end function int f(int y); return y + 1; endfunction endmodule",
    );
    clean(&design);
}

#[test]
fn a_function_of_the_compilation_unit_may_be_declared_after_its_call() {
    let design = resolve(concat!(
        "task t;\n  int x;\n  x = f(1);\nendtask\n",
        "function int f(int y); return y + 1; endfunction\n",
        "module top; initial t; endmodule",
    ));
    clean(&design);
}

#[test]
fn a_name_of_the_compilation_unit_is_used_only_after_its_definition() {
    let design = resolve(concat!(
        "task t;\n  int x;\n  x = 5 + b;\nendtask\n",
        "bit b;\n",
        "module top; initial t; endmodule",
    ));
    one_error(
        &design,
        &["t.sv:3:11: error: `b` is used before its declaration: the variable is declared at 5:5"],
    );
}

#[test]
fn unit_qualification_does_not_reach_a_name_defined_later() {
    let design = resolve(concat!(
        "task t;\n  int x;\n  x = 5 + $unit::b;\nendtask\n",
        "bit b;\n",
        "module top; initial t; endmodule",
    ));
    one_error(
        &design,
        &["t.sv:3:18: error: `b` is used before its declaration: the variable is declared at 5:5"],
    );
}

#[test]
fn a_parameter_and_a_type_of_the_compilation_unit_are_used_only_after_their_definition() {
    let design = resolve("module top;\n  wire [W-1:0] w;\nendmodule\nparameter W = 8;\n");
    one_error(
        &design,
        &["t.sv:2:9: error: `W` is used before its declaration: the parameter is declared at 4:11"],
    );
    let design = resolve("module top;\n  t v;\nendmodule\ntypedef int t;\n");
    one_error(
        &design,
        &["t.sv:2:3: error: `t` is used before its declaration: the type is declared at 4:1"],
    );
}

#[test]
fn a_name_of_the_compilation_unit_is_used_only_after_the_file_that_defines_it() {
    let design = Design::resolve(vec![
        SourceFile::systemverilog("a.sv", "module top; initial $display(b); endmodule"),
        SourceFile::systemverilog("b.sv", "bit b;\n"),
    ]);
    one_error(
        &design,
        &["a.sv:1:30: error: `b` is used before its declaration: the variable is declared at b.sv:1:5"],
    );
    let design = Design::resolve(vec![
        SourceFile::systemverilog("b.sv", "bit b;\n"),
        SourceFile::systemverilog("a.sv", "module top; initial $display(b); endmodule"),
    ]);
    clean(&design);
}

#[test]
fn an_instantiated_element_may_be_declared_after_the_instantiation() {
    let design = resolve("module top; child u(); endmodule module child; wire q = 1; endmodule");
    clean(&design);
    assert!(matches!(target(&design, "child"), Target::Symbol(_)));
}

#[test]
fn an_instance_declared_after_a_hierarchical_name_is_reached() {
    let design = resolve(concat!(
        "module leaf; wire q = 1; endmodule ",
        "module top; wire z; assign z = u.q; leaf u(); endmodule",
    ));
    clean(&design);
    assert!(matches!(target(&design, "u.q"), Target::Symbol(_)));
}

#[test]
fn a_hierarchical_name_whose_first_name_is_declared_later_is_reported() {
    let design = resolve(concat!(
        "module top;\n",
        "  typedef struct { bit a, b; } s_t;\n",
        "  wire y;\n",
        "  assign y = s.a;\n",
        "  s_t s;\n",
        "endmodule",
    ));
    one_error(
        &design,
        &["t.sv:4:14: error: `s` is used before its declaration: the variable is declared at 5:7 (s.a)"],
    );
    assert_eq!(reference(&design, "s.a").target, None);
}

#[test]
fn the_names_of_a_module_header_bind_to_the_declarations_of_its_body() {
    let design = resolve(
        "module top(a, .b(inner), input .c(again));\n  input a, inner, again;\n  wire w = a & inner & again;\nendmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "a"), Target::Symbol(_)));
}

#[test]
fn the_default_value_of_a_port_declaration_is_read_as_written() {
    let design = resolve("module top(input int x = v);\n  int v = 1;\nendmodule");
    one_error(
        &design,
        &["t.sv:1:26: error: `v` is used before its declaration: the variable is declared at 2:7"],
    );
}

#[test]
fn an_implicit_port_connection_reads_its_signal_after_its_declaration_only() {
    let child = "module child(input x); endmodule ";
    let design = resolve(&format!(
        "{child}module top;\n  child c(.x);\n  wire x;\nendmodule"
    ));
    one_error(
        &design,
        &["t.sv:2:12: error: `x` is used before its declaration: the net is declared at 3:8"],
    );
    let design = resolve(&format!(
        "{child}module top;\n  child c(.*);\n  wire x;\nendmodule"
    ));
    one_error(
        &design,
        &["t.sv:2:11: error: `x` is used before its declaration: the net is declared at 3:8"],
    );
    let design = resolve(&format!(
        "{child}module top; wire x; child c(.x, .*); endmodule"
    ));
    clean(&design);
}

// ---- packages (clause 26)

#[test]
fn an_explicit_import_brings_one_name_into_its_scope_only() {
    let design = resolve(
        "package p; int v = 1; int w = 2; endpackage module m; initial begin import p::v; $display(v); end endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "v"), Target::Symbol(_)));
    let design = resolve(
        "package p; int v = 1; endpackage module m; initial begin import p::v; end initial $display(v); endmodule",
    );
    one_error(&design, &["`v` is not declared"]);
}

#[test]
fn a_wildcard_import_brings_the_exported_names_in() {
    let design = resolve(
        "package p; int v = 1; typedef int T; endpackage module m; import p::*; T x = v; endmodule",
    );
    clean(&design);
    let module = element(&design, "m");
    assert_eq!(declared(&design, module, "x"), SymbolKind::Var);
}

#[test]
fn a_local_declaration_hides_a_wildcard_import() {
    let design = resolve(
        "package p; int v = 1; endpackage module m; import p::*; int v = 2; initial $display(v); endmodule",
    );
    clean(&design);
    let local = *design.symbols_of(body(&design, "m")).get("v").unwrap();
    assert_eq!(target(&design, "v"), Target::Symbol(local));
}

#[test]
fn an_import_of_an_inner_scope_hides_a_declaration_of_an_outer_scope() {
    let design = resolve(
        "package p; int v = 1; endpackage module m; int v = 2; initial begin import p::*; $display(v); end endmodule",
    );
    clean(&design);
    let local = *design.symbols_of(body(&design, "m")).get("v").unwrap();
    assert_ne!(target(&design, "v"), Target::Symbol(local));
    let design = resolve(
        "package p; int v = 1; endpackage int v = 3; module m; import p::v; initial $display(v); endmodule",
    );
    clean(&design);
    assert!(design.lookup(design.unit(), "v").is_some());
    assert_ne!(
        target(&design, "v"),
        Target::Symbol(design.lookup(design.unit(), "v").unwrap())
    );
}

#[test]
fn an_explicit_import_hides_a_wildcard_import() {
    let design = resolve(
        "package p; int v = 1; endpackage package q; int v = 2; endpackage module m; import p::v; import q::*; initial $display(v); endmodule",
    );
    clean(&design);
    let imported = *design.symbols_of(body(&design, "m")).get("v").unwrap();
    assert_eq!(target(&design, "v"), Target::Symbol(imported));
}

#[test]
fn a_name_two_wildcard_imports_export_is_ambiguous() {
    let design = resolve(
        "package a; int v; endpackage package b; int v; endpackage module m; import a::*, b::*; initial $display(v); endmodule",
    );
    one_error(
        &design,
        &["`v` is ambiguous: it is exported by `a` and `b`"],
    );
    assert_eq!(design.wildcard_sources(body(&design, "m"), "v").len(), 2);
}

#[test]
fn the_same_name_through_two_wildcard_imports_is_not_ambiguous() {
    let design = resolve(
        "package p; int v; endpackage package q; import p::*; int used = v; export p::*; endpackage module m; import p::*, q::*; initial $display(v); endmodule",
    );
    clean(&design);
}

#[test]
fn an_explicit_import_of_a_name_the_package_does_not_export_is_reported() {
    let design = resolve("package a; int v; endpackage module m; import a::w; endmodule");
    one_error(
        &design,
        &["t.sv:1:47: error: `w` is not exported by package `a`"],
    );
}

#[test]
fn a_qualified_name_is_read_in_the_package() {
    let design = resolve(
        "package a; localparam int W = 8; endpackage module m; wire [a::W-1:0] w; initial $display(a::W); endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "a::W"), Target::Symbol(_)));
    assert_eq!(
        target(&design, "a::W"),
        Target::Symbol(*design.symbols_of(body(&design, "a")).get("W").unwrap())
    );
}

#[test]
fn a_qualified_name_the_package_does_not_export_is_reported() {
    let design =
        resolve("package a; int v; endpackage module m; initial $display(a::w); endmodule");
    one_error(&design, &["`w` is not exported by package `a` (a::w)"]);
}

#[test]
fn a_name_that_is_not_a_package_is_reported() {
    let design = resolve("module b; endmodule module m; initial $display(b::v); endmodule");
    one_error(
        &design,
        &["`b` is a module, not a package, a type or a class (b::v)"],
    );
    let design = resolve("module m; import a::*; endmodule");
    one_error(&design, &["`a` is not declared"]);
}

#[test]
fn a_package_exports_what_it_declares_and_what_it_exports() {
    let design = resolve(
        "package p; int v; endpackage package q; import p::*; int used = v; export p::*; endpackage module m; import q::*; int x = v; endmodule",
    );
    clean(&design);
    let design = resolve(
        "package p; int v; endpackage package q; import p::*; export p::*; endpackage module m; import q::*; int x = v; endmodule",
    );
    one_error(&design, &["`v` is not declared"]);
    let design = resolve(
        "package p; int v; endpackage package q; import p::*; endpackage module m; import q::*; int x = v; endmodule",
    );
    one_error(&design, &["`v` is not declared"]);
}

#[test]
fn an_explicit_import_and_a_declaration_of_the_same_name_are_reported() {
    let design = resolve("package a; int v; endpackage module m; import a::v;\n int v; endmodule");
    one_error(
        &design,
        &["t.sv:2:6: error: `v` is imported into this scope and also declared here"],
    );
}

#[test]
fn the_same_explicit_import_twice_is_one() {
    let design =
        resolve("package a; int v; endpackage module m; import a::v; import a::v; endmodule");
    clean(&design);
}

// "If a wildcard imported symbol is made locally visible in a scope, any
// later locally visible declaration of the same name in that scope shall be
// illegal" (IEEE 1800 §26.3).

/// What the `index`-th reference written as `text` resolved to, in the
/// order of the source.
fn nth_reference(design: &Design, text: &str, index: usize) -> Option<Target> {
    let mut found: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == text)
        .collect();
    found.sort_by_key(|reference| reference.node.text_range().start);
    found.get(index).and_then(|reference| reference.target)
}

#[test]
fn a_declaration_after_a_wildcard_import_was_made_visible_is_reported() {
    // A reference before a declaration of the same name binds the wildcard
    // import, and the declaration that follows it is reported where it is
    // written, naming the reference. A task of the compilation unit makes
    // the reference, as its body is a scope of the unit. A typedef is
    // reported at its declaration, the others at their name.
    for (later, kind, column) in [
        ("int v;", "variable", 5),
        ("parameter v = 2;", "parameter", 11),
        ("typedef logic v;", "type", 1),
        ("event v;", "event", 7),
    ] {
        let program = format!(
            "package p; int v = 1; endpackage\nimport p::*;\ntask t; int w; w = v; endtask\n{later}\nmodule top; int q = v; endmodule\n"
        );
        let design = resolve(&program);
        one_error(
            &design,
            &[&format!(
                "t.sv:4:{column}: error: `v` is declared after a reference made it locally visible from package `p` by wildcard import: a later declaration of the name in the scope is illegal (the reference is at 3:20)"
            )],
        );
        // The reference binds the import, and a later one the declaration.
        let imported = design.symbols_of(body(&design, "p"))["v"];
        assert_eq!(
            nth_reference(&design, "v", 0),
            Some(Target::Symbol(imported)),
            "{kind}"
        );
        assert_eq!(
            nth_reference(&design, "v", 1),
            Some(Target::Symbol(design.symbols_of(design.unit())["v"]))
        );
    }
    // In a module, a net as a variable, and once for several references.
    for (later, kind) in [("wire v = 1;", "net"), ("int v;", "variable")] {
        let line =
            format!("module m; import p::*; wire a = v, b = v; {later} wire c = v; endmodule");
        let column = if kind == "net" { 48 } else { 47 };
        let design = resolve(&format!("package p; int v = 1; endpackage\n{line}\n"));
        one_error(
            &design,
            &[&format!(
                "t.sv:2:{column}: error: `v` is declared after a reference made it locally visible from package `p` by wildcard import: a later declaration of the name in the scope is illegal (the reference is at 2:33)"
            )],
        );
        // Both references before the declaration bind the import, and the
        // one after it the declaration.
        let imported = design.symbols_of(body(&design, "p"))["v"];
        let local = design.symbols_of(body(&design, "m"))["v"];
        for index in [0, 1] {
            assert_eq!(
                nth_reference(&design, "v", index),
                Some(Target::Symbol(imported)),
                "{kind}"
            );
        }
        assert_eq!(
            nth_reference(&design, "v", 2),
            Some(Target::Symbol(local)),
            "{kind}"
        );
    }
    // A call finds a task or a function declared later in the scope, so no
    // import is made visible (§26.3); a declaration before the reference
    // hides the import; a declaration in a nested scope is another scope's.
    clean(&resolve(concat!(
        "package p; task v(); endtask endpackage\n",
        "module m; import p::*; initial v(); task v(); endtask endmodule\n",
    )));
    clean(&resolve(concat!(
        "package p; int v = 1; endpackage\n",
        "module m; import p::*; int v; wire w = v; endmodule\n",
        "module n; import p::*; initial begin int w = v; int v; int y = v; end endmodule\n",
    )));
    // Another file: the reference names its file.
    let design = Design::resolve(vec![
        SourceFile::systemverilog(
            "a.sv",
            "package p; int v = 1; endpackage import p::*; task t; int w; w = v; endtask\n",
        ),
        SourceFile::systemverilog("b.sv", "int v;\n"),
    ]);
    one_error(&design, &["b.sv:1:5: error: `v` is declared after a reference made it locally visible from package `p` by wildcard import: a later declaration of the name in the scope is illegal (the reference is at a.sv:1:66)"]);
}

#[test]
fn a_wildcard_import_only_participates_after_its_declaration() {
    let design = resolve(concat!(
        "int v = 1; package p; int v = 2; endpackage\n",
        "module top; int w = v; import p::*; int v = 3; endmodule",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "v"),
        Target::Symbol(design.symbols_of(design.unit())["v"])
    );

    // Only the first import is in scope at the reference, even across files.
    let design = Design::resolve(vec![
        SourceFile::systemverilog(
            "a.sv",
            concat!(
                "package a; int v; endpackage package b; int v; endpackage\n",
                "import a::*; int w = v;"
            ),
        ),
        SourceFile::systemverilog("b.sv", "import b::*;"),
    ]);
    clean(&design);
    assert_eq!(
        target(&design, "v"),
        Target::Symbol(design.symbols_of(body(&design, "a"))["v"])
    );

    // A named export may precede its matching import (§26.6).
    let design = resolve(concat!(
        "package p; parameter V = 1; endpackage\n",
        "package q; export p::V; import p::*; endpackage\n",
        "module top; localparam int R = q::V; endmodule",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "q::V"),
        Target::Symbol(design.symbols_of(body(&design, "p"))["V"])
    );
}

#[test]
fn a_wildcard_name_stays_visible_after_a_second_wildcard_import() {
    let packages =
        "package a; parameter V = 1; endpackage\npackage b; parameter V = 2; endpackage\n";
    for first_use in ["localparam W = V;", "initial begin $display(V); end"] {
        let design = resolve(&format!(
            "{packages}module top; import a::*; {first_use} import b::*; localparam X = V; endmodule"
        ));
        clean(&design);
        let imported = Target::Symbol(design.symbols_of(body(&design, "a"))["V"]);
        assert_eq!(nth_reference(&design, "V", 0), Some(imported));
        assert_eq!(nth_reference(&design, "V", 1), Some(imported));
        assert_eq!(
            design.lookup(body(&design, "top"), "V"),
            Some(design.symbols_of(body(&design, "a"))["V"])
        );
    }
    let design = resolve(&format!(
        "{packages}module V; endmodule\n\
         module top; import a::*; V u(); import b::*; localparam X = V; endmodule"
    ));
    one_error(
        &design,
        &["`V` is ambiguous: it is exported by `a` and `b`"],
    );

    let design = resolve(&format!(
        "{packages}module sink(input wire V); endmodule\n\
         module top; import a::*; if (1) begin : g sink u(.*); end\n\
         import b::*; localparam X = V; endmodule"
    ));
    clean(&design);
    let imported = Target::Symbol(design.symbols_of(body(&design, "a"))["V"]);
    assert_eq!(target(&design, ".*"), imported);
    assert_eq!(target(&design, "V"), imported);
}

#[test]
fn a_later_explicit_import_conflicts_with_an_activated_wildcard() {
    let packages =
        "package a; parameter V = 1; endpackage\npackage b; parameter V = 2; endpackage\n";
    let design = resolve(&format!(
        "{packages}module top; import a::*; localparam W = V;\n  import b::V;\n  localparam X = V; endmodule"
    ));
    one_error(
        &design,
        &["t.sv:4:10: error:", "explicit import", "`V`", "package `a`"],
    );
    let from_a = Target::Symbol(design.symbols_of(body(&design, "a"))["V"]);
    assert_eq!(nth_reference(&design, "V", 0), Some(from_a));
    assert_eq!(nth_reference(&design, "V", 1), Some(from_a));

    let design = resolve(&format!(
        "{packages}module top; import a::*; import b::V; localparam W = V; endmodule"
    ));
    clean(&design);
    assert_eq!(
        target(&design, "V"),
        Target::Symbol(design.symbols_of(body(&design, "b"))["V"])
    );
    let design = resolve(&format!(
        "{packages}module top; import a::*; localparam W = V; import a::V; localparam X = V; endmodule"
    ));
    clean(&design);
    let from_a = Target::Symbol(design.symbols_of(body(&design, "a"))["V"]);
    assert_eq!(nth_reference(&design, "V", 0), Some(from_a));
    assert_eq!(nth_reference(&design, "V", 1), Some(from_a));
}

#[test]
fn an_interface_port_type_does_not_activate_an_unrelated_wildcard_import() {
    for header in [
        "module leaf import pk::*; (bus.m p);",
        "module leaf(p); import pk::*; bus.m p;",
        "module leaf import pk::*; (bus p);",
    ] {
        let design = resolve(&format!(
            "interface bus; wire x; modport m(input x); endinterface\n\
             package pk; int bus; endpackage\n\
             {header}\n\
             int bus; wire w = p.x; endmodule\n\
             module top; bus a(); leaf u(a); endmodule"
        ));
        clean(&design);
        assert_eq!(
            target(&design, "p.x"),
            Target::Symbol(design.symbols_of(body(&design, "bus"))["x"])
        );
    }

    let design = resolve(concat!(
        "interface bus; endinterface\n",
        "package pk; typedef logic bus; endpackage\n",
        "module leaf import pk::*; (bus p);\n",
        "typedef bit bus; endmodule",
    ));
    one_error(&design, &["t.sv:4:1:", "locally visible from package `pk`"]);
    assert_eq!(
        target(&design, "bus"),
        Target::Symbol(design.symbols_of(body(&design, "pk"))["bus"])
    );
}

#[test]
fn a_later_module_parameter_conflicts_with_a_wildcard_use() {
    let design = resolve(concat!(
        "package p; parameter int V = 1; endpackage\n",
        "module top; import p::*; localparam int R = V;\n",
        "localparam int V = 2; endmodule",
    ));
    one_error(
        &design,
        &[
            "t.sv:3:16:",
            "locally visible from package `p`",
            "the reference is at 2:45",
        ],
    );
    assert_eq!(
        target(&design, "V"),
        Target::Symbol(design.symbols_of(body(&design, "p"))["V"])
    );
}

#[test]
fn an_inherited_member_does_not_activate_a_wildcard_import() {
    let design = resolve(concat!(
        "class Base; int v; endclass\n",
        "class Derived extends Base; function int f(); return v; endfunction int v; endclass",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "v"),
        Target::Symbol(design.symbols_of(body(&design, "Base"))["v"])
    );
}

#[test]
fn an_unrelated_module_does_not_change_the_wildcard_use_of_a_derived_class() {
    let element = concat!(
        "package a; int v; endpackage\n",
        "package b; int unrelated; endpackage\n",
        "module top;\n",
        "  import a::*;\n",
        "  class Base; int v; endclass\n",
        "  class D extends Base; function int f(); return v; endfunction endclass\n",
        "  int v;\n",
        "endmodule\n",
    );
    let alone = resolve(element);
    clean(&alone);
    let with = resolve(&format!(
        "{element}module unrelated; import a::*; import b::*; endmodule"
    ));
    clean(&with);
    for design in [&alone, &with] {
        let base = design
            .elements()
            .iter()
            .find(|element| element.name == "Base")
            .unwrap()
            .scope;
        assert_eq!(
            target(design, "v"),
            Target::Symbol(design.symbols_of(base)["v"])
        );
    }
}

#[test]
fn a_base_selected_by_an_earlier_import_hides_the_enclosing_wildcard() {
    for (kind, end) in [("module", "endmodule"), ("package", "endpackage")] {
        let design = resolve(&format!(
            "package a; class C; int x; endclass int x; endpackage\n\
             package b; class C; int y; endclass endpackage\n\
             {kind} p; import a::*; C first; import b::*;\n\
             class D extends C; function int get(); return x; endfunction endclass\n\
             int x; D d; int result = d.x; {end}"
        ));
        clean(&design);
        let class = design.symbols_of(body(&design, "a"))["C"];
        let members = design.symbol(class).members.unwrap();
        let inherited = design.symbols_of(members)["x"];
        assert_eq!(target(&design, "x"), Target::Symbol(inherited));
        assert_eq!(target(&design, "d.x"), Target::Member(inherited));
    }
}

#[test]
fn a_named_export_keeps_its_binding_across_a_later_declaration() {
    for (imports, export_site) in [
        ("import a::*; export a::V;", "the reference is at 2:32"),
        ("export a::V; import a::*;", "the reference is at 2:19"),
    ] {
        let design = resolve(&format!(
            "package a; parameter V=1; endpackage\n\
             package p; {imports}\n\
             parameter V=2; endpackage\n\
             module top; localparam R=p::V; endmodule"
        ));
        one_error(
            &design,
            &[
                "t.sv:3:11:",
                "`V` is declared after a reference",
                "package `a`",
                export_site,
            ],
        );
        let imported = design.symbols_of(body(&design, "a"))["V"];
        assert_eq!(target(&design, "p::V"), Target::Symbol(imported));
    }
    // A wildcard export in the same package must publish the same binding,
    // even if a later explicit import of a different symbol is diagnosed.
    let design = resolve(concat!(
        "package a; parameter V=1; endpackage\n",
        "package b; parameter V=2; endpackage\n",
        "package p; import a::*; export a::V; import b::V; export *::*; endpackage\n",
        "module top; localparam R=p::V; endmodule",
    ));
    one_error(&design, &["explicit import of `V` conflicts"]);
    assert_eq!(
        target(&design, "p::V"),
        Target::Symbol(design.symbols_of(body(&design, "a"))["V"])
    );

    // A local declaration already in scope prevents the export from importing V.
    let design = resolve(concat!(
        "package a; parameter V=1; endpackage\n",
        "package p; import a::*; parameter V=2; export a::V; endpackage\n",
        "module top; localparam R=p::V; endmodule",
    ));
    one_error(&design, &["cannot export `a::V`"]);
    assert_eq!(
        target(&design, "p::V"),
        Target::Symbol(design.symbols_of(body(&design, "p"))["V"])
    );
}

#[test]
fn a_later_class_declaration_conflicts_with_an_activated_wildcard_class() {
    let module = concat!(
        "package a; class C; int x; endclass endpackage\n",
        "module top;\n",
        "  import a::*;\n",
        "  C obj;\n",
        "  class C; int y; endclass\n",
        "  int z = obj.x;\n",
        "endmodule",
    );
    one_error(
        &resolve(module),
        &[
            "t.sv:5:3:",
            "locally visible from package `a`",
            "the reference is at 4:3",
        ],
    );
    let package = concat!(
        "package a; class C; int x; endclass endpackage\n",
        "package p;\n",
        "  import a::*;\n",
        "  C obj;\n",
        "  class C; int y; endclass\n",
        "endpackage",
    );
    one_error(
        &resolve(package),
        &[
            "t.sv:5:3:",
            "locally visible from package `a`",
            "the reference is at 4:3",
        ],
    );
}

#[test]
fn an_interface_port_dimension_is_classified_by_the_name_it_resolves_to() {
    let program = |declarations: &str, header: &str, body: &str| {
        format!(
            "interface bus; endinterface\n\
             {declarations}\n\
             module leaf{header}; {body} endmodule\n\
             module top; bus q[3](); leaf u(.p(q)); endmodule"
        )
    };
    // A typedef of a package and a type parameter are index types.
    one_error_at(
        &program(
            "package pk; typedef int index_t; endpackage",
            "(bus p[pk::index_t])",
            "",
        ),
        3,
        "[pk::index_t]",
        &["associative array dimension `[pk::index_t]`".to_owned()],
    );
    one_error_at(
        &program("", " #(parameter type T = int) (bus p[T])", ""),
        3,
        "[T]",
        &["associative array dimension `[T]`".to_owned()],
    );
    // A class can resolve to either its symbol or its package-qualified scope.
    for (declaration, index) in [
        ("class key_t; endclass", "key_t"),
        ("package pk; class key_t; endclass endpackage", "pk::key_t"),
    ] {
        let dimension = format!("[{index}]");
        one_error_at(
            &program(declaration, &format!("(bus p{dimension})"), ""),
            3,
            &dimension,
            &[format!("associative array dimension `{dimension}`")],
        );
    }
    // A parameter of a package, or a unit parameter that a later import of
    // a typedef of the same name does not hide, is a size.
    let unit = "package pk; typedef int N; endpackage\nparameter N = 3;";
    clean(&resolve(&program(unit, "(bus p[N])", "import pk::*;")));
    clean(&resolve(&program(unit, "(bus p[N])", "import pk::N;")));
    clean(&resolve(&program(
        "package pk; parameter M = 3; endpackage",
        "(bus p[pk::M])",
        "",
    )));
}

// ---- hierarchical names (§25.3, §25.4)

#[test]
fn a_hierarchical_name_reads_downward_through_an_instance() {
    let design = resolve(
        "module m; parameter P = 1; integer q; endmodule module top; m u(); initial $display(u.P, u.q, u.r); endmodule",
    );
    one_error(&design, &["`r` is not declared in `u` (u.r)"]);
    assert!(matches!(target(&design, "u.P"), Target::Symbol(_)));
    let (_, child) = top_and_child(&design);
    assert_eq!(reference(&design, "u.P").instance, Some(child));
}

#[test]
fn the_first_name_is_searched_upward_through_the_enclosing_instances() {
    let design = resolve(
        "module top; wire [3:0] w; child c(); endmodule module child; wire z; assign z = top.w[1]; endmodule",
    );
    clean(&design);
    let design = resolve(
        "module top; integer x; child c(); endmodule module child; initial $display($root.top.x); endmodule",
    );
    clean(&design);
    assert_eq!(
        reference(&design, "$root.top.x").instance,
        Some(top_and_child(&design).0)
    );
}

#[test]
fn a_module_finds_itself_and_its_siblings_under_root() {
    let design = resolve(
        "module top; integer x; initial $display(top.x, $root.top.x); endmodule module other; wire y; initial $display(other.y); endmodule",
    );
    clean(&design);
}

#[test]
fn a_name_no_enclosing_instance_declares_is_reported_once() {
    let design = resolve("module m; wire z; assign z = top.w[1]; endmodule");
    one_error(
        &design,
        &["`top` is not declared: no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance (top.w[1])"],
    );
}

#[test]
fn a_name_of_an_enclosing_module_is_not_reachable_by_its_simple_name() {
    let design = resolve(
        "module top; integer x; child c(); endmodule module child; initial $display(x); endmodule",
    );
    one_error(&design, &["`x` is not declared"]);
}

// ---- upward name referencing through every instance (§23.8)

/// An element instantiated under each of two parents under `top`, where
/// each parent declares what the upward name `l.q` finds.
fn two_parents(p1: &str, p2: &str) -> String {
    format!(
        "module top; p1 a(); p2 b(); endmodule module p1; {p1} child c(); endmodule \
         module p2; {p2} child c(); endmodule module child; wire z; assign z = l.q; endmodule"
    )
}

fn check_upward_field(design: &Design, path: &str, good: &str, bad: &str) {
    let sites = &reference(design, path).sites;
    assert_eq!(sites.len(), 2);
    for (reader, target) in [(good, Some(field(design, "a"))), (bad, None)] {
        let expected = Site {
            instance: instance_at(design, reader),
            target,
            descended: None,
        };
        assert!(sites.contains(&expected), "{reader}: {sites:?}");
    }
}

#[test]
fn an_upward_value_uses_the_type_of_each_enclosing_instance() {
    let design = resolve(concat!(
        "typedef struct packed {int a;} s_t;\n",
        "module mid #(type T = int); T x; leaf l(); endmodule\n",
        "module leaf; int y = x.a; endmodule\n",
        "module top; mid bad(); mid #(s_t) good(); endmodule\n",
    ));
    one_error(
        &design,
        &["`x` is a variable and has no member `a` (x.a in the instance `top.bad.l`)"],
    );
    check_upward_field(&design, "x.a", "top.good.l", "top.bad.l");
}

#[test]
fn an_upward_value_uses_the_type_forwarded_to_the_declaring_instance() {
    let design = resolve(concat!(
        "typedef struct packed {int a;} s_t;\n",
        "module mid #(type T = int); leaf #(T) l(); endmodule\n",
        "module leaf #(type T = int); T v; relay r(); endmodule\n",
        "module relay; reader u(); endmodule\n",
        "module reader; int y = v.a; endmodule\n",
        "module top; mid #(s_t) good(); mid bad(); endmodule\n",
    ));
    one_error(
        &design,
        &["`v` is a variable and has no member `a` (v.a in the instance `top.bad.l.r.u`)"],
    );
    check_upward_field(&design, "v.a", "top.good.l.r.u", "top.bad.l.r.u");
}

#[test]
fn an_upward_name_is_searched_through_every_instance_of_its_element() {
    let design = resolve("module leaf; wire q; endmodule module p1; leaf l(); child c(); endmodule module p2; leaf l(); child c(); endmodule module top; p1 a(); p2 b(); endmodule module child; wire z; assign z = l.q; endmodule");
    clean(&design);
    let reference = reference(&design, "l.q");
    let (first, second) = (&reference.sites[0], &reference.sites[1]);
    assert_eq!(reference.sites.len(), 2);
    assert_eq!(first.instance, instance_at(&design, "top.a.c"));
    assert_eq!(second.instance, instance_at(&design, "top.b.c"));
    let q = Some(Target::Symbol(
        *design.symbols_of(body(&design, "leaf")).get("q").unwrap(),
    ));
    assert_eq!((first.target, second.target), (q, q));
    assert_eq!(first.descended, Some(instance_at(&design, "top.a.l")));
    assert_eq!(second.descended, Some(instance_at(&design, "top.b.l")));
    assert_eq!(
        (reference.target, reference.instance),
        (first.target, first.descended)
    );
}

#[test]
fn an_upward_name_may_denote_a_different_declaration_in_each_instance() {
    let design = resolve(&format!(
        "{} {}",
        "module leaf; wire q; endmodule module leaf2; wire q; endmodule",
        two_parents("leaf l();", "leaf2 l();")
    ));
    clean(&design);
    let reference = reference(&design, "l.q");
    let q_of = |name: &str| {
        Some(Target::Symbol(
            *design.symbols_of(body(&design, name)).get("q").unwrap(),
        ))
    };
    let (first, second) = (&reference.sites[0], &reference.sites[1]);
    assert_eq!(first.instance, instance_at(&design, "top.a.c"));
    assert_eq!(first.target, q_of("leaf"));
    assert_eq!(second.instance, instance_at(&design, "top.b.c"));
    assert_eq!(second.target, q_of("leaf2"));
    assert_eq!(
        (reference.target, reference.instance),
        (first.target, first.descended)
    );
}

#[test]
fn an_upward_name_that_does_not_resolve_in_one_instance_is_reported_there() {
    let design = resolve(&format!(
        "{} {}",
        "module leaf; wire q; endmodule",
        two_parents("leaf l();", "wire l;")
    ));
    one_error(
        &design,
        &["`l` is a net and has no member `q` (l.q in the instance `top.b.c`)"],
    );
    let reference = reference(&design, "l.q");
    assert!(reference.sites[0].target.is_some());
    assert_eq!(reference.sites[1].instance, instance_at(&design, "top.b.c"));
    assert_eq!(
        (reference.sites[1].target, reference.sites[1].descended),
        (None, None)
    );
}

#[test]
fn an_upward_name_one_instance_cannot_find_is_reported_as_missing_from_that_instance() {
    let design = resolve(&format!(
        "{} {}",
        "module leaf; wire q; endmodule",
        two_parents("leaf l();", "")
    ));
    one_error(&design, &["`l` is not declared in the instance `top.b.c`: no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance (l.q)"]);
    assert_eq!(reference(&design, "l.q").sites.len(), 2);
}

#[test]
fn an_upward_name_missing_from_several_instances_names_each() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module p1; leaf l(); child c(); endmodule module p2; child c(); endmodule module p3; child c(); endmodule ",
        "module top; p1 a(); p2 b(); p3 d(); endmodule ",
        "module child; wire z; assign z = l.q; endmodule",
    ));
    one_error(
        &design,
        &["`l` is not declared in the instances `top.b.c` and `top.d.c`: "],
    );
}

#[test]
fn an_upward_name_is_reported_once_for_each_way_it_fails() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module p1; leaf l(); child c(); endmodule module p2; wire l; child c(); endmodule module p3; child c(); endmodule ",
        "module top; p1 a(); p2 b(); p3 d(); endmodule ",
        "module child; wire z; assign z = l.q; endmodule",
    ));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 2, "{}", rendered.join("\n"));
    assert!(
        rendered.iter().any(|line| line
            .contains("`l` is a net and has no member `q` (l.q in the instance `top.b.c`)")),
        "{}",
        rendered.join("\n")
    );
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("`l` is not declared in the instance `top.d.c`: ")),
        "{}",
        rendered.join("\n")
    );
}

#[test]
fn an_upward_name_no_instance_finds_is_reported_once() {
    let design = resolve(concat!(
        "module p1; child c(); endmodule module p2; child c(); endmodule ",
        "module top; p1 a(); p2 b(); endmodule ",
        "module child; wire z; assign z = nowhere.q; endmodule",
    ));
    one_error(&design, &["`nowhere` is not declared: no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance (nowhere.q)"]);
    let reference = reference(&design, "nowhere.q");
    assert_eq!(reference.sites.len(), 2);
    assert!(reference.sites.iter().all(|site| site.target.is_none()));
}

#[test]
fn every_instance_of_an_element_is_a_site_wherever_it_is_instantiated() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule module mid; child c(); endmodule ",
        "module top; leaf l(); mid m1(); mid m2(); endmodule ",
        "module child; wire z; assign z = l.q; endmodule",
    ));
    clean(&design);
    assert_eq!(
        reference(&design, "l.q")
            .sites
            .iter()
            .map(|site| site.instance)
            .collect::<Vec<_>>(),
        [
            instance_at(&design, "top.m1.c"),
            instance_at(&design, "top.m2.c")
        ],
        "two levels down"
    );
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module top; leaf l(); if (1) begin : g1 child c(); end if (1) begin : g2 child c(); end endmodule ",
        "module child; wire z; assign z = l.q; endmodule",
    ));
    clean(&design);
    let sites: Vec<_> = reference(&design, "l.q").sites.iter().collect();
    assert_eq!(sites.len(), 2, "inside generate blocks");
    let scopes: Vec<_> = sites
        .iter()
        .map(|site| design.instance(site.instance).scope)
        .collect();
    let named = |name: &str| {
        design
            .scopes()
            .iter()
            .position(|scope| scope.name.as_deref() == Some(name))
            .unwrap()
    };
    assert_eq!(scopes, [named("g1"), named("g2")]);
}

#[test]
fn a_lexically_found_first_name_has_no_sites_and_an_array_is_one_site() {
    let design = resolve("module leaf; wire q; endmodule module top; leaf u(); leaf v(); wire z; assign z = v.q; endmodule");
    clean(&design);
    let found = reference(&design, "v.q");
    assert!(found.sites.is_empty());
    assert_eq!(found.instance, Some(instance_at(&design, "top.v")));
    let design = resolve("module leaf; wire q; endmodule module top; leaf l(); child c[1:0](); endmodule module child; wire z; assign z = l.q; endmodule");
    clean(&design);
    assert_eq!(
        reference(&design, "l.q").sites.len(),
        1,
        "an instance array is one instance"
    );
}

#[test]
fn an_element_instantiated_once_is_searched_through_that_instance() {
    let design = resolve("module m; wire z; assign z = top.w[1]; endmodule");
    one_error(&design, &["`top` is not declared"]);
    assert_eq!(
        reference(&design, "top.w[1]").sites,
        [Site {
            instance: instance_at(&design, "m"),
            target: None,
            descended: None,
        }]
    );
}

#[test]
fn an_upward_search_before_the_instance_tree_is_built_starts_from_root() {
    // The names of a package are resolved before any instance exists.
    let design = resolve("package p; function automatic int f; return top.x; endfunction endpackage module top; int x; int y = p::f(); endmodule");
    one_error(&design, &["`top` is not declared"]);
    assert_eq!(
        reference(&design, "top.x").sites,
        [Site {
            instance: ROOT,
            target: None,
            descended: None,
        }]
    );
}

#[test]
fn a_downward_name_is_searched_in_the_scope_it_reaches_only() {
    let design = resolve(
        "module m; int y = 7; initial $display(top.m.y); endmodule module top; m u(); endmodule",
    );
    one_error(&design, &["`m` is not declared in `top` (top.m.y)"]);
}

#[test]
fn an_instance_array_is_indexed_and_a_scalar_instance_is_not() {
    let design = resolve(
        "module child; wire z; endmodule module top; child u[1:0](); child s(); wire y = u[1].z; endmodule",
    );
    clean(&design);
    assert!(reference(&design, "u[1].z").instance.is_some());
    let design = resolve(
        "module child; wire z; endmodule module top; child u(); wire y = u[1].z; endmodule",
    );
    one_error(
        &design,
        &["`u` is not an array and cannot be indexed (u[1].z)"],
    );
}

#[test]
fn a_loop_generate_block_is_named_with_its_index() {
    let design = resolve(
        "module top; genvar i; for (i = 0; i < 2; i++) begin : b wire x; end initial $display(b[1].x); endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "b[1].x"), Target::Symbol(_)));
    let design = resolve(
        "module top; for (genvar i = 0; i < 2; i++) begin : b if (1) begin : c wire x; end end initial $display(b[0].c.x); endmodule",
    );
    clean(&design);
}

#[test]
fn a_generate_block_without_iterations_cannot_be_indexed() {
    let design =
        resolve("module top; if (1) begin : c wire x; end initial $display(c[0].x); endmodule");
    one_error(
        &design,
        &["`c` is not a loop generate block and cannot be indexed (c[0].x)"],
    );
}

// "The expression shall evaluate to one of the legal index values of the
// array" (IEEE 1800 §23.6): an instance select of an instance array or of a
// loop generate block that selects nothing is reported at the index.

#[test]
fn an_instance_select_out_of_range_is_reported_at_the_index() {
    one_error_at(
        "module child; wire z; endmodule\nmodule top; child u[1:0](); wire y = u[2].z; endmodule",
        2,
        "[2]",
        &[selects_nothing(
            "2",
            "instance array `u`",
            "its elements are indexed from 0 to 1",
            "u[2].z",
        )],
    );
    // A size counts from zero and a range from either bound. Of several
    // indices, the first that selects nothing is reported, and only it.
    let design = resolve(concat!(
        "module child; wire z; endmodule\n",
        "module top; child u[2](); child c[0:2](); child g[1:0][2:0]();\n",
        "wire a = u[1].z; wire b = c[2].z; wire d = g[1][2].z;\n",
        "wire e = u[2].z; wire f = u[-1].z; wire h = c[3].z; wire i = c[-1].z;\n",
        "wire j = g[2][0].z; wire k = g[1][3].z; endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 6, "{}", design.render());
    for (path, array, range) in [
        ("u[2].z", "u", "from 0 to 1"),
        ("u[-1].z", "u", "from 0 to 1"),
        ("c[3].z", "c", "from 0 to 2"),
        ("c[-1].z", "c", "from 0 to 2"),
        ("g[2][0].z", "g", "from 0 to 1"),
        ("g[1][3].z", "g", "from 0 to 2"),
    ] {
        assert!(
            messages.iter().any(|message| {
                message.ends_with(&format!("({path})"))
                    && message.contains(&format!(
                        "of instance array `{array}` is out of range: its elements are indexed {range}"
                    ))
            }),
            "{path}: {messages:?}"
        );
        assert_eq!(reference(&design, path).target, None, "{path}");
    }
    for path in ["u[1].z", "c[2].z", "g[1][2].z"] {
        assert!(matches!(target(&design, path), Target::Symbol(_)), "{path}");
    }
}

#[test]
fn an_instance_select_is_compared_wherever_the_hierarchy_is_entered() {
    // An interface instance array is an array of instances too.
    one_error(
        &resolve(
            "interface bus; wire x; endinterface module top; bus a[1:0](); wire y = a[3].x; endmodule",
        ),
        &[selects_nothing("3", "instance array `a`", "its elements are indexed from 0 to 1", "a[3].x").as_str()],
    );
    // The index is read where the hierarchical name is written, so it is
    // compared in each instance that reads it: through an instance above,
    // from `$root`, and from a sub-instance.
    let design = resolve(concat!(
        "module child; wire z; endmodule module sub; wire y = top.u[2].z; endmodule\n",
        "module top; child u[1:0](); sub s(); wire y = u[2].z; wire w = $root.top.u[2].z;\n",
        "initial begin : blk $display(u[2].z); end endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 4, "{}", design.render());
    for (path, count) in [("top.u[2].z", 1), ("u[2].z", 2), ("$root.top.u[2].z", 1)] {
        let expected = selects_nothing(
            "2",
            "instance array `u`",
            "its elements are indexed from 0 to 1",
            path,
        );
        assert_eq!(
            messages
                .iter()
                .filter(|message| message.ends_with(&expected))
                .count(),
            count,
            "{path}: {messages:?}"
        );
    }
    // The array may be the last name of a hierarchical reference, as the
    // actual of an interface port is: the index selects an element there
    // too. A range on an array port selects a subarray and is not an
    // instance select.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface module leaf(bus ib); wire w = ib.x; endmodule\n",
            "module top; bus a[1:0](); leaf u(.ib(a[2])); endmodule",
        )),
        &[selects_nothing(
            "2",
            "instance array `a`",
            "its elements are indexed from 0 to 1",
            "a[2]",
        )
        .as_str()],
    );
    one_error(
        &resolve("module child; wire z; endmodule module top; child u[1:0](); initial $display(u[2]); endmodule"),
        &[selects_nothing("2", "instance array `u`", "its elements are indexed from 0 to 1", "u[2]").as_str()],
    );
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus ib, bus p[2]); wire w = ib.x + p[0].x; endmodule\n",
        "module top; bus a[2](); leaf u(.ib(a[1]), .p(a[0:1])); endmodule",
    )));
}

/// An instance select whose index is an index of a string is compared as
/// the plan reads a constant (IEEE 1800-2017 §6.16, Table 6-9; §23.6):
/// through the typing layer's evaluator over the scope of the plan, which
/// keeps no reading of the index of its own.
#[test]
fn an_instance_select_indexed_by_an_index_of_a_string_is_compared() {
    let program = |index: &str| {
        format!(
            "module child; wire z; endmodule module top; localparam string S = \"ab\"; \
             child u[1:0](); wire y = u[{index}].z; endmodule"
        )
    };
    // `S[1]` is 98: an index of 1 selects an element, and one of 98 none.
    clean(&resolve(&program("S[1] - 97")));
    one_error(
        &resolve(&program("S[1]")),
        &[selects_nothing(
            "98",
            "instance array `u`",
            "its elements are indexed from 0 to 1",
            "u[S[1]].z",
        )
        .as_str()],
    );
}

#[test]
fn an_instance_select_is_compared_in_each_instance() {
    // A parameter gives the index in one instance a value the array has
    // no element at, and another instance the index of its last element.
    let design = resolve(concat!(
        "module child; wire z; endmodule\n",
        "module mid #(parameter N = 1); child u[1:0](); wire y = u[N].z; endmodule\n",
        "module top; mid #(.N(1)) m1(); mid #(.N(2)) m2(); endmodule",
    ));
    one_error(
        &design,
        &[selects_nothing(
            "2",
            "instance array `u`",
            "its elements are indexed from 0 to 1",
            "u[N].z in the instance `top.m2`",
        )
        .as_str()],
    );
    // The size of the array is read in its own instance as well.
    let design = resolve(concat!(
        "module child; wire z; endmodule\n",
        "module mid #(parameter W = 2); child u[W-1:0](); wire y = u[1].z; endmodule\n",
        "module top; mid #(.W(2)) m1(); mid #(.W(1)) m2(); endmodule",
    ));
    one_error(
        &design,
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "u[1].z in the instance `top.m2`",
        )
        .as_str()],
    );
    // No instance is named when every one fails.
    let design = resolve(concat!(
        "module child; wire z; endmodule\n",
        "module mid #(parameter W = 1); child u[W-1:0](); wire y = u[1].z; endmodule\n",
        "module top; mid #(.W(1)) m1(); mid #(.W(1)) m2(); endmodule",
    ));
    one_error(
        &design,
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "u[1].z",
        )
        .as_str()],
    );
}

#[test]
fn an_instance_select_inside_a_generate_loop_is_compared_in_each_iteration() {
    // The genvar gives the index another value in each iteration; the
    // first iteration whose index selects nothing is named.
    let design = resolve(concat!(
        "module child; wire z; endmodule\n",
        "module top; child u[1:0](); child v[3:0]();\n",
        "for (genvar i = 0; i < 2; i++) begin : g wire y = u[i].z; wire w = u[i+2].z; end\n",
        "for (genvar i = 0; i < 3; i++) begin : h wire y = v[i+2].z; end\n",
        "endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 2, "{}", design.render());
    for (path, array, index, range, block) in [
        ("u[i+2].z", "u", 2, "from 0 to 1", "top.g[0]"),
        ("v[i+2].z", "v", 4, "from 0 to 3", "top.h[2]"),
    ] {
        assert!(
            messages.iter().any(|message| {
                message.ends_with(&format!("({path} in the generate block `{block}`)"))
                    && message.contains(&format!(
                        "index {index} of instance array `{array}` is out of range: its elements are indexed {range}"
                    ))
            }),
            "{path}: {messages:?}"
        );
    }
    assert!(matches!(target(&design, "u[i].z"), Target::Symbol(_)));
}

#[test]
fn an_instance_array_declared_in_a_generate_loop_is_compared_with_its_own_sizes() {
    // The bounds of the array take the genvar, so each iteration declares
    // an array of another size; a reference in that iteration is compared
    // with the array that iteration declares.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module top; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); wire y = u[i].z; end endmodule",
        )),
        &[selects_nothing("1", "instance array `u`", "its elements are indexed 0", "u[i].z in the generate block `top.g[1]`").as_str()],
    );
    // An array of one size in every iteration is compared from outside too.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module top; for (genvar i = 0; i < 2; i++) begin : g child u[1:0](); end\n",
            "wire y = g[1].u[0].z; wire w = g[0].u[2].z; endmodule",
        )),
        &[selects_nothing(
            "2",
            "instance array `u`",
            "its elements are indexed from 0 to 1",
            "g[0].u[2].z",
        )
        .as_str()],
    );
}

#[test]
fn an_index_of_a_loop_generate_block_out_of_range_is_reported_at_the_index() {
    // "The index values in this array are the values assumed by the genvar
    // during elaboration" (§27.4), which need not be contiguous.
    one_error_at(
        "module top; for (genvar i = 0; i < 2; i++) begin : b wire x; end\ninitial $display(b[1].x, b[0].x, b[5].x); endmodule",
        2,
        "[5]",
        &[selects_nothing("5", "loop generate block `b`", "its blocks are indexed from 0 to 1", "b[5].x")],
    );
    one_error(
        &resolve(
            "module top; for (genvar i = 1; i < 6; i = i + 2) begin : b wire x; end initial $display(b[4].x, b[3].x); endmodule",
        ),
        &[selects_nothing("4", "loop generate block `b`", "its blocks are indexed 1, 3, 5", "b[4].x").as_str()],
    );
    one_error(
        &resolve(
            "module top; for (genvar i = 2; i > 0; i = i - 1) begin : b wire x; end initial $display(b[0].x, b[2].x); endmodule",
        ),
        &[selects_nothing("0", "loop generate block `b`", "its blocks are indexed from 1 to 2", "b[0].x").as_str()],
    );
    // The array is declared even when the loop ran no iteration (§27.4).
    one_error(
        &resolve(
            "module top; for (genvar i = 0; i < 0; i++) begin : b wire x; end initial $display(b[0].x); endmodule",
        ),
        &[selects_nothing("0", "loop generate block `b`", "the loop ran no iteration", "b[0].x").as_str()],
    );
}

/// The index of a hierarchical name is a constant expression that a
/// finished plan reads, and a select of a parameter in it is read there by
/// the typing layer's evaluator as everywhere else (#515): `b[V[3:0]]` of
/// `localparam [7:0] V = 8'hA5` names `b[5]`, which selects nothing, and a
/// bit select of a parameter names a block of the array.
#[test]
fn an_index_of_a_loop_generate_block_is_read_through_a_select_of_a_parameter() {
    one_error_at(
        "module top; localparam [7:0] V = 8'hA5, N = 2; for (genvar i = 0; i < 2; i++) begin : b wire x; end\n\
         initial $display(b[V[1]].x, b[N[2] * V[1]].x, b[V[3:0]].x); endmodule",
        2,
        "[V[3:0]].x",
        &[selects_nothing("5", "loop generate block `b`", "its blocks are indexed from 0 to 1", "b[V[3:0]].x")],
    );
}

#[test]
fn an_index_of_a_loop_generate_block_is_compared_through_another_instance() {
    // The index is read in the caller, and the bounds come from the
    // instance the path reaches (§23.6, §27.4).
    for prefix in ["", "top.", "$root.top."] {
        let path = format!("{prefix}short_loop.b[N].x");
        let program = format!(
            "module mid #(parameter N = 2); for (genvar i = 0; i < N; i++) begin : b wire x; end endmodule\n\
             module top; localparam N = 1; mid long_loop(); mid #(.N(1)) short_loop();\n\
             wire a = {prefix}long_loop.b[N].x; wire y = {path}; endmodule"
        );
        one_error_at(
            &program,
            3,
            "[N].x; endmodule",
            &[selects_nothing(
                "1",
                "loop generate block `b`",
                "its blocks are indexed 0",
                &path,
            )],
        );
    }
}

#[test]
fn an_index_of_a_loop_generate_block_is_compared_in_each_instance_and_iteration() {
    let design = resolve(concat!(
        "module mid #(parameter N = 2); for (genvar i = 0; i < N; i++) begin : b wire x; end\n",
        "initial $display(b[1].x); endmodule\n",
        "module top; mid #(.N(2)) m1(); mid #(.N(1)) m2(); endmodule",
    ));
    one_error(
        &design,
        &[selects_nothing(
            "1",
            "loop generate block `b`",
            "its blocks are indexed 0",
            "b[1].x in the instance `top.m2`",
        )
        .as_str()],
    );
    // An inner loop runs another number of iterations in each iteration of
    // the outer one; a reference in that iteration is compared with its own.
    one_error(
        &resolve(concat!(
            "module top;\n",
            "for (genvar i = 0; i < 2; i++) begin : g\n",
            "  for (genvar j = 0; j < i + 1; j++) begin : h wire x; end\n",
            "  wire y = h[1].x; end\n",
            "endmodule",
        )),
        &[selects_nothing(
            "1",
            "loop generate block `h`",
            "its blocks are indexed 0",
            "h[1].x in the generate block `top.g[0]`",
        )
        .as_str()],
    );
}

#[test]
fn an_index_the_elaboration_plan_cannot_read_is_not_compared() {
    // The value of an index and the extent of what it selects come from
    // the elaboration plan, which reads the parameters of an instance and
    // not those of a package.
    clean(&resolve(concat!(
        "package pkg; parameter N = 2, I = 1; endpackage\n",
        "module top; import pkg::*; child u[N-1:0](); wire y = u[I].z; wire w = u[5].z; endmodule\n",
        "module child; wire z; endmodule",
    )));
    // An index that is not a constant expression gives the plan no value
    // either; the references refuse it, and no rule here reports it.
    clean(&resolve(
        "module child; wire z; endmodule module top; child u[1:0](); int r; wire y = u[r].z; endmodule",
    ));
}

#[test]
fn an_index_is_compared_with_the_declaration_its_own_instance_reaches() {
    // Each instance of `mid` selects the last element of its own array.
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus b); wire z = b.x; endmodule\n",
        "module mid #(parameter N=1); bus a[N-1:0](); leaf v(.b(a[N-1])); endmodule\n",
        "module top; mid #(.N(1)) m1(); mid #(.N(2)) m2(); endmodule",
    )));
}

#[test]
fn an_index_reads_the_name_a_named_block_declares() {
    // The local parameter of the block supplies the legal index 1.
    clean(&resolve(concat!(
        "module child; wire z; endmodule\n",
        "module top; localparam N = 2; child u[1:0]();\n",
        "initial begin : blk localparam N = 1; $display(u[N].z); end endmodule",
    )));
}

#[test]
fn an_explicit_generate_index_is_not_read_in_the_iteration_that_holds_the_name() {
    // `top.g[2].u[1]` exists whichever iteration the name is written in.
    clean(&resolve(concat!(
        "module child; wire z; endmodule\n",
        "module top; for (genvar i = 1; i <= 2; i++) begin : g child u[i-1:0](); ",
        "wire y = top.g[2].u[1].z; end endmodule",
    )));
}

// "The expression shall evaluate to one of the legal index values of the
// array" (IEEE 1800 §23.6). An index of a loop generate block names one of
// its iterations (§27.4), and what the path reads after it is what that
// iteration declares: an array the loop repeats with another extent in each
// iteration is the one the selected iteration declares, wherever the name is
// written.

#[test]
fn an_instance_array_in_a_loop_is_compared_in_the_iteration_the_path_selects() {
    // From outside the loop.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module top; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end\n",
            "wire y = g[2].u[1].z; wire w = g[1].u[1].z; endmodule",
        )),
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "g[1].u[1].z",
        )
        .as_str()],
    );
    // From inside the loop: the array is that of the iteration the path
    // selects, not of the one the name is written in.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module top; for (genvar i = 1; i <= 2; i++) begin : g child u[i-1:0]();\n",
            "  wire y = top.g[2].u[1].z; wire w = top.g[1].u[1].z; end\n",
            "endmodule",
        )),
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "top.g[1].u[1].z in the generate block `top.g[1]`",
        )
        .as_str()],
    );
    // The array is the last name of the path.
    one_error_at(
        concat!(
            "module child; wire z; endmodule\n",
            "module top; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end\n",
            "initial $display(g[1].u[1], g[2].u[1]); endmodule",
        ),
        3,
        "[1],",
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "g[1].u[1]",
        )],
    );
    // The name is written in another loop.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module top; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end\n",
            "for (genvar k = 1; k < 3; k++) begin : h wire y = g[k].u[1].z; end endmodule",
        )),
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "g[k].u[1].z in the generate block `top.h[1]`",
        )
        .as_str()],
    );
    // Through another instance, and with a bound of the loop a parameter
    // the instance overrides.
    for (mid, top, path) in [
        (
            "module mid; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end endmodule\n",
            "module top; mid m(); wire y = m.g[2].u[1].z; wire w = m.g[1].u[1].z; endmodule",
            "m.g[1].u[1].z",
        ),
        (
            "module mid #(parameter N = 2); for (genvar i = 1; i <= N; i++) begin : g child u[i-1:0](); end endmodule\n",
            "module top; mid #(.N(3)) m(); wire y = m.g[3].u[2].z; wire w = m.g[1].u[1].z; endmodule",
            "m.g[1].u[1].z",
        ),
        (
            "module sub; wire y = top.g[2].u[1].z; wire w = top.g[1].u[1].z; endmodule\n",
            "module top; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end sub s(); endmodule",
            "top.g[1].u[1].z",
        ),
    ] {
        one_error(
            &resolve(&format!(
                "module child; wire z; endmodule\n{mid}{top}"
            )),
            &[selects_nothing("1", "instance array `u`", "its elements are indexed 0", path).as_str()],
        );
    }
    // An array of interface instances, declared in the loop.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module top; for (genvar i = 1; i < 3; i++) begin : g bus u[i-1:0](); end\n",
            "wire y = g[2].u[1].x; wire w = g[1].u[1].x; endmodule",
        )),
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "g[1].u[1].x",
        )
        .as_str()],
    );
    // An instance in the loop takes a parameter from the iteration, which
    // gives the array its element declares its extent.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module holder #(parameter N = 1); child u[N-1:0](); endmodule\n",
            "module top; for (genvar i = 1; i <= 2; i++) begin : g holder #(.N(i)) m(); end\n",
            "wire y = g[2].m.u[1].z; wire w = g[1].m.u[1].z; endmodule",
        )),
        &[selects_nothing(
            "1",
            "instance array `u`",
            "its elements are indexed 0",
            "g[1].m.u[1].z",
        )
        .as_str()],
    );
    // The path selects an iteration of a loop inside an iteration of
    // another, through the instance the outer loop repeats.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module mid; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end endmodule\n",
            "module top; for (genvar j = 0; j < 2; j++) begin : t mid m(); end\n",
            "wire y = t[1].m.g[2].u[1].z; wire w = t[1].m.g[1].u[1].z; endmodule",
        )),
        &[selects_nothing("1", "instance array `u`", "its elements are indexed 0", "t[1].m.g[1].u[1].z").as_str()],
    );
    // The loop stands in a conditional generate block.
    one_error(
        &resolve(concat!(
            "module child; wire z; endmodule\n",
            "module top; if (1) begin : c for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end end\n",
            "wire y = c.g[2].u[1].z; wire w = c.g[1].u[1].z; endmodule",
        )),
        &[selects_nothing("1", "instance array `u`", "its elements are indexed 0", "c.g[1].u[1].z").as_str()],
    );
    // The block-local N selects iteration 2, whose array has element 1.
    clean(&resolve(concat!(
        "module child; wire z; endmodule\n",
        "module top; localparam N = 1; for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end\n",
        "initial begin : blk localparam N = 2; $display(g[N].u[1].z); end endmodule",
    )));
}

#[test]
fn a_loop_block_in_a_loop_is_compared_in_the_iteration_the_path_selects() {
    // The inner loop runs another number of iterations in each iteration of
    // the outer one; the path selects one of each.
    one_error(
        &resolve(concat!(
            "module top;\n",
            "for (genvar i = 0; i < 2; i++) begin : g\n",
            "  for (genvar j = 0; j < i + 1; j++) begin : h wire x; end end\n",
            "wire y = g[0].h[1].x; wire w = g[1].h[0].x; endmodule",
        )),
        &[selects_nothing(
            "1",
            "loop generate block `h`",
            "its blocks are indexed 0",
            "g[0].h[1].x",
        )
        .as_str()],
    );
    // The path selects an iteration of the outer loop from inside the loop:
    // `g[0]` ran `h` once, whichever iteration the name is written in.
    one_error(
        &resolve(concat!(
            "module top;\n",
            "for (genvar i = 0; i < 2; i++) begin : g\n",
            "  for (genvar j = 0; j < i + 1; j++) begin : h wire x; end\n",
            "  wire y = top.g[0].h[1].x; wire w = top.g[1].h[1].x; end\n",
            "endmodule",
        )),
        &[selects_nothing(
            "1",
            "loop generate block `h`",
            "its blocks are indexed 0",
            "top.g[0].h[1].x in the generate block `top.g[0]`",
        )
        .as_str()],
    );
}

#[test]
fn an_interface_port_array_is_compared_in_the_iteration_the_path_selects() {
    // The extent of the port array is a parameter of the instantiated
    // element, which the iteration's instantiation overrides.
    let program = |path: &str| {
        format!(
            concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter W = 1) (interface p[W]); endmodule\n",
                "module top; bus a[2]();\n",
                "  for (genvar i = 1; i <= 2; i++) begin : g leaf #(.W(i)) m(.p(a[i-1:0])); end\n",
                "  wire y = {path};\n",
                "endmodule",
            ),
            path = path
        )
    };
    for (path, index) in [
        ("g[1].m.p[1].x", "1"),
        ("g[1].m.p[-1].x", "-1"),
        ("$root.top.g[1].m.p[2].x", "2"),
    ] {
        one_error(
            &resolve(&program(path)),
            &[selects_nothing(
                index,
                "interface port array `p`",
                "its elements are indexed 0",
                path,
            )
            .as_str()],
        );
    }
    for path in ["g[1].m.p[0].x", "g[2].m.p[1].x", "g[2].m.p[0].x"] {
        clean(&resolve(&program(path)));
    }
}

#[test]
fn the_last_index_of_a_dotted_name_is_compared() {
    let design = resolve(concat!(
        "module child; wire z; endmodule module mid; child u[1:0](); endmodule\n",
        "module top; mid m(); initial $dumpvars(0, m.u[2]); endmodule",
    ));
    one_error(&design, &["index 2 of instance array `u` is out of range"]);
    clean(&resolve(concat!(
        "module child; wire z; endmodule module mid; child u[1:0](); endmodule\n",
        "module top; mid m(); initial $dumpvars(0, m.u[1]); endmodule",
    )));
}

// An array of interface ports is indexed as an instance array is: "The
// expression shall evaluate to one of the legal index values of the array"
// (IEEE 1800 §23.6), and the legal index values of a port array are those of
// the dimensions its declaration writes.

#[test]
fn an_index_of_an_array_of_interface_ports_is_compared_with_its_dimension() {
    // A generic port array, one that declares its interface, and one declared
    // in the body of a non-ANSI header.
    for (formal, declared) in [
        ("interface p[2]", ""),
        ("bus p[2]", ""),
        ("p", "bus p[2]; "),
    ] {
        one_error_at(
            &format!(
                "interface bus; wire x; endinterface\nmodule leaf({formal}); {declared}wire w = p[2].x; endmodule\nmodule top; bus a[2](); leaf u(.p(a)); endmodule"
            ),
            2,
            "[2].x",
            &[selects_nothing(
                "2",
                "interface port array `p`",
                "its elements are indexed from 0 to 1",
                "p[2].x",
            )],
        );
    }
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(interface p[2], bus q[2]); wire w = p[1].x + p[0].x + q[1].x; endmodule\n",
        "module top; bus a[2](); leaf u(.p(a), .q(a)); endmodule",
    )));
    // A size counts from zero and a range from either bound. Of several
    // indices, the first that selects nothing is reported, and only it.
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(interface p[0:2], interface q[2][3]);\n",
        "wire a = p[2].x; wire b = p[3].x; wire c = p[-1].x;\n",
        "wire d = q[1][2].x; wire e = q[2][0].x; wire f = q[1][3].x; endmodule\n",
        "module top; bus a[3](); bus b[2][3](); leaf u(.p(a), .q(b)); endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 4, "{}", design.render());
    for (path, index, range) in [
        ("p[3].x", "3", "from 0 to 2"),
        ("p[-1].x", "-1", "from 0 to 2"),
        ("q[2][0].x", "2", "from 0 to 1"),
        ("q[1][3].x", "3", "from 0 to 2"),
    ] {
        let array = &path[..1];
        assert!(
            messages.iter().any(|message| {
                message.ends_with(&format!("({path})"))
                    && message.contains(&format!(
                        "index {index} of interface port array `{array}` is out of range: its elements are indexed {range}"
                    ))
            }),
            "{path}: {messages:?}"
        );
        assert_eq!(reference(&design, path).target, None, "{path}");
    }
    for path in ["p[2].x", "q[1][2].x"] {
        assert!(matches!(target(&design, path), Target::Symbol(_)), "{path}");
    }
    // An index that selects an element reads the member in the interface.
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p[2]); wire w = p[1].x; endmodule\n",
        "module top; bus a[2](); leaf u(.p(a)); endmodule",
    ));
    assert_eq!(
        target(&design, "p[1].x"),
        Target::Symbol(design.symbols_of(body(&design, "bus"))["x"])
    );
}

#[test]
fn an_index_of_an_array_of_interface_ports_is_compared_wherever_the_hierarchy_is_entered() {
    // The index is read where the hierarchical name is written: through the
    // instance above, from `$root`, from a sub-instance, and in a named block.
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p[2]); endmodule module sub; wire z = top.u.p[2].x; endmodule\n",
        "module top; bus a[2](); leaf u(.p(a)); sub s(); wire y = u.p[2].x; wire w = $root.top.u.p[2].x;\n",
        "initial begin : blk $display(u.p[2].x); end endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 4, "{}", design.render());
    for (path, count) in [
        ("top.u.p[2].x", 1),
        ("u.p[2].x", 2),
        ("$root.top.u.p[2].x", 1),
    ] {
        let expected = selects_nothing(
            "2",
            "interface port array `p`",
            "its elements are indexed from 0 to 1",
            path,
        );
        assert_eq!(
            messages
                .iter()
                .filter(|message| message.ends_with(&expected))
                .count(),
            count,
            "{path}: {messages:?}"
        );
    }
    // An upward name reaches the port array of an enclosing instance.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module mid(bus q[2]); child c(); endmodule module child; wire z = q[2].x; endmodule\n",
            "module top; bus a[2](); mid m(.q(a)); endmodule",
        )),
        &[selects_nothing(
            "2",
            "interface port array `q`",
            "its elements are indexed from 0 to 1",
            "q[2].x",
        )
        .as_str()],
    );
    // The array may be the last name of a hierarchical reference, as the
    // actual of an interface port is.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf(bus b); wire z = b.x; endmodule\n",
            "module mid(bus q[2]); leaf u(.b(q[2])); endmodule\n",
            "module top; bus a[2](); mid m(.q(a)); endmodule",
        )),
        &[selects_nothing(
            "2",
            "interface port array `q`",
            "its elements are indexed from 0 to 1",
            "q[2]",
        )
        .as_str()],
    );
}

#[test]
fn an_index_of_an_array_of_interface_ports_is_compared_in_each_instance_and_iteration() {
    // A parameter gives the port one size in an instance and another in the
    // next; the index is compared with the size of each.
    for formal in ["interface p[N]", "bus p[N]"] {
        one_error(
            &resolve(&format!(concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter N = 2)({}); wire w = p[2].x; endmodule\n",
                "module top; bus a[2](); bus b[3](); leaf #(.N(2)) m1(.p(a)); leaf #(.N(3)) m2(.p(b)); endmodule",
            ), formal)),
            &[selects_nothing(
                "2",
                "interface port array `p`",
                "its elements are indexed from 0 to 1",
                "p[2].x in the instance `top.m1`",
            )
            .as_str()],
        );
    }
    // No instance is named when every one fails.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf(interface p[2]); wire w = p[2].x; endmodule\n",
            "module top; bus a[2](); bus b[2](); leaf m1(.p(a)); leaf m2(.p(b)); endmodule",
        )),
        &[selects_nothing(
            "2",
            "interface port array `p`",
            "its elements are indexed from 0 to 1",
            "p[2].x",
        )
        .as_str()],
    );
    // The instance is named though one interface instance array supplies
    // both connections: a subarray of it and the whole of it.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf #(parameter N = 2)(interface p[N]); wire w = p[2].x; endmodule\n",
            "module top; bus a[3](); leaf #(.N(2)) m1(.p(a[1:0])); leaf #(.N(3)) m2(.p(a)); endmodule",
        )),
        &[selects_nothing(
            "2",
            "interface port array `p`",
            "its elements are indexed from 0 to 1",
            "p[2].x in the instance `top.m1`",
        )
        .as_str()],
    );
    // The genvar gives the index another value in each iteration of a loop
    // the name is written in; the first iteration that selects nothing is
    // named.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf(interface p[2]);\n",
            "for (genvar i = 0; i < 2; i++) begin : g wire w = p[i+2].x; end endmodule\n",
            "module top; bus a[2](); leaf u(.p(a)); endmodule",
        )),
        &[selects_nothing(
            "2",
            "interface port array `p`",
            "its elements are indexed from 0 to 1",
            "p[i+2].x in the generate block `top.u.g[0]`",
        )
        .as_str()],
    );
}

#[test]
fn an_array_port_actual_checks_the_indices_that_select_a_subarray() {
    for (actual, local) in [("q", true), ("q.mp", true), ("m.q", false)] {
        let program = |index| {
            let path = actual.replacen('q', &format!("q[{index}]"), 1);
            let leaf = format!("leaf u(.p({path}));");
            let (inside, outside) = if local {
                (leaf.as_str(), "")
            } else {
                ("", leaf.as_str())
            };
            format!(
                concat!(
                    "interface bus; wire x; modport mp(input x); endinterface\n",
                    "module leaf(bus p[3]); wire z = p[0].x; endmodule\n",
                    "module mid(bus q[2][3]); {} endmodule\n",
                    "module top; bus a[2][3](); mid m(.q(a)); {} endmodule",
                ),
                inside, outside
            )
        };
        let path = actual.replacen('q', "q[2]", 1);
        one_error_at(
            &program(2),
            if local { 3 } else { 4 },
            if actual == "q.mp" { "[2].mp" } else { "[2])" },
            &[selects_nothing(
                "2",
                "interface port array `q`",
                "its elements are indexed from 0 to 1",
                &path,
            )],
        );
        clean(&resolve(&program(1)));
    }
}

#[test]
fn an_interface_port_array_reference_keeps_the_target_in_each_valid_instance() {
    let check = |design: &Design, path, parent, target| {
        let bad = format!("{parent}.bad");
        assert_eq!(
            resolved_in(design, path),
            [
                (bad.clone(), None),
                (format!("{parent}.good"), Some(target))
            ],
            "{path}: {}",
            design.render()
        );
        assert_eq!(reference(design, path).target, None);
        one_error(
            design,
            &[&selects_nothing(
                "2",
                "interface port array `q`",
                "its elements are indexed from 0 to 1",
                &format!("{path} in the instance `{bad}`"),
            )],
        );
    };
    for path in ["q[I].x", "top.m.q[I].x", "$root.top.m.q[I].x"] {
        let design = resolve(&format!(
            "interface bus; wire x; endinterface\n\
             module child #(parameter I=0); wire z = {path}; endmodule\n\
             module mid(bus q[2]); child #(2) bad(); child #(1) good(); endmodule\n\
             module top; bus a[2](); mid m(.q(a)); endmodule"
        ));
        check(
            &design,
            path,
            "top.m",
            interface_member(&design, "bus", "x"),
        );
    }
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus b); wire z = b.x; endmodule\n",
        "module mid #(parameter I=0)(bus q[2]); leaf u(.b(q[I])); endmodule\n",
        "module top; bus a[2](); mid #(2) bad(.q(a)); mid #(1) good(.q(a)); endmodule",
    ));
    let port = Target::Symbol(design.symbols_of(body(&design, "mid"))["q"]);
    check(&design, "q[I]", "top", port);
}

#[test]
fn an_interface_port_array_checks_known_bounds_in_each_dimension() {
    for (formal, actual, invalid, at, valid) in [
        ("[2][pk::N]", "[2][3]", "p[2][0].x", "[2][0]", "p[1][0].x"),
        ("[pk::N][2]", "[3][2]", "p[0][2].x", "[2].x", "p[0][1].x"),
    ] {
        let program = |path| {
            format!(
                concat!(
                    "package pk; parameter N=3; endpackage\n",
                    "interface bus; wire x; endinterface\n",
                    "module leaf(interface p{}); wire w = {}; endmodule\n",
                    "module top; bus a{}(); leaf u(.p(a)); endmodule",
                ),
                formal, path, actual
            )
        };
        one_error_at(
            &program(invalid),
            3,
            at,
            &[selects_nothing(
                "2",
                "interface port array `p`",
                "its elements are indexed from 0 to 1",
                invalid,
            )],
        );
        clean(&resolve(&program(valid)));
    }
}

#[test]
fn an_index_of_an_array_of_interface_ports_the_plan_cannot_read_is_not_compared() {
    // The value of the index and the bounds of the dimension come from the
    // elaboration plan, which reads the parameters of an instance and not
    // those of a package or of `$unit`.
    for (prefix, imported, top) in [
        (
            "package pkg; parameter I = 2, N = 2; endpackage\n",
            "import pkg::*; ",
            "module top; bus a[2](); leaf u(.p(a)); endmodule",
        ),
        (
            "parameter I = 2, N = 2;\n",
            "",
            "module top; bus a[2](); leaf u(.p(a)); endmodule",
        ),
    ] {
        clean(&resolve(&format!(
            "interface bus; wire x; endinterface\n{prefix}\
             module leaf {imported}(interface p[N]); wire w = p[I].x; endmodule\n{top}"
        )));
    }
}

// An interface port declares `{ unpacked_dimension }` (IEEE 1800 A.1.3), and
// an unpacked dimension is a constant range or a constant expression (A.2.5);
// the unsized dimension `[]` is that of a variable. "Each dimension of the
// port shall have the same size as the corresponding dimension of the array
// being connected" (§23.3.3.5), which a dimension without a size cannot.

#[test]
fn an_interface_port_array_declares_the_size_of_each_dimension() {
    // A generic port array, one that names a modport, and one declared in
    // the body of a non-ANSI header.
    for (formal, declared) in [("interface p[]", ""), ("bus.m p[]", ""), ("p", "bus p[]; ")] {
        one_error_at(
            &format!(
                "interface bus; wire x; modport m(input x); endinterface\n\
                 module leaf({formal}); {declared}wire w = p[0].x; endmodule\n\
                 module top; bus a[2](); leaf u(.p(a)); endmodule"
            ),
            2,
            "[]",
            &["error: the interface port `p` of `leaf` declares an unsized dimension `[]`: each dimension of an array of interface ports shall have a size".to_owned()],
        );
    }
    // Of several dimensions, each one without a size is reported.
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(interface p[2][][2][]); endmodule\n",
        "module top; bus a[2][2][2][2](); leaf u(.p(a)); endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 2, "{}", design.render());
    assert!(
        messages
            .iter()
            .all(|message| message.contains("declares an unsized dimension `[]`")),
        "{messages:?}"
    );
}

#[test]
fn an_interface_port_array_rejects_associative_and_queue_dimensions() {
    let program = |dimension| {
        format!(
            "interface bus; endinterface\n\
             module leaf(bus p{dimension}); endmodule\n\
             module top; bus q[3](); leaf u(.p(q)); endmodule"
        )
    };
    for (dimension, kind) in [
        ("[int]", "associative array"),
        ("[*]", "associative array"),
        ("[$]", "queue"),
        ("[$:2]", "queue"),
    ] {
        one_error_at(
            &program(dimension),
            2,
            dimension,
            &[format!("{kind} dimension `{dimension}`")],
        );
    }
    clean(&resolve(&program("[3]")));
    clean(&resolve(&program("[2:0]")));
}

#[test]
fn an_interface_port_dimension_is_a_cast_a_parameter_or_a_named_index_type() {
    let program = |declarations: &str, dimension: &str| {
        format!(
            "interface bus; endinterface\n\
             {declarations}\n\
             module leaf(bus p{dimension}); endmodule\n\
             module top; bus q[3](); leaf u(.p(q)); endmodule"
        )
    };
    clean(&resolve(&program("", "[int'(3)]")));
    clean(&resolve(&program("parameter count = 3;", "[count]")));
    one_error_at(
        &program("typedef int index_t;", "[index_t]"),
        3,
        "[index_t]",
        &["associative array dimension `[index_t]`".to_owned()],
    );
}

#[test]
fn a_base_class_binds_the_wildcard_name_a_earlier_use_made_visible() {
    let design = resolve(concat!(
        "package a; class C; int x; endclass endpackage\n",
        "package b; class C; int y; endclass endpackage\n",
        "module top; import a::*; C obj; import b::*;\n",
        "class D extends C; function int f(); return x; endfunction endclass\n",
        "endmodule"
    ));
    clean(&design);
}

#[test]
fn a_named_export_is_a_use_that_makes_a_wildcard_name_visible() {
    let design = resolve(concat!(
        "package a; parameter V = 1; endpackage\n",
        "package b; parameter V = 2; endpackage\n",
        "package p; import a::*; export a::V; import b::*; localparam X = V; endpackage"
    ));
    clean(&design);
}

#[test]
fn a_name_inside_a_generate_block_is_reached_through_the_block() {
    let design =
        resolve("module top; if (1) begin : c wire x; end initial $display(c.x, x); endmodule");
    one_error(&design, &["t.sv:1:64: error: `x` is not declared"]);
}

#[test]
fn single_item_conditional_branches_have_distinct_scopes() {
    for branches in [
        "if (P) wire s=P; else wire s=P;",
        "case (P) 0: wire s=P; default: wire s=P; endcase",
    ] {
        let design = resolve(&format!(
            "module top; parameter P=1; {branches}\nwire x=s; endmodule"
        ));
        one_error(&design, &["t.sv:2:8:", "`s` is not declared"]);
        let top = body(&design, "top");
        assert_eq!(design.lookup(top, "s"), None);
        let branches: Vec<_> = design
            .scopes()
            .iter()
            .enumerate()
            .filter(|(_, s)| s.parent == Some(top) && s.kind == ScopeKind::GenerateBlock)
            .map(|(id, _)| id)
            .collect();
        assert_eq!(branches.len(), 2);
        for branch in branches {
            assert_eq!(design.symbol(design.symbols_of(branch)["s"]).scope, branch);
            assert_eq!(
                design
                    .references()
                    .iter()
                    .filter(|r| r.scope == branch
                        && r.target == Some(Target::Symbol(design.symbols_of(top)["P"])))
                    .count(),
                1
            );
        }
        assert_eq!(
            design
                .references()
                .iter()
                .filter(|r| r.scope == top && r.node.text() == "P")
                .count(),
            1
        );
    }
}

#[test]
fn the_genvar_of_a_loop_header_belongs_to_the_loop() {
    let design =
        resolve("module top; for (genvar i = 0; i < 2; i++) begin : b wire x = i; end endmodule");
    clean(&design);
    assert!(design.lookup(body(&design, "top"), "i").is_none());
}

#[test]
fn an_unknown_module_type_is_reported() {
    let design = resolve("module top; child c(); endmodule");
    one_error(&design, &["t.sv:1:13: error: unknown module type `child`"]);
}

#[test]
fn a_recursive_instantiation_is_reported() {
    let design = resolve("module a; b x(); endmodule module b; a y(); endmodule");
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 1, "{}", rendered.join("\n"));
    assert!(
        rendered[0].contains("instantiates `a`, which is being instantiated above it"),
        "{}",
        rendered[0]
    );
}

#[test]
fn a_member_of_a_gate_instance_is_diagnosed_at_the_reference() {
    let design = resolve(concat!(
        "module top; wire a, b; and g1(a, b, 1'b0);\n",
        "wire x = g1.q; wire good; wire y = good; endmodule",
    ));
    one_error(
        &design,
        &["t.sv:2:13: error:", "`g1` is a gate instance", "g1.q"],
    );
    assert_eq!(reference(&design, "g1.q").target, None);
    assert_eq!(
        target(&design, "good"),
        Target::Symbol(design.symbols_of(body(&design, "top"))["good"])
    );
}

#[test]
fn a_member_of_an_instance_with_an_unknown_type_is_diagnosed() {
    let design = resolve(concat!(
        "module leaf; missing u(); endmodule\n",
        "module top; leaf v(); wire x = v.u.q; endmodule",
    ));
    let diagnostics = rendered(&design);
    assert_eq!(diagnostics.len(), 2, "{}", design.render());
    assert!(diagnostics[0].contains("t.sv:1:14: error: unknown module type `missing`"));
    assert!(
        diagnostics[1].contains("t.sv:2:36: error:"),
        "{}",
        design.render()
    );
    assert!(diagnostics[1].contains("`u` is an instance without a resolved module type"));
    assert_eq!(reference(&design, "v.u.q").target, None);
}

#[test]
fn a_recursive_instantiation_reachable_from_a_top_is_reported_once() {
    let design = resolve(concat!(
        "module top; a u(), another(); endmodule\n",
        "module a; b v(); endmodule\n",
        "module b; a w(); endmodule",
    ));
    one_error(
        &design,
        &[
            "t.sv:3:13: error:",
            "`w` instantiates `a`, which is being instantiated above it",
        ],
    );
}

#[test]
fn every_element_nothing_instantiates_is_a_top_level_instance() {
    let design = resolve(
        "module top; m u(); m v[3:0](); endmodule module m; wire w; endmodule module other; endmodule",
    );
    clean(&design);
    let tops: Vec<_> = design.children(ROOT).collect();
    assert_eq!(
        tops.iter()
            .map(|&top| design.instance(top).name.as_str())
            .collect::<Vec<_>>(),
        ["top", "other"]
    );
    let top = tops[0];
    let under: Vec<_> = design.children(top).collect();
    assert_eq!(under.len(), 2);
    assert_eq!(design.instance(under[1]).name, "v");
    assert!(design.instance(under[1]).array);
    assert_eq!(design.instance_path(under[0]), ["top", "u"]);
    assert_eq!(design.instance_path(top), ["top"]);
}

#[test]
fn a_defparam_names_a_parameter_through_the_hierarchy() {
    let design = resolve(
        "module m; parameter P = 1; endmodule module top; m u(); defparam u.P = 3; endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "u.P"), Target::Symbol(_)));
    let top = element(&design, "top");
    assert_eq!(
        declared(&design, top, "u"),
        SymbolKind::Instance {
            target: Some(element(&design, "m")),
            gate: false
        }
    );
}

#[test]
fn a_member_of_a_value_is_read_through_the_type_its_declaration_names() {
    let design = resolve(
        "module top; struct packed { logic a; logic b; } st; typedef enum { RED, GREEN } color_t; color_t c; initial $display(st.a, c == RED, color_t::GREEN); endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "st.a"), Target::Member(_)));
    assert!(matches!(
        target(&design, "color_t::GREEN"),
        Target::Member(_)
    ));
}

/// A typedef names a type and no object (IEEE 1800 §6.18): the member of a
/// struct or of a union is read through a value of the type (§7.2, §7.3),
/// and the name of an enum where the enum is declared, or through the
/// type after `::` (§6.19). `.` after the name of the type, at `$unit`,
/// through an import, in a method of a class, after a typedef chain and
/// after a scope qualifier, reaches no member. A covergroup type names no
/// instance either (§19.3).
#[test]
fn a_member_is_not_read_after_the_name_of_a_type() {
    let not_read = |prefix: &str, member: &str, path: &str| {
        format!(
            "`{member}` is not read after `{prefix}`, which names a type and no object: a member is read through a value of the type ({path})"
        )
    };
    for (program, line, at, path) in [
        // A struct.
        (
            "module top; typedef struct packed {int a;} T; int r = T.a; endmodule\n",
            1,
            "a; endmodule",
            "T.a",
        ),
        // A union.
        (
            "module top; typedef union packed {int a; bit [7:0] b;} U; int r = U.b; endmodule\n",
            1,
            "b; endmodule",
            "U.b",
        ),
        // Through `$unit::`.
        (
            concat!(
                "typedef struct packed {int a;} T;\n",
                "module top; int r = $unit::T.a; endmodule\n",
            ),
            2,
            "a; endmodule",
            "$unit::T.a",
        ),
        // Through an import, named and wildcard.
        (
            concat!(
                "package p; typedef struct packed {int a;} T; endpackage\n",
                "module top; import p::T; int r = T.a; endmodule\n",
            ),
            2,
            "a; endmodule",
            "T.a",
        ),
        (
            concat!(
                "package p; typedef struct packed {int a;} T; endpackage\n",
                "module top; import p::*; T t; int r = T.a; endmodule\n",
            ),
            2,
            "a; endmodule",
            "T.a",
        ),
        // Through a chain of typedefs.
        (
            concat!(
                "module top;\n",
                "  typedef struct packed {int a;} T;\n",
                "  typedef T T2;\n",
                "  int q = T2.a;\n",
                "endmodule\n",
            ),
            4,
            "a;",
            "T2.a",
        ),
        // In a method of a class.
        (
            concat!(
                "typedef struct packed {int a;} T;\n",
                "class D; static function int f(); return T.a; endfunction endclass\n",
                "module top; initial $display(D::f()); endmodule\n",
            ),
            2,
            "a; endfunction",
            "T.a",
        ),
        // After a scope qualifier that names the type.
        (
            concat!(
                "class C; typedef struct packed {int a;} S; typedef enum {RED} E; endclass\n",
                "module top; int r = C::S.a; endmodule\n",
            ),
            2,
            "a; endmodule",
            "C::S.a",
        ),
        (
            "class C; typedef struct packed {int a;} T; endclass\nmodule top; C h; int r = h.T.a; endmodule\n",
            2,
            "a; endmodule",
            "h.T.a",
        ),
    ] {
        let (prefix, member) = path.rsplit_once('.').unwrap();
        let prefix = prefix.rsplit('.').next().unwrap();
        let prefix = prefix.rsplit("::").next().unwrap();
        error_at(program, line, at, &[&not_read(prefix, member, path)]);
    }
    error_at(
        concat!(
            "typedef struct packed {int x;} S;\n",
            "class C #(type T=S); function int f(); return T.x; endfunction endclass\n",
        ),
        2,
        "x; endfunction",
        &["`x` is not read after `T`, which names a type parameter and no object"],
    );
    error_at(
        concat!(
            "covergroup cg; cp: coverpoint 1; endgroup\n",
            "module top; int r = cg.cp; endmodule\n",
        ),
        2,
        "cp; endmodule",
        &[
            "`cp` is not read after `cg`, which names a covergroup type and no object: a member is read through an instance of the covergroup (cg.cp)",
        ],
    );
    // A value of the type reads its members, as an instance of a
    // covergroup reads its coverage items.
    clean(&resolve(concat!(
        "module top;\n",
        "  typedef struct packed {int a;} T;\n",
        "  typedef T T2;\n",
        "  T t;\n",
        "  T2 t2;\n",
        "  typedef union packed {int a; bit [7:0] b;} U;\n",
        "  U u;\n",
        "  typedef enum {RED, GREEN} E;\n",
        "  initial $display(t.a, t2.a, u.b, u.a, E::RED, RED);\n",
        "endmodule\n",
    )));
    assert!(matches!(
        target(
            &resolve("module top; typedef struct packed {int a;} T; T t; initial $display(t.a); endmodule"),
            "t.a"
        ),
        Target::Member(_)
    ));
    clean(&resolve(concat!(
        "covergroup cg; cp: coverpoint 1; endgroup\n",
        "module top; initial begin cg c = new; $display(c.cp); end endmodule\n",
    )));
}

/// The name of a class names no object either: a member is read through an
/// object of the class or, for one that is static, after `::` (IEEE 1800
/// §8.7). `.` after the name of the class reaches no member, a property
/// that is static included and a method called included, after a package
/// and after the class that declares it as a nested class; `this`, `super`
/// and an object read the members as before.
#[test]
fn a_member_is_not_read_after_the_name_of_a_class() {
    let property = |member: &str, path: &str| {
        format!(
            "`{member}` is not read after `{}`, which names a class and no object: a member is read through an object of the class, or after `::` for a member that is static ({path})",
            path
                .split('.')
                .next()
                .unwrap()
                .rsplit("::")
                .next()
                .unwrap()
        )
    };
    error_at(
        concat!(
            "class C; int x; endclass\n",
            "module top; int r = C.x; endmodule\n",
        ),
        2,
        "x; endmodule",
        &[&property("x", "C.x")],
    );
    error_at(
        concat!(
            "class C; static int s; endclass\n",
            "module top; int r = C.s; endmodule\n",
        ),
        2,
        "s; endmodule",
        &[&property("s", "C.s")],
    );
    error_at(
        concat!(
            "class C; static function int f(); return 1; endfunction endclass\n",
            "module top; int r = C.f(); endmodule\n",
        ),
        2,
        "f(); endmodule",
        &[&property("f", "C.f")],
    );
    error_at(
        concat!(
            "class C; function int t(); return 1; endfunction endclass\n",
            "module top; int r = C.t(); endmodule\n",
        ),
        2,
        "t(); endmodule",
        &[&property("t", "C.t")],
    );
    // In a method of another class.
    error_at(
        concat!(
            "class C; static int s; endclass\n",
            "class D; static function int f(); return C.s; endfunction endclass\n",
            "module top; initial $display(D::f()); endmodule\n",
        ),
        2,
        "s; endfunction",
        &[&property("s", "C.s")],
    );
    // After a package and after the class that declares it as a nested
    // class.
    error_at(
        concat!(
            "package p; class C; static int s; endclass endpackage\n",
            "module top; int r = p::C.s; endmodule\n",
        ),
        2,
        "s; endmodule",
        &[&property("s", "p::C.s")],
    );
    error_at(
        concat!(
            "class C; class D; static int s; endclass endclass\n",
            "module top; int r = C::D.s; endmodule\n",
        ),
        2,
        "s; endmodule",
        &[&property("s", "C::D.s")],
    );
    error_at(
        "class C; class D; static int x; endclass endclass\nmodule top; C h; int r = h.D.x; endmodule\n",
        2, "x; endmodule",
        &["`x` is not read after `D`, which names a class and no object", "(h.D.x)"],
    );
    // Through an object, after `::`, after `this` and `super`, the members
    // are read; an object of a class qualifies the names of an enum the
    // class declares (§8.5).
    clean(&resolve(concat!(
        "class B; int y; endclass\n",
        "class C extends B;\n",
        "  int x;\n",
        "  static int s;\n",
        "  typedef enum {RED, GREEN} color_t;\n",
        "  function int t(); return 1; endfunction\n",
        "  static function int f(); return 1; endfunction\n",
        "  function int own(); return this.x + this.s + this.t() + super.y; endfunction\n",
        "endclass\n",
        "module top; initial begin C c = new; $display(c.x, c.s, c.t(), c.f(), C::s, C::f(), c.RED); end endmodule\n",
    )));
}

/// The names of an enum are declared in the scope of the enum, not in a
/// value of its type (IEEE 1800 §6.19): a member read through a value of
/// an enum type declared outside a class is reported at the member, by
/// name, through a member of a struct, an element of an array, a port, a
/// package import and an interface instance. The names are read by name
/// in that scope, through the type after `::`, and the built-in methods
/// of an enum are called on the value. A class lets an instance of it
/// qualify the names of an enum the class declares (§8.5), which is read.
#[test]
fn a_value_of_an_enum_type_declared_outside_a_class_has_no_member() {
    let no_member = |value: &str, member: &str, path: &str| {
        format!(
            "`{value}` is a value of the enum type `E` and has no member `{member}`: use `{member}` from its declaring scope ({path})"
        )
    };
    error_at(
        concat!(
            "module top;\n",
            "  typedef enum {RED, GREEN} E;\n",
            "  E e;\n",
            "  int r = e.RED;\n",
            "endmodule\n",
        ),
        4,
        "RED;",
        &[&no_member("e", "RED", "e.RED")],
    );
    error_at(
        concat!(
            "module top;\n",
            "  typedef enum {RED, GREEN} E;\n",
            "  struct {E e;} s;\n",
            "  int r = s.e.GREEN;\n",
            "endmodule\n",
        ),
        4,
        "GREEN;",
        &[&no_member("e", "GREEN", "s.e.GREEN")],
    );
    error_at(
        concat!(
            "module top;\n",
            "  typedef enum {RED, GREEN} E;\n",
            "  E arr[2];\n",
            "  int r = arr[0].RED;\n",
            "endmodule\n",
        ),
        4,
        "RED;",
        &[&no_member("arr", "RED", "arr[0].RED")],
    );
    error_at(
        concat!(
            "typedef enum {RED, GREEN} E;\n",
            "module m(E e); int r = e.RED; endmodule\n",
            "module top; m u(.e(E'(0))); endmodule\n",
        ),
        2,
        "RED;",
        &[&no_member("e", "RED", "e.RED")],
    );
    error_at(
        concat!(
            "package p; typedef enum {RED, GREEN} E; endpackage\n",
            "module top; import p::*; E e; int r = e.RED; endmodule\n",
        ),
        2,
        "RED;",
        &[&no_member("e", "RED", "e.RED")],
    );
    error_at(
        concat!(
            "interface bus; typedef enum {RED, GREEN} E; E e; endinterface\n",
            "module top; bus b(); int r = b.e.RED; endmodule\n",
        ),
        2,
        "RED;",
        &["read the enum literal in its declaring interface `bus` (b.e.RED)"],
    );
    // An enum written without a name.
    error_at(
        concat!(
            "module top;\n",
            "  function automatic int f();\n",
            "    enum {RED, GREEN} e;\n",
            "    return e.RED;\n",
            "  endfunction\n",
            "  initial $display(f());\n",
            "endmodule\n",
        ),
        4,
        "RED;",
        &[
            "`e` is a value of an enum type and has no member `RED`: use `RED` from its declaring scope (e.RED)",
        ],
    );
    // The names by name and through the type, the built-in methods on the
    // value, and an enum a class declares.
    clean(&resolve(concat!(
        "module top;\n",
        "  typedef enum {RED, GREEN} E;\n",
        "  E e;\n",
        "  initial $display(e == RED, e == E::GREEN, e.name(), e.next(), e.first(), e.last(), e.num());\n",
        "endmodule\n",
    )));
    clean(&resolve(concat!(
        "class C; typedef enum {RED, GREEN} color_t; color_t c; int r = c.RED; endclass\n",
        "module top; initial begin C k = new; $display(k.c.RED, k.RED, C::RED); end endmodule\n",
    )));
}

#[test]
fn enum_diagnostics_only_suggest_visible_literals() {
    for (declarations, path, guidance) in [
        (
            "typedef enum {RED} E;",
            "E.RED",
            "use `RED` from its declaring scope",
        ),
        (
            "typedef enum {RED} E; typedef E Alias;",
            "Alias.RED",
            "use `RED` from its declaring scope",
        ),
        (
            "class C; typedef enum {RED} E; endclass",
            "C::E.RED",
            "read the enum literal in its declaring class `C`",
        ),
        (
            "typedef enum {RED} E; class C #(type T=int); endclass C #(E) c;",
            "c.T.RED",
            "use `RED` from its declaring scope",
        ),
        (
            "package p; typedef enum {RED} E; endpackage",
            "p::E.RED",
            "read the enum literal in its declaring package `p`",
        ),
        (
            "typedef enum {RED} E; E e; int BLUE;",
            "e.BLUE",
            "the enum declares no literal `BLUE`",
        ),
        (
            "typedef enum {RED} E;",
            "E.BLUE",
            "the enum declares no literal `BLUE`",
        ),
        (
            "package p; typedef enum {RED} E; endpackage p::E e; int RED;",
            "e.RED",
            "read the enum literal in its declaring package `p`",
        ),
    ] {
        let program = format!("{declarations}\nmodule top; int r = {path}; endmodule");
        let member = path.rsplit_once('.').unwrap().1;
        error_at(
            &program,
            2,
            &format!("{member};"),
            &[&format!(": {guidance} ({path})")],
        );
    }
}

#[test]
fn enum_methods_with_and_without_parentheses_resolve_to_builtins() {
    for method in ["first", "last", "next", "prev", "num", "name"] {
        for suffix in ["", "()"] {
            let program = format!(
                "typedef enum {{idle, {method}}} E;
                 class C #(type T=E); T val; typedef enum {{other, {method}}} F; F f; endclass
                 module top; E e; C h; initial $display(e.{method}{suffix}, h.val.{method}{suffix},
                     h.f.{method}{suffix}, h.{method}, {method}); endmodule"
            );
            let design = resolve(&program);
            clean(&design);
            assert_eq!(target(&design, &format!("e.{method}")), Target::Builtin);
            assert_eq!(target(&design, &format!("h.val.{method}")), Target::Builtin);
            assert_eq!(target(&design, &format!("h.f.{method}")), Target::Builtin);
            assert!(matches!(
                target(&design, &format!("h.{method}")),
                Target::Member(_)
            ));
            let Target::Symbol(literal) = target(&design, method) else {
                panic!("expected enum literal {method}");
            };
            assert_eq!(design.symbol(literal).kind, SymbolKind::EnumLiteral);
        }
    }
}

#[test]
fn nested_aggregate_members_keep_their_declared_types() {
    let design = resolve(concat!(
        "package p; typedef struct packed { logic [3:0] hi; } inner_t; endpackage\n",
        "module top;\n",
        "typedef p::inner_t alias_t;\n",
        "typedef struct packed { alias_t a; logic f; } outer_t;\n",
        "outer_t w; wire [3:0] x = w.a.hi;\n",
        "struct packed { struct packed { logic g; } n, m; } s;\n",
        "wire y = s.n.g, y2 = s.m.g;\n",
        "typedef union packed { logic [7:0] b; struct packed { logic [3:0] h, l; } n; } u_t;\n",
        "u_t u; wire q = u.n.h[0]; endmodule",
    ));
    clean(&design);
    let original = design.symbols_of(body(&design, "p"))["inner_t"];
    let members = design.symbol(original).members.unwrap();
    assert_eq!(
        target(&design, "w.a.hi"),
        Target::Member(design.symbols_of(members)["hi"])
    );
    for (path, member) in [("s.n.g", "g"), ("s.m.g", "g"), ("u.n.h[0]", "h")] {
        let Target::Member(symbol) = target(&design, path) else {
            panic!("{path} must resolve to a member");
        };
        assert_eq!(design.symbol(symbol).name, member);
        assert_eq!(design.symbol(symbol).node.text().trim(), member);
    }
    assert_eq!(target(&design, "s.n.g"), target(&design, "s.m.g"));
}

#[test]
fn a_member_a_value_does_not_have_is_reported() {
    let design = resolve("module top; wire [3:0] w; initial $display(w.x); endmodule");
    one_error(&design, &["`w` is a net and has no member `x` (w.x)"]);
}

#[test]
fn a_call_of_a_builtin_method_is_not_a_name() {
    let design = resolve(
        "module top; int a[4]; string s; initial $display(a.size(), a.sum(), s.len()); endmodule",
    );
    clean(&design);
    assert_eq!(target(&design, "a.size"), Target::Builtin);
}

#[test]
fn array_methods_without_parentheses_resolve_on_variables_of_aggregate_arrays() {
    // An array variable whose element type has members reads a parameterless
    // array method with or without parentheses (A.8.2) on each kind of
    // unpacked array: the unpacked dimensions of the declaration are read
    // before a member of an element, so the method is the array's.
    for (head, element) in [
        ("class C; int x; endclass\n", "C"),
        ("typedef struct packed { int x; } S;\n", "S"),
    ] {
        for (shape, method) in [
            ("[$]", "size"),
            ("[]", "size"),
            ("[int]", "num"),
            ("[2]", "reverse"),
        ] {
            // `reverse` returns void (§7.12.2), so it is a statement; the
            // others return a value and are read in an expression.
            let used = |uses: &str| {
                if method == "reverse" {
                    format!("initial begin {uses} end")
                } else {
                    format!("initial $display({uses});")
                }
            };
            let call = |suffix: &str| format!("v.{method}{suffix}");
            for suffix in ["", "()"] {
                let body = used(&if method == "reverse" {
                    format!("{};", call(suffix))
                } else {
                    call(suffix)
                });
                let program = format!("{head}module top; {element} v{shape}; {body} endmodule\n");
                let design = resolve(&program);
                clean(&design);
                assert_eq!(
                    target(&design, &format!("v.{method}")),
                    Target::Builtin,
                    "{program}"
                );
            }
            // Both spellings of one method, written together, resolve alike.
            let both = if method == "reverse" {
                format!("v.{method}; v.{method}();")
            } else {
                format!("v.{method}, v.{method}()")
            };
            let body = used(&both);
            let program = format!("{head}module top; {element} v{shape}; {body} endmodule\n");
            let design = resolve(&program);
            clean(&design);
            for index in 0..2 {
                assert_eq!(
                    nth_reference(&design, &format!("v.{method}"), index),
                    Some(Target::Builtin),
                    "{program}"
                );
            }
            // A member neither the array nor its element has is reported at
            // the member, whichever way it is written.
            for suffix in ["", "()"] {
                let misspelled = format!("{method}m");
                let program = format!(
                    "{head}module top; {element} v{shape}; initial $display(v.{misspelled}{suffix}); endmodule\n"
                );
                one_error_at(
                    &program,
                    2,
                    &misspelled,
                    &[format!("has no member `{misspelled}`")],
                );
            }
        }
    }
    // The unpacked dimensions a typedef writes count as well.
    for (head, typedef, name, method) in [
        (
            "class C; int x; endclass\n",
            "typedef C Q[$];\n",
            "Q",
            "size",
        ),
        (
            "typedef struct packed { int x; } S;\n",
            "typedef S A[2];\n",
            "A",
            "sum",
        ),
    ] {
        for suffix in ["", "()"] {
            let program = format!(
                "{head}{typedef}module top; {name} v; initial $display(v.{method}{suffix}); endmodule\n"
            );
            let design = resolve(&program);
            clean(&design);
            assert_eq!(
                target(&design, &format!("v.{method}")),
                Target::Builtin,
                "{program}"
            );
        }
    }
}

#[test]
fn array_methods_of_a_variable_take_precedence_over_element_members() {
    // A queue answers `size` as its own method before a member of its
    // element named `size` (§7.10), with or without parentheses; read
    // through an index, the element has the member.
    let head = concat!(
        "class Item; int size; endclass\n",
        "typedef struct packed { int size; } S;\n",
        "typedef Item Q[$];\n",
    );
    for (declaration, name) in [("Item q[$]", "q"), ("Q t", "t"), ("S s[$]", "s")] {
        let program = format!(
            "{head}module top; {declaration}; initial $display({name}.size, {name}.size()); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        for index in 0..2 {
            assert_eq!(
                nth_reference(&design, &format!("{name}.size"), index),
                Some(Target::Builtin),
                "{program}"
            );
        }
        let program = format!(
            "{head}module top; {declaration}; initial $display({name}[0].size); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        let Target::Member(member) = target(&design, &format!("{name}[0].size")) else {
            panic!("{program}: the element declares `size`");
        };
        assert_eq!(design.symbol(member).name, "size", "{program}");
    }
}

// ---- interfaces and modports (§25.8, clause 15)

#[test]
fn an_interface_port_declares_its_interface_and_its_modport() {
    let design = resolve(
        "interface bus; logic ready; logic valid; modport slave (input ready, output valid); endinterface module top(bus.slave b); assign b.valid = b.ready; endmodule",
    );
    clean(&design);
    let bus = element(&design, "bus");
    let top = element(&design, "top");
    assert_eq!(
        declared(&design, top, "b"),
        SymbolKind::InterfacePort {
            interface: Some(bus),
            modport: Some("slave".into()),
            generic: false
        }
    );
    assert!(matches!(target(&design, "b.ready"), Target::Symbol(_)));
}

#[test]
fn a_member_behind_a_modport_is_declared_in_the_modport() {
    let design = resolve(
        "interface bus; logic a; logic b; modport m (input a); endinterface module top(bus.m p); initial $display(p.a, p.b); endmodule",
    );
    one_error(
        &design,
        &["`b` is not declared in modport `m` of interface `bus`, the port `p` names (p.b)"],
    );
}

#[test]
fn a_subprogram_behind_a_modport_is_imported_in_the_modport() {
    let design = resolve(
        "interface bus; function f(input int x); return x; endfunction modport m (import f); modport n (); endinterface module top(bus.m p, bus.n q); initial $display(p.f(1), q.f(1)); endmodule",
    );
    one_error(
        &design,
        &["`f` is not declared in modport `n` of interface `bus`, the port `q` names (q.f)"],
    );
}

#[test]
fn a_parameter_of_an_interface_is_reachable_through_a_modport() {
    let design = resolve(
        "interface bus; parameter W = 2; modport m (); endinterface module top(bus.m p); wire [p.W-1:0] x; endmodule",
    );
    clean(&design);
}

#[test]
fn a_member_of_an_interface_port_without_a_modport_is_declared_in_the_interface() {
    let design = resolve(
        "interface bus; logic a; endinterface module top(bus p, bus q[2]); assign q[1].a = p.a; endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "q[1].a"), Target::Symbol(_)));
}

#[test]
fn an_unknown_modport_is_reported() {
    let design = resolve("interface bus; endinterface module top(bus.nope p); endmodule");
    one_error(
        &design,
        &["t.sv:1:49: error: interface `bus` has no modport `nope`"],
    );
}

#[test]
fn an_unknown_interface_type_is_reported() {
    let design = resolve("module top(busx p); endmodule");
    one_error(
        &design,
        &["t.sv:1:12: error: `busx` is not declared: no interface of that name is declared"],
    );
}

#[test]
fn an_interface_instance_declared_in_a_module_is_an_instance() {
    let design = resolve(
        "interface bus; logic x, y; endinterface module top; bus b1; bus b2[2]; initial $display(b1.x, b2[1].y); endmodule",
    );
    clean(&design);
    let top = element(&design, "top");
    assert_eq!(
        declared(&design, top, "b1"),
        SymbolKind::Instance {
            target: Some(element(&design, "bus")),
            gate: false
        }
    );
    let top_instance = design.children(ROOT).next().unwrap();
    let under: Vec<_> = design.children(top_instance).collect();
    assert_eq!(
        under
            .iter()
            .map(|&id| design.instance(id).name.as_str())
            .collect::<Vec<_>>(),
        ["b1", "b2"]
    );
    assert!(design.instance(under[1]).array);
}

#[test]
fn a_type_that_is_not_an_interface_declares_a_variable() {
    let design = resolve("typedef int my_t; module top; my_t v; initial $display(v); endmodule");
    clean(&design);
    let top = element(&design, "top");
    assert_eq!(declared(&design, top, "v"), SymbolKind::Var);
}

#[test]
fn an_interface_port_declared_in_a_body_names_its_interface() {
    let design = resolve(
        "interface bus; logic x; modport slave (input x); endinterface module top2(p, q); bus.slave p; input q; endmodule module top; bus b(); top2 t(.p(b)); endmodule",
    );
    clean(&design);
    let top2 = element(&design, "top2");
    assert_eq!(
        declared(&design, top2, "p"),
        SymbolKind::InterfacePort {
            interface: Some(element(&design, "bus")),
            modport: Some("slave".into()),
            generic: false
        }
    );
}

#[test]
fn an_interface_instantiated_in_a_generate_block_is_reached_through_the_block() {
    let design = resolve(concat!(
        "interface bus; logic s; modport m (input s); endinterface ",
        "module leaf(bus.m p); wire w = p.s; endmodule ",
        "module top; for (genvar i = 0; i < 2; i++) begin : blk bus ib; leaf u(.p(ib)); end ",
        "initial $display(blk[1].ib.s, blk[0].u.w, blk[0].u.p.s); endmodule",
    ));
    clean(&design);
    assert!(matches!(target(&design, "blk[0].u.w"), Target::Symbol(_)));
    assert!(matches!(target(&design, "blk[1].ib.s"), Target::Symbol(_)));
}

/// The symbol `member` of the interface named `interface`.
fn interface_member(design: &Design, interface: &str, member: &str) -> Target {
    Target::Symbol(
        *design
            .symbols_of(body(design, interface))
            .get(member)
            .unwrap(),
    )
}

/// The sites of the name `text`, as the instance each is read in and what
/// the name resolved to there.
fn resolved_in(design: &Design, text: &str) -> Vec<(String, Option<Target>)> {
    reference(design, text)
        .sites
        .iter()
        .map(|site| (design.instance_path(site.instance).join("."), site.target))
        .collect()
}

#[test]
fn a_generic_interface_port_has_the_interface_its_connection_names_in_each_instance() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic x; endinterface ",
        "module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule",
    ));
    clean(&design);
    let reference = reference(&design, "ib.x");
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [
            (
                "top.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            (
                "top.v".to_owned(),
                Some(interface_member(&design, "bus_b", "x"))
            ),
        ]
    );
    assert_eq!(
        (reference.target, reference.instance),
        (Some(interface_member(&design, "bus_a", "x")), None)
    );
}

#[test]
fn a_member_a_connected_interface_lacks_is_reported_in_that_instance() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic x; logic y; endinterface ",
        "module leaf(interface ib); assign ib.x = 1; assign ib.y = 1; endmodule ",
        "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:142: error: `y` is not declared in interface `bus_a` (ib.y in the instance `top.u`)"],
    );
    assert_eq!(
        resolved_in(&design, "ib.y"),
        [
            ("top.u".to_owned(), None),
            (
                "top.v".to_owned(),
                Some(interface_member(&design, "bus_b", "y"))
            ),
        ]
    );
}

#[test]
fn an_expression_that_is_not_an_interface_cannot_be_connected_to_an_interface_port() {
    let design = resolve(
        "module leaf(interface ib); endmodule\nmodule top; wire w; leaf u(.ib(w)); endmodule",
    );
    one_error(
        &design,
        &["t.sv:2:32: error: `w` is a net; the port `ib` of `leaf` is an interface port (w)"],
    );
    let design = resolve("interface bus_a; logic x; endinterface module leaf(bus_a p); endmodule module top; wire w; leaf u(.p(w)); endmodule");
    one_error(
        &design,
        &["`w` is a net; the port `p` of `leaf` is an interface port (w)"],
    );
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib); endmodule ",
        "module other; endmodule module top; other o(); leaf u(.ib(o)); endmodule",
    ));
    one_error(
        &design,
        &["`o` is an instance of module `other`; the port `ib` of `leaf` is an interface port (o)"],
    );
}

// ---- connections by position (§23.3.2, §23.3.2.1)

#[test]
fn a_generic_interface_port_connected_by_position_has_the_interface_at_its_position() {
    // An ordered connection reaches the port at its position (§23.3.2.1), so
    // a generic interface port has, in each instance, the interface at its
    // position there (§25.3.3).
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic x; endinterface ",
        "module leaf(input logic c, interface ib); assign ib.x = c; endmodule ",
        "module top; logic c; bus_a a(); bus_b b(); leaf u(c, a); leaf v(c, b); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [
            (
                "top.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            (
                "top.v".to_owned(),
                Some(interface_member(&design, "bus_b", "x"))
            ),
        ]
    );
    // Two instances wired to interfaces of one type, which Verilator 5.054
    // does not read (see the coverage document).
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; bus_a a(); bus_a b(); leaf u(a); leaf v(b); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [
            (
                "top.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            (
                "top.v".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
        ]
    );
    // A modport at the position gives the port its interface and restricts
    // the members it reaches (§25.5.3).
    let design = resolve(concat!(
        "interface bus_a; logic x; logic y; modport m (input x); endinterface ",
        "module leaf(interface ib); wire w = ib.x, z = ib.y; endmodule ",
        "module top; bus_a a(); leaf u(a.m); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:119: error: `y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y)"],
    );
    assert!(matches!(target(&design, "ib.x"), Target::Symbol(_)));
    // An interface port of the instantiating element is followed to its own
    // connection in the enclosing instance (§25.3).
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic x; endinterface ",
        "module mid(input logic c, interface ib); leaf u(c, ib); endmodule ",
        "module leaf(input logic c, interface ib); assign ib.x = c; endmodule ",
        "module top; logic c; bus_a a(); bus_b b(); mid m1(c, a); mid m2(c, b); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [
            (
                "top.m1.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            (
                "top.m2.u".to_owned(),
                Some(interface_member(&design, "bus_b", "x"))
            ),
        ]
    );
    // An element of an instance array by its index, and an array of
    // interface ports by the whole array.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module pair(interface ib[2]); wire w = ib[1].x; endmodule ",
        "module top; bus_a arr[2](); leaf u(arr[1]); pair p(arr); endmodule",
    ));
    clean(&design);
    // A non-ANSI header lists its ports in order too.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(c, p); input c; bus_a p; wire w = p.x & c; endmodule ",
        "module top; logic c; bus_a a(); leaf u(c, a); endmodule",
    ));
    clean(&design);
    assert!(matches!(target(&design, "p.x"), Target::Symbol(_)));
    // An instance in a generate block.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; if (1) begin : g bus_a a(); leaf u(a); end endmodule",
    ));
    clean(&design);
}

#[test]
fn a_forwarded_modport_resolves_in_each_enclosing_instance() {
    for actual in ["p.m", ".q(p.m)"] {
        let design = resolve(&format!(
            "interface bus_a; wire x; modport m(input x); endinterface\n\
             interface bus_b; wire y; modport m(input y); endinterface\n\
             module leaf(interface q); wire w = q.x; endmodule\n\
             module mid(interface p); leaf u({actual}); endmodule\n\
             module top; bus_a a(); bus_b b(); mid first(a); mid second(b); endmodule",
        ));
        one_error(
            &design,
            &["t.sv:3:38: error: `x` is not declared in interface `bus_b` (q.x in the instance `top.second.u`)"],
        );
        assert_eq!(
            resolved_in(&design, "q.x"),
            [
                (
                    "top.first.u".to_owned(),
                    Some(interface_member(&design, "bus_a", "x"))
                ),
                ("top.second.u".to_owned(), None),
            ]
        );
    }
}

#[test]
fn a_forwarded_modport_is_checked_against_a_typed_port_in_each_instance() {
    let design = resolve(concat!(
        "interface bus_a; wire x; modport m(input x); endinterface\n",
        "interface bus_b; wire y; modport m(input y); endinterface\n",
        "module leaf(bus_a q); endmodule\n",
        "module mid(interface p); leaf u(p.m); endmodule\n",
        "module top; bus_a a(); bus_b b(); mid first(a); mid second(b); endmodule",
    ));
    one_error(
        &design,
        &["`p.m` is a modport of interface `bus_b`; the port `q` of `leaf` is an instance of interface `bus_a` (p.m in the instance `top.second.u`)"],
    );
}

#[test]
fn a_hierarchical_interface_actual_resolves_in_each_enclosing_instance() {
    let design = resolve(concat!(
        "interface bus_a; wire x; endinterface\n",
        "interface bus_b; wire y; endinterface\n",
        "module holder_a; bus_a a(); endmodule\n",
        "module holder_b; bus_b a(); endmodule\n",
        "module leaf(interface q); wire w = q.x; endmodule\n",
        "module mid; leaf u(holder.a); endmodule\n",
        "module left; holder_a holder(); mid m(); endmodule\n",
        "module right; holder_b holder(); mid m(); endmodule\n",
        "module top; left first(); right second(); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:5:38: error: `x` is not declared in interface `bus_b` (q.x in the instance `top.second.m.u`)"],
    );
    assert_eq!(
        resolved_in(&design, "q.x"),
        [
            (
                "top.first.m.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            ("top.second.m.u".to_owned(), None),
        ]
    );
}

#[test]
fn a_hierarchical_actual_reports_a_missing_modport_in_its_enclosing_instance() {
    for (actual, column) in [("h.p.m", 50), (".q(h.p.m)", 53)] {
        for (first, second, good, bad) in [
            ("a", "b", "top.first", "top.second"),
            ("b", "a", "top.second", "top.first"),
        ] {
            let design = resolve(&format!(
                "interface good; wire x; modport m(input x); endinterface\n\
                 interface bad; wire x; endinterface\n\
                 module holder(interface p); endmodule\n\
                 module leaf(interface q); wire w=q.x; endmodule\n\
                 module mid(interface p); holder h(p); leaf u({actual}); endmodule\n\
                 module top; good a(); bad b(); mid first({first}); mid second({second}); endmodule",
            ));
            one_error(&design, &[&format!(
                "t.sv:5:{column}: error: `m` is not declared in interface `bad` (h.p.m in the instance `{bad}`)"
            )]);
            let actual_sites = resolved_in(&design, "h.p.m");
            assert!(
                actual_sites.contains(&(good.into(), Some(interface_member(&design, "good", "m"))))
            );
            assert!(actual_sites.contains(&(bad.into(), None)));
            let sites = resolved_in(&design, "q.x");
            assert!(sites.contains(&(
                format!("{good}.u"),
                Some(interface_member(&design, "good", "x"))
            )));
            assert!(sites.contains(&(format!("{bad}.u"), None)));
        }
    }
}

#[test]
fn a_forwarded_typed_port_keeps_the_modport_selected_at_its_connection() {
    for (middle, top) in [
        ("leaf u(p);", "mid child(a.m);"),
        ("leaf u(.q(p));", "mid child(a.m);"),
        ("", "mid child(a.m); leaf u(child.p);"),
    ] {
        let design = resolve(&format!(
            "interface bus; wire x,y; modport m(input .sense(x)); endinterface\n\
             module leaf(interface q); wire a=q.sense, b=q.y; endmodule\n\
             module mid(bus p); wire v=p.sense; {middle} endmodule\n\
             module top; bus a(); {top} endmodule",
        ));
        one_error(
            &design,
            &["`y` is not declared in modport `m` of interface `bus`, the port `q` names (q.y)"],
        );
        let aliases = design.element_by_id(element(&design, "bus")).modports["m"]
            .aliases
            .unwrap();
        assert_eq!(
            target(&design, "q.sense"),
            Target::Symbol(design.symbols_of(aliases)["sense"])
        );
    }

    let design = resolve(concat!(
        "interface bus; wire x,y; modport m(input x); endinterface\n",
        "module leaf(interface q); wire w=q.y; endmodule\n",
        "module mid(bus p); leaf u(p); endmodule\n",
        "module top; bus a(); mid restricted(a.m); mid full(a); endmodule",
    ));
    one_error(&design, &["`y` is not declared in modport `m` of interface `bus`, the port `q` names (q.y in the instance `top.restricted.u`)"]);
    assert_eq!(
        resolved_in(&design, "q.y"),
        [
            (
                "top.full.u".into(),
                Some(interface_member(&design, "bus", "y"))
            ),
            ("top.restricted.u".into(), None),
        ]
    );
}

#[test]
fn a_forwarded_interface_member_uses_its_connected_instance() {
    for actual in ["p.pp", ".q(p.pp)", "top.b.pp"] {
        let design = resolve(&format!(
            "interface inner; wire x; endinterface\n\
             interface outer(interface pp); wire y; endinterface\n\
             module leaf(interface q); wire v=q.x, w=q.y; endmodule\n\
             module mid(interface p); leaf u({actual}); endmodule\n\
             module top; inner a(); outer b(a); mid m(b); endmodule"
        ));
        one_error(
            &design,
            &["t.sv:3:", "`y` is not declared in interface `inner`"],
        );
        assert_eq!(
            target(&design, "q.x"),
            interface_member(&design, "inner", "x")
        );
    }
    // Two instances of outer have the same declaration but different actuals for pp.
    let design = resolve(concat!(
        "interface a; wire x; endinterface interface b; wire x; endinterface\n",
        "interface outer(interface pp); endinterface\n",
        "module leaf(interface q); wire w=q.x; endmodule\n",
        "module mid(outer p); leaf u(p.pp); endmodule\n",
        "module top; a i(); b j(); outer o(i), t(j); mid m(o), n(t); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "q.x"),
        [
            ("top.m.u".into(), Some(interface_member(&design, "a", "x"))),
            ("top.n.u".into(), Some(interface_member(&design, "b", "x"))),
        ]
    );
}

#[test]
fn circular_interface_connections_report_once_at_the_actual() {
    for (instances, column, written) in [
        ("leaf u(u.p);", 8, "u.p"),
        ("leaf u(.p(u.p));", 11, "u.p"),
        ("leaf u(v.p), v(u.p);", 8, "v.p"),
    ] {
        let design = resolve(&format!(
            "module leaf(interface p); wire w=p.x; endmodule\nmodule top;\n{instances}\nendmodule"
        ));
        one_error(
            &design,
            &[&format!("t.sv:3:{column}:"), "circular", written],
        );
    }
}

// ---- a hierarchical reference to an interface (§25.3)

/// An interface, a module `holder` that instantiates it, and a module
/// `leaf` whose generic interface port `ib` reads `x`.
const THROUGH: &str = concat!(
    "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
    "module holder; bus_a a(); endmodule\n",
    "module leaf(interface ib); assign ib.x = 1; endmodule\n",
);

/// "... the hierarchical reference shall refer to an interface instance
/// and shall not resolve through an arrayed instance or a generate block"
/// (§25.3).
const NOT_THROUGH: &str = "shall refer to an interface instance and shall not resolve through an arrayed instance or a generate block";

/// The diagnostic of the actual `written`, which resolves through `what`
/// to the interface port `port` of `owner`.
fn resolves_through(written: &str, what: &str, port: &str, owner: &str) -> String {
    format!(
        "`{written}` resolves through the {what}; the actual of the interface port `{port}` of `{owner}` {NOT_THROUGH}"
    )
}

#[test]
fn a_hierarchical_actual_that_resolves_through_an_arrayed_instance_is_refused() {
    // Whatever index selects its element, and by position as by name.
    for (instance, connection, written, at) in [
        ("h[2]()", ".ib(h.a)", "h.a", "h.a"),
        ("h[2]()", ".ib(h[0].a)", "h[0].a", "h[0]"),
        ("h[2]()", "h.a", "h.a", "h.a"),
        ("h[2]()", "h[0].a", "h[0].a", "h[0]"),
        ("h[1:0]()", ".ib(h[1].a)", "h[1].a", "h[1]"),
        ("h[2]()", ".ib(h[0].a.m)", "h[0].a.m", "h[0]"),
        (
            "h[2]()",
            ".ib($root.top.h[0].a)",
            "$root.top.h[0].a",
            "h[0]",
        ),
    ] {
        one_error_at(
            &format!("{THROUGH}module top; holder {instance}; leaf u({connection}); endmodule\n"),
            4,
            at,
            &[resolves_through(
                written,
                "arrayed instance `h`",
                "ib",
                "leaf",
            )],
        );
    }
    // A port that declares its interface takes no such reference either.
    one_error_at(
        &format!(
            "{THROUGH}module typed(bus_a p); assign p.x = 1; endmodule\n\
             module top; bus_a b(); holder h[2](); leaf ok(.ib(b)); typed u(.p(h[0].a)); endmodule\n"
        ),
        5,
        "h[0]",
        &[resolves_through("h[0].a", "arrayed instance `h`", "p", "typed")],
    );
    // An interface port of the arrayed instance, and an array of interface
    // ports.
    one_error_at(
        &format!(
            "{THROUGH}module ports(interface p); endmodule\n\
             module top; bus_a b(); ports h[2](.p(b)); leaf u(.ib(h[0].p)); endmodule\n"
        ),
        5,
        "h[0]",
        &[resolves_through(
            "h[0].p",
            "arrayed instance `h`",
            "ib",
            "leaf",
        )],
    );
    one_error_at(
        &format!(
            "{THROUGH}module pair(interface ib[2]); endmodule\n\
             module top; bus_a b(); holder h[2](); leaf ok(.ib(b)); pair u(.ib(h.a)); endmodule\n"
        ),
        5,
        "h.a",
        &[resolves_through(
            "h.a",
            "arrayed instance `h`",
            "ib",
            "pair",
        )],
    );
    // The array is declared in an instance that encloses the reference.
    one_error_at(
        &format!(
            "{THROUGH}module top; mid m[2](); endmodule\n\
             module mid; bus_a a(); leaf u(.ib(m[0].a)); endmodule\n"
        ),
        5,
        "m[0]",
        &[resolves_through(
            "m[0].a",
            "arrayed instance `m`",
            "ib",
            "leaf",
        )],
    );
    // Under two parents, the instantiation is refused once.
    one_error_at(
        &format!(
            "{THROUGH}module mid; holder h[2](); leaf u(.ib(h[0].a)); endmodule\n\
             module top; mid first(); mid second(); endmodule\n"
        ),
        4,
        "h[0]",
        &[resolves_through(
            "h[0].a",
            "arrayed instance `h`",
            "ib",
            "leaf",
        )],
    );
}

#[test]
fn a_hierarchical_actual_that_resolves_through_a_generate_block_is_refused() {
    // A conditional block, a loop block with or without its index, and a
    // block nested in another.
    for (blocks, connection, written, what) in [
        (
            "if (1) begin : g bus_a a(); end ",
            "leaf u(.ib(g.a));",
            "g.a",
            "generate block `g`",
        ),
        (
            "if (1) begin : g bus_a a(); end ",
            "leaf u(g.a);",
            "g.a",
            "generate block `g`",
        ),
        (
            "if (1) begin : g bus_a a(); end ",
            "leaf u(.ib(g.a.m));",
            "g.a.m",
            "generate block `g`",
        ),
        (
            "case (1) 1: begin : g bus_a a(); end endcase ",
            "leaf u(.ib(g.a));",
            "g.a",
            "generate block `g`",
        ),
        (
            "if (1) begin : g if (1) begin : h bus_a a(); end end ",
            "leaf u(.ib(g.h.a));",
            "g.h.a",
            "generate block `g`",
        ),
        (
            "for (genvar i = 0; i < 2; i++) begin : blk bus_a a(); end ",
            "leaf u(.ib(blk[0].a));",
            "blk[0].a",
            "loop generate block `blk`",
        ),
        (
            "for (genvar i = 0; i < 2; i++) begin : blk bus_a a(); end ",
            "leaf u(.ib(blk.a));",
            "blk.a",
            "loop generate block `blk`",
        ),
    ] {
        one_error_at(
            &format!("{THROUGH}module top; {blocks}{connection} endmodule\n"),
            4,
            written,
            &[resolves_through(written, what, "ib", "leaf")],
        );
    }
    // Written in the block itself, the reference still resolves through it.
    one_error_at(
        &format!(
            "{THROUGH}module top; if (1) begin : g bus_a a(); leaf u(.ib(g.a)); end endmodule\n"
        ),
        4,
        "g.a",
        &[resolves_through("g.a", "generate block `g`", "ib", "leaf")],
    );
    // An array of interface ports.
    for actual in ["g.arr", "g.arr[0]"] {
        one_error_at(
            &format!(
                "{THROUGH}module pair(interface ib[2]); endmodule\n\
                 module top; if (1) begin : g bus_a arr[2](); leaf ok(.ib(arr[0])); end pair u(.ib({actual})); endmodule\n"
            ),
            5,
            actual,
            &[resolves_through(actual, "generate block `g`", "ib", "pair")],
        );
    }
}

#[test]
fn a_hierarchical_actual_through_what_is_neither_is_accepted() {
    // The reference refers to one interface instance (§25.3).
    for connection in [
        "h.a",
        ".ib(h.a)",
        "h.a.m",
        ".ib(h.a.m)",
        "top.h.a",
        ".ib($root.top.h.a)",
    ] {
        clean(&resolve(&format!(
            "{THROUGH}module top; holder h(); leaf u({connection}); endmodule\n"
        )));
    }
    // A modport selects a view of an interface instance array; the reference
    // does not resolve through the array to reach it (§25.5).
    for (formal, actual) in [
        ("interface p", "a[0].m"),
        ("interface p[2]", "a.m"),
        ("bus_a p", ".p(a[0].m)"),
    ] {
        clean(&resolve(&format!(
            "interface bus_a; logic x; modport m (input x); endinterface\n\
             module takes({formal}); endmodule\n\
             module top; bus_a a[2](); takes u({actual}); endmodule\n"
        )));
    }
    // An instance in a generate block connects an interface declared beside
    // it by its name (§25.3.3).
    clean(&resolve(&format!(
        "{THROUGH}module top; if (1) begin : g bus_a a(); leaf u(.ib(a)); end endmodule\n"
    )));
}

#[test]
fn what_is_not_an_interface_keeps_its_diagnostic_through_an_arrayed_instance() {
    // The reference is refused for what it refers to, not for its path.
    let program = concat!(
        "interface bus_a; logic x; endinterface\n",
        "module holder; bus_a a(); wire w; endmodule\n",
        "module leaf(interface ib); assign ib.x = 1; endmodule\n",
    );
    for actual in ["h[0].w", "h.w"] {
        one_error(
            &resolve(&format!(
                "{program}module top; holder h[2](); leaf u(.ib({actual})); endmodule\n"
            )),
            &[&format!(
                "`{actual}` is a net; the port `ib` of `leaf` is an interface port ({actual})"
            )],
        );
    }
    one_error_at(
        &format!(
            "{THROUGH}module top; if (1) begin : g bus_a a(); end leaf u(.ib(g.nope)); endmodule\n"
        ),
        4,
        "nope",
        &["`nope` is not declared in generate block `g` (g.nope)".to_owned()],
    );
}

#[test]
fn a_gate_connected_to_an_unused_interface_port_is_reported_at_the_gate() {
    for actual in ["h.b", "h[0].b"] {
        for connection in [actual.to_owned(), format!(".p({actual})")] {
            one_error_at(
                &format!(
                    "module holder; wire y, x; buf b(y,x); endmodule\n\
                     module leaf(interface p); endmodule\n\
                     module top; holder h[2](); leaf u({connection}); endmodule"
                ),
                3,
                "b)",
                &[format!(
                    "`{actual}` is a gate instance; the port `p` of `leaf` is an interface port"
                )],
            );
        }
    }
}

#[test]
fn renamed_interface_ports_check_their_external_connections() {
    let leaf = "interface bus; wire x,y; modport m(input y); endinterface\n\
                module leaf(.external(p)); bus p; wire y=p.x; endmodule\n";
    for (actual, column) in [("w", 20), (".external(w)", 30)] {
        let design = resolve(&format!(
            "{leaf}module top; wire w;\n            leaf u({actual}); endmodule"
        ));
        one_error(
            &design,
            &[
                &format!("t.sv:4:{column}:"),
                "`w` is a net",
                "the port `external` of `leaf` is an interface port",
            ],
        );
    }
    for actual in ["external", ".external(external)", ".external", ".*"] {
        let design = resolve(&format!(
            "{leaf}module top; bus external(); leaf u({actual}); endmodule"
        ));
        clean(&design);
        assert!(matches!(
            declared(&design, element(&design, "leaf"), "p"),
            SymbolKind::InterfacePort { .. }
        ));
    }
    for actual in ["b.m", ".external(b.m)"] {
        let design = resolve(&format!(
            "{leaf}module top; bus b(); leaf u({actual}); endmodule"
        ));
        one_error(&design, &["`x` is not declared in modport `m`", "(p.x)"]);
    }
    let design = resolve(&format!(
        "{leaf}module top; wire w; leaf u(.p(w)); endmodule"
    ));
    one_error(&design, &["port `p` is not declared by `leaf`"]);
}

#[test]
fn the_examples_of_the_standard_connect_a_modport_to_a_generic_port_by_position() {
    // §25.5.3: a modport of an interface instance is connected to a generic
    // interface port by position, and its members are read through it.
    let design = resolve(concat!(
        "interface simple_bus (input logic clk); logic req, gnt; ",
        "modport slave (input req, clk, output gnt); ",
        "modport master (input gnt, clk, output req); endinterface ",
        "module memMod(interface a); always @(posedge a.clk) a.gnt <= a.req; endmodule ",
        "module cpuMod(interface b); wire w = b.req & b.clk; endmodule ",
        "module top; logic clk; simple_bus sb_intf(clk); ",
        "memMod mem(sb_intf.slave); cpuMod cpu(sb_intf.master); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "a.gnt"),
        [(
            "top.mem".to_owned(),
            Some(interface_member(&design, "simple_bus", "gnt"))
        )]
    );
    assert_eq!(
        resolved_in(&design, "b.req"),
        [(
            "top.cpu".to_owned(),
            Some(interface_member(&design, "simple_bus", "req"))
        )]
    );
    // §25.5.4: a modport expression names a member of its own, and a
    // connection by position binds each as a connection by name does.
    let standard_2554 = |u1: &str, u2: &str| {
        resolve(&format!(
            "interface I; logic [7:0] r; const int x = 1; bit R; \
             modport A (output .P(r[3:0]), input .Q(x), R); \
             modport B (output .P(r[7:4]), input .Q(2), R); endinterface \
             module M (interface i); initial i.P = i.Q; endmodule \
             module top; I i1(); M u1({u1}); M u2({u2}); \
             initial #1 $display(\"%b\", i1.r); endmodule",
        ))
    };
    let positional = standard_2554("i1.A", "i1.B");
    let by_name = standard_2554(".i(i1.A)", ".i(i1.B)");
    clean(&positional);
    clean(&by_name);
    // The alias `name` the modport `modport` of interface `I` declares.
    let alias = |design: &Design, modport: &str, name: &str| {
        let aliases = design
            .element_by_id(element(design, "I"))
            .modports
            .get(modport)
            .and_then(|modport| modport.aliases)
            .unwrap();
        Some(Target::Symbol(
            *design.symbols_of(aliases).get(name).unwrap(),
        ))
    };
    for name in ["i.P", "i.Q"] {
        assert_eq!(resolved_in(&positional, name), resolved_in(&by_name, name));
    }
    assert_eq!(
        resolved_in(&positional, "i.P"),
        [
            ("top.u1".to_owned(), alias(&positional, "A", "P")),
            ("top.u2".to_owned(), alias(&positional, "B", "P")),
        ]
    );
}

#[test]
fn an_expression_that_is_not_an_interface_cannot_be_connected_by_position() {
    // A port that declares an interface takes that interface only
    // (§23.3.3.4), and what reaches an interface port by position is what
    // reaches it by name (§25.3).
    let design = resolve(
        "interface bus_a; logic x; endinterface\ninterface bus_b; logic x; endinterface\nmodule leaf(bus_a p);\n  wire w = p.x;\nendmodule\nmodule top;\n  bus_b b();\n  leaf u(b);\nendmodule",
    );
    one_error(
        &design,
        &["t.sv:8:10: error: `b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
    );
    let design = resolve(
        "module leaf(interface ib);\nendmodule\nmodule top;\n  wire w;\n  leaf u(w);\nendmodule",
    );
    one_error(
        &design,
        &["t.sv:5:10: error: `w` is a net; the port `ib` of `leaf` is an interface port (w)"],
    );
    let design = resolve(concat!(
        "module other; endmodule module leaf(interface ib); endmodule ",
        "module top; other o(); leaf u(o); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:92: error: `o` is an instance of module `other`; the port `ib` of `leaf` is an interface port (o)"],
    );
    // An expression that names nothing an interface port takes.
    let design =
        resolve("module leaf(interface ib);\nendmodule\nmodule top;\n  leaf u(1'b0);\nendmodule");
    one_error(
        &design,
        &["t.sv:4:10: error: `1'b0` is not an interface instance, a modport or an interface port; the port `ib` of `leaf` is an interface port (1'b0)"],
    );
    // A modport the connected interface lacks.
    let design = resolve(concat!(
        "interface bus_a; logic x; modport m (input x); endinterface interface bus_b; logic x; endinterface ",
        "module leaf(interface.m ib); assign ib.x = 1; endmodule ",
        "module top; bus_b b(); leaf u(b); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:186: error: interface `bus_b` has no modport `m`, which the port `ib` of `leaf` names (b)"],
    );
    // A non-ANSI interface port.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(c, p); input c; bus_a p; endmodule ",
        "module top; wire w; leaf u(w, w); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:117: error: `w` is a net; the port `p` of `leaf` is an interface port (w)"],
    );
    // Only the instances whose enclosing port gives another interface.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic y; endinterface ",
        "module mid(interface ib); leaf u(ib); endmodule ",
        "module leaf(bus_a q); wire w = q.x; endmodule ",
        "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:112: error: `ib` is an interface port of interface `bus_b`; the port `q` of `leaf` is an instance of interface `bus_a` (ib in the instance `top.m2.u`)"],
    );
    // Every instance of an instance array is connected the same way.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(bus_a p); wire w = p.x; endmodule ",
        "module top; wire w; leaf u[1:0](w); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:118: error: `w` is a net; the port `p` of `leaf` is an interface port (w)"],
    );
}

#[test]
fn attributes_on_blank_ordered_connections_leave_the_following_interface_in_place() {
    use iapyx_syntax::ast::{AstNode, PortConnection};

    let source = concat!(
        "interface bus; logic x; endinterface\n",
        "module leaf(input logic c, interface p, input logic d); wire y = p.x; endmodule\n",
        "module top; bus a(); leaf u((* keep *), a, (* keep *)); endmodule\n",
    );
    let parsed = iapyx_syntax::parse_systemverilog(source);
    assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));
    let connections = parsed
        .syntax()
        .descendants()
        .filter_map(PortConnection::cast);
    assert_eq!(
        connections
            .map(|connection| connection.is_empty())
            .collect::<Vec<_>>(),
        [true, false, true]
    );
    let design = resolve(source);
    clean(&design);
    assert_eq!(
        target(&design, "p.x"),
        interface_member(&design, "bus", "x")
    );
}

#[test]
fn attributed_named_connections_bind_to_the_named_interface_ports() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface\n",
        "interface bus_b; logic y; endinterface\n",
        "module leaf(bus_a p, bus_b q); wire x = p.x, y = q.y; endmodule\n",
        "module top; bus_a a(); bus_b b(); leaf u((* keep *) .\\q (b), (* keep *) .p(a)); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn empty_non_ansi_header_ports_keep_their_positions() {
    for (header, declarations, actuals, column, expected) in [
        (",p", "", ",w", 11, vec![None, Some("p")]),
        (
            "c,,p,",
            "input c;",
            "1'b0,,w,",
            16,
            vec![Some("c"), None, Some("p"), None],
        ),
    ] {
        let source = format!(
            "interface bus; endinterface\nmodule leaf({header}); {declarations} bus p; endmodule\n\
             module top; wire w;\n  leaf u({actuals});\nendmodule"
        );
        let parsed = iapyx_syntax::parse_systemverilog(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("t.sv"));

        let design = resolve(&source);
        let ports = &design.element_by_id(element(&design, "leaf")).port_order;
        assert_eq!(
            ports
                .iter()
                .map(|port| port.map(|id| design.symbol(id).name.as_str()))
                .collect::<Vec<_>>(),
            expected
        );
        one_error(&design, &[&format!("t.sv:4:{column}: error: `w` is a net; the port `p` of `leaf` is an interface port (w)")]);
    }
}

#[test]
fn an_attributed_positional_connection_reports_the_invalid_expression() {
    let design = resolve(concat!(
        "module leaf(interface p); endmodule\n",
        "module top;\n  leaf u((* keep *) 42);\nendmodule",
    ));
    assert_eq!(rendered(&design), [
        "t.sv:3:21: error: `42` is not an interface instance, a modport or an interface port; the port `p` of `leaf` is an interface port (42)",
    ]);
}

#[test]
fn parentheses_preserve_the_interface_actual() {
    for connection in ["(a)", "((a.m))", ".p((a))", ".p((a.m))"] {
        let design = resolve(&format!(
            "interface bus; logic x; modport m (input x); endinterface\n\
             module leaf(interface p); wire x = p.x; endmodule\n\
             module top; bus a(); leaf u({connection}); endmodule"
        ));
        clean(&design);
    }

    let design = resolve(concat!(
        "interface bus; logic x, y; modport m (input x); endinterface\n",
        "module leaf(interface p); wire y = p.y; endmodule\n",
        "module top; bus a(); leaf u((a.m)); endmodule",
    ));
    one_error(&design, &["`y`", "modport `m`"]);
}

#[test]
fn positional_and_named_port_connections_are_not_mixed_in_one_instantiation() {
    // "Positional and named module port connections shall not be mixed in
    // the same module instantiation" (§23.3.2): the first connection written
    // in the other form is reported.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(interface ib, input logic c); assign ib.x = c; endmodule ",
        "module top;\n  logic c; bus_a a();\n  leaf u(c, .ib(a));\n  leaf v(.ib(a), c);\nendmodule",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:3:13: error: positional and named port connections shall not be mixed in one instantiation of `leaf`",
            "t.sv:4:18: error: positional and named port connections shall not be mixed in one instantiation of `leaf`",
        ]
    );
    // The three forms of named connections may be mixed.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module leaf(interface ib, input logic c, input logic d); assign ib.x = c & d; endmodule ",
        "module top; logic c; logic d; bus_a ib(); leaf u(.ib(ib), .c, .*); endmodule",
    ));
    clean(&design);
}

#[test]
fn an_ordered_connection_with_no_port_at_its_position_is_reported() {
    // "The port expressions listed for the module instance shall be in the
    // same order as the ports listed in the module declaration" (§23.3.2.1):
    // an ordered connection past the last position of the header, an
    // expression or a blank, has no port to connect to, and each is
    // reported at the connection.
    let design = resolve(concat!(
        "module leaf(input logic a, input logic b); endmodule\n",
        "module top;\n",
        "  logic x, y;\n",
        "  leaf u(x, y, x);\n",
        "  leaf v(x, y, );\n",
        "  leaf w[1:0](x, y, , (* keep *) x);\n",
        "endmodule",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:4:16: error: `leaf` declares 2 ports; ordered connection 3 (`x`) has no port",
            "t.sv:5:16: error: `leaf` declares 2 ports; ordered connection 3 (blank) has no port",
            "t.sv:6:21: error: `leaf` declares 2 ports; ordered connection 3 (blank) has no port",
            "t.sv:6:34: error: `leaf` declares 2 ports; ordered connection 4 (`x`) has no port",
        ]
    );
    // An element that declares no port takes no ordered connection; an
    // empty list connects none.
    let design = resolve(concat!(
        "module leaf; endmodule\n",
        "module top; logic x; leaf u(x); leaf v(); leaf w( ); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:2:29: error: `leaf` declares no ports; ordered connection 1 (`x`) has no port"],
    );
    // A token literal is reported at the literal, even after an attribute
    // on another line.
    let design = resolve(concat!(
        "module leaf; endmodule\n",
        "module top;\n",
        "  leaf u((* keep *)\n",
        "         \"abc\");\n",
        "  leaf v(null);\n",
        "  leaf w((* keep *)\n",
        "         null);\n",
        "endmodule",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:4:10: error: `leaf` declares no ports; ordered connection 1 (`\"abc\"`) has no port",
            "t.sv:5:10: error: `leaf` declares no ports; ordered connection 1 (`null`) has no port",
            "t.sv:7:10: error: `leaf` declares no ports; ordered connection 1 (`null`) has no port",
        ]
    );
    // Fewer ordered connections than ports leave the rest unconnected,
    // which is no error here.
    let design = resolve(concat!(
        "module leaf(input logic a, input logic b); endmodule\n",
        "module top; logic x; leaf u(x); leaf v(, x); endmodule",
    ));
    clean(&design);
    // An empty slot of a non-ANSI header holds its position: a connection
    // there has a position, and one past it has no port.
    let design = resolve(concat!(
        "module leaf(, p); input p; endmodule\n",
        "module top; logic x, y, z; leaf u(x, y); leaf v(, x, z); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:2:54: error: `leaf` declares 2 ports; ordered connection 3 (`z`) has no port"],
    );
    // A concatenation in a non-ANSI header is one position, which names
    // no port; a connection past it has no port.
    let design = resolve(concat!(
        "module leaf({a, b}); input a; input b; endmodule\n",
        "module top; logic x, y; leaf u(x, y); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:2:35: error: `leaf` declares one port; ordered connection 2 (`y`) has no port"],
    );
    // An interface port is a position too, and a connection past the last
    // port of the header has none, whichever it would reach.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface\n",
        "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
        "module top; logic c; bus_a a(); leaf u(a, c, c); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:3:46: error: `leaf` declares 2 ports; ordered connection 3 (`c`) has no port"],
    );
    // A program is checked as a module is, each instance on its own.
    let design = resolve(concat!(
        "program leaf(input logic a); endprogram\n",
        "module top; logic x, y; leaf u(x, y), v(x, y, y); endmodule",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:2:35: error: `leaf` declares one port; ordered connection 2 (`y`) has no port",
            "t.sv:2:44: error: `leaf` declares one port; ordered connection 2 (`y`) has no port",
            "t.sv:2:47: error: `leaf` declares one port; ordered connection 3 (`y`) has no port",
        ]
    );
    // The names of a reported connection are still resolved.
    let design = resolve(concat!(
        "module leaf(input logic a, input logic b); endmodule\n",
        "module top; logic x, y; leaf u(x, y, z); endmodule",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:2:38: error: `leaf` declares 2 ports; ordered connection 3 (`z`) has no port",
            "t.sv:2:38: error: `z` is not declared: no declaration in this scope, its enclosing scopes, `$unit` or a package import",
        ]
    );
}

#[test]
fn a_typed_interface_port_takes_its_own_interface_only() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic x; endinterface ",
        "module leaf(bus_a p); endmodule module top; bus_b b(); leaf u(.p(b)); endmodule",
    ));
    one_error(
        &design,
        &["`b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
    );
    // An instance of the interface, a modport of it and an interface port of
    // the instantiating module each give the port its interface.
    let design = resolve(concat!(
        "interface bus_a; logic x; modport m (input x); endinterface ",
        "module leaf(bus_a p, bus_a q); wire w = p.x, y = q.x; endmodule ",
        "module mid(bus_a r); leaf u(.p(r), .q(r.m)); endmodule ",
        "module top; bus_a a(); mid m1(.r(a)); leaf u(.p(a), .q(a.m)); endmodule",
    ));
    clean(&design);
}

#[test]
fn a_generic_interface_port_takes_no_implicit_connection() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib); wire w = ib.x; endmodule ",
        "module top; bus_a ib(); leaf u(.ib); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:1:123: error: an implicit connection cannot give the generic interface port `ib` of `leaf` an interface; connect it by name, `.ib(expr)` (.ib)"],
    );
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib, input logic c); wire w = ib.x & c; endmodule ",
        "module top; logic c; bus_a ib(); leaf u(.*); endmodule",
    ));
    one_error(&design, &["connect it by name, `.ib(expr)` (.*)"]);
    let design = resolve(concat!(
        "module leaf(interface ib); wire w = ib.x; endmodule ",
        "module top; leaf u(.ib); endmodule",
    ));
    one_error(
        &design,
        &["an implicit connection cannot give the generic interface port `ib` of `leaf` an interface"],
    );
    // The other ports may still be connected implicitly (§25.3.3).
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib, input logic c); wire w = ib.x & c; endmodule ",
        "module top; logic c; bus_a b(); leaf u(.*, .ib(b)); endmodule",
    ));
    clean(&design);
}

#[test]
fn a_generic_interface_port_no_connection_gives_an_interface_is_reported_at_its_use() {
    let design = resolve("module top(interface ib); assign ib.x = 1; endmodule");
    one_error(
        &design,
        &["t.sv:1:34: error: `ib` is a generic interface port, and nothing is connected to it (ib.x)"],
    );
    let design = resolve("module leaf(interface ib); assign ib.x = 1; endmodule\nmodule top; leaf u(.ib()); endmodule");
    one_error(&design, &["nothing is connected to it (ib.x)"]);
    // A blank positional connection leaves the port unconnected (§23.3.2.1).
    let design = resolve("module leaf(interface ib, input logic c);\n  assign ib.x = c;\nendmodule\nmodule top;\n  logic c;\n  leaf u(, c);\nendmodule");
    one_error(
        &design,
        &["t.sv:2:10: error: `ib` is a generic interface port, and nothing is connected to it (ib.x)"],
    );
    // Only one of two instances is left without a connection.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib); wire w = ib.x; endmodule ",
        "module top; bus_a a(); leaf u(.ib(a)); leaf v(); endmodule",
    ));
    one_error(
        &design,
        &["`ib` is a generic interface port, and nothing is connected to it in the instance `top.v` (ib.x)"],
    );
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [
            (
                "top.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            ("top.v".to_owned(), None),
        ]
    );
    // A port nothing reads needs no interface.
    let design =
        resolve("module leaf(interface ib); wire w; endmodule module top; leaf u(); endmodule");
    clean(&design);
}

#[test]
fn a_generic_interface_port_passes_its_interface_down_through_ports() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module mid(interface ib); leaf u(.ib(ib)); endmodule ",
        "module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; bus_a a(); mid m(.ib(a)); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [(
            "top.m.u".to_owned(),
            Some(interface_member(&design, "bus_a", "x"))
        )]
    );
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic y; endinterface ",
        "module mid(interface ib); leaf u(.ib(ib)); endmodule ",
        "module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["`x` is not declared in interface `bus_b` (ib.x in the instance `top.m2.u`)"],
    );
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [
            (
                "top.m1.u".to_owned(),
                Some(interface_member(&design, "bus_a", "x"))
            ),
            ("top.m2.u".to_owned(), None),
        ]
    );
}

#[test]
fn a_generic_interface_port_connected_on_to_an_open_port_is_reported_at_its_use() {
    let design = resolve(concat!(
        "module mid(interface bus); leaf u(.ib(bus)); endmodule ",
        "module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; mid m(); endmodule",
    ));
    one_error(
        &design,
        &["`ib` is connected to the generic interface port `bus` of the instance `top.m`, which has nothing connected to it (ib.x)"],
    );
}

#[test]
fn a_modport_a_generic_interface_port_names_is_read_in_the_connected_interface() {
    let design = resolve(concat!(
        "interface bus_a; logic x; modport m (input x); endinterface interface bus_b; logic x; endinterface ",
        "module leaf(interface.m ib); assign ib.x = 1; endmodule ",
        "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["interface `bus_b` has no modport `m`, which the port `ib` of `leaf` names (b)"],
    );
    let design = resolve(concat!(
        "interface bus_a; logic x; logic y; modport m (input x); endinterface ",
        "module leaf(interface.m ib); wire w = ib.x, z = ib.y; endmodule ",
        "module top; bus_a a(); leaf u(.ib(a)); endmodule",
    ));
    one_error(
        &design,
        &["`y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y)"],
    );
    assert!(matches!(target(&design, "ib.x"), Target::Symbol(_)));
}

#[test]
fn a_modport_the_connection_names_restricts_a_generic_interface_port() {
    let design = resolve(concat!(
        "interface bus_a; logic x; logic y; modport m (input x); endinterface ",
        "interface bus_b; logic x; logic y; endinterface ",
        "module leaf(interface ib); wire w = ib.x, z = ib.y; endmodule ",
        "module top; bus_a a(); bus_b b(); leaf u(.ib(a.m)); leaf v(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["`y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y in the instance `top.u`)"],
    );
}

// "If a port connection specifies a modport list name in both the module
// instance and module header declaration, then the two modport list names
// shall be identical" (IEEE 1800 §25.5).

#[test]
fn a_connection_names_the_modport_the_port_names() {
    let bus = "interface bus; logic x, y; modport m(input x); modport n(input y); endinterface\n";
    for (formal, connection) in [
        ("bus.m p", ".p(a.n)"),
        ("bus.m p", "a.n"),
        ("interface.m p", ".p(a.n)"),
    ] {
        one_error(
            &resolve(&format!(
                "{bus}module leaf({formal}); wire w = p.x; endmodule\n\
                 module top; bus a(); leaf u({connection}); endmodule"
            )),
            &["`a.n` specifies modport `n` of interface `bus`; the port `p` of `leaf` specifies modport `m`, and the two shall be identical (a.n)"],
        );
    }
    // The same modport at the connection and in the header, and a connection
    // that names none, leave the port the modport it declares.
    for (formal, connection) in [
        ("bus.m p", ".p(a.m)"),
        ("bus.m p", "a.m"),
        ("bus.m p", "a"),
        ("interface.m p", ".p(a.m)"),
    ] {
        let design = resolve(&format!(
            "{bus}module leaf({formal}); wire w = p.x, z = p.y; endmodule\n\
             module top; bus a(); leaf u({connection}); endmodule"
        ));
        one_error(
            &design,
            &["`y` is not declared in modport `m` of interface `bus`, the port `p` names (p.y)"],
        );
        assert!(matches!(target(&design, "p.x"), Target::Symbol(_)));
    }
    // A port forwarded through a port carries its modport to the connection.
    for (forwarded, error) in [
        (
            "bus.n q",
            Some("`q` specifies modport `n` of interface `bus`; the port `p` of `leaf` specifies modport `m`, and the two shall be identical (q)"),
        ),
        ("bus.m q", None),
    ] {
        let design = resolve(&format!(
            "{bus}module leaf(bus.m p); endmodule\n\
             module mid({forwarded}); leaf u(.p(q)); endmodule\n\
             module top; bus a(); mid m(a); endmodule"
        ));
        match error {
            Some(error) => one_error(&design, &[error]),
            None => clean(&design),
        }
    }
    // A generic port takes the modport of each connection: the instance that
    // names another than the port's is reported, and the other is not.
    one_error_at(
        &format!(
            "{bus}module leaf(interface.m p); endmodule\n\
             module top; bus a(); bus b(); leaf u(.p(a.m)); leaf v(.p(b.n)); endmodule"
        ),
        3,
        "n",
        &["error: `b.n` specifies modport `n` of interface `bus`; the port `p` of `leaf` specifies modport `m`, and the two shall be identical (b.n)".to_owned()],
    );
    // The report is at the modport the connection names.
    one_error_at(
        &format!(
            "{bus}module leaf(bus.m p); endmodule\n\
             module top; bus a(); leaf u(.p(a.n)); endmodule"
        ),
        3,
        "n",
        &["error: `a.n` specifies modport `n` of interface `bus`".to_owned()],
    );
}

#[test]
fn an_interface_instance_array_is_connected_to_an_interface_port_by_its_index() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; bus_a arr[2](); leaf u(.ib(arr[1])); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [(
            "top.u".to_owned(),
            Some(interface_member(&design, "bus_a", "x"))
        )]
    );
    let design = resolve("interface bus_a; logic x; endinterface\nmodule leaf(interface ib); wire w = ib.x; endmodule\nmodule top; bus_a arr[2](); leaf u(.ib(arr)); endmodule");
    one_error(
        &design,
        &["t.sv:3:40: error: instance array `arr` requires an index (arr)"],
    );
    // An array of interface ports takes a whole instance array.
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib[2]); wire w = ib[1].x; endmodule ",
        "module top; bus_a arr[2](); leaf u(.ib(arr)); endmodule",
    ));
    clean(&design);
}

#[test]
fn an_array_port_reports_the_first_excess_index_on_an_interface_actual() {
    for (instance, actual, error) in [
        ("a()", "a[0]", "`a` is not an array and cannot be indexed"),
        (
            "a[2]()",
            "a[1][0]",
            "instance array `a` requires 1 index, found 2",
        ),
        (
            "a[2]()",
            "a[1][0].m",
            "instance array `a` requires 1 index, found 2",
        ),
    ] {
        for connection in [actual.to_owned(), format!(".p({actual})")] {
            let line = format!("module top; bus {instance}; leaf u({connection}); endmodule");
            let column = line.find("[0]").unwrap() + 1;
            let design = resolve(&format!(
                "interface bus; wire x; modport m(input x); endinterface\nmodule leaf(interface p[2]); wire w = p[0].x; endmodule\n{line}"
            ));
            one_error(&design, &[&format!("t.sv:3:{column}: error: {error}")]);
            assert_eq!(reference(&design, "p[0].x").target, None);
        }
    }
}

#[test]
fn an_array_port_can_select_the_modport_of_an_interface_array_row() {
    let connect = |dimensions, actual, reads| {
        resolve(&format!(
            "interface bus; wire x, hidden; modport m(input x); endinterface\nmodule leaf(interface p[2]); {reads} endmodule\nmodule top; bus a{dimensions}(); leaf u({actual}); endmodule"
        ))
    };
    for actual in ["a[0].m", ".p(a[0].m)"] {
        let design = connect("[2][2]", actual, "wire w = p[0].x, z = p[1].hidden;");
        one_error(&design, &["`hidden` is not declared in modport `m`"]);
        assert_eq!(
            target(&design, "p[0].x"),
            interface_member(&design, "bus", "x")
        );
    }

    // A range can be the array actual itself. Before a dot, each
    // select in the instance path must be a single index.
    clean(&connect("[2]", "a[0:1]", "wire w = p[0].x;"));
    one_error(
        &connect("[2][2]", "a[0:1].m", "wire w = p[0].x;"),
        &["a range select cannot select one element"],
    );
}

#[test]
fn a_select_on_a_modport_is_reported_at_the_select() {
    for (formal, instance, actual) in [
        ("interface p", "a()", "a.m[0]"),
        ("bus p", "a()", ".p(a.m[3:0])"),
        ("interface p", "a[2]()", "a[0].m[0]"),
        ("interface p[2]", "a[2]()", ".p(a.m[0])"),
    ] {
        let line = format!("module top; bus {instance}; leaf u({actual}); endmodule");
        let column = line.find("m[").unwrap() + 2;
        let design = resolve(&format!(
            "interface bus; wire x; modport m(input x); endinterface\nmodule leaf({formal}); endmodule\n{line}"
        ));
        one_error(
            &design,
            &[
                &format!("t.sv:3:{column}:"),
                "`m` is not an array and cannot be indexed",
            ],
        );
    }
}

#[test]
fn an_interface_array_can_connect_through_its_modport() {
    for (formal, actual, member) in [
        ("interface p[2]", "a.m", "p[0].x"),
        ("bus p[2]", ".p((a.m))", "p[1].x"),
        ("interface p", "a[0].m", "p.x"),
    ] {
        let design = resolve(&format!(
            "interface bus; wire x; modport m(input x); endinterface\nmodule leaf({formal}); wire y={member}; endmodule\nmodule top; bus a[2](); leaf u({actual}); endmodule"
        ));
        clean(&design);
        assert_eq!(
            target(&design, member),
            interface_member(&design, "bus", "x")
        );
    }

    let design = resolve(concat!(
        "interface bus; wire x, hidden; modport m(input x); endinterface\n",
        "module leaf(interface p[2]); wire y = p[0].x, z = p[1].hidden; endmodule\n",
        "module mid(interface q[2]); leaf u(q.m); endmodule\n",
        "module top; bus a[2](); mid v(a); endmodule",
    ));
    one_error(&design, &["`hidden` is not declared in modport `m`"]);
    assert_eq!(
        target(&design, "p[0].x"),
        interface_member(&design, "bus", "x")
    );

    for (formal, actual) in [
        ("interface p", "a.m"),
        ("interface p[2]", "a.x"),
        ("interface p[2]", "a.m.x"),
    ] {
        let design = resolve(&format!(
            "interface bus; wire x; modport m(input x); endinterface\nmodule leaf({formal}); endmodule\nmodule top; bus a[2](); leaf u({actual}); endmodule"
        ));
        one_error(&design, &["instance array `a` requires an index"]);
    }
}

#[test]
fn an_interface_port_array_takes_an_actual_with_as_many_dimensions() {
    // `@` marks the name the mismatch is reported at.
    let connect = |formal: &str, instance: &str, actual: &str, named: bool| {
        let member = if formal.contains("][") {
            "p[0][1].x"
        } else {
            "p[0].x"
        };
        let connection = if named {
            format!(".p({actual})")
        } else {
            actual.to_owned()
        };
        let line = format!("module top; bus a{instance}(); leaf u({connection}); endmodule",);
        let column = line.find('@').map_or(0, |at| at + 1);
        let design = resolve(&format!(
            "interface bus; wire x; modport m(input x); endinterface\nmodule leaf({formal}); wire w = {member}; endmodule\n{}",
            line.replace('@', "")
        ));
        (column, design)
    };
    let dimensions = |count: usize| {
        if count == 1 {
            "1 dimension".to_owned()
        } else {
            format!("{count} dimensions")
        }
    };
    for (formal, instance, actual, of_actual) in [
        (
            "interface p[2]",
            "[2][2]",
            "@a",
            "is an array of 2 dimensions",
        ),
        (
            "interface p[2]",
            "[2][2][2]",
            "@a[0]",
            "is an array of 2 dimensions",
        ),
        // A range select keeps its dimension (§25.3).
        (
            "interface p[2]",
            "[2][2]",
            "@a[0:1]",
            "is an array of 2 dimensions",
        ),
        (
            "interface p[2]",
            "[2][2]",
            "a.@m",
            "is an array of 2 dimensions",
        ),
        (
            "interface p[2][2]",
            "[2]",
            "@a",
            "is an array of 1 dimension",
        ),
        (
            "interface p[2][2]",
            "[2][2][2]",
            "@a[0][1]",
            "is an array of 1 dimension",
        ),
        (
            "interface p[2][2]",
            "[2][2][2]",
            "a[0][1].@m",
            "is an array of 1 dimension",
        ),
        ("interface p[2]", "[2]", "@a[0]", "is not an array"),
        ("interface p[2]", "[2]", "a[0].@m", "is not an array"),
    ] {
        for named in [true, false] {
            let (column, design) = connect(formal, instance, actual, named);
            let written = actual.replace('@', "");
            one_error(
                &design,
                &[&format!(
                    "t.sv:3:{column}: error: `{written}` {of_actual}; the port `p` of `leaf` is an array of {} of interface ports ({written})",
                    dimensions(formal.matches('[').count())
                )],
            );
        }
    }
    for (formal, instance, actual) in [
        ("interface p[2]", "[2]", "a"),
        ("interface p[2]", "[2][2]", "a[0]"),
        ("interface p[2]", "[2][2]", "a[0].m"),
        ("interface p[2][2]", "[2][2]", "a[0:1]"),
        ("interface p[2]", "[2]", "a[0:1]"),
        ("interface p[2]", "[4]", "a[0+:2]"),
    ] {
        for named in [true, false] {
            let (_, design) = connect(formal, instance, actual, named);
            clean(&design);
        }
    }
}

#[test]
fn the_dimensions_of_an_array_port_are_compared_for_every_connection() {
    // `@` marks the name the mismatch is reported at.
    let connect = |lines: &[&str]| {
        let columns: Vec<usize> = lines
            .iter()
            .map(|line| line.find('@').map_or(0, |at| at + 1))
            .collect();
        let program = lines.join("\n").replace('@', "");
        (columns, resolve(&program))
    };
    let (columns, design) = connect(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module top; bus a[2][2](); leaf u(.p(@a)); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)",
            columns[2]
        )],
    );
    // A port that declares another interface reports that first.
    let (columns, design) = connect(&[
        "interface bus; wire x; endinterface",
        "interface other; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module top; other a[2][2](); leaf u(.p(@a)); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:4:{}: error: `a` is an instance of interface `other`; the port `p` of `leaf` is an instance of interface `bus` (a)",
            columns[3]
        )],
    );
    // An implicit `.name` connection reads the name of the port.
    let (columns, design) = connect(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module top; bus p[2][2](); leaf u(@.p); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `p` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (p)",
            columns[2]
        )],
    );
    let (_, design) = connect(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module top; bus p[2](); leaf u(.p); endmodule",
    ]);
    clean(&design);
    // An interface port array forwarded through a port of the instantiating
    // element keeps its dimensions.
    let forwarded = |port: &str, instance: &str| {
        connect(&[
            "interface bus; wire x; endinterface",
            "module leaf(bus p[2]); wire w = p[0].x; endmodule",
            &format!("module mid(bus q{port}); leaf u(.p(@q)); endmodule"),
            &format!("module top; bus a{instance}(); mid v(.q(a)); endmodule"),
        ])
    };
    let (columns, design) = forwarded("[2][2]", "[2][2]");
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `q` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (q)",
            columns[2]
        )],
    );
    let (_, design) = forwarded("[2]", "[2]");
    clean(&design);
    // The instances of an instantiation connected wrongly are named unless
    // all of them are: `a.m` resolves upward in each instance of `mid`.
    let (columns, design) = connect(&[
        "interface bus; wire x; modport m(input x); endinterface",
        "module leaf(interface p[2]); wire w = p[0].x; endmodule",
        "module mid; leaf u(.p(a.@m)); endmodule",
        "module p1; bus a[2](); mid m(); endmodule",
        "module p2; bus a[2][2](); mid m(); endmodule",
        "module top; p1 x(); p2 y(); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `a.m` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a.m in the instance `top.y.m.u`)",
            columns[2]
        )],
    );
    // A non-ANSI port declares its dimensions in the body.
    let (columns, design) = connect(&[
        "interface bus; wire x; endinterface",
        "module leaf(p, c); bus p[2]; input c; endmodule",
        "module top; logic c; bus a[2][2](); leaf u(.p(@a), .c(c)); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)",
            columns[2]
        )],
    );
}

#[test]
fn each_dimension_of_an_array_port_has_the_size_of_the_actual() {
    // `@` marks the name the mismatch is reported at.
    let bus = "interface bus; wire x; modport m(input x); endinterface";
    let connect = |formal: &str, instance: &str, connection: &str| {
        let member = if formal.contains("][") {
            "p[0][1].x"
        } else {
            "p[0].x"
        };
        let line = format!("module top; bus a{instance}(); leaf u({connection}); endmodule");
        let column = line.find('@').map_or(0, |at| at + 1);
        let design = resolve(&format!(
            "{bus}\nmodule leaf({formal}); wire w = {member}; endmodule\n{}",
            line.replace('@', "")
        ));
        (column, design)
    };
    let mismatch = |written: &str, actual: &str, declared: &str| {
        format!(
            "error: `{written}` is an array of {actual}; the port `p` of `leaf` is an array of interface ports with {declared} ({written})"
        )
    };
    // A dimension of the port has the size of the dimension of the actual it
    // corresponds to (§23.3.3.5): a whole array by name or by position and
    // the array a modport selects, a range of the size it selects, and each
    // dimension of a multidimensional port and of a subarray.
    for (formal, instance, connection, written, actual, declared) in [
        (
            "interface p[2]",
            "[3]",
            ".p(@a)",
            "a",
            "3 elements",
            "2 elements",
        ),
        (
            "interface p[2]",
            "[3]",
            "@a",
            "a",
            "3 elements",
            "2 elements",
        ),
        ("bus p[2]", "[3]", ".p(@a)", "a", "3 elements", "2 elements"),
        (
            "interface p[1]",
            "[2]",
            ".p(@a)",
            "a",
            "2 elements",
            "1 element",
        ),
        // The report is at the last name of the expression.
        (
            "interface p[2]",
            "[3]",
            ".p(a.@m)",
            "a.m",
            "3 elements",
            "2 elements",
        ),
        (
            "interface p[4]",
            "[2]",
            ".p(@a[0:1])",
            "a[0:1]",
            "2 elements",
            "4 elements",
        ),
        (
            "interface p[3]",
            "[2]",
            ".p(@a[0:1])",
            "a[0:1]",
            "2 elements",
            "3 elements",
        ),
        (
            "interface p[3]",
            "[4]",
            ".p(@a[1+:2])",
            "a[1+:2]",
            "2 elements",
            "3 elements",
        ),
        (
            "interface p[3]",
            "[4]",
            ".p(@a[2-:2])",
            "a[2-:2]",
            "2 elements",
            "3 elements",
        ),
        // A dimension written as a range has its size, whichever way it runs.
        (
            "bus p[0:1]",
            "[0:2]",
            ".p(@a)",
            "a",
            "3 elements",
            "2 elements",
        ),
        (
            "bus p[1:0]",
            "[0:2]",
            ".p(@a)",
            "a",
            "3 elements",
            "2 elements",
        ),
        (
            "interface p[2]",
            "[0:2]",
            ".p(@a)",
            "a",
            "3 elements",
            "2 elements",
        ),
        (
            "interface p[2][3]",
            "[2][2]",
            ".p(@a)",
            "a",
            "2x2 elements",
            "2x3 elements",
        ),
        (
            "interface p[2][2]",
            "[2][3]",
            ".p(@a)",
            "a",
            "2x3 elements",
            "2x2 elements",
        ),
        (
            "interface p[3]",
            "[2][2]",
            ".p(@a[0])",
            "a[0]",
            "2 elements",
            "3 elements",
        ),
        (
            "interface p[3]",
            "[2][2]",
            ".p(@a[0:1][0])",
            "a[0:1][0]",
            "2 elements",
            "3 elements",
        ),
        (
            "interface p[3]",
            "[2][2]",
            ".p(@a[1][0:1])",
            "a[1][0:1]",
            "2 elements",
            "3 elements",
        ),
        (
            "interface p[2][2]",
            "[3][2][3]",
            ".p(@a[0:2][1][0:1])",
            "a[0:2][1][0:1]",
            "3x2 elements",
            "2x2 elements",
        ),
    ] {
        let (column, design) = connect(formal, instance, connection);
        one_error(
            &design,
            &[&format!(
                "t.sv:3:{column}: {}",
                mismatch(written, actual, declared)
            )],
        );
    }
    for (formal, instance, connection) in [
        ("interface p[2]", "[2]", ".p(a)"),
        ("interface p[2]", "[2]", "a"),
        ("bus p[1:0]", "[0:1]", ".p(a)"),
        // A range of the size of the port's dimension.
        ("interface p[2]", "[4]", ".p(a[0:1])"),
        ("interface p[2]", "[4]", ".p(a[2:3])"),
        ("interface p[3]", "[4]", ".p(a[1+:3])"),
        ("interface p[2][2]", "[2][2]", ".p(a)"),
        ("interface p[2]", "[2][2]", ".p(a[0])"),
        ("interface p[2]", "[2][2]", ".p(a[0:1][0])"),
        ("interface p[2]", "[2][2]", ".p(a[1][0:1])"),
        ("interface p[2][2]", "[3][2][3]", ".p(a[0:1][1][0:1])"),
        ("interface p[2]", "[3][2]", ".p(a[1].m)"),
    ] {
        let (_, design) = connect(formal, instance, connection);
        clean(&design);
    }

    // The program of `lines`, which reports `expected` at the `@` of its
    // line `line`.
    fn reported(lines: &[&str], line: usize, expected: &str) {
        let column = lines[line - 1].find('@').unwrap() + 1;
        one_error(
            &resolve(&lines.join("\n").replace('@', "")),
            &[&format!("t.sv:{line}:{column}: {expected}")],
        );
    }
    let interface = "interface bus; wire x; endinterface";
    let leaf = "module leaf(interface p[2]); wire w = p[0].x; endmodule";
    let wrong = |written: &str| {
        format!(
            "error: `{written}` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements ({written})"
        )
    };
    // An implicit `.name` connection reads the array of the port's name.
    reported(
        &[
            interface,
            "module leaf(bus p[2]); wire w = p[0].x; endmodule",
            "module top; bus p[3](); leaf u(@.p); endmodule",
        ],
        3,
        &wrong("p"),
    );
    // The size is the value of the dimension expression in the instance: a
    // parameter of the port's element, overridden or not, gives the port's
    // size, and one of the instantiating element gives the actual's.
    let parameterized =
        "module leaf #(parameter N = 2)(interface p[N]); wire w = p[0].x; endmodule";
    for (port, top, expected) in [
        (
            parameterized,
            "module top; bus a[3](); leaf #(.N(2)) u(.p(@a)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        (
            parameterized,
            "module top; bus a[3](); leaf u(.p(@a)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        (
            parameterized,
            "module top; bus a[3](); leaf #(.N(3)) u(.p(@a)); endmodule",
            None,
        ),
        (
            leaf,
            "module top; parameter N = 3; bus a[N](); leaf u(.p(@a)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        (
            leaf,
            "module top; localparam N = 3; bus a[N-1:0](); leaf u(.p(@a)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        (
            leaf,
            "module top; localparam N = 2; bus a[N](); leaf u(.p(@a)); endmodule",
            None,
        ),
        (
            "module leaf #(parameter N = 4)(interface p[$clog2(N)]); wire w = p[0].x; endmodule",
            "module top; bus a[3](); leaf u(.p(@a)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        (
            "module leaf #(parameter W = 1)(bus p[2*W+1]); wire w = p[0].x; endmodule",
            "module top; parameter N = 2; bus a[N+2](); leaf #(.W(1)) u(.p(@a)); endmodule",
            Some(("a", "4 elements", "3 elements")),
        ),
        (
            "module leaf #(parameter W = 1)(bus p[2*W+1]); wire w = p[0].x; endmodule",
            "module top; parameter N = 2; bus a[N+1](); leaf u(.p(@a)); endmodule",
            None,
        ),
        // The range of a select is read at the connection.
        (
            leaf,
            "module top; parameter W = 3; bus a[4](); leaf u(.p(@a[0:W-1])); endmodule",
            Some(("a[0:W-1]", "3 elements", "2 elements")),
        ),
        // A non-ANSI port declares its dimensions in the body.
        (
            "module leaf(p, c); bus p[2]; input c; endmodule",
            "module top; logic c; bus a[3](); leaf u(.p(@a), .c(c)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        // An interface written as a typed declarator is an instance array.
        (
            leaf,
            "module top; parameter N = 3; bus a[N]; leaf u(.p(@a)); endmodule",
            Some(("a", "3 elements", "2 elements")),
        ),
        // An interface port array forwarded through a port keeps its size,
        // a generic one included.
        (
            "module leaf(bus p[2]); wire w = p[0].x; endmodule",
            "module mid(bus q[3]); leaf u(.p(@q)); endmodule\nmodule top; bus a[3](); mid v(.q(a)); endmodule",
            Some(("q", "3 elements", "2 elements")),
        ),
        (
            leaf,
            "module mid(interface q[3]); leaf u(.p(@q)); endmodule\nmodule top; bus a[3](); mid v(.q(a)); endmodule",
            Some(("q", "3 elements", "2 elements")),
        ),
        (
            "module leaf(bus p[2]); wire w = p[0].x; endmodule",
            "module mid(bus q[2]); leaf u(.p(@q)); endmodule\nmodule top; bus a[2](); mid v(.q(a)); endmodule",
            None,
        ),
    ] {
        let lines = [interface, port, top];
        let design = resolve(&lines.join("\n").replace('@', ""));
        if let Some((written, actual, declared)) = expected {
            let column = top.find('@').unwrap() + 1;
            one_error(
                &design,
                &[&format!(
                    "t.sv:3:{column}: error: `{written}` is an array of {actual}; the port `p` of `leaf` is an array of interface ports with {declared} ({written})"
                )],
            );
        } else {
            clean(&design);
        }
    }
    // A declaration in a generate block is read in the block's scope.
    reported(
        &[
            interface,
            leaf,
            "module top;",
            "  if (1) begin : g",
            "    localparam W = 3; bus a[W]();",
            "    leaf u(.p(@a));",
            "  end",
            "endmodule",
        ],
        6,
        &wrong("a"),
    );
    // A hierarchical actual has the size its declaration gives it in the
    // instance it is declared in.
    let typed = "module leaf(bus p[2]); wire w = p[0].x; endmodule";
    let holder = "module holder; parameter H = 3; bus a[H](); endmodule";
    reported(
        &[
            interface,
            typed,
            holder,
            "module top; parameter H = 2; holder h(); leaf u(.p(h.@a)); endmodule",
        ],
        4,
        "error: `h.a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (h.a)",
    );
    let design = resolve(&format!(
        "{interface}\n{typed}\n{holder}\nmodule top; parameter H = 3; holder #(.H(2)) h(); leaf u(.p(h.a)); endmodule"
    ));
    clean(&design);
    // A port of an interface is compared too.
    reported(
        &[
            interface,
            "interface outer(bus p[2]); wire w = p[0].x; endinterface",
            "module top; bus a[3](); outer o(.p(@a)); endmodule",
        ],
        3,
        "error: `a` is an array of 3 elements; the port `p` of `outer` is an array of interface ports with 2 elements (a)",
    );
}

#[test]
fn the_size_of_an_array_port_dimension_is_compared_in_each_instance() {
    // `@` marks the name the mismatch is reported at.
    let program = |lines: &[&str]| {
        let columns: Vec<usize> = lines
            .iter()
            .map(|line| line.find('@').map_or(0, |at| at + 1))
            .collect();
        (columns, resolve(&lines.join("\n").replace('@', "")))
    };
    // A parameter overridden in one instance of the element gives the actual
    // another size there; the instance is named unless all are so.
    let (columns, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module mid; parameter N = 2; bus a[N](); leaf u(.p(@a)); endmodule",
        "module top; mid m1(); mid #(.N(3)) m2(); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a in the instance `top.m2.u`)",
            columns[2]
        )],
    );
    let (columns, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module mid; parameter N = 2; bus a[N](); leaf u(.p(@a)); endmodule",
        "module p1; mid m(); endmodule",
        "module p2; mid #(.N(3)) m(); endmodule",
        "module top; p1 x(); p2 y(); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: `a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a in the instance `top.y.m.u`)",
            columns[2]
        )],
    );
    // Each iteration of a loop that repeats the instantiation is compared
    // with its own sizes: a port and an actual that take the index of the
    // iteration agree in every one.
    let (_, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf #(parameter N)(interface p[N]); wire w = p[0].x; endmodule",
        "module top;",
        "  for (genvar i = 1; i <= 3; i++) begin : g",
        "    bus a[i]();",
        "    leaf #(.N(i)) u(.p(a));",
        "  end",
        "endmodule",
    ]);
    clean(&design);
    // A size that differs in an iteration is reported for the instance,
    // with the first iteration that differs.
    let (columns, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf(interface p[2]); wire w = p[0].x; endmodule",
        "module top;",
        "  for (genvar i = 0; i < 3; i++) begin : g",
        "    localparam W = i + 2; bus a[W]();",
        "    leaf u(.p(@a));",
        "  end",
        "endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:6:{}: error: `a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)",
            columns[5]
        )],
    );
}

// A range select on the actual of an interface port names every element of
// the dimension from its lowest to its highest index, and "the expression
// shall evaluate to one of the legal index values of the array" (IEEE 1800
// §23.6): an index that is none selects no instance of the interface, and
// what the port takes shall be one (§25.3).

/// The diagnostic of a range select on an interface actual that reaches
/// past the dimension it selects (IEEE 1800 §23.6): the index `index`, which
/// is no legal index of `what`, whose legal index values are `values`, in
/// the range select `range` of the path `text`.
fn reaches_past(index: &str, range: &str, what: &str, values: &str, text: &str) -> String {
    format!(
        "index {index} of the range select `{range}` of {what} is out of range: {values} ({text})"
    )
}

#[test]
fn a_range_select_on_an_interface_actual_is_compared_with_its_dimension() {
    // `@` marks the range select the report is at.
    let connect = |formal: &str, instance: &str, connection: &str| {
        let member = if formal.contains("][") {
            "p[0][0].x"
        } else {
            "p[0].x"
        };
        let line = format!("module top; bus a{instance}(); leaf u({connection}); endmodule");
        let column = line.find('@').map_or(0, |at| at + 1);
        let design = resolve(&format!(
            "interface bus; wire x; endinterface\nmodule leaf({formal}); wire w = {member}; endmodule\n{}",
            line.replace('@', "")
        ));
        (column, design)
    };
    let past = |index: &str, range: &str, values: &str, written: &str| {
        format!(
            "error: {}",
            reaches_past(
                index,
                range,
                "instance array `a`",
                &format!("its elements are indexed {values}"),
                written
            )
        )
    };
    // By name and by position, at a port that declares its interface and at
    // a generic one; a dimension counts from zero or from either bound; the
    // index reported is the first bound of the range that is no legal index.
    for (formal, instance, connection, index, range, values, written) in [
        (
            "bus p[4]",
            "[4]",
            ".p(a@[5:2])",
            "5",
            "[5:2]",
            "from 0 to 3",
            "a[5:2]",
        ),
        (
            "bus p[4]",
            "[4]",
            "a@[5:2]",
            "5",
            "[5:2]",
            "from 0 to 3",
            "a[5:2]",
        ),
        (
            "interface p[4]",
            "[4]",
            ".p(a@[5:2])",
            "5",
            "[5:2]",
            "from 0 to 3",
            "a[5:2]",
        ),
        (
            "bus p[4]",
            "[4:1]",
            ".p(a@[5:2])",
            "5",
            "[5:2]",
            "from 1 to 4",
            "a[5:2]",
        ),
        (
            "bus p[4]",
            "[4]",
            ".p(a@[0:4])",
            "4",
            "[0:4]",
            "from 0 to 3",
            "a[0:4]",
        ),
        // Both bounds past the dimension: the lower one is reported.
        (
            "bus p[4]",
            "[4]",
            ".p(a@[5:6])",
            "5",
            "[5:6]",
            "from 0 to 3",
            "a[5:6]",
        ),
        // An indexed range names the index its width reaches, upward or
        // downward of its base, whichever way the dimension runs.
        (
            "bus p[4]",
            "[8]",
            ".p(a@[6+:4])",
            "9",
            "[6+:4]",
            "from 0 to 7",
            "a[6+:4]",
        ),
        (
            "bus p[4]",
            "[8]",
            ".p(a@[2-:4])",
            "-1",
            "[2-:4]",
            "from 0 to 7",
            "a[2-:4]",
        ),
        (
            "bus p[4]",
            "[4:1]",
            ".p(a@[4+:4])",
            "7",
            "[4+:4]",
            "from 1 to 4",
            "a[4+:4]",
        ),
        // The range selects the second dimension.
        (
            "bus p[2][4]",
            "[2][4]",
            ".p(a[1]@[5:2])",
            "5",
            "[5:2]",
            "from 0 to 3",
            "a[1][5:2]",
        ),
        // The sizes agree and the range still reaches past the dimension.
        (
            "interface p[3]",
            "[2]",
            ".p(a@[0:2])",
            "2",
            "[0:2]",
            "from 0 to 1",
            "a[0:2]",
        ),
    ] {
        let (column, design) = connect(formal, instance, connection);
        one_error(
            &design,
            &[&format!(
                "t.sv:3:{column}: {}",
                past(index, range, values, written)
            )],
        );
        assert_eq!(reference(&design, written).target, None, "{written}");
    }
    // A range within the dimension is read, and the member through the port
    // resolves to the interface: one that covers the whole array, written
    // in either order, one within it, an indexed one and one on the second
    // dimension.
    for (formal, instance, connection) in [
        ("bus p[4]", "[8]", ".p(a[3:6])"),
        ("bus p[4]", "[4]", "a[3:0]"),
        ("bus p[4]", "[4]", "a[0:3]"),
        ("bus p[4]", "[4:1]", ".p(a[4:1])"),
        ("bus p[4]", "[8]", ".p(a[4+:4])"),
        ("bus p[4]", "[8]", ".p(a[3-:4])"),
        ("bus p[2]", "[4]", ".p(a[1:0])"),
        ("interface p[4]", "[4]", ".p(a[3:0])"),
        ("bus p[2]", "[2][4]", ".p(a[1][0:1])"),
    ] {
        let (_, design) = connect(formal, instance, connection);
        clean(&design);
        let member = if formal.contains("][") {
            "p[0][0].x"
        } else {
            "p[0].x"
        };
        assert_eq!(
            target(&design, member),
            Target::Symbol(design.symbols_of(body(&design, "bus"))["x"])
        );
    }
}

#[test]
fn an_indexed_range_on_an_interface_actual_checks_indices_at_integer_limits() {
    for (limit, literal, operator) in [
        (i128::MAX, "7fff_ffff_ffff_ffff_ffff_ffff_ffff_ffff", "+:"),
        (i128::MIN, "8000_0000_0000_0000_0000_0000_0000_0000", "-:"),
    ] {
        let connect = |dimension: &str, select: &str| {
            format!(
                "interface bus; endinterface\n\
                 module leaf(bus p[1]); endmodule\n\
                 module top;\n\
                 localparam B = 128'sh{literal};\n\
                 bus a{dimension}();\n\
                 leaf u(.p(a{select}));\n\
                 endmodule"
            )
        };
        let single = format!("[B{operator}1]");
        let program = connect("[4]", &single);
        one_error_at(
            &program,
            6,
            &single,
            &[reaches_past(
                &limit.to_string(),
                &single,
                "instance array `a`",
                "its elements are indexed from 0 to 3",
                &format!("a{single}"),
            )],
        );
        clean(&resolve(&connect("[B:B]", &single)));

        // The base is legal but the other endpoint is beyond the limit.
        let pair = format!("[B{operator}2]");
        let program = connect("[B:B]", &pair);
        one_error_at(
            &program,
            6,
            &pair,
            &[format!(
                "an endpoint of the range select `{pair}` of instance array `a` is out of range: its elements are indexed {limit}"
            )],
        );
    }
}

#[test]
fn an_indexed_range_on_an_interface_actual_requires_a_positive_width() {
    for (base, operator) in [(0, "+:"), (3, "-:")] {
        for width in [0, -1] {
            let program = format!(
                "interface bus; endinterface\n\
                 module leaf(bus p[1]); endmodule\n\
                 module top; localparam W = {width};\n\
                 bus a[4](); leaf u(.p(a[{base}{operator}W])); endmodule"
            );
            one_error_at(
                &program,
                4,
                "W]",
                &[format!("must have a positive width, found {width}")],
            );
        }
    }
}

#[test]
fn an_indexed_range_on_an_interface_actual_checks_width_without_known_bounds() {
    // The plan cannot read cfg::N or cfg::B. The literal width alone proves
    // an indexed range invalid, including in a later dimension or a port
    // forwarded through another port.
    for (declaration, actual, tail, what) in [
        (
            "module top; bus a[cfg::N]();",
            "a",
            "endmodule",
            "instance array",
        ),
        (
            "module top; bus a[2][cfg::N]();",
            "a[1]",
            "endmodule",
            "instance array",
        ),
        (
            "module mid(bus a[cfg::N]);",
            "a",
            "endmodule\nmodule top; bus b[4](); mid m(.a(b)); endmodule",
            "interface port array",
        ),
    ] {
        for operator in ["+:", "-:"] {
            let connect = |base: &str, width: &str| {
                format!(
                    "package cfg; parameter int N = 4; parameter int B = 1; endpackage\n\
                     interface bus; endinterface\n\
                     module leaf(bus p[1]); endmodule\n\
                     {declaration}\n\
                     leaf u(.p({actual}[{base}{operator}{width}]));\n\
                     {tail}"
                )
            };
            for base in ["cfg::B", "1"] {
                for width in ["0", "-1"] {
                    one_error_at(
                        &connect(base, width),
                        5,
                        &format!("{width}]"),
                        &[
                            format!("of {what} `a`"),
                            format!("must have a positive width, found {width}"),
                        ],
                    );
                }
                clean(&resolve(&connect(base, "1")));
            }
        }
    }
}

#[test]
fn a_range_select_with_an_unevaluated_operand_still_checks_its_known_endpoint() {
    // `cfg::LO` is 2 and `cfg::ONE` is 1, but the plan gives neither a value
    // here; the literal alone proves the first four connections invalid.
    let connect = |dimension: &str, port: &str, select: &str| {
        format!(
            "package cfg; parameter int LO = 2; parameter int ONE = 1; endpackage\n\
             interface bus; endinterface\n\
             module leaf(bus p{port}); endmodule\n\
             module top;\n\
             bus a{dimension}();\n\
             leaf u(.p(a{select}));\n\
             endmodule"
        )
    };
    for (dimension, port, select) in [
        ("[3:0]", "[4]", "[5:cfg::LO]"),
        ("[0:3]", "[4]", "[cfg::LO:5]"),
        ("[0:3]", "[1]", "[5+:cfg::ONE]"),
        ("[0:3]", "[1]", "[5-:cfg::ONE]"),
    ] {
        one_error_at(
            &connect(dimension, port, select),
            6,
            select,
            &[format!(
                "the range select `{select}` of instance array `a` is out of range"
            )],
        );
    }
    // The known endpoint is legal, so nothing proves the connection invalid.
    clean(&resolve(&connect("[3:0]", "[2]", "[3:cfg::LO]")));
}

#[test]
fn a_range_select_on_an_interface_actual_is_compared_in_each_instance_and_iteration() {
    // `@` marks the range select the report is at.
    let program = |lines: &[&str]| {
        let columns: Vec<usize> = lines
            .iter()
            .map(|line| line.find('@').map_or(0, |at| at + 1))
            .collect();
        (columns, resolve(&lines.join("\n").replace('@', "")))
    };
    // A parameter overridden in one instance of the element gives the
    // actual another extent there; the instance is named unless all are so.
    let (columns, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[3]); wire w = p[0].x; endmodule",
        "module mid; parameter N = 4; bus a[N](); leaf u(.p(a@[0:2])); endmodule",
        "module top; mid m1(); mid #(.N(2)) m2(); endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{}: error: {}",
            columns[2],
            reaches_past(
                "2",
                "[0:2]",
                "instance array `a`",
                "its elements are indexed from 0 to 1",
                "a[0:2] in the instance `top.m2`"
            )
        )],
    );
    // The bound is a parameter of the connection's scope, read in each
    // instance: the range and the port's dimension take it there.
    let (_, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf #(parameter W)(bus p[W]); wire w = p[0].x; endmodule",
        "module mid; parameter N = 4; bus a[4](); leaf #(.W(N)) u(.p(a[0:N-1])); endmodule",
        "module top; mid m1(); mid #(.N(2)) m2(); endmodule",
    ]);
    clean(&design);
    // Each iteration of a loop that repeats the instantiation is compared
    // with the extent of that iteration: the first that fails is named.
    let (columns, design) = program(&[
        "interface bus; wire x; endinterface",
        "module leaf(bus p[2]); wire w = p[0].x; endmodule",
        "module top;",
        "  for (genvar i = 1; i <= 3; i++) begin : g",
        "    bus a[i*2]();",
        "    leaf u(.p(a@[0:i+1]));",
        "  end",
        "endmodule",
    ]);
    one_error(
        &design,
        &[&format!(
            "t.sv:6:{}: error: {}",
            columns[5],
            reaches_past(
                "2",
                "[0:i+1]",
                "instance array `a`",
                "its elements are indexed from 0 to 1",
                "a[0:i+1] in the generate block `top.g[1]`"
            )
        )],
    );
    // An interface port array forwarded through a port, an array of
    // instances each taking the actual, and a hierarchical actual.
    for (lines, line, index, range, what, values, written) in [
        (
            vec![
                "interface bus; wire x; endinterface",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule",
                "module mid(bus q[4]); leaf u(.p(q@[5:2])); endmodule",
                "module top; bus a[4](); mid m(.q(a)); endmodule",
            ],
            3,
            "5",
            "[5:2]",
            "interface port array `q`",
            "its elements are indexed from 0 to 3",
            "q[5:2]",
        ),
        (
            vec![
                "interface bus; wire x; endinterface",
                "module leaf(bus p); wire w = p.x; endmodule",
                "module top; bus a[4](); leaf u[4](.p(a@[5:2])); endmodule",
            ],
            3,
            "5",
            "[5:2]",
            "instance array `a`",
            "its elements are indexed from 0 to 3",
            "a[5:2]",
        ),
        (
            vec![
                "interface bus; wire x; endinterface",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule",
                "module sub; bus a[4](); endmodule",
                "module top; sub s(); leaf u(.p(s.a@[5:2])); endmodule",
            ],
            4,
            "5",
            "[5:2]",
            "instance array `a`",
            "its elements are indexed from 0 to 3",
            "s.a[5:2]",
        ),
    ] {
        let (columns, design) = program(&lines);
        one_error(
            &design,
            &[&format!(
                "t.sv:{line}:{}: error: {}",
                columns[line - 1],
                reaches_past(index, range, what, values, written)
            )],
        );
    }
    // A hierarchical actual within the extent of the instance it is
    // declared in is read.
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
        "module sub; bus a[4](); endmodule\n",
        "module top; sub s(); leaf u(.p(s.a[3:0])); endmodule\n",
    )));
    // A bound whose value the elaboration plan cannot read is not compared:
    // one naming a parameter of a package and one that is not constant.
    for (prefix, connection) in [
        (
            "package pk; parameter N = 3; endpackage\nimport pk::*;\n",
            ".p(a[pk::N:0])",
        ),
        ("int r;\n", ".p(a[0:r])"),
    ] {
        clean(&resolve(&format!(
            "{prefix}interface bus; wire x; endinterface\nmodule leaf(bus p[2]); wire w = p[0].x; endmodule\nmodule top; bus a[2](); leaf u({connection}); endmodule\n"
        )));
    }
    // A range past the dimension is reported before the size it selects is
    // compared with the port, and a range on a scalar instance keeps its
    // diagnostic.
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf(bus p[6]); wire w = p[0].x; endmodule\n",
            "module top; bus a[2](); leaf u(.p(a[0:5])); endmodule\n",
        )),
        &[&reaches_past(
            "5",
            "[0:5]",
            "instance array `a`",
            "its elements are indexed from 0 to 1",
            "a[0:5]",
        )],
    );
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf(bus p); wire w = p.x; endmodule\n",
            "module top; bus a(); leaf u(.p(a[0:1])); endmodule\n",
        )),
        &["`a` is not an array and cannot be indexed (a[0:1])"],
    );
}

#[test]
fn a_dimension_the_elaboration_plan_cannot_read_is_not_compared() {
    // The value of a dimension comes from the elaboration plan, which reads
    // the parameters of an instance and not those of a package or of `$unit`.
    for (prefix, top) in [
        (
            "package pkg; parameter N = 3; endpackage\n",
            "module top; import pkg::*; bus a[N](); leaf u(.p(a)); endmodule",
        ),
        (
            "parameter N = 3;\n",
            "module top; bus a[N](); leaf u(.p(a)); endmodule",
        ),
    ] {
        let design = resolve(&format!(
            "{prefix}interface bus; wire x; endinterface\n\
             module leaf(interface p[2]); wire w = p[0].x; endmodule\n{top}"
        ));
        clean(&design);
    }
}

#[test]
fn an_instance_in_a_generate_block_connects_a_generic_interface_port() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface module leaf(interface ib); assign ib.x = 1; endmodule ",
        "module top; if (1) begin : g bus_a a(); leaf u(.ib(a)); end endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [(
            "top.u".to_owned(),
            Some(interface_member(&design, "bus_a", "x"))
        )]
    );
}

#[test]
fn an_upward_name_reaches_a_generic_interface_port_of_an_enclosing_instance() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface ",
        "module mid(interface ib); child c(); endmodule ",
        "module child; wire z; assign z = ib.x; endmodule ",
        "module top; bus_a a(); mid m(.ib(a)); endmodule",
    ));
    clean(&design);
    assert_eq!(
        resolved_in(&design, "ib.x"),
        [(
            "top.m.c".to_owned(),
            Some(interface_member(&design, "bus_a", "x"))
        )]
    );
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic y; endinterface ",
        "module mid(interface ib); child c(); endmodule ",
        "module child; wire z; assign z = ib.x; endmodule ",
        "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["`x` is not declared in interface `bus_b` (ib.x in the instance `top.m2.c`)"],
    );
}

#[test]
fn a_generic_port_connected_to_a_typed_port_is_checked_against_its_interface() {
    let design = resolve(concat!(
        "interface bus_a; logic x; endinterface interface bus_b; logic y; endinterface ",
        "module mid(interface ib); leaf u(.q(ib)); endmodule ",
        "module leaf(bus_a q); wire w = q.x; endmodule ",
        "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule",
    ));
    one_error(
        &design,
        &["`ib` is an interface port of interface `bus_b`; the port `q` of `leaf` is an instance of interface `bus_a` (ib in the instance `top.m2.u`)"],
    );
}

#[test]
fn a_modport_of_an_interface_is_a_name_of_its_scope() {
    let design = resolve(
        "interface bus; logic a; modport m (input a); endinterface module top; virtual bus.m v; initial $display(v.a); endmodule",
    );
    clean(&design);
    let bus = element(&design, "bus");
    assert_eq!(declared(&design, bus, "m"), SymbolKind::Modport);
    assert_eq!(design.element_by_id(bus).kind, ElementKind::Interface);
}

// ---- classes (§8), to the extent resolved

#[test]
fn a_member_of_a_class_variable_is_read_in_its_class() {
    let design = resolve(
        "class C; int p; function int f(); return p; endfunction endclass module top; C h; initial $display(h.p, h.f()); endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "h.p"), Target::Member(_)));
}

#[test]
fn a_member_a_class_does_not_have_is_reported_through_its_base_classes() {
    let design = resolve(
        "class A; int p; endclass class B extends A; int q; endclass module top; B b; initial $display(b.p, b.r); endmodule",
    );
    one_error(&design, &["`b` is a variable and has no member `r` (b.r)"]);
}

#[test]
fn this_and_super_are_read_in_the_class_a_name_is_written_in() {
    let design = resolve(
        "class A; int p; endclass class B extends A; int q; function int f(); return this.q + super.p; endfunction endclass module top; initial $display(this.q); endmodule",
    );
    one_error(&design, &["`this` is used outside a class (this.q)"]);
}

// ---- constructs name resolution does not read yet

// ---- configurations (§33.4)

/// The element the name `text` of a configuration resolved to.
fn cell_of(design: &Design, text: &str) -> usize {
    match target(design, text) {
        Target::Symbol(symbol) => match &design.symbol(symbol).kind {
            SymbolKind::Element(element) => *element,
            kind => panic!("{text:?} resolved to {kind:?}, not to a design element"),
        },
        found => panic!("{text:?} resolved to {found:?}, not to a symbol"),
    }
}

/// A configuration around a design of `top`, `leaf` and `leaf2`, with the
/// rules `clauses` written after its design statement.
fn configuration(clauses: &str) -> String {
    format!(
        concat!(
            "config cfg;\n",
            "  design top;\n",
            "{}",
            "endconfig\n",
            "module top; leaf a(); leaf2 b(); endmodule\n",
            "module leaf; endmodule\n",
            "module leaf2; endmodule\n",
        ),
        clauses
    )
}

#[test]
fn a_configuration_names_the_cells_of_its_design_statement() {
    let design = resolve(concat!(
        "config cfg;\n",
        "  design work.top, leaf;\n",
        "  default liblist work;\n",
        "endconfig\n",
        "module top; endmodule\n",
        "module leaf; endmodule\n",
    ));
    clean(&design);
    for cell in ["top", "leaf"] {
        assert_eq!(cell_of(&design, cell), element(&design, cell));
    }
    // The cells a cell clause and a use clause name resolve too.
    let design = resolve(&configuration(
        "  cell leaf liblist work;\n  instance top.a use work.leaf2;\n",
    ));
    clean(&design);
    assert_eq!(cell_of(&design, "leaf"), element(&design, "leaf"));
    assert_eq!(cell_of(&design, "leaf2"), element(&design, "leaf2"));
}

#[test]
fn a_configuration_shall_have_one_design_statement_before_its_rules() {
    error_at(
        "config cfg;\n  default liblist work;\nendconfig\nmodule top; endmodule\n",
        1,
        "cfg",
        &["configuration `cfg` has no design statement: there shall be one and only one (§33.4.1.1)"],
    );
    error_at(
        &configuration("  design top;\n"),
        3,
        "design",
        &["configuration `cfg` has a second design statement: there shall be one and only one, and the first is at 2:3 (§33.4.1.1)"],
    );
    error_at(
        "config cfg;\n  default liblist work;\n  design top;\nendconfig\nmodule top; endmodule\n",
        3,
        "design",
        &["the design statement shall appear before any config rule statement (§33.4.1.1)"],
    );
    error_at(
        "config cfg;\n  design ;\nendconfig\nmodule top; endmodule\n",
        2,
        "design",
        &["the design statement of configuration `cfg` names no cell (§33.4.1.1)"],
    );
}

#[test]
fn a_design_statement_names_top_level_cells_that_are_not_configurations() {
    error_at(
        "config cfg;\n  design nosuch;\nendconfig\nmodule top; endmodule\n",
        2,
        "nosuch",
        &[
            "`nosuch` is not a cell of the compilation: no module, interface, program, primitive or configuration is declared with that name (§33.2.1)",
        ],
    );
    error_at(
        concat!(
            "config other; design top; endconfig\n",
            "config cfg;\n  design other;\nendconfig\n",
            "module top; endmodule\n",
        ),
        3,
        "other",
        &["`other` is a configuration: the cells a design statement names cannot be configurations (§33.4.1.1)"],
    );
    for (cell, declared, what) in [
        ("pk", "package pk; endpackage", "a package"),
        (
            "u1",
            "primitive u1(out, a); output out; input a; table 0 : 0; endtable endprimitive",
            "a primitive",
        ),
        ("c", "class c; endclass", "a class"),
        ("chk", "checker chk; endchecker", "a checker"),
    ] {
        let expected = format!(
            "`{cell}` is {what}: the design statement names a top-level module, an interface or a program of the design (§33.4.1.1)"
        );
        error_at(
            &format!(
                "config cfg;\n  design {cell};\nendconfig\nmodule top; endmodule\n{declared}\n"
            ),
            2,
            cell,
            &[&expected],
        );
    }
    clean(&resolve(concat!(
        "config cfg;\n  design top, itf, prog;\nendconfig\n",
        "module top; endmodule\ninterface itf; endinterface\nprogram prog; endprogram\n",
    )));
}

#[test]
fn a_cell_of_a_configuration_is_named_in_the_library_work_only() {
    clean(&resolve(&configuration(concat!(
        "  cell work.leaf use work.leaf2;\n",
        "  instance top.a use work.leaf2;\n",
        "  default liblist work;\n",
    ))));
    let library = "library `rtlLib` is not `work`: iapyx reads no library map file, so every cell of a compilation is in the library `work` (§33.3.1)";
    error_at(
        "config cfg;\n  design rtlLib.top;\nendconfig\nmodule top; endmodule\n",
        2,
        "rtlLib",
        &[library],
    );
    error_at(
        &configuration("  cell rtlLib.leaf use work.leaf2;\n"),
        3,
        "rtlLib",
        &[library],
    );
    error_at(
        &configuration("  instance top.a use rtlLib.leaf2;\n"),
        3,
        "rtlLib",
        &[library],
    );
    error_at(
        &configuration("  default liblist rtlLib;\n"),
        3,
        "rtlLib",
        &[library],
    );
}

#[test]
fn a_default_clause_takes_one_liblist_only() {
    error_at(
        &configuration("  default use leaf2;\n"),
        3,
        "use",
        &["the use expansion clause cannot be used with a default selection clause (§33.4.1.2)"],
    );
    error_at(
        &configuration("  default liblist work;\n  default liblist work;\n"),
        4,
        "default",
        &["a second default clause for a liblist in configuration `cfg`: there cannot be more than one default clause that specifies the expansion clause, and the first is at 3:3 (§33.4.1.2)"],
    );
}

#[test]
fn a_cell_clause_with_a_library_name_shall_not_have_a_liblist() {
    error_at(
        &configuration("  cell work.leaf liblist work;\n"),
        3,
        "work",
        &["a cell clause that names a library shall not have a liblist clause (§33.4.1.4)"],
    );
    clean(&resolve(&configuration(
        "  cell work.leaf use work.leaf2;\n",
    )));
}

#[test]
fn a_use_clause_binds_to_a_module_a_primitive_an_interface_a_program_or_a_configuration() {
    let bound = configuration(concat!(
        "  cell leaf liblist work;\n",
        "  cell leaf use leaf2;\n",
        "  instance top.a use leaf2;\n",
        "  instance top.a use other;\n",
        "  instance top.a use other:config;\n",
    )) + "config other; design top; endconfig\n";
    clean(&resolve(&bound));
    error_at(
        &configuration("  instance top.a use leaf:config;\n"),
        3,
        "leaf",
        &["`leaf` is a module: `:config` names a configuration (§33.4.1.6)"],
    );
    // A module of the same name does not hide the configuration.
    let with_config = configuration("  instance top.a use leaf:config;\n")
        + "config leaf; design top; endconfig\n";
    let design = resolve(&with_config);
    clean(&design);
    assert_eq!(
        design.element("leaf").map(|element| element.kind),
        Some(ElementKind::Module)
    );
    assert!(
        design.references().iter().any(|reference| {
            reference.node.text() == "leaf"
                && matches!(reference.target, Some(Target::Symbol(symbol)) if matches!(
                    design.symbol(symbol).kind,
                    SymbolKind::Element(found) if design.element_by_id(found).kind == ElementKind::Config
                ))
        }),
        "no name `leaf` resolves to the configuration: {design}"
    );
    error_at(
        &configuration("  instance top.a use nosuch:config;\n"),
        3,
        "nosuch",
        &["`nosuch` is not a cell of the compilation"],
    );
    for (clause, cell, declared, what) in [
        (
            "  instance top.a use pk;\n",
            "pk",
            "package pk; endpackage",
            "a package",
        ),
        (
            "  cell pk liblist work;\n",
            "pk",
            "package pk; endpackage",
            "a package",
        ),
        (
            "  instance top.a use klass;\n",
            "klass",
            "class klass; endclass",
            "a class",
        ),
        (
            "  cell klass liblist work;\n",
            "klass",
            "class klass; endclass",
            "a class",
        ),
    ] {
        let rule = if clause.contains("use") {
            "a use clause binds an instance to a module, a primitive, an interface, a program or a configuration (§33.4, §33.4.1.6)"
        } else {
            "a cell clause selects instances of a module, a primitive, an interface or a program (§33.4, §33.4.1.4)"
        };
        error_at(
            &(configuration(clause) + declared + "\n"),
            3,
            cell,
            &[&format!("`{cell}` is {what}: {rule}")],
        );
    }
}

#[test]
fn a_cell_clause_selects_instances_of_a_module_a_primitive_an_interface_or_a_program() {
    const SELECTS: &str =
        "a cell clause selects instances of a module, a primitive, an interface or a program (§33.4, §33.4.1.4)";
    const OTHER: &str = "config other; design top; endconfig\n";
    error_at(
        concat!(
            "module leaf; endmodule\nmodule top; leaf a(); endmodule\n\n",
            "config other; design top; endconfig\n",
            "config cfg;\n  design top;\n  cell other liblist work;\nendconfig\n",
        ),
        7,
        "other",
        &["`other` is a configuration: ", SELECTS],
    );
    error_at(
        &(configuration("  cell work.other use leaf2;\n") + OTHER),
        3,
        "other",
        &["`other` is a configuration: ", SELECTS],
    );
    clean(&resolve(
        &(configuration(concat!(
            "  cell leaf liblist work;\n",
            "  cell u1 liblist work;\n",
            "  cell itf use leaf2;\n",
            "  cell prog liblist work;\n",
        )) + concat!(
            "primitive u1(out, a); output out; input a; table 0 : 0; endtable endprimitive\n",
            "interface itf; endinterface\nprogram prog; endprogram\n",
        )),
    ));
    // A configuration a use clause binds instances to is not a selection.
    let design = resolve(
        &(configuration(concat!(
            "  cell leaf use other;\n",
            "  cell leaf use work.other:config;\n",
            "  instance top.a use other;\n",
            "  instance top.a use work.other:config;\n",
        )) + OTHER),
    );
    clean(&design);
    let bound: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "other")
        .collect();
    assert_eq!(
        bound.len(),
        4,
        "each use clause names `other` once: {design}"
    );
    assert!(
        bound.iter().all(|reference| matches!(reference.target, Some(Target::Symbol(symbol)) if matches!(
            design.symbol(symbol).kind,
            SymbolKind::Element(found) if design.element_by_id(found).kind == ElementKind::Config
        ))),
        "a name `other` of a use clause does not resolve to the configuration: {design}"
    );
    // A configuration of the same name does not hide the cell selected.
    let shared = resolve(concat!(
        "config cfg;\n  design top;\n  cell leaf liblist work;\nendconfig\n",
        "config leaf; design top; endconfig\n",
        "module top; endmodule\nmodule leaf; endmodule\n",
    ));
    clean(&shared);
    assert!(
        matches!(target(&shared, "leaf"), Target::Symbol(symbol) if matches!(
            shared.symbol(symbol).kind,
            SymbolKind::Element(found) if shared.element_by_id(found).kind == ElementKind::Module
        )),
        "the cell clause selects module `leaf`, not the configuration: {shared}"
    );
}

#[test]
fn an_instance_clause_starts_at_a_cell_of_the_design_statement() {
    clean(&resolve(&configuration("  instance top.a liblist work;\n")));
    clean(&resolve(&configuration("  instance top use leaf2;\n")));
    // Rebinding the top also changes where its children are looked up.
    error_at(
        &configuration("  instance top.a liblist work;\n  instance top use leaf2;\n"),
        3,
        "a liblist",
        &["`a` is not declared in module `leaf2` (top.a)"],
    );
    error_at(
        &configuration("  instance tb.a liblist work;\n"),
        3,
        "tb",
        &["`tb` is not a cell the design statement of configuration `cfg` names: an instance clause starts at a top-level cell it names, `top` (§33.4.1.3)"],
    );
    error_at(
        &configuration("  instance top.*.a liblist work;\n"),
        3,
        "*",
        &["`*` names no instance: the instance name of an instance clause is a path of instance identifiers (top.*.a) (A.1.5)"],
    );
    error_at(
        &configuration("  instance * liblist work;\n"),
        3,
        "*",
        &["`*` names no instance: an instance clause starts at a top-level cell the design statement names, `top` (§33.4.1.3)"],
    );
    error_at(
        &configuration("  instance liblist work;\n"),
        3,
        "instance",
        &["an instance clause of configuration `cfg` names no instance (§33.4.1.3)"],
    );
}

#[test]
fn each_name_of_an_instance_path_is_an_instance_declared_in_the_element_before() {
    const DESIGN: &str = concat!(
        "module top; leaf a(); leaf u[3:0](); and g(); wire w; generate if (1) begin : gen leaf n(); end endgenerate endmodule\n",
        "module leaf; leaf2 l(); endmodule\nmodule leaf2; endmodule\n",
    );
    let design = resolve(&format!(
        "config cfg;\n  design top;\n  instance top.a.l liblist work;\n  instance top.u liblist work;\n  instance top.g liblist work;\nendconfig\n{DESIGN}"
    ));
    clean(&design);
    let top = body(&design, "top");
    let instance = |name: &str| {
        design
            .references()
            .iter()
            .find(|reference| {
                reference.node.text() == name
                    && matches!(reference.target, Some(Target::Symbol(symbol)) if design.symbol(symbol).scope == top)
            })
            .unwrap_or_else(|| panic!("no reference to the instance `{name}` of `top`"))
    };
    for name in ["a", "u", "g"] {
        assert!(
            matches!(instance(name).target, Some(Target::Symbol(symbol)) if matches!(design.symbol(symbol).kind, SymbolKind::Instance { .. }))
        );
    }
    for (path, name, expected) in [
        ("top.nosuch", "nosuch", "`nosuch` is not declared in module `top` (top.nosuch): the instance name of an instance clause is a path of instances (§33.4.1.3)"),
        ("top.a.nosuch", "nosuch", "`nosuch` is not declared in module `leaf` (top.a.nosuch): the instance name of an instance clause is a path of instances (§33.4.1.3)"),
        ("top.w", "w", "`w` is a net, not an instance (top.w) (§33.4.1.3)"),
        ("top.gen.n", "gen", "`gen` is a generate block, not an instance (top.gen.n) (§33.4.1.3)"),
        ("top.g.q", "g", "`g` is a gate instance, which has no instance in it (top.g.q) (§33.4.1.3)"),
    ] {
        error_at(
            &format!("config cfg;\n  design top;\n  instance {path} liblist work;\nendconfig\n{DESIGN}"),
            3,
            name,
            &[expected],
        );
    }
}

#[test]
fn an_instance_clause_does_not_reach_into_a_hierarchy_another_configuration_specifies() {
    const DESIGN: &str = "module top; bot bot(); leaf a(); endmodule\nmodule bot; leaf a1(); endmodule\nmodule leaf; leaf2 l(); endmodule\nmodule leaf2; endmodule\n";
    const NOT_REACHED: &str = "names an instance within the hierarchy configuration `bot` specifies for `top.bot`: an instance clause shall not specify a hierarchical path to an instance that occurs within a hierarchy specified by another config (§33.4.2)";
    error_at(
        &format!(
            "{}{DESIGN}",
            concat!(
                "config bot; design bot; endconfig\n",
                "config cfg;\n",
                "  design top;\n",
                "  instance top.bot use work.bot:config;\n",
                "  instance top.bot.a1 liblist work;\n",
                "endconfig\n",
            )
        ),
        5,
        "a1",
        &["`top.bot.a1`", NOT_REACHED],
    );
    // The order of the two clauses does not matter.
    error_at(
        &format!(
            "{}{DESIGN}",
            concat!(
                "config bot; design bot; endconfig\n",
                "config cfg;\n",
                "  design top;\n",
                "  instance top.bot.a1 liblist work;\n",
                "  instance top.bot use work.bot:config;\n",
                "endconfig\n",
            )
        ),
        4,
        "a1",
        &["`top.bot.a1`", NOT_REACHED],
    );
    // An instance of a cell a cell clause binds to a configuration is in
    // that hierarchy too.
    error_at(
        &format!(
            "{}{DESIGN}",
            concat!(
                "config sub2; design leaf; endconfig\n",
                "config cfg;\n",
                "  design top;\n",
                "  cell leaf use sub2:config;\n",
                "  instance top.a.l liblist work;\n",
                "endconfig\n",
            )
        ),
        5,
        "l",
        &["`top.a.l` names an instance within the hierarchy configuration `sub2` specifies for `top.a`"],
    );
    clean(&resolve(&format!(
        "{}{DESIGN}",
        concat!(
            "config bot; design bot; endconfig\n",
            "config cfg;\n",
            "  design top;\n",
            "  instance top.bot use work.bot:config;\n",
            "  instance top.a liblist work;\n",
            "endconfig\n",
        )
    )));
}

#[test]
fn a_configuration_shares_its_name_with_a_module_and_not_with_another_configuration() {
    clean(&resolve(concat!(
        "config top;\n  design top;\n  default liblist work;\nendconfig\n",
        "module top; leaf l(); endmodule\nmodule leaf; endmodule\n",
    )));
    error_at(
        "config cfg; design top; endconfig\nconfig cfg;\n  design top;\nendconfig\nmodule top; endmodule\n",
        2,
        "config",
        &["`cfg` is already declared in this scope as a design element; the first declaration is at 1:1"],
    );
}

#[test]
fn a_clause_of_a_configuration_that_names_nothing_is_reported() {
    error_at(
        &configuration("  cell liblist work;\n"),
        3,
        "cell",
        &["a cell clause of configuration `cfg` names no cell (§33.4.1.4)"],
    );
    error_at(
        &configuration("  instance top.a use ;\n"),
        3,
        "use",
        &["a use clause of a configuration names no cell (§33.4.1.6)"],
    );
    error_at(
        &configuration("  instance lib1.lib2.top liblist work;\n"),
        3,
        "lib1",
        &["`lib1` is not a cell the design statement of configuration `cfg` names"],
    );
}

#[test]
fn an_asterisk_names_no_cell_of_a_configuration() {
    let star =
        "`*` names no cell: a cell of a configuration is named `cell` or `library.cell` (§33.4.1)";
    error_at(
        "config cfg;\n  design *;\nendconfig\nmodule top; endmodule\n",
        2,
        "*",
        &[star],
    );
    error_at(
        "config cfg;\n  design work.*;\nendconfig\nmodule top; endmodule\n",
        2,
        "*",
        &[star],
    );
    error_at(&configuration("  instance top.a use *;\n"), 3, "*", &[star]);
    error_at(
        &configuration("  cell work.* use work.leaf2;\n"),
        3,
        "*",
        &[star],
    );
    error_at(
        &configuration("  cell *.* use work.leaf2;\n"),
        3,
        "*",
        &["`*` names no library: a cell of a configuration is named `cell` or `library.cell` (§33.4.1)"],
    );
}

#[test]
fn a_configuration_names_the_cells_declared_in_every_file_of_the_compilation() {
    let configuration = SourceFile::systemverilog(
        "cfg.sv",
        "config cfg;\n  design top;\n  instance top.a use leaf;\nendconfig\n",
    );
    let design_text = "module top; leaf a(); endmodule\nmodule leaf; endmodule\n";
    for files in [
        vec![
            configuration.clone(),
            SourceFile::systemverilog("top.sv", design_text),
        ],
        vec![
            SourceFile::systemverilog("top.sv", design_text),
            configuration,
        ],
    ] {
        let design = Design::resolve(files);
        clean(&design);
        assert_eq!(
            design.element("cfg").map(|element| element.kind),
            Some(ElementKind::Config)
        );
    }
}

/// A configuration that declares the local parameters `P` and `Q` before
/// its design statement, then the rules `rules`, over a `top` that
/// instantiates `leaf`, which declares the parameter `W`, the type
/// parameter `T` and the local parameter `L`, and `leaf2`, which declares
/// the parameter `X`.
fn configuration_with_parameters(rules: &str) -> String {
    format!(
        concat!(
            "config cfg;\n",
            "  localparam P = 4, Q = 5;\n",
            "  design top;\n",
            "{}",
            "endconfig\n",
            "module top; leaf a(); leaf2 b(); endmodule\n",
            "module leaf #(parameter W = 1, parameter type T = int) (); localparam L = 2; endmodule\n",
            "module leaf2 #(parameter X = 1) (); endmodule\n",
        ),
        rules
    )
}

/// The symbol of the name `name` declared in the element `owner`.
fn symbol_of(design: &Design, owner: &str, name: &str) -> SymbolId {
    let scope = design.element_by_id(element(design, owner)).scope;
    design.symbols_of(scope)[name]
}

/// Fails unless exactly one diagnostic is at line `line`, at the first
/// character of `at` in that line, and contains each fragment of
/// `expected`; other diagnostics may be reported elsewhere.
fn an_error_at(program: &str, line: usize, at: &str, expected: &[&str]) {
    let column = program.lines().nth(line - 1).unwrap().find(at).unwrap() + 1;
    let prefix = format!("t.sv:{line}:{column}: error:");
    let rendered = rendered(&resolve(program));
    let found: Vec<&String> = rendered.iter().filter(|d| d.starts_with(&prefix)).collect();
    assert_eq!(
        found.len(),
        1,
        "one diagnostic at {prefix}, got {rendered:#?}"
    );
    for fragment in expected {
        assert!(
            found[0].contains(fragment),
            "{} does not contain {fragment:?}",
            found[0]
        );
    }
}

#[test]
fn a_configuration_declares_its_local_parameters_in_itself() {
    // `{ local_parameter_declaration ; }` comes before the design statement
    // (A.1.5): the local parameters are names of the configuration
    // (§33.4.3), and what their types and their values name is read there.
    let design = resolve(concat!(
        "config cfg;\n",
        "  localparam P = 4, Q = -5;\n",
        "  localparam int R = 'h10;\n",
        "  localparam S = \"text\";\n",
        "  localparam type T2 = logic [P-1:0];\n",
        "  design top;\n",
        "endconfig\n",
        "module top; endmodule\n",
    ));
    clean(&design);
    let scope = design.element_by_id(element(&design, "cfg")).scope;
    let symbol = |name: &str| design.symbols_of(scope)[name];
    for (name, kind) in [
        ("P", SymbolKind::Param { local: true }),
        ("Q", SymbolKind::Param { local: true }),
        ("R", SymbolKind::Param { local: true }),
        ("T2", SymbolKind::TypeParam { local: true }),
    ] {
        assert_eq!(design.symbol(symbol(name)).kind, kind, "{name}");
    }
    assert_eq!(
        nth_reference(&design, "P", 0),
        Some(Target::Symbol(symbol("P")))
    );
    // What a type names is read in the configuration and in what encloses
    // it, the compilation unit here.
    let design = resolve(concat!(
        "typedef int t;\n",
        "config cfg;\n",
        "  localparam t Q = 3;\n",
        "  design top;\n",
        "endconfig\n",
        "module top; endmodule\n",
    ));
    clean(&design);
    let unit = *design.symbols_of(design.unit()).get("t").unwrap();
    assert_eq!(target(&design, "t"), Target::Symbol(unit));
    // A local parameter is assigned a literal value (§33.4.3).
    // A sign is one operator on a number: two are an expression.
    for (initializer, at) in [("P + 1", "P"), ("U", "U"), ("2 * 3", "2"), ("- -1", "- -1")] {
        let program = format!(
            concat!(
                "int U = 3;\n",
                "config cfg;\n",
                "  localparam P = 4;\n",
                "  localparam Q = {};\n",
                "  design top;\n",
                "endconfig\n",
                "module top; endmodule\n",
            ),
            initializer
        );
        an_error_at(
            &program,
            4,
            at,
            &["local parameter `Q` of a configuration is not a literal"],
        );
    }
    // The local parameters come before the design statement: the parser
    // reports one after it.
    assert!(!iapyx_syntax::Language::SystemVerilog
        .parse("config cfg;\n  design top;\n  localparam P = 4;\nendconfig\n")
        .is_ok());
    // A local parameter is declared once, and a type names what is declared.
    error_at(
        concat!(
            "config cfg;\n",
            "  localparam P = 1;\n",
            "  localparam P = 2;\n",
            "  design top;\n",
            "endconfig\n",
            "module top; endmodule\n",
        ),
        3,
        "P",
        &[
            "`P` is already declared in this scope as a local parameter; the first declaration is at 2:14",
        ],
    );
    error_at(
        concat!(
            "config cfg;\n",
            "  localparam NOSUCH P = 1;\n",
            "  design top;\n",
            "endconfig\n",
            "module top; endmodule\n",
        ),
        2,
        "NOSUCH",
        &["`NOSUCH` is not declared: no declaration in this scope"],
    );
    // A local parameter is visible in its configuration only: not in
    // another one and not in a module.
    let program = concat!(
        "config cfg;\n",
        "  localparam P = 4;\n",
        "  design top;\n",
        "endconfig\n",
        "config other;\n",
        "  design top;\n",
        "  instance top.a use leaf.W(P);\n",
        "endconfig\n",
        "module top; leaf a(); initial $display(P); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
    );
    an_error_at(program, 7, "P", &["`P` is not declared"]);
    an_error_at(program, 9, "P", &["`P` is not declared"]);
    assert_eq!(rendered(&resolve(program)).len(), 2);
}

#[test]
fn a_use_clause_of_a_configuration_overrides_parameters_of_the_cell_it_names() {
    // Each named parameter assignment of a use clause names a parameter of
    // the cell the clause binds to, and its value is read in the
    // configuration, where its local parameters are declared (§33.4.1.6,
    // §33.4.3, A.1.5).
    let design = resolve(&configuration_with_parameters(concat!(
        "  instance top.a use leaf.W(P), .T(bit);\n",
        "  instance top.b use work.leaf2.X(Q + 1);\n",
        "  cell leaf use leaf2.X(8);\n",
        "  instance top.b use leaf.W();\n",
    )));
    clean(&design);
    for (name, owner) in [("W", "leaf"), ("T", "leaf"), ("X", "leaf2")] {
        assert_eq!(
            target(&design, name),
            Target::Symbol(symbol_of(&design, owner, name)),
            "{name}"
        );
    }
    assert_eq!(
        nth_reference(&design, "P", 0),
        Some(Target::Symbol(symbol_of(&design, "cfg", "P")))
    );
    assert_eq!(
        target(&design, "Q"),
        Target::Symbol(symbol_of(&design, "cfg", "Q"))
    );
    // The assignments come before a `:config` (A.1.5).
    clean(&resolve(
        &(configuration_with_parameters("  instance top.a use sub.Q(P):config;\n")
            + "config sub; design leaf; endconfig\n"),
    ));
    // A type parameter takes a type (§6.20.3).
    error_at(
        &configuration_with_parameters("  instance top.a use leaf.T(4);\n"),
        4,
        "4",
        &["a type parameter override requires a type"],
    );
    error_at(
        &configuration_with_parameters("  instance top.a use leaf.T(P);\n"),
        4,
        "P",
        &["`P` is a local parameter, not a type"],
    );
    for (rule, name, expected) in [
        (
            "  instance top.a use leaf.NOSUCH(4);\n",
            "NOSUCH",
            "parameter `NOSUCH` is not declared by `leaf`",
        ),
        (
            "  instance top.a use leaf.L(4);\n",
            "L",
            "local parameter `L` of `leaf` cannot be overridden",
        ),
        (
            "  cell leaf use leaf2.NOSUCH(4);\n",
            "NOSUCH",
            "parameter `NOSUCH` is not declared by `leaf2`",
        ),
        (
            "  instance top.a use work.leaf.NOSUCH(4);\n",
            "NOSUCH",
            "parameter `NOSUCH` is not declared by `leaf`",
        ),
    ] {
        error_at(&configuration_with_parameters(rule), 4, name, &[expected]);
    }
    // What a value names is read in the configuration.
    error_at(
        &configuration_with_parameters("  instance top.a use leaf.W(NOSUCH);\n"),
        4,
        "NOSUCH",
        &["`NOSUCH` is not declared"],
    );
    error_at(
        &configuration_with_parameters("  instance top.a use leaf.W(4), .X(1);\n"),
        4,
        "X",
        &["parameter `X` is not declared by `leaf`"],
    );
    // A clause may override parameters and name no cell: the names are
    // those of the instance or of the cell the clause selects (A.1.5).
    let design = resolve(&configuration_with_parameters(concat!(
        "  instance top.a use .W(4), .T();\n",
        "  cell leaf2 use .X(P);\n",
    )));
    clean(&design);
    for (name, owner) in [("W", "leaf"), ("T", "leaf"), ("X", "leaf2")] {
        assert_eq!(
            target(&design, name),
            Target::Symbol(symbol_of(&design, owner, name)),
            "{name}"
        );
    }
    for (rule, name, expected) in [
        (
            "  instance top.a use .NOSUCH(4);\n",
            "NOSUCH",
            "parameter `NOSUCH` is not declared by `leaf`",
        ),
        (
            "  instance top.b use .W(4);\n",
            "W",
            "parameter `W` is not declared by `leaf2`",
        ),
        (
            "  instance top.a use .L(4);\n",
            "L",
            "local parameter `L` of `leaf` cannot be overridden",
        ),
        (
            "  cell leaf use .X(4);\n",
            "X",
            "parameter `X` is not declared by `leaf`",
        ),
    ] {
        error_at(&configuration_with_parameters(rule), 4, name, &[expected]);
    }
    // No cell and no overrides names nothing.
    error_at(
        &configuration_with_parameters("  instance top.a use :config;\n"),
        4,
        "use",
        &["a use clause of a configuration names no cell (§33.4.1.6)"],
    );
    // `.T()` gives a type parameter its default; an actual is checked.
    clean(&resolve(&configuration_with_parameters(
        "  instance top.a use leaf.T();\n",
    )));
    error_at(
        &configuration_with_parameters("  instance top.a use .T(4);\n"),
        4,
        "4",
        &["a type parameter override requires a type"],
    );
    // A name the configuration does not declare is read in the scope the
    // selected instance is in; a hierarchical identifier of a design
    // parameter stands alone (§33.4.3).
    let program = concat!(
        "config cfg;\n",
        "  localparam P = 4;\n",
        "  design top;\n",
        "  instance top.a use .W(WIDTH);\n",
        "  instance top.b use .X(P);\n",
        "endconfig\n",
        "module top; parameter WIDTH = 8; leaf a(); leaf2 b(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
        "module leaf2 #(parameter X = 1) (); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    assert_eq!(
        target(&design, "WIDTH"),
        Target::Symbol(symbol_of(&design, "top", "WIDTH"))
    );
    // The parameter of another scope is not seen from the configuration.
    an_error_at(
        &program.replace(".X(P)", ".X(WIDTH2)"),
        5,
        "WIDTH2",
        &["`WIDTH2` is not declared"],
    );
    clean(&resolve(&program.replace(".W(WIDTH)", ".W(top.WIDTH)")));
    an_error_at(
        &program.replace(".W(WIDTH)", ".W(top.WIDTH + 7)"),
        4,
        "top.WIDTH",
        &["hierarchical identifier `top.WIDTH` is part of an expression"],
    );
    clean(&resolve(&program.replace(".W(WIDTH)", ".W(WIDTH + P)")));
    // IEEE 1364-2005 writes no parameter override in a use clause
    // (§13.3.1.6, A.1.5): a list in parentheses after the cell is read as
    // an error, and `use leaf;` is read.
    let verilog = concat!(
        "module top; leaf a(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
        "config cfg;\n",
        "  design top;\n",
        "  instance top.a use leaf;\n",
        "endconfig\n",
    );
    clean(&Design::resolve(vec![SourceFile::verilog2005(
        "t.v", verilog,
    )]));
    let listed = verilog.replace("use leaf;", "use leaf(W = 4);");
    assert!(
        !iapyx_syntax::Language::Verilog2005.parse(&listed).is_ok(),
        "a parameter list in a use clause of Verilog-2005 is a syntax error"
    );
    // A use clause with `:config` binds an instance to a configuration: its
    // values are read in the configuration, and its names name parameters
    // the standard does not identify, so they are not compared.
    clean(&resolve(
        &(configuration_with_parameters("  instance top.a use sub.Q(P):config;\n")
            + "config sub; design leaf; endconfig\n"),
    ));
    error_at(
        &(configuration_with_parameters("  instance top.a use sub.Q(NOSUCH):config;\n")
            + "config sub; design leaf; endconfig\n"),
        4,
        "NOSUCH",
        &["`NOSUCH` is not declared"],
    );
}

#[test]
fn an_override_reads_the_names_the_configuration_does_not_declare_in_the_parent_of_the_instance() {
    // The compilation unit that encloses the configuration does not hide the
    // parent's declaration (§33.4.3).
    let program = concat!(
        "parameter WIDTH = 13;\n",
        "config cfg;\n",
        "  design top;\n",
        "  instance top.a use .W(WIDTH);\n",
        "endconfig\n",
        "module top #(parameter type PT = int); parameter WIDTH = 8; leaf a(); sib s(); endmodule\n",
        "module leaf #(parameter W = 1, parameter type T = int) (); endmodule\n",
        "module sib #(parameter SIZE = 2) (); endmodule\n",
    );
    let top_width = |design: &Design| Target::Symbol(symbol_of(design, "top", "WIDTH"));
    let design = resolve(program);
    clean(&design);
    assert_eq!(target(&design, "WIDTH"), top_width(&design));
    // A name relative to the parent, a type parameter of the parent, and a
    // cell rule whose only instance is in the parent.
    let design = resolve(&program.replace(".W(WIDTH)", ".W(s.SIZE)"));
    clean(&design);
    assert_eq!(
        target(&design, "s.SIZE"),
        Target::Symbol(symbol_of(&design, "sib", "SIZE"))
    );
    let design = resolve(&program.replace(".W(WIDTH)", ".T(PT)"));
    clean(&design);
    assert_eq!(
        target(&design, "PT"),
        Target::Symbol(symbol_of(&design, "top", "PT"))
    );
    let design = resolve(&program.replace("instance top.a use", "cell leaf use"));
    clean(&design);
    assert_eq!(target(&design, "WIDTH"), top_width(&design));
    // A local parameter of the configuration is found first.
    let design =
        resolve(&program.replace("config cfg;\n", "config cfg;\n  localparam WIDTH = 4;\n"));
    clean(&design);
    assert_eq!(
        target(&design, "WIDTH"),
        Target::Symbol(symbol_of(&design, "cfg", "WIDTH"))
    );
    // A name neither declares is not declared.
    an_error_at(
        &program.replace(".W(WIDTH)", ".W(NOSUCH)"),
        4,
        "NOSUCH",
        &["`NOSUCH` is not declared"],
    );
}

#[test]
fn a_cell_clause_override_is_resolved_starting_in_the_parent_scope_of_each_instance() {
    // A cell clause overrides each instance of its cell, and a parameter
    // identifier in the value is resolved starting in the parent scope of
    // each instance (§33.4.3): instantiated in two elements, the cell has
    // two parents, and the name shall resolve from both.
    let program = concat!(
        "config cfg;\n",
        "  design top;\n",
        "  cell leaf use leaf.W(SIZE);\n",
        "endconfig\n",
        "module top; leaf a(); mid m(); endmodule\n",
        "module mid; parameter SIZE = 3; leaf b(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
    );
    // Declared by one parent only: the other is named, at the value.
    error_at(
        program,
        3,
        "SIZE",
        &[
            "`SIZE` is not declared in module `top`: a cell clause overrides each instance of `leaf`, in module `top` and module `mid`, and the value of its override is resolved starting in the parent scope of each instance (§33.4.3)",
        ],
    );
    // Where the parent declares it, the name resolves; an instance clause
    // selects the one instance.
    let design = resolve(program);
    assert_eq!(
        target(&design, "SIZE"),
        Target::Symbol(symbol_of(&design, "mid", "SIZE"))
    );
    let instance = program.replace("cell leaf use", "instance top.m.b use");
    clean(&resolve(&instance));
    // Declared by the first parent only, or by neither.
    let in_top = program
        .replace("module top; leaf", "module top; parameter SIZE = 2; leaf")
        .replace("parameter SIZE = 3; ", "");
    an_error_at(
        &in_top,
        3,
        "SIZE",
        &["`SIZE` is not declared in module `mid`: "],
    );
    let neither = program.replace("parameter SIZE = 3; ", "");
    an_error_at(
        &neither,
        3,
        "SIZE",
        &["`SIZE` is not declared in module `top` or module `mid`: "],
    );
    assert_eq!(reference(&resolve(&neither), "SIZE").target, None);
    // Declared by each parent, by the compilation unit above them, or by the
    // configuration itself, which is found first: one name, one reference.
    let references = |design: &Design| {
        design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "SIZE")
            .count()
    };
    let in_both = program.replace("module top; leaf", "module top; parameter SIZE = 2; leaf");
    let above = format!("parameter SIZE = 5;\n{program}");
    for with in [&in_both, &above] {
        let design = resolve(with);
        clean(&design);
        assert_eq!(references(&design), 1);
    }
    let both = resolve(&in_both);
    assert_eq!(
        target(&both, "SIZE"),
        Target::Symbol(symbol_of(&both, "top", "SIZE"))
    );
    let own = resolve(&program.replace("config cfg;\n", "config cfg;\n  localparam SIZE = 4;\n"));
    clean(&own);
    assert_eq!(
        target(&own, "SIZE"),
        Target::Symbol(symbol_of(&own, "cfg", "SIZE"))
    );
    // A name inside an expression and a hierarchical identifier are read
    // starting in each parent scope too.
    let sum = |with: &str| with.replace("leaf.W(SIZE)", "leaf.W(SIZE + 1)");
    clean(&resolve(&sum(&in_both)));
    an_error_at(
        &sum(program),
        3,
        "SIZE",
        &["`SIZE` is not declared in module `top`: "],
    );
    clean(&resolve(
        &program.replace("leaf.W(SIZE)", "leaf.W(top.m.SIZE)"),
    ));
    an_error_at(
        &program.replace("leaf.W(SIZE)", "leaf.W(top.NOSUCH.SIZE)"),
        3,
        "top.NOSUCH.SIZE",
        &["`top.NOSUCH.SIZE` is not declared in module `top` or module `mid`: "],
    );
    // The type a type parameter is given is read the same way.
    let typed = concat!(
        "config cfg;\n",
        "  design top;\n",
        "  cell leaf use leaf.T(TT);\n",
        "endconfig\n",
        "module top; parameter type TT = bit; leaf a(); mid m(); endmodule\n",
        "module mid; parameter type TT = int; leaf b(); endmodule\n",
        "module leaf #(parameter type T = int) (); endmodule\n",
    );
    clean(&resolve(typed));
    an_error_at(
        &typed.replace("parameter type TT = int; ", ""),
        3,
        "TT",
        &["`TT` is not declared in module `mid`: "],
    );
    // Declared by neither parent: reported once. A parameter of one parent
    // is not a type there, and is not declared in the other.
    error_at(
        &typed
            .replace("parameter type TT = bit; ", "")
            .replace("parameter type TT = int; ", ""),
        3,
        "TT",
        &["`TT` is not declared in module `top` or module `mid`: "],
    );
    let rendered = rendered(&resolve(
        &typed
            .replace("parameter type TT = bit;", "parameter TT = 1;")
            .replace("parameter type TT = int; ", ""),
    ));
    assert_eq!(rendered.len(), 2, "{rendered:#?}");
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("is a parameter, not a type")),
        "{rendered:#?}"
    );
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("`TT` is not declared in module `mid`: ")),
        "{rendered:#?}"
    );
}

#[test]
fn a_cell_override_reads_the_declaring_scope_of_each_selected_instance() {
    let program = concat!(
        "config cfg;\n",
        "  design top;\n",
        "  cell leaf use leaf.W(SIZE);\n",
        "endconfig\n",
        "module top; if (1) begin : g localparam SIZE = 2; leaf a(); end mid m(); endmodule\n",
        "module mid; parameter SIZE = 3; leaf b(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
    );
    clean(&resolve(program));
    // A second generate scope in the same element has its own declarations.
    let missing = program.replace("mid m();", "if (1) begin : h leaf c(); end mid m();");
    an_error_at(
        &missing,
        3,
        "SIZE",
        &["not declared in generate block `h`", "module `top`"],
    );
    // An instance rule takes precedence regardless of its order. The same
    // declaration reached by another instance path still needs the cell rule.
    let selected = program.replace(
        "if (1) begin : g localparam SIZE = 2; leaf a(); end",
        "leaf a();",
    ) + "module other #(parameter W = 2) (); endmodule\n";
    let rule = "  instance top.a use other.W(1);\n";
    for ordered in [
        selected.replace("endconfig", &format!("{rule}endconfig")),
        selected.replace("  cell leaf", &format!("{rule}  cell leaf")),
    ] {
        clean(&resolve(&ordered));
    }
    let repeated = selected
        .replace("leaf a(); mid m();", "mid m(); mid n();")
        .replace("parameter SIZE = 3;", "")
        .replace("endconfig", "  instance top.m.b use other.W(1);\nendconfig");
    an_error_at(&repeated, 3, "SIZE", &["is not declared"]);
    // Both paths now have instance rules. SIZE has no declaration in cfg.
    error_at(
        &repeated.replace("endconfig", "  instance top.n.b use other.W(1);\nendconfig"),
        3,
        "SIZE",
        &["`SIZE` is not declared: no declaration in this scope"],
    );
}

#[test]
fn a_fully_superseded_cell_clause_reads_its_override_in_the_configuration_scope() {
    let program = concat!(
        "module leaf #(parameter W=1, parameter type T=int) (); endmodule\n",
        "module top; parameter P=3; leaf a(); endmodule\n",
        "config cfg; localparam K=2;\n",
        "  design top;\n",
        "  instance top.a use leaf.W(1);\n",
        "  cell leaf use leaf.W(K);\n",
        "endconfig\n",
    );
    let design = resolve(program);
    clean(&design);
    assert_eq!(
        target(&design, "K"),
        Target::Symbol(symbol_of(&design, "cfg", "K"))
    );
    for name in ["UNDECLARED", "P"] {
        error_at(
            &program.replace(".W(K)", &format!(".W({name})")),
            6,
            name,
            &["is not declared"],
        );
    }
    error_at(
        &program.replace(".W(K)", ".T(K)"),
        6,
        "K",
        &["is a local parameter", "not a type"],
    );
    clean(&resolve(&program.replace(".W(K)", ".T(int)")));
}

#[test]
fn a_cell_override_checks_the_kind_and_lookup_failure_in_each_parent() {
    let program = concat!(
        "module top; parameter SIZE = 2; leaf a(); mid m(); endmodule\n",
        "module mid; logic SIZE; leaf b(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
        "config cfg;\n",
        "  design top;\n",
        "  cell leaf use leaf.W(SIZE);\n",
        "endconfig\n",
    );
    error_at(
        program,
        6,
        "SIZE",
        &["is a variable", "not a parameter", "module `mid`"],
    );
    let ambiguous = concat!(
        "package p; parameter SIZE = 1; endpackage\n",
        "package q; parameter SIZE = 2; endpackage\n",
        "module top; import p::*; import q::*; leaf a(); mid m(); endmodule\n",
        "module mid; parameter SIZE = 3; leaf b(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
        "config cfg;\n",
        "  design top;\n",
        "  cell leaf use leaf.W(SIZE);\n",
        "endconfig\n",
    );
    error_at(
        ambiguous,
        8,
        "SIZE",
        &["is ambiguous", "`p`", "`q`", "module `top`"],
    );
    // Type lookup and hierarchical lookup share the same aggregation. A
    // parent-specific ambiguity must retain its cause and source location.
    let typed = ambiguous
        .replace("parameter SIZE = 1", "parameter type SIZE = int")
        .replace("parameter SIZE = 2", "parameter type SIZE = bit")
        .replace("parameter SIZE = 3", "parameter type SIZE = logic")
        .replace("parameter W = 1", "parameter type T = int")
        .replace("leaf.W(SIZE)", "leaf.T(SIZE)");
    error_at(
        &typed,
        8,
        "SIZE",
        &["is ambiguous", "`p`", "`q`", "module `top`"],
    );
    let hierarchical = ambiguous
        .replace("parameter SIZE = 3; leaf b();", "sized SIZE(); leaf b();")
        .replace("leaf.W(SIZE)", "leaf.W(SIZE.X)")
        + "module sized #(parameter X = 1) (); endmodule\n";
    error_at(
        &hierarchical,
        8,
        "SIZE",
        &["is ambiguous", "`p`", "`q`", "module `top`"],
    );
    let mixed = ambiguous.replace("parameter SIZE = 3; ", "");
    let messages = rendered(&resolve(&mixed));
    assert_eq!(messages.len(), 2, "{messages:#?}");
    assert!(
        messages
            .iter()
            .any(|line| line.contains("is ambiguous") && line.contains("module `top`")),
        "{messages:#?}"
    );
    assert!(
        messages
            .iter()
            .any(|line| line.contains("is not declared in module `mid`")),
        "{messages:#?}"
    );
    let later = program
        .replace("logic SIZE; leaf b();", "leaf b();")
        .replace(
            "module top; parameter SIZE = 2; leaf a(); mid m(); endmodule\n",
            "",
        )
        + "module top; logic SIZE; leaf a(); mid m(); endmodule\n";
    let messages = rendered(&resolve(&later));
    assert!(
        messages
            .iter()
            .any(|line| line.contains("used before its declaration")
                && line.contains("module `top`")),
        "{messages:#?}"
    );
}

#[test]
fn a_cell_override_follows_the_binding_of_each_ancestor() {
    let program = concat!(
        "module top; parameter SIZE=1; leaf a(); mid m(); endmodule\n",
        "module mid; leaf b(); endmodule\n",
        "module other; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top;\n",
        "  cell leaf use leaf.W(SIZE);\n",
        "  RULE\n",
        "endconfig\n",
    );
    for rule in ["instance top.m use other;", "cell mid use other;"] {
        let removed = program.replace("RULE", rule);
        clean(&resolve(&removed));
        // Removing the last selected instance leaves only the configuration scope.
        error_at(
            &removed.replace("leaf a(); ", ""),
            6,
            "SIZE",
            &["`SIZE` is not declared: no declaration in this scope"],
        );
        let added = program
            .replace("mid; leaf b();", "mid;")
            .replace("other; endmodule", "other; leaf c(); endmodule")
            .replace("RULE", rule);
        error_at(&added, 6, "SIZE", &["is not declared in module `other`"]);
        // A more specific rule can name a child introduced by the binding.
        clean(&resolve(&added.replace(
            "config cfg; design top;",
            "config cfg; design top; instance top.m.c liblist work;",
        )));
    }
    // A specific instance rule retaining the declared cell wins over a cell binding.
    clean(&resolve(
        &program
            .replace("RULE", "cell mid use other; instance top.m liblist work;")
            .replace("mid; leaf b();", "mid; parameter SIZE=2; leaf b();")
            .replace("other; endmodule", "other; leaf c(); endmodule"),
    ));
}

#[test]
fn a_cell_override_checks_parameter_names_inside_selects() {
    let program = concat!(
        "module top; parameter [3:0] MASK=15; parameter IDX=1; leaf a(); mid m(); endmodule\n",
        "module mid; parameter [3:0] MASK=15; logic IDX; leaf b(); endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; cell leaf use leaf.W(VALUE); endconfig\n",
    );
    for value in [
        "MASK[IDX]",
        "MASK[IDX +: 1]",
        "MASK[IDX:0]",
        "MASK[MASK[IDX]]",
    ] {
        let selected = program.replace("VALUE", value);
        error_at(
            &selected,
            4,
            "IDX",
            &["is a variable", "not a parameter", "module `mid`"],
        );
        clean(&resolve(&selected.replace("logic IDX", "parameter IDX=1")));
        clean(&resolve(
            &selected.replace("config cfg;", "config cfg; localparam IDX=1;"),
        ));
    }
    error_at(
        &program.replace("VALUE", "MASK[top.IDX]"),
        4,
        "top.IDX",
        &["hierarchical identifier", "stands alone"],
    );
}

#[test]
fn a_cell_override_recognizes_only_the_enclosing_generate_loop_index_as_a_parameter() {
    let program = concat!(
        "module top; for (genvar k=0; k<2; k++) begin : g if (1) begin : h leaf a(); end end mid m(); endmodule\n",
        "module mid; parameter k=1; leaf b(); endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; cell leaf use leaf.W(k); endconfig\n",
    );
    clean(&resolve(program));
    let separate = program.replace("for (genvar k", "genvar k; for (k");
    clean(&resolve(&separate));
    let outside = separate.replace("mid m();", "leaf outside(); mid m();");
    error_at(&outside, 4, "k)", &["is a genvar", "module `top`"]);
    let unrelated = separate
        .replace("genvar k;", "genvar j, k;")
        .replace("W(k)", "W(j)")
        .replace("parameter k", "parameter j");
    error_at(
        &unrelated,
        4,
        "j)",
        &["is a genvar", "loop generate block `g`"],
    );
}

#[test]
fn a_cell_override_reads_only_the_parents_of_instances_that_are_elaborated() {
    let program = concat!(
        "module top; parameter SIZE=2; leaf a(); mid m(); if (0) begin : g logic SIZE; leaf c(); end endmodule\n",
        "module mid; parameter SIZE=3; leaf b(); endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; cell leaf use leaf.W(SIZE); endconfig\n",
    );
    clean(&resolve(program));
    let unselected_case = program.replace(
        "if (0) begin : g logic SIZE; leaf c(); end",
        "case (1) 0: begin : g logic SIZE; leaf c(); end default: ; endcase",
    );
    clean(&resolve(&unselected_case));
    let no_iterations = program.replace("if (0) begin", "for (genvar i=0; i<0; i++) begin");
    clean(&resolve(&no_iterations));
    // The same declarations are read once the block is elaborated.
    for enabled in [
        program.replace("if (0)", "if (1)"),
        unselected_case.replace("case (1) 0:", "case (0) 0:"),
        no_iterations.replace("i<0", "i<1"),
    ] {
        error_at(
            &enabled,
            4,
            "SIZE)",
            &["is a variable", "generate block `g`"],
        );
    }
}

#[test]
fn a_hierarchical_override_value_is_read_through_the_definition_the_configuration_binds() {
    // IEEE 1800-2017 §33.4.1: a use clause binds an instance to the cell it
    // names. The parameter a hierarchical identifier in an override names
    // is read in the definition the configuration gives each instance it
    // passes through, in the parent scope of each instance the clause
    // selects (§33.4.3).
    let program = concat!(
        "module top; DECL s(); leaf a(); mid m(); endmodule\n",
        "module mid; sized s(); leaf b(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; RULE cell leaf use leaf.W(VALUE); endconfig\n",
    );
    let with = |decl: &str, rule: &str, value: &str| {
        program
            .replace("DECL", decl)
            .replace("RULE", rule)
            .replace("VALUE", value)
    };
    let missing =
        "the configuration binds the instance `s` to module `empty`, which does not declare `SIZE` (s.SIZE)";
    // An instance clause and a cell clause give `top.s` the parameter;
    // `mid.s` keeps its declared definition.
    for rule in ["instance top.s use sized;", "cell empty use sized;"] {
        let design = resolve(&with("empty", rule, "s.SIZE"));
        clean(&design);
        assert_eq!(
            target(&design, "s.SIZE"),
            Target::Symbol(symbol_of(&design, "sized", "SIZE"))
        );
    }
    // A binding that takes the parameter away is reported at the name that
    // is missing, in each parent scope that reads it there.
    for (rule, parents) in [
        ("instance top.s use empty;", "module `top`"),
        ("cell sized use empty;", "module `top`, module `mid`"),
    ] {
        let expected = format!("{missing} (when read in {parents})");
        error_at(
            &with("sized", rule, "s.SIZE"),
            6,
            "SIZE)",
            &[expected.as_str()],
        );
    }
    // An instance clause's own value is read once every rule is known.
    let instance_value = concat!(
        "module top; DECL s(); leaf a(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; instance top.a use .W(s.SIZE); instance top.s use BOUND; endconfig\n",
    );
    clean(&resolve(
        &instance_value
            .replace("DECL", "empty")
            .replace("BOUND", "sized"),
    ));
    error_at(
        &instance_value
            .replace("DECL", "sized")
            .replace("BOUND", "empty"),
        5,
        "SIZE)",
        &[missing],
    );
    // Without a binding, the declared hierarchy is read.
    clean(&resolve(&with("sized", "", "s.SIZE")));
    // A binding to another configuration is not a definition to read.
    let to_config = concat!(
        "module top; empty s(); leaf a(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config other; design sized; endconfig\n",
        "config cfg; design top; instance top.s use other:config; cell leaf use leaf.W(s.SIZE); endconfig\n",
    );
    error_at(
        to_config,
        6,
        "SIZE)",
        &["the configuration binds the instance `s` to configuration `other`: iapyx does not resolve"],
    );
    // The definition an instance is bound to is entered in its turn, by
    // either clause, and an instance clause reaches an instance in it.
    let nested = concat!(
        "module top; empty s(); leaf a(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; unit u(); unit bank[1:0](); endmodule\n",
        "module unit; parameter SIZE=2; logic w; endmodule\n",
        "module other; parameter SIZE=4; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; BIND RULE cell leaf use leaf.W(VALUE); endconfig\n",
    );
    let nested_with = |bind: &str, rule: &str, value: &str| {
        nested
            .replace("BIND", bind)
            .replace("RULE", rule)
            .replace("VALUE", value)
    };
    let instance = "instance top.s use sized;";
    for bind in [instance, "cell empty use sized;"] {
        let design = resolve(&nested_with(bind, "", "s.u.SIZE"));
        clean(&design);
        assert_eq!(
            target(&design, "s.u.SIZE"),
            Target::Symbol(symbol_of(&design, "unit", "SIZE"))
        );
        let design = resolve(&nested_with(
            bind,
            "instance top.s.u use other;",
            "s.u.SIZE",
        ));
        clean(&design);
        assert_eq!(
            target(&design, "s.u.SIZE"),
            Target::Symbol(symbol_of(&design, "other", "SIZE"))
        );
        // What a hierarchical identifier in an override shall not pass
        // through counts in the definition bound too.
        error_at(
            &nested_with(bind, "", "s.bank[0].SIZE"),
            7,
            "bank",
            &["`s.bank[0].SIZE` resolves through the arrayed instance `bank`"],
        );
    }
    for (rule, value, expected) in [
        (
            "instance top.s.u use other;",
            "s.u.NOSUCH",
            "the configuration binds the instance `u` to module `other`, which does not declare `NOSUCH` (s.u.NOSUCH)",
        ),
        ("", "s.u.NOSUCH", "`NOSUCH` is not declared in `u` (s.u.NOSUCH)"),
        (
            "",
            "s.u.w",
            "`s.u.w` is a variable, not a parameter: a hierarchical identifier in an override names a parameter of the design (§33.4.3)",
        ),
    ] {
        let at = format!("{})", value.rsplit('.').next().unwrap());
        error_at(&nested_with(instance, rule, value), 7, &at, &[expected]);
    }
}

#[test]
fn a_top_qualified_override_value_is_read_through_the_bound_definition() {
    // A hierarchical identifier that starts at a top-level cell the design
    // statement names, from `$root` or by its name, is read through the
    // definition the configuration binds each instance it names to, alike
    // from every parent scope (§33.4.1, §33.4.3).
    let program = concat!(
        "module top; DECL s(); leaf a(); mid m(); endmodule\n",
        "module mid; leaf b(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; RULE cell leaf use leaf.W(top.s.SIZE); endconfig\n",
    );
    for value in ["top.s.SIZE", "$root.top.s.SIZE"] {
        let bound = program.replace("top.s.SIZE", value);
        clean(&resolve(
            &bound
                .replace("DECL", "empty")
                .replace("RULE", "instance top.s use sized;"),
        ));
        let expected = format!(
            "which does not declare `SIZE` ({value}) (when read in module `top`, module `mid`)"
        );
        error_at(
            &bound
                .replace("DECL", "sized")
                .replace("RULE", "cell sized use empty;"),
            6,
            "SIZE)",
            &[expected.as_str()],
        );
    }
    // An instance clause can carry the value.
    let by_instance = program
        .replace("DECL", "sized")
        .replace(
            "cell leaf use leaf.W(top.s.SIZE)",
            "instance top.a use .W(top.s.SIZE)",
        )
        .replace("RULE", "instance top.s use empty;");
    error_at(
        &by_instance,
        6,
        "SIZE)",
        &["which does not declare `SIZE` (top.s.SIZE)"],
    );
    // Without the binding, the declared hierarchy is read.
    clean(&resolve(
        &program.replace("DECL", "sized").replace("RULE", ""),
    ));
    // A top-level cell the design statement does not name is not bound.
    let outside = concat!(
        "module top; leaf a(); endmodule\n",
        "module spare; empty s(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; cell empty use sized; cell leaf use leaf.W(spare.s.SIZE); endconfig\n",
    );
    error_at(
        outside,
        6,
        "SIZE)",
        &["`SIZE` is not declared in `s` (spare.s.SIZE)"],
    );
}

#[test]
fn a_cell_override_reads_generate_blocks_only_of_instances_below_the_design() {
    let program = concat!(
        "module top; parameter SIZE=2; leaf a(); mid #(.EN(0)) m(); endmodule\n",
        "module mid #(parameter EN=0) (); if (EN) begin : g logic SIZE; leaf b(); end endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "module unrelated; mid #(.EN(1)) u(); endmodule\n",
        "config cfg; design top; cell leaf use leaf.W(SIZE); endconfig\n",
    );
    // The block is enabled only in an instance outside the design.
    clean(&resolve(program));
    // Enabled below the design, the same declaration is read.
    error_at(
        &program.replace("#(.EN(0)) m", "#(.EN(1)) m"),
        5,
        "SIZE)",
        &["is a variable", "generate block `g`"],
    );
    // Two differently parameterized instances of one module: the enabled one counts.
    let both = program.replace(
        "mid #(.EN(0)) m();",
        "mid #(.EN(0)) m(); mid #(.EN(1)) n();",
    );
    error_at(&both, 5, "SIZE)", &["is a variable", "generate block `g`"]);
}

#[test]
fn a_cell_override_reports_unknown_generate_activity_after_rebinding() {
    let program = concat!(
        "module top; parameter SIZE=2; leaf a(); empty m(); endmodule\n",
        "module empty; endmodule\n",
        "module mid; if (1) begin : g logic SIZE; leaf b(); end endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; RULE cell leaf use leaf.W(SIZE); endconfig\n",
    );
    for rule in ["instance top.m use mid;", "cell empty use mid;"] {
        let selected = program.replace("RULE", rule);
        an_error_at(
            &selected,
            5,
            "SIZE",
            &[
                "cannot determine generate activity",
                "generate block `g`",
                "`leaf`",
            ],
        );
        clean(&resolve(
            &selected.replace("logic SIZE; leaf b();", "logic SIZE;"),
        ));
    }

    // An override can change which branches are active without rebinding.
    let parameterized = program
        .replace("empty m();", "mid m();")
        .replace(
            "module mid; if (1)",
            "module mid #(parameter EN=0) (); if (EN)",
        )
        .replace("RULE", "instance top.m use .EN(1);");
    an_error_at(
        &parameterized,
        5,
        "SIZE",
        &[
            "cannot determine generate activity",
            "generate block `g`",
            "`leaf`",
        ],
    );
    clean(&resolve(
        &parameterized.replace("instance top.m use .EN(1);", ""),
    ));
}

#[test]
fn a_configured_top_uses_its_default_parameters_for_generate_activity() {
    let program = concat!(
        "module top #(parameter EN=0) (); parameter SIZE=1; leaf a(); if (EN) begin : g logic SIZE; leaf b(); end endmodule\n",
        "module unrelated; top #(.EN(1)) t(); endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; cell leaf use leaf.W(SIZE); endconfig\n",
    );
    clean(&resolve(program));
    // The configured top's own default wins in both directions.
    an_error_at(
        &program.replace("EN=0", "EN=1").replace(".EN(1)", ".EN(0)"),
        4,
        "SIZE",
        &["is a variable", "generate block `g`"],
    );
}

#[test]
fn a_hierarchical_override_uses_the_effective_instance_binding() {
    let program = concat!(
        "module top; sized s(); leaf a(); endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module empty; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; cell sized use empty; instance top.s use sized; cell leaf use leaf.W(s.SIZE); endconfig\n",
    );
    // An instance rule that keeps the declared definition takes precedence
    // over a cell rule that would change it.
    for value in ["s.SIZE", "top.s.SIZE", "$root.top.s.SIZE"] {
        let selected = program.replace("W(s.SIZE)", &format!("W({value})"));
        clean(&resolve(&selected));
        clean(&resolve(&selected.replace(
            "instance top.s use sized;",
            "instance top.s liblist work;",
        )));
        // Without it, the cell rule takes the parameter away.
        error_at(
            &selected.replace("instance top.s use sized;", ""),
            5,
            "SIZE)",
            &["the configuration binds the instance `s` to module `empty`, which does not declare `SIZE`"],
        );
    }

    // A rule for one occurrence of a parent does not affect the other: the
    // instance the name is read in is the one that does not find `SIZE`.
    let repeated = program
        .replace("sized s(); leaf a();", "mid m(); mid n();")
        .replace(
            "module sized;",
            "module mid; sized s(); leaf a(); endmodule\nmodule sized;",
        )
        .replace("instance top.s use sized;", "instance top.m.s use sized;");
    error_at(
        &repeated,
        6,
        "SIZE)",
        &[
            "the configuration binds the instance `s` to module `empty`",
            "which does not declare `SIZE` (s.SIZE in the instance `top.n`)",
        ],
    );
    clean(&resolve(&repeated.replace(
        "cell leaf use",
        "instance top.n.s use sized; cell leaf use",
    )));
}

#[test]
fn an_instance_rule_binds_only_the_occurrence_its_path_names() {
    // An instance clause names occurrences by their path from a top-level
    // cell (§33.4.1.3). An instance of the same name in a parent the path
    // does not name keeps its declared definition, whichever way the rule
    // binds the one it names.
    let program = concat!(
        "module top; sized s(); leaf a(); mid m(); endmodule\n",
        "module mid; sized s(); leaf b(); endmodule\n",
        "module empty; endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; instance top.m.s use sized; cell leaf use leaf.W(s.SIZE); endconfig\n",
    );
    clean(&resolve(program));
    error_at(
        &program.replace("use sized; cell", "use empty; cell"),
        6,
        "SIZE)",
        &[
            "the configuration binds the instance `s` to module `empty`, which does not declare `SIZE` (s.SIZE)",
            "(when read in module `mid`)",
        ],
    );
}

#[test]
fn an_instance_clause_that_keeps_the_declared_definition_binds_nothing() {
    let program = concat!(
        "module top; sized s(); leaf a(); endmodule\n",
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "config cfg; design top; instance top.s use sized; instance top.a use .W(s.SIZE); endconfig\n",
    );
    clean(&resolve(program));
}

#[test]
fn a_hierarchical_identifier_in_an_override_names_a_design_parameter() {
    let program = concat!(
        "parameter UNIT_IDX = 1;\n",
        "config cfg;\n",
        "  localparam K = 1;\n",
        "  design top;\n",
        "  instance top.a use .W(top.WIDTH);\n",
        "endconfig\n",
        "module top; parameter WIDTH = 8; parameter FLAGS = 4'b0101; int dynamic_value;\n",
        "  leaf a(); sib bank [1:0] ();\n",
        "  if (1) begin : g localparam K = 3; end\n",
        "endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
        "module sib #(parameter SIZE = 2) (); endmodule\n",
    );
    let with = |value: &str| program.replace("top.WIDTH", value);
    for value in ["top.WIDTH", "top.FLAGS[1]", "top.FLAGS[K]"] {
        clean(&resolve(&with(value)));
    }
    let design = resolve(program);
    assert_eq!(
        target(&design, "top.WIDTH"),
        Target::Symbol(symbol_of(&design, "top", "WIDTH"))
    );
    for (value, at, expected) in [
        ("top.g.K", "g", "resolves through the generate block"),
        (
            "top.bank[0].SIZE",
            "bank",
            "resolves through the arrayed instance `bank`",
        ),
        (
            "top.FLAGS[UNIT_IDX]",
            "[UNIT_IDX]",
            "is not a literal or a local parameter of the configuration",
        ),
        ("top.dynamic_value", "dynamic_value", "not a parameter"),
    ] {
        an_error_at(&with(value), 5, at, &[expected]);
    }
}

#[test]
fn only_a_built_in_constant_system_function_is_called_in_an_override() {
    let program = concat!(
        "config cfg;\n",
        "  design top;\n",
        "  instance top.a use .W($clog2(8));\n",
        "endconfig\n",
        "module top; leaf a(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
        "function int cf(int n); return n + 1; endfunction\n",
    );
    clean(&resolve(program));
    an_error_at(
        &program.replace("$clog2(8)", "cf(1)"),
        3,
        "cf",
        &["`cf` is called in the value of an override"],
    );
}

#[test]
fn an_override_only_use_clause_takes_the_configuration_suffix_of_the_cell_it_selects() {
    let program = concat!(
        "config cfg;\n",
        "  design top;\n",
        "  instance top.a use .W(4):config;\n",
        "endconfig\n",
        "config leaf; design leaf; endconfig\n",
        "module top; leaf a(); endmodule\n",
        "module leaf #(parameter W = 1) (); endmodule\n",
    );
    clean(&resolve(program));
    clean(&resolve(
        &program.replace("instance top.a use", "cell leaf use"),
    ));
    // The configuration of that name shall exist.
    let missing = program.replace("config leaf; design leaf; endconfig\n", "");
    an_error_at(&missing, 3, "use", &["`leaf` names no configuration"]);
    // A suffix with nothing to bind is still reported.
    error_at(
        &program.replace(".W(4)", ""),
        3,
        "use",
        &["a use clause of a configuration names no cell"],
    );
}

#[test]
fn the_label_of_endconfig_names_the_configuration() {
    // `endconfig [ : config_identifier ]` (A.1.5).
    let design = resolve("config cfg;\n  design top;\nendconfig : cfg\nmodule top; endmodule\n");
    clean(&design);
    assert_eq!(cell_of(&design, "cfg"), element(&design, "cfg"));
    // A configuration may share its name with a module (§33.2.1).
    clean(&resolve(
        "config top;\n  design top;\nendconfig : top\nmodule top; endmodule\n",
    ));
    let mismatch = "does not name the configuration `cfg` it closes";
    error_at(
        "config cfg;\n  design top;\nendconfig : other\nmodule top; endmodule\n",
        3,
        "other",
        &[mismatch],
    );
    // Another configuration of that name does not make the label right.
    error_at(
        concat!(
            "config other; design top; endconfig\n",
            "config cfg;\n  design top;\nendconfig : other\nmodule top; endmodule\n",
        ),
        4,
        "other",
        &[mismatch],
    );
}

// ---- covergroups (§19.3–§19.10)

/// `one_error_at`, with the fragments of the diagnostic as literals.
fn error_at(program: &str, line: usize, at: &str, expected: &[&str]) {
    let expected: Vec<String> = expected
        .iter()
        .map(|fragment| fragment.to_string())
        .collect();
    one_error_at(program, line, at, &expected);
}

/// The scope of the body of the first covergroup of the design.
fn covergroup_scope(design: &Design) -> usize {
    design
        .scopes()
        .iter()
        .position(|scope| scope.kind == ScopeKind::Covergroup)
        .unwrap_or_else(|| panic!("no covergroup in the design"))
}

/// The coverage item `name` of the first covergroup, when it declares one.
fn coverage_item(design: &Design, name: &str) -> Option<usize> {
    design.scopes()[covergroup_scope(design)]
        .coverage
        .get(name)
        .copied()
}

/// The kind of the coverage item `name` of the covergroup named `group`.
fn coverage_kind_in(design: &Design, group: &str, name: &str) -> SymbolKind {
    let scope = design
        .scopes()
        .iter()
        .position(|scope| {
            scope.kind == ScopeKind::Covergroup && scope.name.as_deref() == Some(group)
        })
        .unwrap_or_else(|| panic!("no covergroup {group:?} in the design"));
    let symbol = design.scopes()[scope]
        .coverage
        .get(name)
        .copied()
        .unwrap_or_else(|| panic!("no coverage item {name:?} in {group:?}"));
    design.symbol(symbol).kind.clone()
}

/// The kind of the coverage item `name` of the first covergroup.
fn coverage_kind(design: &Design, name: &str) -> SymbolKind {
    design
        .symbol(coverage_item(design, name).unwrap_or_else(|| panic!("no coverage item {name:?}")))
        .kind
        .clone()
}

#[test]
fn a_covergroup_is_a_scope_for_its_formals_and_what_it_covers() {
    let design = resolve(concat!(
        "module top; logic [3:0] x; logic clk;\n",
        "  covergroup cg(ref logic [3:0] v, input int lim) @(posedge clk);\n",
        "    option.goal = lim;\n",
        "    cp: coverpoint v iff (lim > 0) { bins low = {[0:3]}; }\n",
        "  endgroup\n",
        "  cg c = new(x, 8);\n",
        "endmodule\n",
    ));
    clean(&design);
    let group = covergroup_scope(&design);
    assert_eq!(design.scopes()[group].name.as_deref(), Some("cg"));
    assert_eq!(design.scopes()[group].parent, Some(body(&design, "top")));
    assert_eq!(
        declared(&design, element(&design, "top"), "cg"),
        SymbolKind::Covergroup
    );
    for name in ["v", "lim"] {
        let symbol = design.lookup(group, name).unwrap();
        assert_eq!(design.symbol(symbol).scope, group, "{name}");
    }
    for (name, written) in [("v", "v"), ("lim", "lim"), ("clk", "clk")] {
        let symbol = design.lookup(group, name).unwrap();
        let use_ = design
            .references()
            .iter()
            .find(|reference| reference.scope == group && reference.node.text() == written)
            .unwrap_or_else(|| panic!("no use of {name:?} in the covergroup"));
        assert_eq!(use_.target, Some(Target::Symbol(symbol)), "{name}");
    }
    // The clocking event is in the scope of the covergroup (§19.3).
    let event = design
        .references()
        .iter()
        .find(|reference| reference.node.text() == "clk")
        .unwrap();
    assert_eq!(event.scope, group);
}

#[test]
fn a_name_used_in_a_covergroup_is_resolved_in_the_scope_the_covergroup_is_declared_in() {
    let design = resolve(concat!(
        "package p; parameter W = 2; int pw; endpackage\n",
        "module top; import p::*; int mw; logic clk;\n",
        "  covergroup cg @(posedge clk);\n",
        "    option.weight = W;\n",
        "    a: coverpoint mw;\n",
        "    b: coverpoint pw;\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    let group = covergroup_scope(&design);
    for name in ["W", "mw", "pw"] {
        let symbol = design
            .lookup(group, name)
            .unwrap_or_else(|| panic!("{name}"));
        assert_ne!(
            design.symbol(symbol).scope,
            group,
            "{name} is declared outside"
        );
        assert_eq!(
            read_in(&design, group, name),
            Some(Target::Symbol(symbol)),
            "{name}"
        );
    }
}

#[test]
fn a_name_no_scope_declares_is_reported_where_it_is_used_in_a_covergroup() {
    let design = resolve(concat!(
        "module top; logic clk;\n",
        "  covergroup cg @(posedge clk);\n",
        "    a: coverpoint nowhere;\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    error_at(
        "module top; logic clk;\n  covergroup cg @(posedge clk);\n    a: coverpoint nowhere;\n  endgroup\nendmodule\n",
        3,
        "nowhere",
        &["`nowhere` is not declared: no declaration in this scope"],
    );
    assert_eq!(read_in(&design, covergroup_scope(&design), "nowhere"), None);
}

#[test]
fn a_covergroup_may_be_declared_in_a_package_an_interface_a_program_a_checker_or_the_unit() {
    let design = resolve(concat!(
        "package p; covergroup pg; coverpoint 8'hff; endgroup endpackage\n",
        "interface ifc; logic clk; covergroup ig @(posedge clk); coverpoint clk; endgroup endinterface\n",
        "program pgm; int v; covergroup qg; coverpoint v; endgroup endprogram\n",
        "checker ck(int v); covergroup kg; coverpoint v; endgroup endchecker\n",
        "int uv;\n",
        "covergroup ug; coverpoint uv; endgroup\n",
        "module top; pgm p(); ck k(1); ug u = new(); endmodule\n",
    ));
    clean(&design);
    let groups: Vec<_> = design
        .scopes()
        .iter()
        .filter(|scope| scope.kind == ScopeKind::Covergroup)
        .map(|scope| scope.name.clone().unwrap())
        .collect();
    let mut sorted = groups.clone();
    sorted.sort();
    assert_eq!(sorted, ["ig", "kg", "pg", "qg", "ug"]);
    let checker = design
        .scopes()
        .iter()
        .position(|scope| scope.kind == ScopeKind::Checker)
        .unwrap();
    let in_checker = design
        .scopes()
        .iter()
        .position(|scope| {
            scope.kind == ScopeKind::Covergroup && scope.name.as_deref() == Some("kg")
        })
        .unwrap();
    // A covergroup in a checker reads the checker's names (§17.6).
    assert_eq!(design.scopes()[in_checker].parent, Some(checker));
    assert!(read_in(&design, in_checker, "v").is_some());
}

#[test]
fn a_formal_argument_of_a_covergroup_is_an_input_or_a_ref() {
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg(output int a);\n",
            "    cp: coverpoint a;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        2,
        "output",
        &[
            "`output` is written before a formal argument of a covergroup: an output or an inout is illegal as a formal argument of a covergroup (§19.3)",
        ],
    );
    error_at(
        "module top; int a;\n  covergroup cg(inout int a);\n    cp: coverpoint a;\n  endgroup\nendmodule\n",
        2,
        "inout",
        &["`inout` is written before a formal argument of a covergroup"],
    );
}

#[test]
fn the_formals_of_the_sample_method_belong_to_the_covergroup() {
    error_at(
        "module top; int v; bit b;\n  covergroup C1 (int v) with function sample (int v, bit b);\n    coverpoint v;\n  endgroup\nendmodule\n",
        2,
        "int v, bit b",
        &["`v` is already declared in this scope as a variable; the first declaration is at 2:18"],
    );
    let design = resolve(concat!(
        "module top; bit b;\n",
        "  covergroup C1 (int w) with function sample (bit b);\n",
        "    coverpoint b;\n",
        "    cx: cross b, w;\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    let group = covergroup_scope(&design);
    for name in ["w", "b"] {
        let symbol = design.lookup(group, name).unwrap();
        assert_eq!(design.symbol(symbol).scope, group);
    }
    error_at(
        "module top;\n  covergroup C1 with function sample (output int v);\n    coverpoint v;\n  endgroup\nendmodule\n",
        2,
        "output",
        &[
            "`output` is written before a formal argument of a covergroup: a formal argument of the sample method does not take an output direction (§19.8.1)",
        ],
    );
}

#[test]
fn a_coverpoint_is_named_by_its_label_or_by_the_variable_it_covers() {
    let design = resolve(concat!(
        "module top; int x, y; logic clk;\n",
        "  covergroup cg @(posedge clk);\n",
        "    a: coverpoint x;\n",
        "    coverpoint y;\n",
        "    coverpoint x + y;\n",
        "  endgroup\n",
        "  cg c = new();\n",
        "  initial $display(c.a, c.y);\n",
        "endmodule\n",
    ));
    clean(&design);
    assert_eq!(coverage_kind(&design, "a"), SymbolKind::Coverpoint);
    assert_eq!(coverage_kind(&design, "y"), SymbolKind::Coverpoint);
    // A coverpoint of an expression that is not one variable has no name
    // the language can use (§19.5).
    assert_eq!(coverage_item(&design, "x"), None);
    assert!(matches!(
        target(&design, "c.y"),
        Target::Member(symbol) if design.symbol(symbol).kind == SymbolKind::Coverpoint
    ));
    // The label and the variable are in two name spaces.
    let design = resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg; a: coverpoint a; b: cross a; endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_coverpoint_or_a_cross_declared_twice_in_a_covergroup_is_reported_at_the_second() {
    let design = resolve(concat!(
        "module top; int x, y;\n",
        "  covergroup cg;\n",
        "    a: coverpoint x;\n",
        "    b: coverpoint y;\n",
        "    a: cross x, y;\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    one_error(
        &design,
        &["`a` is already a coverpoint of this covergroup; the first declaration is at 3:5"],
    );
    let design = resolve(concat!(
        "module top; int x;\n",
        "  covergroup cg;\n",
        "    coverpoint x;\n",
        "    x: coverpoint x;\n",
        "  endgroup\n",
        "endgroup\n",
    ));
    one_error(
        &design,
        &["`x` is already a coverpoint of this covergroup; the first declaration is at 3:16"],
    );
}

#[test]
fn a_coverpoint_with_a_data_type_is_named_by_its_label() {
    let design = resolve(concat!(
        "module top; int x;\n",
        "  covergroup cg;\n",
        "    bit [7:0] d: coverpoint x[31:24];\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    assert_eq!(coverage_kind(&design, "d"), SymbolKind::Coverpoint);
    error_at(
        "module top; int x;\n  covergroup cg;\n    bit [7:0] coverpoint x[31:24];\n  endgroup\nendmodule\n",
        3,
        "bit",
        &["a coverpoint with a data type is named by its label (§19.5)"],
    );
}

#[test]
fn a_coverpoint_name_is_read_in_a_cross_in_a_hierarchical_name_and_after_scope_resolution_only() {
    // In the expression of a coverpoint, `a` is not the coverpoint `a`.
    error_at(
        "module top; int x, w;\n  covergroup cg;\n    a: coverpoint x;\n    b: coverpoint a;\n  endgroup\nendmodule\n",
        4,
        "a;",
        &["`a` is not declared"],
    );
    let design = resolve(concat!(
        "module top; int x, w;\n",
        "  covergroup cg;\n",
        "    a: coverpoint x;\n",
        "    b: cross a;\n",
        "  endgroup\n",
        "  cg c = new();\n",
        "  initial begin\n",
        "    w = c.a;\n",
        "    w = c.a.get_inst_coverage();\n",
        "    w = c.b.get_coverage();\n",
        "    w = cg::a::get_coverage();\n",
        "    cg::b::type_option.weight = 1;\n",
        "    c.a.option.weight = 2;\n",
        "  end\n",
        "endmodule\n",
    ));
    clean(&design);
    let group = covergroup_scope(&design);
    let item = coverage_item(&design, "a").unwrap();
    assert_eq!(read_in(&design, group, "a"), Some(Target::Symbol(item)));
    assert_eq!(target(&design, "c.a"), Target::Member(item));
    for name in [
        "c.a.get_inst_coverage",
        "c.b.get_coverage",
        "cg::a::get_coverage",
        "cg::b::type_option.weight",
        "c.a.option.weight",
    ] {
        assert_eq!(target(&design, name), Target::Builtin, "{name}");
    }
    // A covergroup variable reaches its coverage items only.
    error_at(
        concat!(
            "module top; int x, w;\n",
            "  covergroup cg; a: coverpoint x; endgroup\n",
            "  cg c = new();\n",
            "  initial c.zz.option.weight = 2;\n",
            "endmodule\n",
        ),
        4,
        "zz",
        &["`c` is a variable and has no member `zz`"],
    );
}

#[test]
fn a_cross_lists_the_coverpoints_of_its_covergroup_and_variables() {
    let design = resolve(concat!(
        "module top; int x, y;\n",
        "  covergroup cg;\n",
        "    a: coverpoint x;\n",
        "    xr: cross a, y;\n",
        "  endgroup\n",
        "  cg c = new();\n",
        "  initial $display(c.y, c.xr);\n",
        "endmodule\n",
    ));
    clean(&design);
    let group = covergroup_scope(&design);
    let a = coverage_item(&design, "a").unwrap();
    assert_eq!(read_in(&design, group, "a"), Some(Target::Symbol(a)));
    // A variable that is crossed gets a coverpoint named after it (§19.6).
    let y = coverage_item(&design, "y").unwrap();
    assert_ne!(y, design.lookup(group, "y").unwrap());
    assert_eq!(read_in(&design, group, "y"), Some(Target::Symbol(y)));
    assert_eq!(coverage_kind(&design, "y"), SymbolKind::Coverpoint);
    assert_eq!(coverage_kind(&design, "xr"), SymbolKind::Cross);
    assert!(
        matches!(target(&design, "c.y"), Target::Member(symbol) if symbol == coverage_item(&design, "y").unwrap())
    );
    assert!(
        matches!(target(&design, "c.xr"), Target::Member(symbol) if symbol == coverage_item(&design, "xr").unwrap())
    );
}

#[test]
fn a_cross_item_that_is_no_coverpoint_and_no_variable_is_reported() {
    error_at(
        concat!(
            "module top; int x;\n",
            "  covergroup cg;\n",
            "    a: coverpoint x;\n",
            "    xr: cross a, nowhere;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        4,
        "nowhere",
        &[
            "`nowhere` is neither a coverpoint of covergroup `cg` nor a variable visible in it: a cross lists coverpoints of its own covergroup and variables (§19.6)",
        ],
    );
    // A coverpoint of another covergroup does not take part (§19.6).
    error_at(
        concat!(
            "module top; int x, y;\n",
            "  covergroup cg1; p1: coverpoint x; endgroup\n",
            "  covergroup cg2; p2: coverpoint y; xr: cross p1, p2; endgroup\n",
            "endmodule\n",
        ),
        3,
        "p1, p2",
        &["`p1` is neither a coverpoint of covergroup `cg2`"],
    );
    // Nor a name that is neither a coverpoint nor a variable.
    error_at(
        concat!(
            "module top; int x;\n",
            "  function f; return 1; endfunction\n",
            "  covergroup cg; a: coverpoint x; xr: cross a, f; endgroup\n",
            "endmodule\n",
        ),
        3,
        "f; endgroup",
        &["`f` is a function; a cross of covergroup `cg` lists its coverpoints and variables (§19.6)"],
    );
}

#[test]
fn binsof_names_a_coverpoint_the_cross_lists_or_a_bin_of_one() {
    let design = resolve(concat!(
        "module top; logic [7:0] a, b;\n",
        "  covergroup cg;\n",
        "    coverpoint a { bins low[] = {[0:127]}; }\n",
        "    coverpoint b { bins two[] = {[0:1]}; }\n",
        "    X: cross a, b { bins c1 = binsof(a.low) || binsof(b); ignore_bins i = binsof(a); }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    let low = design
        .symbol(coverage_item(&design, "a").unwrap())
        .members
        .map(|bins| design.symbols_of(bins)["low"])
        .unwrap();
    assert_eq!(target(&design, "a.low"), Target::Member(low));
    let b = coverage_item(&design, "b").unwrap();
    assert!(design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "b")
        .any(|reference| reference.target == Some(Target::Symbol(b))));
    error_at(
        concat!(
            "module top; logic [7:0] a, b;\n",
            "  covergroup cg;\n",
            "    coverpoint a { bins low[] = {[0:127]}; }\n",
            "    coverpoint b;\n",
            "    X: cross a, b { bins c1 = binsof(a.nosuch) || binsof(b); }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        5,
        "nosuch",
        &["`nosuch` is not a bin of coverpoint `a` of covergroup `cg` (a.nosuch)"],
    );
    error_at(
        concat!(
            "module top; logic [7:0] a, b, c;\n",
            "  covergroup cg;\n",
            "    coverpoint a;\n",
            "    coverpoint c;\n",
            "    X: cross a, b { bins c1 = binsof(c); }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        5,
        "c);",
        &[
            "`c` is not a coverpoint cross `X` lists; `binsof` names a coverpoint of the cross, or a bin of one (c)",
        ],
    );
}

#[test]
fn the_selection_of_a_bin_names_its_own_coverpoint_or_cross_only() {
    let design = resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg;\n",
        "    b: coverpoint a;\n",
        "    b2: coverpoint a { bins f[] = b2 with (item % 2 == 0); }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        read_in(&design, covergroup_scope(&design), "b2"),
        Some(Target::Symbol(coverage_item(&design, "b2").unwrap()))
    );
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    b: coverpoint a;\n",
            "    b2: coverpoint a { bins f[] = b with (item % 2 == 0); }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        4,
        "b with",
        &[
            "`b` is not the coverpoint this bin is declared in; the selection of a bin of a coverpoint names that coverpoint only (§19.5.1.1)",
        ],
    );
    // In a cross, the selection names the cross itself (§19.6.1.2).
    let design = resolve(concat!(
        "module top; int a, b;\n",
        "  covergroup cg;\n",
        "    coverpoint a;\n",
        "    coverpoint b;\n",
        "    X: cross a, b { bins one = X with (a + b < 4); }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        read_in(&design, covergroup_scope(&design), "X"),
        Some(Target::Symbol(coverage_item(&design, "X").unwrap()))
    );
    error_at(
        concat!(
            "module top; int a, b;\n",
            "  covergroup cg;\n",
            "    coverpoint a;\n",
            "    coverpoint b;\n",
            "    Y: cross a, b;\n",
            "    X: cross a, b { bins one = Y with (a + b < 4); }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        6,
        "Y with",
        &[
            "`Y` is not the cross this bin is declared in; the selection of a bin of a cross names that cross only (§19.6.1.2)",
        ],
    );
}

#[test]
fn item_in_the_filter_of_a_coverpoint_bin_is_the_candidate_value() {
    let design = resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg;\n",
        "    b: coverpoint a { bins m[] = {[0:255]} with (item % 3 == 0); }\n",
        "    c: coverpoint a { bins n[] = {[0:255]} with (item % 2); }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    assert_eq!(target(&design, "item"), Target::Builtin);
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    b: coverpoint a { bins m[] = {[0:255]} with (itm % 3 == 0); }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "itm",
        &["`itm` is not declared"],
    );
}

#[test]
fn a_coverage_option_is_read_at_its_level_specified_once_and_with_its_value() {
    let design = resolve(concat!(
        "module top; int a, w; string s;\n",
        "  covergroup cg;\n",
        "    option.comment = s;\n",
        "    option.weight = w;\n",
        "    type_option.strobe = 1;\n",
        "    b: coverpoint a { option.auto_bin_max = 8; option.weight = 2; type_option.weight = 3; }\n",
        "    X: cross a, b { option.cross_num_print_missing = 4; option.goal = 90; }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    assert!(design.lookup(covergroup_scope(&design), "w").is_some());
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    b: coverpoint a { option.name = \"b\"; }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "name",
        &["`option.name` is an option of a covergroup, not of a coverpoint (§19.7)"],
    );
    let design = resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg;\n",
        "    b: coverpoint a;\n",
        "    X: cross a, b { option.auto_bin_max = 4; }\n",
        "    b2: coverpoint a { type_option.strobe = 1; }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 2, "{}", rendered.join("\n"));
    assert!(
        rendered[0].contains("`option.auto_bin_max` is an option of a covergroup or a coverpoint, not of a cross (§19.7)"),
        "{}",
        rendered[0]
    );
    assert!(
        rendered[1].contains(
            "`type_option.strobe` is an option of a covergroup, not of a coverpoint (§19.7)"
        ),
        "{}",
        rendered[1]
    );
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    option.foo = 1;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "foo",
        &["`option.foo` names no coverage option; `option` has the members name, weight, goal, comment, at_least, auto_bin_max"],
    );
    // An option is specified once for one item (§19.7).
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    option.weight = 1;\n",
            "    option.weight = 2;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        4,
        "weight",
        &["`option.weight` is specified twice for this covergroup; an option is specified once (§19.7)"],
    );
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    b: coverpoint a { option.goal = 1; option.goal = 2; }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "goal = 2",
        &["`option.goal` is specified twice for this coverpoint; an option is specified once (§19.7)"],
    );
}

#[test]
fn an_embedded_covergroup_declares_an_instance_variable_that_reads_the_class() {
    let design = resolve(concat!(
        "class xyz;\n",
        "  bit [3:0] m_x;\n",
        "  int m_y;\n",
        "  bit m_z;\n",
        "  covergroup cov1 @m_z;\n",
        "    coverpoint m_x;\n",
        "    cp_y: coverpoint this.m_y;\n",
        "    option.comment = \"c\";\n",
        "  endgroup\n",
        "  function new(); cov1 = new; endfunction\n",
        "endclass\n",
        "module top; xyz o = new(); initial begin o.cov1.sample(); $display(o.cov1.m_x); end endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        declared(&design, element(&design, "xyz"), "cov1"),
        SymbolKind::Var
    );
    let group = design
        .scopes()
        .iter()
        .position(|scope| scope.kind == ScopeKind::Covergroup)
        .unwrap();
    assert_eq!(design.scopes()[group].parent, Some(body(&design, "xyz")));
    for name in ["m_x", "m_z"] {
        assert!(read_in(&design, group, name).is_some(), "{name}");
    }
    assert!(matches!(target(&design, "this.m_y"), Target::Symbol(_)));
    assert_eq!(target(&design, "o.cov1.sample"), Target::Builtin);
    assert!(matches!(target(&design, "o.cov1.m_x"), Target::Member(_)));
}

#[test]
fn a_covergroup_variable_has_the_methods_of_a_covergroup() {
    let design = resolve(concat!(
        "module top; int a, r;\n",
        "  covergroup cg(ref int a);\n",
        "    option.per_instance = 1;\n",
        "    b: coverpoint a;\n",
        "  endgroup\n",
        "  cg c = new(a);\n",
        "  initial begin\n",
        "    c.sample();\n",
        "    c.set_inst_name(\"n\");\n",
        "    c.start();\n",
        "    c.stop();\n",
        "    r = c.get_coverage();\n",
        "    r = c.get_inst_coverage();\n",
        "    r = c.b.get_inst_coverage();\n",
        "    c.b.start();\n",
        "  end\n",
        "endmodule\n",
    ));
    clean(&design);
    for name in [
        "c.sample",
        "c.set_inst_name",
        "c.start",
        "c.stop",
        "c.get_coverage",
        "c.get_inst_coverage",
        "c.b.get_inst_coverage",
        "c.b.start",
    ] {
        assert_eq!(target(&design, name), Target::Builtin, "{name}");
    }
    // A method a covergroup does not have is reported.
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg; b: coverpoint a; endgroup\n",
            "  cg c = new();\n",
            "  initial c.b.sample();\n",
            "endmodule\n",
        ),
        4,
        "sample",
        &["`b` is a coverpoint and has no member `sample` (c.b.sample)"],
    );
}

#[test]
fn a_formal_argument_of_a_covergroup_is_not_reached_by_a_hierarchical_name() {
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg(ref int r);\n",
            "    cp: coverpoint r;\n",
            "  endgroup\n",
            "  cg c = new(a);\n",
            "  initial $display(c.r);\n",
            "endmodule\n",
        ),
        6,
        "r);",
        &["`c` is a variable and has no member `r` (c.r)"],
    );
}

#[test]
fn the_bins_of_a_coverpoint_are_declared_in_its_own_scope() {
    let design = resolve(concat!(
        "module top; int a, lo;\n",
        "  covergroup cg;\n",
        "    b: coverpoint a { bins lo = {[0:3]}; bins hi[] = {[lo:9]}; ignore_bins ig = {7}; }\n",
        "    c: coverpoint a { bins lo = {1}; }\n",
        "  endgroup\n",
        "  cg obj = new();\n",
        "  initial $display(obj.b.hi);\n",
        "endmodule\n",
    ));
    clean(&design);
    let b = coverage_item(&design, "b").unwrap();
    let bins = design.symbol(b).members.unwrap();
    assert_eq!(design.scopes()[bins].kind, ScopeKind::Coverpoint);
    let kinds: Vec<_> = design
        .symbols_of(bins)
        .values()
        .map(|&symbol| design.symbol(symbol).kind.clone())
        .collect();
    assert!(kinds.iter().all(|kind| *kind == SymbolKind::Bin));
    assert_eq!(design.symbols_of(bins).len(), 3);
    assert!(
        matches!(target(&design, "obj.b.hi"), Target::Member(symbol) if design.symbol(symbol).kind == SymbolKind::Bin)
    );
    // A bin name is not visible to an expression (§19.5.1.2).
    assert_eq!(
        read_in(&design, covergroup_scope(&design), "lo").map(|t| match t {
            Target::Symbol(symbol) => design.symbol(symbol).scope,
            _ => usize::MAX,
        }),
        Some(body(&design, "top"))
    );
    // The same bin name in two coverpoints is two bins.
    let c = coverage_item(&design, "c").unwrap();
    assert_ne!(b, c);
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    b: coverpoint a { bins lo = {[0:3]}; bins lo = {[4:9]}; }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "lo = {[4:9]}",
        &["`lo` is already declared in this scope as a bins; the first declaration is at 3:28"],
    );
}

#[test]
fn the_covergroup_of_the_standard_crosses_coverpoints_and_selects_bins() {
    // The example of §19.6.1.2, with its `intersect` in parentheses left
    // out, which the parser does not read yet.
    let design = resolve(concat!(
        "module top;\n",
        "  logic [0:7] a, b;\n",
        "  parameter [0:7] mask = 8'h0f;\n",
        "  covergroup cg;\n",
        "    coverpoint a\n",
        "    {\n",
        "      bins low[] = {[0:127]};\n",
        "      bins high = {[128:255]};\n",
        "    }\n",
        "    coverpoint b\n",
        "    {\n",
        "      bins two[] = b with (item % 2 == 0);\n",
        "      bins three[] = b with (item % 3 == 0);\n",
        "    }\n",
        "    X: cross a,b\n",
        "    {\n",
        "      bins apple = X with (a+b < 257) matches 127;\n",
        "      bins cherry = binsof(b) intersect {[0:50]} && binsof(a.low) intersect {[0:50]} with (a==b);\n",
        "      bins plum = binsof(b.two) with (b > 12)\n",
        "               || binsof(a.low) with (a & b & mask);\n",
        "    }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    let group = covergroup_scope(&design);
    for name in ["a", "b", "X"] {
        assert!(coverage_item(&design, name).is_some(), "{name}");
    }
    assert_eq!(
        read_in(&design, group, "X"),
        Some(Target::Symbol(coverage_item(&design, "X").unwrap()))
    );
    assert!(matches!(target(&design, "b.two"), Target::Member(_)));
    assert!(matches!(target(&design, "mask"), Target::Symbol(_)));
}

#[test]
fn the_covergroup_of_the_standard_with_arguments_and_implicit_coverpoints() {
    // The examples of §19.3 and §19.5.
    let design = resolve(concat!(
        "module top;\n",
        "  bit [3:0] pixel_adr, pixel_offset, pixel_hue;\n",
        "  enum { red, green, blue } color;\n",
        "  logic clk;\n",
        "  int c;\n",
        "  covergroup g2 @(posedge clk);\n",
        "    Hue: coverpoint pixel_hue;\n",
        "    Offset: coverpoint pixel_offset;\n",
        "    AxC: cross color, pixel_adr;\n",
        "    all: cross color, Hue, Offset;\n",
        "  endgroup\n",
        "  covergroup cg (ref int x, ref int y, input int c);\n",
        "    coverpoint x;\n",
        "    b: coverpoint y;\n",
        "    cx: coverpoint x;\n",
        "    option.weight = c;\n",
        "    bit [7:0] d: coverpoint y[31:24];\n",
        "    e: coverpoint x { option.weight = 2; }\n",
        "    cross x, y { option.weight = c; }\n",
        "  endgroup\n",
        "endmodule\n",
    ));
    clean(&design);
    for name in ["x", "y", "cx", "d", "e"] {
        assert_eq!(
            coverage_kind_in(&design, "cg", name),
            SymbolKind::Coverpoint,
            "{name}"
        );
    }
    for name in ["Hue", "Offset", "AxC", "all", "color", "pixel_adr"] {
        assert_eq!(
            coverage_kind_in(&design, "g2", name),
            if matches!(name, "AxC" | "all") {
                SymbolKind::Cross
            } else {
                SymbolKind::Coverpoint
            },
            "{name}"
        );
    }
}

// ---- checkers (§17.2, §17.3)

/// What the use of `name` written in `scope` resolved to.
fn read_in(design: &Design, scope: usize, name: &str) -> Option<Target> {
    design
        .references()
        .iter()
        .find(|reference| reference.scope == scope && reference.node.text() == name)
        .unwrap_or_else(|| panic!("no reference to {name:?} in scope {scope}"))
        .target
}

/// The scope of the body of the one checker of the design, wherever it is
/// declared.
fn checker_scope(design: &Design) -> usize {
    design
        .scopes()
        .iter()
        .position(|scope| scope.kind == ScopeKind::Checker)
        .unwrap_or_else(|| panic!("no checker in the design"))
}

#[test]
fn a_checker_is_a_scope_for_its_formals_and_what_its_body_declares() {
    let design = resolve(concat!(
        "checker c(logic a, b); int v; initial begin : blk int w; w = a; end endchecker\n",
        "module top(input logic x, y); c ck(x, y); endmodule\n",
    ));
    clean(&design);
    assert_eq!(design.scopes()[body(&design, "c")].kind, ScopeKind::Checker);
    let checker = element(&design, "c");
    for name in ["a", "b"] {
        assert_eq!(
            declared(&design, checker, name),
            SymbolKind::Port {
                direction: Direction::Input
            }
        );
    }
    assert_eq!(declared(&design, checker, "v"), SymbolKind::Var);
    assert_eq!(declared(&design, checker, "blk"), SymbolKind::Scope);
}

#[test]
fn a_name_used_in_a_checker_is_resolved_in_the_scope_the_checker_is_declared_in() {
    let design = resolve(concat!(
        "module top; int v = 1; checker c(logic a); int w; ",
        "initial $display(a, v, w); endchecker c ck(1); endmodule\n",
    ));
    clean(&design);
    let checker = checker_scope(&design);
    let top = body(&design, "top");
    assert_eq!(
        read_in(&design, checker, "a"),
        Some(Target::Symbol(design.symbols_of(checker)["a"]))
    );
    assert_eq!(
        read_in(&design, checker, "v"),
        Some(Target::Symbol(design.symbols_of(top)["v"]))
    );
    assert_eq!(
        read_in(&design, checker, "w"),
        Some(Target::Symbol(design.symbols_of(checker)["w"]))
    );
    let design = resolve(concat!(
        "module top; int v = 1; checker c(logic a); int v; ",
        "initial $display(v); endchecker c ck(1); endmodule\n",
    ));
    clean(&design);
    let checker = checker_scope(&design);
    assert_eq!(
        read_in(&design, checker, "v"),
        Some(Target::Symbol(design.symbols_of(checker)["v"]))
    );
}

#[test]
fn a_name_no_scope_declares_is_reported_where_it_is_used_in_a_checker() {
    one_error_at(
        "checker c(logic a); wire w = a & nosuch; endchecker\nmodule top(input logic x); c ck(x); endmodule\n",
        1,
        "nosuch",
        &["`nosuch` is not declared".to_owned()],
    );
    let design = resolve(concat!(
        "checker c(logic a); initial $display(v); int v; endchecker\n",
        "module top(input logic x); c ck(x); endmodule\n",
    ));
    one_error(
        &design,
        &["`v` is used before its declaration: the variable is declared at 1:46"],
    );
}

#[test]
fn a_checker_formal_takes_the_direction_written_or_that_of_the_formal_before_it() {
    let design = resolve(concat!(
        "checker c(logic a, b, output bit f, g, input logic h); endchecker\n",
        "module top(input logic x, y, z); c ck(.a(x), .b(x), .f(y), .g(y), .h(z)); endmodule\n",
    ));
    clean(&design);
    let checker = element(&design, "c");
    for (name, direction) in [
        ("a", Direction::Input),
        ("b", Direction::Input),
        ("f", Direction::Output),
        ("g", Direction::Output),
        ("h", Direction::Input),
    ] {
        assert_eq!(
            declared(&design, checker, name),
            SymbolKind::Port { direction },
            "{name}"
        );
    }
}

#[test]
fn a_checker_formal_with_no_type_of_its_own_has_the_type_of_the_formal_before_it() {
    let design = resolve(concat!(
        "typedef struct packed { logic [3:0] hi; logic [3:0] lo; } pair_t;\n",
        "checker c(pair_t p, q, r); pair_t s; wire [3:0] w = p.hi & q.lo & r.hi & s.hi; endchecker\n",
        "module top(input logic [3:0] x); c ck(x); endmodule\n",
    ));
    clean(&design);
    for path in ["p.hi", "q.lo", "r.hi", "s.hi"] {
        assert!(
            matches!(target(&design, path), Target::Member(_)),
            "{path} must resolve to a member"
        );
    }
}

#[test]
fn the_default_of_a_checker_formal_is_read_in_the_checker() {
    let design = resolve(concat!(
        "checker c(logic a, logic en = 1'b1); wire w = a & en; endchecker\n",
        "module top(input logic x); int q; c ck(x); endmodule\n",
    ));
    clean(&design);
    let design = resolve(concat!(
        "checker c(logic a, logic en = q); wire w = a & en; endchecker\n",
        "module top(input logic x); int q; c ck(x); endmodule\n",
    ));
    one_error(&design, &["`q` is not declared"]);
}

#[test]
fn what_a_checker_declares_in_its_items_is_resolved() {
    let design = resolve(concat!(
        "checker c(logic a, event clock);\n",
        "  default clocking @clock; endclocking\n",
        "  function automatic logic f(logic x); return ~x; endfunction\n",
        "  property p(logic sig); sig |-> f(sig); endproperty\n",
        "  sequence s(logic x); x ##1 x; endsequence\n",
        "  if (1) begin : g int k; initial k = 1; end\n",
        "  for (genvar i = 0; i < 2; i++) begin : h int m; initial m = i; end\n",
        "  a1: assert property (@clock a |-> f(a));\n",
        "endchecker\n",
        "module top(input logic x, clk); c ck(x, posedge clk); endmodule\n",
    ));
    clean(&design);
    let checker = body(&design, "c");
    let named = |name: &str, kind: ScopeKind| {
        design
            .scopes()
            .iter()
            .position(|scope| {
                scope.parent == Some(checker)
                    && scope.kind == kind
                    && scope.name.as_deref() == Some(name)
            })
            .unwrap_or_else(|| panic!("no scope of kind {:?} named {name:?}", kind.as_str()))
    };
    let function = named("f", ScopeKind::Function);
    let property = named("p", ScopeKind::Block);
    let sequence = named("s", ScopeKind::Block);
    let block = named("g", ScopeKind::GenerateBlock);
    let loop_ = named("h", ScopeKind::GenerateLoop);
    for (scope, name) in [
        (function, "x"),
        (property, "sig"),
        (sequence, "x"),
        (block, "k"),
        (loop_, "i"),
    ] {
        assert_eq!(
            read_in(&design, scope, name),
            Some(Target::Symbol(design.symbols_of(scope)[name])),
            "{name:?} in scope {scope}"
        );
    }
    assert_eq!(
        read_in(&design, checker, "clock"),
        Some(Target::Symbol(design.symbols_of(checker)["clock"]))
    );
}

#[test]
fn a_checker_instance_connects_its_formals_as_a_module_instance_does() {
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x, y); c ck(.b(y), .a(x)); endmodule\n",
    ));
    clean(&design);
    let checker = body(&design, "c");
    for formal in ["a", "b"] {
        let Target::Symbol(symbol) = target(&design, formal) else {
            panic!(".{formal} must bind the formal {formal}");
        };
        assert_eq!(symbol, design.symbols_of(checker)[formal]);
    }
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x, y); c ck(y, x); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_checker_connection_to_a_formal_the_checker_does_not_declare_is_reported() {
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x, y); c ck(.a(x), .nosuch(y)); endmodule\n",
    ));
    one_error(&design, &["port `nosuch` is not declared by `c`"]);
}

#[test]
fn an_ordered_checker_connection_past_the_last_formal_is_reported() {
    one_error_at(
        "checker c(logic a, b); endchecker\nmodule top(input logic x, y); c ck(x, y, x); endmodule\n",
        2,
        "x);",
        &["`c` declares 2 ports; ordered connection 3 (`x`) has no port".to_owned()],
    );
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x); c ck(x); endmodule\n",
    ));
    clean(&design);
    one_error_at(
        "checker c; int v; endchecker\nmodule top(input logic x, y); c ck(x); endmodule\n",
        2,
        "x);",
        &["`c` declares no ports; ordered connection 1 (`x`) has no port".to_owned()],
    );
}

#[test]
fn positional_and_named_checker_connections_are_not_mixed() {
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x, y); c ck(.a(x), y); endmodule\n",
    ));
    one_error(
        &design,
        &["positional and named port connections shall not be mixed in one instantiation of `c`"],
    );
}

#[test]
fn a_checker_formal_connected_more_than_once_is_reported() {
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x, y); c ck(.a(x), .a(y)); endmodule\n",
    ));
    one_error(&design, &["port `a` is connected more than once"]);
}

#[test]
fn a_wildcard_or_implicit_connection_binds_a_checker_instance_in_the_instantiating_scope() {
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic a, b); c ck(.a, .b), ck2(.*); endmodule\n",
    ));
    clean(&design);
    let top = body(&design, "top");
    let checker = body(&design, "c");
    for name in ["a", "b"] {
        // `.a` binds the formal `a` and reads `a` in `top` (§23.3.2.3).
        let bound: Vec<Option<Target>> = design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == name)
            .map(|reference| reference.target)
            .collect();
        assert!(bound.contains(&Some(Target::Symbol(design.symbols_of(checker)[name]))));
        assert!(bound.contains(&Some(Target::Symbol(design.symbols_of(top)[name]))));
    }
    let wildcard: Vec<Option<Target>> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == ".*")
        .map(|reference| reference.target)
        .collect();
    assert_eq!(wildcard.len(), 2);
    for name in ["a", "b"] {
        assert!(
            wildcard.contains(&Some(Target::Symbol(design.symbols_of(top)[name]))),
            "`.*` must read {name} in `top`"
        );
    }
    let design = resolve(concat!(
        "checker c(logic a, b); endchecker\n",
        "module top(input logic x); c ck(.*); endmodule\n",
    ));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 2, "{}", rendered.join("\n"));
    for name in ["a", "b"] {
        assert!(
            rendered.iter().any(|line| line.contains(&format!(
                "`.*` finds no `{name}` in scope for the port of `c`"
            ))),
            "{}",
            rendered.join("\n")
        );
    }
}

#[test]
fn a_checker_is_named_through_its_package() {
    let design = resolve(concat!(
        "package p; checker c(logic a); endchecker endpackage\n",
        "module top(input logic x); p::c ck(x); import p::c; c ck2(x); ",
        "import p::*; c ck3(x); endmodule\n",
    ));
    clean(&design);
    let Target::Symbol(named) = target(&design, "p::c") else {
        panic!("`p::c` must resolve");
    };
    let SymbolKind::Element(checker) = design.symbol(named).kind else {
        panic!("`p::c` must name a design element");
    };
    assert_eq!(design.element_by_id(checker).kind, ElementKind::Checker);
    for name in ["ck", "ck2", "ck3"] {
        assert_eq!(
            declared(&design, element(&design, "top"), name),
            SymbolKind::CheckerInstance { target: checker },
            "{name}"
        );
    }
}

#[test]
fn a_checker_may_be_declared_in_a_module_a_package_or_a_checker() {
    let design = resolve(concat!(
        "checker inner(logic a); endchecker\n",
        "checker outer(logic b); inner i(b); endchecker\n",
        "module top(input logic x, y); checker helper(logic c); endchecker ",
        "helper l(x); outer o(y); endmodule\n",
    ));
    clean(&design);
    let inner = element(&design, "inner");
    assert_eq!(
        declared(&design, element(&design, "outer"), "i"),
        SymbolKind::CheckerInstance { target: inner }
    );
    let SymbolKind::Element(helper) = declared(&design, element(&design, "top"), "helper") else {
        panic!("`helper` must be declared in `top`");
    };
    assert_eq!(design.element_by_id(helper).kind, ElementKind::Checker);
    assert_eq!(
        design.scopes()[design.element_by_id(helper).scope].parent,
        Some(body(&design, "top"))
    );
    assert_eq!(
        declared(&design, element(&design, "top"), "l"),
        SymbolKind::CheckerInstance { target: helper }
    );
    let design = resolve(concat!(
        "package p; checker c(logic a); endchecker endpackage\n",
        "module top(input logic x); import p::*; c ck(x); endmodule\n",
    ));
    clean(&design);
    let package = body(&design, "p");
    let SymbolKind::Element(packaged) = design.symbol(design.symbols_of(package)["c"]).kind else {
        panic!("`c` must be declared in `p`");
    };
    assert_eq!(design.element_by_id(packaged).kind, ElementKind::Checker);
    assert_eq!(
        declared(&design, element(&design, "top"), "ck"),
        SymbolKind::CheckerInstance { target: packaged }
    );
}

#[test]
fn a_hierarchical_name_does_not_reach_into_a_checker() {
    let design = resolve(concat!(
        "checker c(logic a, b); int v; endchecker\n",
        "module top(input logic x, y); c ck(x, y); initial $display(ck.v, c.v); endmodule\n",
    ));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 2, "{}", rendered.join("\n"));
    assert!(rendered[0].contains(
        "`ck` is an instance of checker `c`; a hierarchical name does not reach into a checker (ck.v)"
    ));
    assert!(rendered[1]
        .contains("`c` is a checker; a hierarchical name does not reach into a checker (c.v)"));
}

#[test]
fn a_module_is_not_instantiated_in_a_checker() {
    let design = resolve(concat!(
        "module child; endmodule\n",
        "checker c(logic a); child u(); endchecker\n",
        "module top(input logic x); c ck(x); endmodule\n",
    ));
    one_error(
        &design,
        &["`child` is a module; a module, an interface or a program shall not be instantiated in a checker"],
    );
}

#[test]
fn an_upward_name_in_a_checker_is_searched_from_the_scope_it_is_declared_in() {
    let design = resolve(concat!(
        "checker c(logic a); initial $display(u.q); endchecker\n",
        "module leaf; int q; endmodule\n",
        "module top; leaf u(); c ck(1); endmodule\n",
    ));
    one_error(
        &design,
        &["`u` is not declared: no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance (u.q)"],
    );
    let design = resolve(concat!(
        "module leaf; int q; endmodule\n",
        "module top; leaf u(); checker c(logic a); initial $display(u.q); endchecker c ck(1); endmodule\n",
    ));
    clean(&design);
    let leaf = body(&design, "leaf");
    assert_eq!(
        target(&design, "u.q"),
        Target::Symbol(design.symbols_of(leaf)["q"])
    );
}

#[test]
fn a_checker_instantiation_naming_no_checker_is_reported() {
    let design = resolve("module top(input logic x); int v; nosuch ck(x); v ck2(x); endmodule\n");
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 2, "{}", rendered.join("\n"));
    assert!(rendered
        .iter()
        .any(|line| line.contains("unknown module type `nosuch`")));
    assert!(rendered
        .iter()
        .any(|line| line.contains("unknown module type `v`")));
}

#[test]
fn a_sequence_a_property_and_a_let_are_scopes_their_bodies_are_read_in() {
    let design = resolve(concat!(
        "module top(input logic x, clk);\n",
        "  sequence s(logic y); y ##1 y; endsequence\n",
        "  property p(logic sig); sig |-> sig; endproperty\n",
        "  let is_high(logic v) = v == 1'b1;\n",
        "  a1: assert property (@(posedge clk) p(x));\n",
        "  always_comb if (is_high(x[0])) top.x = 1'b0;\n",
        "endmodule\n",
    ));
    clean(&design);
    let top = body(&design, "top");
    let scope_of = |name: &str| {
        design
            .scopes()
            .iter()
            .position(|scope| scope.parent == Some(top) && scope.name.as_deref() == Some(name))
            .unwrap_or_else(|| panic!("no scope named {name:?}"))
    };
    for (name, formal) in [("s", "y"), ("p", "sig"), ("is_high", "v")] {
        let scope = scope_of(name);
        assert_eq!(
            read_in(&design, scope, formal),
            Some(Target::Symbol(design.symbols_of(scope)[formal])),
            "{formal:?} must be read in {name:?}"
        );
    }
    // Each `y` of the sequence is read once, in the sequence, and not again
    // in the module.
    let reads: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "y")
        .map(|reference| reference.scope)
        .collect();
    assert_eq!(reads, vec![scope_of("s"); 2]);
}

// ---- the other language

#[test]
fn verilog_2005_is_read_with_its_own_keywords() {
    let design = Design::resolve(vec![SourceFile::verilog2005(
        "t.v",
        "module top; reg logic; always @(posedge clk) logic = 1'b1; endmodule",
    )]);
    one_error(&design, &["t.v:1:41: error: `clk` is not declared"]);
}

#[test]
fn a_scope_of_each_kind_is_built() {
    let design = resolve(
        "package p; endpackage interface i; endinterface module top; task t; begin : b end endtask initial begin end for (int i = 0; i < 2; i++) begin end if (1) begin : g end for (genvar k = 0; k < 2; k++) begin : l end endmodule",
    );
    let kinds: Vec<ScopeKind> = design.scopes().iter().map(|scope| scope.kind).collect();
    for kind in [
        ScopeKind::Unit,
        ScopeKind::Package,
        ScopeKind::Interface,
        ScopeKind::Module,
        ScopeKind::Task,
        ScopeKind::Block,
        ScopeKind::GenerateBlock,
        ScopeKind::GenerateLoop,
    ] {
        assert!(
            kinds.contains(&kind),
            "no scope of kind {:?}",
            kind.as_str()
        );
    }
    assert_eq!(
        design.element_by_id(element(&design, "top")).scopes.len(),
        7
    );
}

#[test]
fn a_bad_modport_allows_resolution_to_continue() {
    let design = resolve("interface bus; wire a; endinterface module top(bus.bad p); wire ok; initial $display(p.a, ok); endmodule");
    one_error(&design, &["interface `bus` has no modport `bad`"]);
    assert_eq!(reference(&design, "p.a").target, None);
    assert!(matches!(target(&design, "ok"), Target::Symbol(_)));
}

#[test]
fn select_expressions_resolve_in_the_referencing_scope() {
    let design = resolve("module leaf; logic [7:0] a; int idx; endmodule module top; leaf u(); int idx; initial $display(u.a[idx], u.a[missing]); endmodule");
    one_error(&design, &["`missing` is not declared"]);
    assert_eq!(
        target(&design, "idx"),
        Target::Symbol(design.symbols_of(body(&design, "top"))["idx"])
    );
    assert_eq!(reference(&design, "missing").target, None);
}

#[test]
fn a_module_definition_and_its_instance_may_share_a_name() {
    let design = resolve("module leaf; wire sig; endmodule module top; leaf leaf(); initial $display(leaf.sig); endmodule");
    clean(&design);
    assert_eq!(
        reference(&design, "leaf.sig").instance,
        Some(top_and_child(&design).1)
    );
}

#[test]
fn a_definition_name_only_reaches_an_enclosing_or_top_instance() {
    let design = resolve("module leaf; wire sig; initial $display(leaf.sig); endmodule module top; leaf u(); initial $display(u.sig, leaf.sig); endmodule");
    one_error(&design, &["`leaf` is not declared", "leaf.sig"]);
    assert_eq!(
        reference(&design, "u.sig").instance,
        Some(top_and_child(&design).1)
    );
    assert_eq!(
        design
            .references()
            .iter()
            .filter(|r| r.node.text() == "leaf.sig" && r.target.is_some())
            .count(),
        1
    );
}

#[test]
fn explicit_imports_retain_the_original_declaration() {
    let design = resolve("package a; typedef struct packed { logic s; } word_t; endpackage package b; import a::word_t; export a::word_t; endpackage module top; import a::word_t; import b::word_t; word_t x; initial $display(x.s); endmodule");
    clean(&design);
    let original = design.symbols_of(body(&design, "a"))["word_t"];
    assert_eq!(target(&design, "word_t"), Target::Symbol(original));
    assert!(matches!(target(&design, "x.s"), Target::Member(_)));
}

#[test]
fn distinct_explicit_imports_collide() {
    let design = resolve("package a; parameter N=1; endpackage package b; parameter N=2; endpackage module top; import a::N; import b::N; endmodule");
    one_error(&design, &["`N`", "different declarations"]);
}

#[test]
fn an_explicit_import_is_private_until_exported() {
    let design = resolve("package p; parameter V=1; endpackage package q; import p::V; endpackage module top; initial $display(q::V); endmodule");
    one_error(&design, &["`V` is not exported by package `q`"]);
}

#[test]
fn ansi_data_ports_inherit_the_direction_and_type() {
    let design = resolve("package p; typedef struct packed {logic [3:0] s;} word_t; endpackage module top import p::*; (word_t a, b, output logic [3:0] c, d); initial $display(a.s, b.s); endmodule");
    clean(&design);
    for (name, direction) in [
        ("a", iapyx::names::Direction::Inout),
        ("b", iapyx::names::Direction::Inout),
        ("c", iapyx::names::Direction::Output),
        ("d", iapyx::names::Direction::Output),
    ] {
        assert_eq!(
            declared(&design, element(&design, "top"), name),
            SymbolKind::Port { direction }
        );
    }
    assert_eq!(target(&design, "a.s"), target(&design, "b.s"));
}

#[test]
fn continuation_ports_inherit_the_interface_and_modport() {
    let design = resolve("interface bus; logic s, hidden; modport reader(input s); endinterface module leaf(bus.reader p, q); initial $display(q.s, q.hidden); endmodule");
    one_error(&design, &["`hidden` is not declared in modport `reader`"]);
    assert_eq!(
        target(&design, "q.s"),
        Target::Symbol(design.symbols_of(body(&design, "bus"))["s"])
    );
}

#[test]
fn conditional_alternatives_can_share_a_label() {
    let design = resolve("module top #(parameter A=1); if(A) begin : impl wire s; wire x=s; end else begin : impl wire s; wire y=s; end endmodule");
    clean(&design);
    let targets: Vec<_> = design
        .references()
        .iter()
        .filter(|r| r.node.text() == "s")
        .map(|r| r.target.unwrap())
        .collect();
    assert_eq!(targets.len(), 2);
    assert_ne!(targets[0], targets[1]);

    let design = resolve(
        "module top; if(1) begin : impl wire s; end if(1) begin : impl wire t; end endmodule",
    );
    one_error(&design, &["`impl` is already declared"]);
}

#[test]
fn descending_through_a_loop_generate_requires_its_index() {
    let design = resolve("module leaf; wire s; endmodule module top; for (genvar i=0;i<2;i++) begin : blk leaf u(); end initial $display(blk.u.s, blk[0].u.s); endmodule");
    one_error(&design, &["`blk`", "index", "blk.u.s"]);
    assert!(matches!(target(&design, "blk[0].u.s"), Target::Symbol(_)));
}

#[test]
fn unit_qualification_bypasses_a_shadowing_declaration() {
    let design = resolve(
        "parameter W=1; module top; parameter W=2; initial $display($unit::W, W); endmodule",
    );
    clean(&design);
    assert_eq!(
        target(&design, "$unit::W"),
        Target::Symbol(design.symbols_of(design.unit())["W"])
    );
    assert_ne!(target(&design, "W"), target(&design, "$unit::W"));
}

#[test]
fn unit_declarations_keep_their_source_file_and_range() {
    let second = "\n\n\n\nint x;\nint x;\n";
    let design = Design::resolve(vec![
        SourceFile::systemverilog("a.sv", "module top; endmodule"),
        SourceFile::systemverilog("b.sv", second),
    ]);
    one_error(&design, &["b.sv:6:5", "first declaration is at 5:5"]);
    let (start, end) = design.diagnostics()[0].range.as_usize();
    assert_eq!(&second[start..end], "x");
    assert_eq!(design.symbol(design.symbols_of(design.unit())["x"]).file, 1);
}

#[test]
fn a_unit_value_and_a_module_definition_can_share_a_name() {
    let design = resolve("int leaf; module leaf; wire sig; endmodule module top; leaf u(); initial $display(u.sig, $unit::leaf); endmodule");
    clean(&design);
    assert_eq!(
        target(&design, "u.sig"),
        Target::Symbol(design.symbols_of(body(&design, "leaf"))["sig"])
    );
    assert_eq!(
        target(&design, "$unit::leaf"),
        Target::Symbol(design.symbols_of(design.unit())["leaf"])
    );
}

#[test]
fn a_named_export_imports_its_candidate_and_retains_its_origin() {
    let design = resolve("package p; parameter V=1; endpackage package q; import p::*; export p::V; endpackage package r; export *::*; import q::V; endpackage module top; import r::V; initial $display(V, r::V); endmodule");
    clean(&design);
    let v = Target::Symbol(design.symbols_of(body(&design, "p"))["V"]);
    assert_eq!(target(&design, "V"), v);
    assert_eq!(target(&design, "r::V"), v);
    let design = resolve("package p; parameter V=1; endpackage package q; export p::V; endpackage");
    one_error(&design, &["cannot export `p::V`"]);
}

#[test]
fn shared_labels_resolve_inside_each_conditional_branch() {
    let design = resolve("module top #(parameter A=1); if (A) begin : impl wire s; wire x=impl.s; end else case(A) 1: begin : impl wire s; wire y=impl.s; end default: begin : impl wire s; wire z=impl.s; end endcase initial $display(impl.s); endmodule");
    one_error(
        &design,
        &["active generate block `impl` requires elaboration"],
    );
    let mut symbols = std::collections::BTreeSet::new();
    for reference in design
        .references()
        .iter()
        .filter(|r| r.node.text() == "impl.s")
    {
        if let Some(Target::Symbol(id)) = reference.target {
            assert_eq!(design.symbol(id).scope, reference.scope);
            symbols.insert(id);
        }
    }
    assert_eq!(symbols.len(), 3);
}

#[test]
fn instance_arrays_and_interface_port_arrays_require_an_index() {
    let design = resolve(concat!(
        "module leaf; wire s; endmodule\n",
        "interface bus; logic s; modport reader(input s); endinterface\n",
        "module reader(bus.reader p[1:0]); initial $display(p.s, p[0].s); endmodule\n",
        "module top; leaf u[1:0](); bus b[1:0](); reader r(b);\n",
        "initial $display(u.s, u[0].s, b.s, b[0].s, r.p.s, r.p[0].s); endmodule",
    ));
    let diagnostics = rendered(&design);
    assert_eq!(diagnostics.len(), 4, "{}", design.render());
    for (path, selected, owner) in [
        ("p.s", "p[0].s", "bus"),
        ("u.s", "u[0].s", "leaf"),
        ("b.s", "b[0].s", "bus"),
        ("r.p.s", "r.p[0].s", "bus"),
    ] {
        assert!(diagnostics.iter().any(|message| {
            message.contains("requires an index") && message.ends_with(&format!("({path})"))
        }));
        assert_eq!(reference(&design, path).target, None);
        assert_eq!(
            target(&design, selected),
            Target::Symbol(design.symbols_of(body(&design, owner))["s"]),
        );
    }
}

#[test]
fn dotted_package_paths_cannot_expose_private_imports() {
    let design = resolve(concat!(
        "package p; parameter V=1; endpackage\n",
        "package q; import p::V; parameter W=2; endpackage\n",
        "module top; initial $display(q.V, q::W); endmodule",
    ));
    one_error(&design, &["t.sv:3:", "`q` is a package", "q.V"]);
    assert_eq!(reference(&design, "q.V").target, None);
    assert_eq!(
        target(&design, "q::W"),
        Target::Symbol(design.symbols_of(body(&design, "q"))["W"]),
    );
}

#[test]
fn a_single_item_generate_loop_has_its_own_genvar_and_body_scope() {
    let design = resolve(concat!(
        "module leaf #(parameter V=0) (); endmodule\n",
        "module top; for (genvar i=0; i<2; ++i) leaf #(.V(i)) u();\n",
        "initial $display(i); endmodule",
    ));
    one_error(&design, &["t.sv:3:", "`i` is not declared"]);
    let top = body(&design, "top");
    let loop_scope = design
        .scopes()
        .iter()
        .position(|scope| scope.kind == ScopeKind::GenerateLoop && scope.parent == Some(top))
        .unwrap();
    let genvar = design.symbols_of(loop_scope)["i"];
    assert_eq!(design.symbol(genvar).kind, SymbolKind::Genvar);
    assert!(design.lookup(top, "u").is_none());
    let (_, child) = top_and_child(&design);
    assert_eq!(design.instance(child).scope, loop_scope);
    let bindings: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "i" && reference.scope == loop_scope)
        .map(|reference| reference.target)
        .collect();
    assert_eq!(bindings, vec![Some(Target::Symbol(genvar)); 4]);
}

#[test]
fn qualified_types_and_alias_chains_keep_the_original_members() {
    let design = resolve(concat!(
        "package p; typedef struct packed {logic flag;} rec_t; ",
        "typedef rec_t pkg_alias_t; endpackage\n",
        "module top; typedef p::pkg_alias_t alias_t; typedef alias_t alias2_t; ",
        "p::rec_t direct; alias2_t via_alias; ",
        "wire a=direct.flag; wire b=via_alias.flag; endmodule",
    ));
    clean(&design);
    let original = design.symbols_of(body(&design, "p"))["rec_t"];
    let members = design.symbol(original).members.unwrap();
    let field = design.symbols_of(members)["flag"];
    assert_eq!(target(&design, "p::rec_t"), Target::Symbol(original));
    assert_eq!(target(&design, "direct.flag"), Target::Member(field));
    assert_eq!(target(&design, "via_alias.flag"), Target::Member(field));
}

#[test]
fn modport_aliases_bind_in_the_modport_and_the_backing_expression_binds_in_the_interface() {
    let design = resolve(concat!(
        "interface bus; logic s, v; modport m(input .v(s)); modport n(input v); endinterface\n",
        "module leaf(bus.m bus, bus.n other); initial $display(bus.v, other.v, bus.s); endmodule",
    ));
    one_error(&design, &["`s` is not declared in modport `m`", "bus.s"]);
    let body = body(&design, "bus");
    assert_eq!(
        target(&design, "s"),
        Target::Symbol(design.symbols_of(body)["s"])
    );
    assert_eq!(
        target(&design, "other.v"),
        Target::Symbol(design.symbols_of(body)["v"])
    );
    let Target::Symbol(alias) = target(&design, "bus.v") else {
        panic!("expected a modport alias");
    };
    assert_eq!(design.symbol(alias).name, "v");
    assert_eq!(design.symbol(alias).node.text(), ".v(s)");
}

#[test]
fn an_interface_type_and_its_port_can_share_a_name() {
    let design = resolve(concat!(
        "interface bus; logic s; modport m(input s); endinterface\n",
        "module leaf(bus.m bus); wire a=bus.s; endmodule\n",
        "module plain(bus bus); wire a=bus.s; endmodule",
    ));
    clean(&design);
    let signal = Target::Symbol(design.symbols_of(body(&design, "bus"))["s"]);
    assert_eq!(
        design
            .references()
            .iter()
            .filter(|r| r.node.text() == "bus.s")
            .map(|r| r.target)
            .collect::<Vec<_>>(),
        vec![Some(signal), Some(signal)],
    );
}

#[test]
fn package_enum_literals_are_importable_with_their_declaration_identity() {
    let design = resolve(concat!(
        "package p; typedef enum {IDLE, BUSY} state_t; endpackage\n",
        "module top; import p::*; state_t s; initial s=IDLE; ",
        "initial s=p::BUSY; endmodule",
    ));
    clean(&design);
    let package = design.symbols_of(body(&design, "p"));
    assert_eq!(target(&design, "IDLE"), Target::Symbol(package["IDLE"]));
    assert_eq!(target(&design, "p::BUSY"), Target::Symbol(package["BUSY"]));
}

#[test]
fn an_unknown_array_method_is_diagnosed_at_the_member() {
    let design = resolve("module top; int a[2]; initial a.nonexistent(); endmodule");
    one_error(
        &design,
        &[
            "t.sv:1:33:",
            "`a` is a variable and has no member `nonexistent`",
        ],
    );
    assert_eq!(reference(&design, "a.nonexistent").target, None);
}

#[test]
fn static_subprogram_locals_are_reachable_only_through_their_scopes() {
    let design = resolve(concat!(
        "module top; function int f(); int local_v; return local_v; endfunction\n",
        "task static t(); int val; endtask\n",
        "initial $display(f.local_v, top.t.val, local_v); endmodule",
    ));
    one_error(&design, &["t.sv:3:", "`local_v` is not declared"]);
    for (path, name, local) in [("f.local_v", "f", "local_v"), ("top.t.val", "t", "val")] {
        let subprogram = design
            .scopes()
            .iter()
            .find(|scope| scope.name.as_deref() == Some(name))
            .unwrap();
        assert_eq!(
            target(&design, path),
            Target::Symbol(subprogram.symbols[local])
        );
    }
}

#[test]
fn an_automatic_subprogram_local_cannot_be_reached_hierarchically() {
    let design = resolve(concat!(
        "module automatic top; function int f(); int local_v; return local_v; endfunction\n",
        "initial $display(f.local_v); endmodule",
    ));
    one_error(&design, &["t.sv:2:", "automatic local", "f.local_v"]);
    assert_eq!(reference(&design, "f.local_v").target, None);
}

#[test]
fn a_subprogram_local_can_override_the_default_lifetime() {
    let design = resolve(concat!(
        "module top; function automatic int f(); static int kept; return kept; endfunction\n",
        "task static t(); automatic int temporary; endtask\n",
        "initial $display(f.kept, t.temporary); endmodule",
    ));
    one_error(&design, &["t.sv:3:", "automatic local", "t.temporary"]);
    assert!(matches!(target(&design, "f.kept"), Target::Symbol(_)));
    assert_eq!(reference(&design, "t.temporary").target, None);
}

#[test]
fn a_non_ansi_output_can_have_a_separate_net_or_variable_declaration() {
    for declaration in ["output y; wire y;", "reg y; output y;"] {
        let source = format!("module top(y); {declaration} endmodule");
        let design = Design::resolve(vec![SourceFile::verilog2005("legacy.v", &source)]);
        clean(&design);
        let port = design.symbols_of(body(&design, "top"))["y"];
        assert!(matches!(design.symbol(port).kind, SymbolKind::Port { .. }));
        assert_eq!(target(&design, "y"), Target::Symbol(port));
    }

    let design = resolve("module top(y); output y; wire y; wire y; endmodule");
    one_error(&design, &["`y` is already declared in this scope"]);
    let design = resolve("module top(output y); wire y; endmodule");
    one_error(&design, &["`y` is already declared in this scope"]);
}

#[test]
fn an_implicit_net_in_a_continuous_assignment_reports_the_limitation_at_the_lvalue() {
    let source = concat!(
        "`default_nettype wire\n",
        "module top(output y);\n",
        "assign x=1'b0;\n",
        "assign y=x;\n",
        "endmodule",
    );
    let design = Design::resolve(vec![SourceFile::verilog2005("legacy.v", source)]);
    let diagnostics = rendered(&design);
    assert_eq!(diagnostics.len(), 2, "{}", design.render());
    assert!(diagnostics[0].starts_with("legacy.v:3:8: error:"));
    assert!(diagnostics[0].contains("implicit nets in continuous assignments"));
    assert!(diagnostics[1].starts_with("legacy.v:4:10: error:"));
    assert_eq!(reference(&design, "x").target, None);
}

#[test]
fn an_enum_range_reports_that_it_requires_constant_evaluation() {
    let design = resolve("module top; typedef enum { BUSY[3] } state_t; endmodule");
    one_error(
        &design,
        &[
            "t.sv:1:",
            "range of enum literal `BUSY` requires constant evaluation",
        ],
    );
    assert!(design.lookup(body(&design, "top"), "BUSY").is_none());
}

#[test]
fn nets_arguments_and_parameters_keep_their_declared_aggregate_type() {
    let design = resolve(concat!(
        "package pkg; typedef struct packed { logic flag; } rec_t; endpackage\n",
        "module top #(parameter pkg::rec_t H=1, J=1, parameter int N=1);\n",
        "import pkg::*; wire rec_t w, v; localparam rec_t R=1, S=1;\n",
        "function logic f(input rec_t a, b); return a.flag | b.flag; endfunction\n",
        "task t(input pkg::rec_t c); $display(c.flag); endtask\n",
        "wire y=w.flag | v.flag | R.flag | S.flag | H.flag | J.flag; endmodule",
    ));
    clean(&design);
    let ty = design.symbols_of(body(&design, "pkg"))["rec_t"];
    let flag = design.symbols_of(design.symbol(ty).members.unwrap())["flag"];
    for value in ["w", "v", "R", "S", "H", "J", "a", "b", "c"] {
        assert_eq!(
            target(&design, &format!("{value}.flag")),
            Target::Member(flag)
        );
    }
    assert!(design
        .symbol(design.symbols_of(body(&design, "top"))["N"])
        .members
        .is_none());
}

#[test]
fn lexical_class_lookup_checks_base_classes_before_enclosing_scopes() {
    let design = resolve(concat!(
        "module top; int a; class base; int a, b, c; endclass\n",
        "class mid extends base; endclass class derived extends mid;\n",
        "int c; function int f(); return a + b + c; endfunction endclass endmodule",
    ));
    clean(&design);
    let top = design.symbols_of(body(&design, "top"));
    let members = |name: &str| design.symbols_of(design.symbol(top[name]).members.unwrap());
    for field in ["a", "b", "c"] {
        let symbol = if field == "c" {
            members("derived")[field]
        } else {
            members("base")[field]
        };
        let reference = reference(&design, field);
        assert_eq!(reference.target, Some(Target::Symbol(symbol)));
        assert_eq!(design.lookup(reference.scope, field), Some(symbol));
    }
}

// A method of a class is a task or a function, which may be referenced
// before its declaration (IEEE 1800 §13.7, §23.8.1), in the class body.

#[test]
fn a_class_method_is_found_before_its_declaration_in_the_class_body() {
    let design = resolve(concat!(
        "class C; int w;\n",
        "  function void a(); b(); this.b(); endfunction\n",
        "  function void c(int p = q()); endfunction\n",
        "  function void b(); endfunction function int q(); return 1; endfunction\n",
        "endclass\n",
        "module top; C c; initial c.a(); endmodule",
    ));
    clean(&design);
    let class = design.symbols_of(body(&design, "C"));
    for (name, method) in [("b", "b"), ("this.b", "b"), ("q", "q")] {
        assert_eq!(
            target(&design, name),
            Target::Symbol(class[method]),
            "{name}"
        );
    }
}

// "An out-of-block method declaration shall be able to access all
// declarations of the class in which the corresponding prototype is
// declared"; it "shall be declared in the same scope as the class
// declaration and shall follow the class declaration", shall match the
// prototype, and "It shall be an error if more than one out-of-block
// declaration is provided for a particular extern method" (IEEE 1800
// §8.24).

#[test]
fn a_method_declared_outside_its_class_is_read_in_the_class() {
    let design = resolve(concat!(
        "parameter W = 4;\n",
        "class C;\n",
        "  local int q = W;\n",
        "  extern function int m(int i, int j = 2);\n",
        "  int later;\n",
        "endclass\n",
        "function int C::m(int i, int j = 2);\n",
        "  int k = 1;\n",
        "  return i + j + k + q + later + W;\n",
        "endfunction\n",
        "module top; C c; int z = c.m(1); endmodule",
    ));
    clean(&design);
    let class = design.symbols_of(body(&design, "C"));
    let scope = design.symbol(class["m"]).members.unwrap();
    let body = design.symbols_of(scope);
    for (name, declared) in [
        ("q", class["q"]),
        ("later", class["later"]),
        ("i", body["i"]),
        ("j", body["j"]),
        ("k", body["k"]),
    ] {
        assert_eq!(target(&design, name), Target::Symbol(declared), "{name}");
    }
    assert_eq!(
        nth_reference(&design, "W", 1),
        Some(Target::Symbol(design.symbols_of(design.unit())["W"]))
    );
    // The name of the class is a reference to the class.
    assert_eq!(
        reference(&design, "C::m").target,
        Some(Target::Symbol(design.lookup(design.unit(), "C").unwrap()))
    );
    // A task, a method of a nested scope of the body, and a static method
    // called through its class.
    let design = resolve(concat!(
        "class C; extern task t(int i); extern static function int f(int p); endclass\n",
        "task C::t(int i); begin : b int q = i; end endtask\n",
        "function int C::f(int p); return p * 2; endfunction\n",
        "module top; initial begin C c = new; c.t(1); $display(C::f(3)); end endmodule",
    ));
    clean(&design);
    assert!(matches!(target(&design, "c.t"), Target::Member(_)));
}

#[test]
fn an_external_method_resolves_locals_and_reports_errors_in_its_definition_file() {
    let design = Design::resolve(vec![
        SourceFile::systemverilog(
            "class.sv",
            "class C; extern function int f(int arg); endclass",
        ),
        SourceFile::systemverilog(
            "body.sv",
            concat!(
                "function int C::f(int arg);\n",
                "  int value = arg;\n",
                "  return value + missing;\n",
                "endfunction"
            ),
        ),
    ]);
    one_error(&design, &["body.sv:3:18:", "`missing` is not declared"]);
    let method = design.symbols_of(body(&design, "C"))["f"];
    let locals = design.symbols_of(design.symbol(method).members.unwrap());
    for name in ["arg", "value"] {
        let reference = reference(&design, name);
        assert_eq!(reference.file, 1);
        assert_eq!(reference.target, Some(Target::Symbol(locals[name])));
    }
}

/// The class a class declares as a member, `class D` in `class C`.
fn nested_class(design: &Design, class: usize, name: &str) -> usize {
    let symbol = design.symbols_of(class)[name];
    match design.symbol(symbol).kind.clone() {
        SymbolKind::Element(element) => element,
        kind => panic!("{name:?} is {}, not a class", kind.as_str()),
    }
}

// A nested class is a member of the outer class and is named through it
// outside the outer class, `C::D` (IEEE 1800 §8.23).
#[test]
fn a_nested_class_is_a_member_of_its_outer_class() {
    let design = resolve(concat!(
        "class C;\n",
        "  int q;\n",
        "  class D;\n",
        "    int r;\n",
        "  endclass\n",
        "endclass\n",
        "class E extends C::D; int s; endclass\n",
        "module top;\n",
        "  C::D d;\n",
        "  E e;\n",
        "  initial $display(d.r, e.r, e.s);\n",
        "endmodule",
    ));
    clean(&design);
    let class = body(&design, "C");
    let d = nested_class(&design, class, "D");
    assert_eq!(design.element_by_id(d).name, "D");
    assert_eq!(
        design.scopes()[design.element_by_id(d).scope].parent,
        Some(class)
    );
    assert_eq!(
        design.scopes()[design.element_by_id(d).scope]
            .name
            .as_deref(),
        Some("D")
    );
    assert_eq!(
        target(&design, "C::D"),
        Target::Symbol(design.symbols_of(class)["D"])
    );
    assert_eq!(design.element_by_id(element(&design, "E")).base, Some(d));
    let d_members = design.symbols_of(design.element_by_id(d).scope);
    let e_members = design.symbols_of(design.element_by_id(element(&design, "E")).scope);
    for (name, members, declared) in [
        ("d.r", &d_members, "r"),
        ("e.r", &d_members, "r"),
        ("e.s", &e_members, "s"),
    ] {
        assert_eq!(
            target(&design, name),
            Target::Member(members[declared]),
            "{name}"
        );
    }
    // Inside the outer class the nested class has its simple name, and
    // outside it a class the outer class does not declare is reported.
    clean(&resolve(concat!(
        "class C; class D; int r; endclass D d; endclass\n",
        "module top; C::D d; initial $display(d.r); endmodule",
    )));
    one_error_at(
        concat!(
            "class C; class D; endclass endclass\n",
            "module top; C::D d; initial $display(C::E); endmodule",
        ),
        2,
        "E)",
        &["`E` is not declared in class `C` (C::E)".to_owned()],
    );
}

#[test]
fn a_method_declared_outside_a_nested_class_is_read_in_the_nested_class() {
    // The definition is in the scope that declares the nested class, as
    // `D::m` after `endclass` of `D`; a static property of the outer class
    // is read by its name (IEEE 1800 §8.24, §8.23).
    let design = resolve(concat!(
        "class C;\n",
        "  static int q = 1;\n",
        "  class D;\n",
        "    int r = 2;\n",
        "    extern function int m(int i, int j = 2);\n",
        "    int later;\n",
        "  endclass\n",
        "  function int D::m(int i, int j = 2);\n",
        "    int k = 1;\n",
        "    return i + j + k + r + q + later;\n",
        "  endfunction\n",
        "endclass\n",
        "module top; C::D d; int z = d.m(1); endmodule",
    ));
    clean(&design);
    let class = body(&design, "C");
    let c = design.symbols_of(class);
    let d = nested_class(&design, class, "D");
    let nested = design.symbols_of(design.element_by_id(d).scope);
    let scope = design.symbol(nested["m"]).members.unwrap();
    let locals = design.symbols_of(scope);
    for (name, declared) in [
        ("r", nested["r"]),
        ("later", nested["later"]),
        ("q", c["q"]),
        ("i", locals["i"]),
        ("j", locals["j"]),
        ("k", locals["k"]),
    ] {
        assert_eq!(target(&design, name), Target::Symbol(declared), "{name}");
    }
    // The name of the nested class is a reference to it.
    assert_eq!(
        reference(&design, "D::m").target,
        Some(Target::Symbol(c["D"]))
    );
    // A class nested twice, and the same name nested in two classes: each
    // body is read in the class its name says.
    let design = resolve(concat!(
        "class A; class D; int v = 1; extern function int m(); endclass\n",
        "  function int D::m(); return v; endfunction endclass\n",
        "class B; class D; int v = 2; extern function int m(); endclass\n",
        "  function int D::m(); return v; endfunction endclass\n",
        "class C; class D; class E; int w = 3; extern task t(); endclass\n",
        "  task E::t(); $display(w); endtask endclass endclass\n",
    ));
    clean(&design);
    let a = design.symbols_of(
        design
            .element_by_id(nested_class(&design, body(&design, "A"), "D"))
            .scope,
    );
    let b = design.symbols_of(
        design
            .element_by_id(nested_class(&design, body(&design, "B"), "D"))
            .scope,
    );
    let d_of_c = design
        .element_by_id(nested_class(&design, body(&design, "C"), "D"))
        .scope;
    let e = nested_class(&design, d_of_c, "E");
    let e_members = design.symbols_of(design.element_by_id(e).scope);
    assert_eq!(nth_reference(&design, "v", 0), Some(Target::Symbol(a["v"])));
    assert_eq!(nth_reference(&design, "v", 1), Some(Target::Symbol(b["v"])));
    assert_eq!(target(&design, "w"), Target::Symbol(e_members["w"]));
    for (index, class) in ["A", "B"].into_iter().enumerate() {
        let outer = design.symbols_of(body(&design, class));
        assert_eq!(
            nth_reference(&design, "D::m", index),
            Some(Target::Symbol(outer["D"])),
            "{class}"
        );
    }
    assert_eq!(
        reference(&design, "E::t").target,
        Some(Target::Symbol(design.symbols_of(d_of_c)["E"]))
    );
}

// The definition of a method of a nested class is in the scope that
// declares the class (IEEE 1800 §8.24): `D::m` in `C`, not `C::D::m` after
// both classes.
#[test]
fn a_method_of_a_nested_class_is_not_declared_outside_the_class_that_declares_it() {
    for (program, line, at, written, class) in [
        (
            "class C; class D; extern function int m(); endclass endclass\n\
             function int C::D::m(); return 1; endfunction\n",
            2,
            "C::D::m",
            "C::D::m",
            "D",
        ),
        (
            "class C; class D; class E; extern task t(); endclass endclass endclass\n\
             task C::D::E::t(); endtask\n",
            2,
            "C::D::E::t",
            "C::D::E::t",
            "E",
        ),
        (
            "class C; class D; class E; extern task t(); endclass endclass\n\
             task D::E::t(); endtask endclass\n",
            2,
            "D::E::t",
            "D::E::t",
            "E",
        ),
    ] {
        one_error_at(
            program,
            line,
            at,
            &[format!(
                "`{written}` is declared in another scope than the class `{class}`: \
                 a declaration outside the class shall be in the scope of the class \
                 ({written})"
            )],
        );
    }
}

// A class is named through a scope in a declaration outside the class (IEEE
// 1800 §8.24, §26.2, A.1.4, A.2.2.2): through the class that declares it,
// `function int C::D::m()` inside `C`, or through its package, `function int
// pk::G::f()`. The name is read where the declaration is, and the
// declaration is in the scope of the class that declares the method.
#[test]
fn a_method_declared_outside_its_class_is_named_through_its_package() {
    let design = resolve(concat!(
        "package pk;\n",
        "  localparam int k = 3;\n",
        "  class G;\n",
        "    int p = 1;\n",
        "    extern function int f(int i, int j = 2);\n",
        "  endclass\n",
        "  function int pk::G::f(int i, int j = 2);\n",
        "    int l = 1;\n",
        "    return i + j + l + p + k;\n",
        "  endfunction\n",
        "  class Outer;\n",
        "    class Inner;\n",
        "      extern function int m();\n",
        "    endclass\n",
        "    function int pk::Outer::Inner::m();\n",
        "      begin : b end\n",
        "      return 7;\n",
        "    endfunction\n",
        "  endclass\n",
        "endpackage\n",
        "module top; initial begin automatic pk::G h = new; $display(h.f(1)); end endmodule",
    ));
    clean(&design);
    let names = design.symbols_of(design.element_by_id(element(&design, "pk")).scope);
    let SymbolKind::Element(g) = design.symbol(names["G"]).kind else {
        panic!("`G` is not a class");
    };
    let g = design.element_by_id(g);
    let g_names = design.symbols_of(g.scope);
    let f = design.symbol(g_names["f"]).members.unwrap();
    let locals = design.symbols_of(f);
    for (name, declared) in [
        ("p", g_names["p"]),
        ("k", names["k"]),
        ("l", locals["l"]),
        ("i", locals["i"]),
        ("j", locals["j"]),
    ] {
        assert_eq!(target(&design, name), Target::Symbol(declared), "{name}");
    }
    // The name of the class through its package is a reference to the class.
    assert_eq!(
        reference(&design, "pk::G::f").target,
        Some(Target::Symbol(names["G"]))
    );
    // A nested class is named through its package and the class that
    // declares it, in the scope of that class; its body is the prototype's.
    let SymbolKind::Element(outer) = design.symbol(names["Outer"]).kind else {
        panic!("`Outer` is not a class");
    };
    let outer = design.element_by_id(outer);
    let outer_names = design.symbols_of(outer.scope);
    assert_eq!(
        reference(&design, "pk::Outer::Inner::m").target,
        Some(Target::Symbol(outer_names["Inner"]))
    );
    let SymbolKind::Element(inner) = design.symbol(outer_names["Inner"]).kind else {
        panic!("`Inner` is not a class");
    };
    let inner = design.element_by_id(inner);
    let m = design
        .symbol(design.symbols_of(inner.scope)["m"])
        .members
        .unwrap();
    let block = design
        .scopes()
        .iter()
        .position(|scope| scope.name.as_deref() == Some("b"))
        .unwrap();
    assert_eq!(design.scopes()[block].parent, Some(m));
    assert_eq!(inner.scopes, [inner.scope, m, block]);
    // The same through the class that declares the nested class, with no
    // package: the body is the prototype's, and its names are read in the
    // nested class.
    let design = resolve(concat!(
        "class C;\n",
        "  static int q = 1;\n",
        "  class D;\n",
        "    int r = 2;\n",
        "    extern function int m();\n",
        "  endclass\n",
        "  function int C::D::m(); return q + r; endfunction\n",
        "endclass\n",
        "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule",
    ));
    clean(&design);
    let c = design.symbols_of(body(&design, "C"));
    let SymbolKind::Element(d) = design.symbol(c["D"]).kind else {
        panic!("`D` is not a class");
    };
    let d_names = design.symbols_of(design.element_by_id(d).scope);
    assert_eq!(
        reference(&design, "C::D::m").target,
        Some(Target::Symbol(c["D"]))
    );
    assert_eq!(target(&design, "r"), Target::Symbol(d_names["r"]));
    assert_eq!(target(&design, "q"), Target::Symbol(c["q"]));
    // Inside the outer class, the declaration follows the nested class.
    one_error_at(
        concat!(
            "class C;\n",
            "  function int C::D::m(); return 1; endfunction\n",
            "  class D; extern function int m(); endclass\n",
            "endclass\n",
        ),
        2,
        "C::D::m",
        &["`C::D::m` is declared before the class `D`: \
             a declaration outside the class shall follow the class declaration (C::D::m)"
            .to_owned()],
    );
    // Outside the package, in a module or in another package, the
    // declaration is in another scope than the class.
    let class = "package pk; class G; extern function int f(); endclass endpackage\n";
    for where_ in [
        "function int pk::G::f(); return 1; endfunction\n",
        "module m; function int pk::G::f(); return 1; endfunction endmodule\n",
        "package q; function int pk::G::f(); return 1; endfunction endpackage\n",
    ] {
        one_error_at(
            &format!("{class}{where_}"),
            2,
            "pk::G::f",
            &[
                "`pk::G::f` is declared in another scope than the class `G`: \
                 a declaration outside the class shall be in the scope of the class \
                 (pk::G::f)"
                    .to_owned(),
            ],
        );
    }
    // A nested class named through its package, at the level of the package.
    one_error_at(
        concat!(
            "package pk; class Outer; class Inner; extern function int m(); endclass endclass\n",
            "function int pk::Outer::Inner::m(); return 1; endfunction endpackage\n",
        ),
        2,
        "pk::Outer::Inner::m",
        &[
            "`pk::Outer::Inner::m` is declared in another scope than the class `Inner`: \
             a declaration outside the class shall be in the scope of the class \
             (pk::Outer::Inner::m)"
                .to_owned(),
        ],
    );
    // The package declares no class of that name: a name it does not
    // declare, a typedef and a function.
    for (members, name) in [
        ("", "Nope"),
        ("typedef int T;", "T"),
        ("function int h(); return 1; endfunction", "h"),
    ] {
        let program = format!(
            "package pk;\n{members}\nendpackage\nfunction int pk::{name}::f(); return 1; endfunction\n"
        );
        one_error_at(
            &program,
            4,
            "pk::",
            &[format!(
                "`pk::{name}::f` names `{name}`, which the package `pk` does not declare as a class: \
                 a declaration outside the class names the class that declares the method \
                 (pk::{name}::f)"
            )],
        );
    }
    // A class missing from the outer class is reported in that class.
    one_error_at(
        concat!(
            "package pk; class Outer; endclass\n",
            "function int pk::Outer::Nope::f(); return 1; endfunction endpackage\n",
        ),
        2,
        "pk::Outer::Nope::f",
        &[
            "`pk::Outer::Nope::f` names `Nope`, which the class `Outer` does not declare as a class: \
             a declaration outside the class names the class that declares the method \
             (pk::Outer::Nope::f)"
                .to_owned(),
        ],
    );
    // A package alone names no class, and a name that is no package names
    // none either.
    one_error_at(
        "package pk; endpackage\nfunction int pk::f(); return 1; endfunction\n",
        2,
        "pk::f",
        &["`pk::f` names `pk`, which is a package, not a class: \
             a declaration outside the class names the class that declares the method (pk::f)"
            .to_owned()],
    );
    one_error_at(
        "class G; extern function int f(); endclass\nfunction int nope::G::f(); return 1; endfunction\n",
        2,
        "nope::G::f",
        &[
            "`nope::G::f` names `nope`, which the scope does not declare as a class: \
             a declaration outside the class names the class that declares the method \
             (nope::G::f)"
                .to_owned(),
        ],
    );
    // The declaration is checked as one that names the class by its name:
    // against the prototype, its position and its duplicates.
    for (class_member, outside, message) in [
        (
            "extern function int f();",
            "function int pk::G::none(); return 1; endfunction",
            "`pk::G` declares no method `none` for the declaration outside the class to give a body (pk::G::none)",
        ),
        (
            "extern function int f();",
            "task pk::G::f(); endtask",
            "the prototype of `f` in `pk::G` is a function and `pk::G::f` a task; the declaration outside the class shall match the prototype (pk::G::f)",
        ),
        (
            "extern function int f();",
            "function int G::f(); return 1; endfunction function int pk::G::f(); return 2; endfunction",
            "`pk::G::f` is declared outside the class again: the first declaration is at 2:1 (pk::G::f)",
        ),
    ] {
        let program = format!("package pk; class G; {class_member} endclass\n{outside} endpackage\n");
        one_error(
            &resolve(&program),
            &[&format!(
                "t.sv:2:{}: error: {message}",
                outside.rfind("pk::").unwrap() + 1
            )],
        );
    }
    one_error_at(
        concat!(
            "package pk;\n",
            "function int pk::G::f(); return 1; endfunction\n",
            "class G; extern function int f(); endclass endpackage\n",
        ),
        2,
        "pk::G::f",
        &["`pk::G::f` is declared before the class `G`: \
             a declaration outside the class shall follow the class declaration (pk::G::f)"
            .to_owned()],
    );
}

// A class is named through `$unit::` in a declaration outside the class
// (IEEE 1800 §8.24, §3.12.1, A.1.4, A.2.2.2): `function int $unit::G::f()`
// in the compilation unit, as `function int pk::G::f()` names it through its
// package. The declaration is in the scope of the class only in the
// compilation unit; in a module, before the class, through `$unit` alone and
// through a name the unit does not declare as a class, it is reported at the
// declaration.
#[test]
fn a_method_declared_outside_its_class_is_named_through_the_unit() {
    let design = resolve(concat!(
        "localparam int k = 3;\n",
        "class G;\n",
        "  int p = 1;\n",
        "  extern function int f(int i, int j = 2);\n",
        "  extern task t();\n",
        "endclass\n",
        "function int $unit::G::f(int i, int j = 2);\n",
        "  int l = 1;\n",
        "  return i + j + l + p + k;\n",
        "endfunction\n",
        "task $unit::G::t();\n",
        "  begin : b end\n",
        "endtask\n",
        "module top; initial begin automatic G h = new; $display(h.f(1)); h.t(); end endmodule",
    ));
    clean(&design);
    let names = design.symbols_of(design.unit());
    let SymbolKind::Element(g) = design.symbol(names["G"]).kind else {
        panic!("`G` is not a class");
    };
    let g = design.element_by_id(g);
    let g_names = design.symbols_of(g.scope);
    let f = design.symbol(g_names["f"]).members.unwrap();
    let locals = design.symbols_of(f);
    for (name, declared) in [
        ("p", g_names["p"]),
        ("k", names["k"]),
        ("l", locals["l"]),
        ("i", locals["i"]),
        ("j", locals["j"]),
    ] {
        assert_eq!(target(&design, name), Target::Symbol(declared), "{name}");
    }
    // The name of the class through `$unit` is a reference to the class,
    // for the function and the task alike.
    for written in ["$unit::G::f", "$unit::G::t"] {
        assert_eq!(
            reference(&design, written).target,
            Some(Target::Symbol(names["G"])),
            "{written}"
        );
    }
    let t = design.symbol(g_names["t"]).members.unwrap();
    let block = design
        .scopes()
        .iter()
        .position(|scope| scope.name.as_deref() == Some("b"))
        .unwrap();
    assert_eq!(design.scopes()[block].parent, Some(t));
    // A nested class is named through `$unit` and the class that declares
    // it, in the scope of that class; its body is the prototype's.
    let design = resolve(concat!(
        "class Outer;\n",
        "  class Inner;\n",
        "    extern function int m();\n",
        "  endclass\n",
        "  function int $unit::Outer::Inner::m();\n",
        "    begin : b end\n",
        "    return 7;\n",
        "  endfunction\n",
        "endclass\n",
        "module top; initial begin automatic Outer::Inner h = new; $display(h.m()); end endmodule",
    ));
    clean(&design);
    let outer = body(&design, "Outer");
    let outer_names = design.symbols_of(outer);
    assert_eq!(
        reference(&design, "$unit::Outer::Inner::m").target,
        Some(Target::Symbol(outer_names["Inner"]))
    );
    let SymbolKind::Element(inner) = design.symbol(outer_names["Inner"]).kind else {
        panic!("`Inner` is not a class");
    };
    let inner = design.element_by_id(inner);
    let m = design
        .symbol(design.symbols_of(inner.scope)["m"])
        .members
        .unwrap();
    let block = design
        .scopes()
        .iter()
        .position(|scope| scope.name.as_deref() == Some("b"))
        .unwrap();
    assert_eq!(design.scopes()[block].parent, Some(m));
    assert_eq!(inner.scopes, [inner.scope, m, block]);
    // After both classes the declaration is outside the scope of the class
    // that declares the nested class, and inside it the declaration
    // follows the nested class.
    let class = concat!(
        "class Outer;\n",
        "  class Inner; extern function int m(); endclass\n",
        "  static int q = 1;\n",
        "endclass\n",
    );
    one_error_at(
        &format!("{class}function int $unit::Outer::Inner::m(); return 1; endfunction\n"),
        5,
        "$unit::Outer::Inner::m",
        &[
            "`$unit::Outer::Inner::m` is declared in another scope than the class `Inner`: \
             a declaration outside the class shall be in the scope of the class \
             ($unit::Outer::Inner::m)"
                .to_owned(),
        ],
    );
    one_error_at(
        concat!(
            "class Outer;\n",
            "  function int $unit::Outer::Inner::m(); return 1; endfunction\n",
            "  class Inner; extern function int m(); endclass\n",
            "endclass\n",
        ),
        2,
        "$unit::Outer::Inner::m",
        &[
            "`$unit::Outer::Inner::m` is declared before the class `Inner`: \
             a declaration outside the class shall follow the class declaration \
             ($unit::Outer::Inner::m)"
                .to_owned(),
        ],
    );
    // In a module the declaration is in another scope than the class.
    one_error_at(
        concat!(
            "class G; extern function int f(); endclass\n",
            "module m; function int $unit::G::f(); return 1; endfunction endmodule\n",
        ),
        2,
        "$unit::G::f",
        &[
            "`$unit::G::f` is declared in another scope than the class `G`: \
             a declaration outside the class shall be in the scope of the class \
             ($unit::G::f)"
                .to_owned(),
        ],
    );
    // Before the class.
    one_error_at(
        concat!(
            "function int $unit::G::f(); return 1; endfunction\n",
            "class G; extern function int f(); endclass\n",
        ),
        1,
        "$unit::G::f",
        &["`$unit::G::f` is declared before the class `G`: \
             a declaration outside the class shall follow the class declaration \
             ($unit::G::f)"
            .to_owned()],
    );
    // `$unit` alone names no class.
    one_error_at(
        concat!(
            "class G; extern function int f(); endclass\n",
            "function int $unit::f(); return 1; endfunction\n",
        ),
        2,
        "$unit::f",
        &[
            "`$unit::f` names `$unit`, which is the compilation-unit scope, not a class: \
             a declaration outside the class names the class that declares the method \
             ($unit::f)"
                .to_owned(),
        ],
    );
    // A name the compilation unit does not declare as a class: a name it
    // does not declare, a typedef and a function.
    for (members, name) in [
        ("", "Nope"),
        ("typedef int T;", "T"),
        ("function int h(); return 1; endfunction", "h"),
    ] {
        let program =
            format!("{members}\nfunction int $unit::{name}::f(); return 1; endfunction\n");
        one_error_at(
            &program,
            2,
            "$unit::",
            &[format!(
                "`$unit::{name}::f` names `{name}`, which `$unit` does not declare as a class: \
                 a declaration outside the class names the class that declares the method \
                 ($unit::{name}::f)"
            )],
        );
    }
    // A class of a module is not declared in the compilation unit.
    one_error_at(
        concat!(
            "module m; class G; extern function int f(); endclass endmodule\n",
            "function int $unit::G::f(); return 1; endfunction\n",
        ),
        2,
        "$unit::G::f",
        &[
            "`$unit::G::f` names `G`, which `$unit` does not declare as a class: \
             a declaration outside the class names the class that declares the method \
             ($unit::G::f)"
                .to_owned(),
        ],
    );
    // A class missing from the outer class is reported in that class.
    one_error_at(
        concat!(
            "class Outer; endclass\n",
            "function int $unit::Outer::Nope::f(); return 1; endfunction\n",
        ),
        2,
        "$unit::Outer::Nope::f",
        &["`$unit::Outer::Nope::f` names `Nope`, which the class `Outer` does not declare as a class: \
             a declaration outside the class names the class that declares the method \
             ($unit::Outer::Nope::f)"
            .to_owned()],
    );
    // The declaration is checked as one that names the class by its name:
    // against the prototype, its kind and its duplicates.
    for (class_member, outside, message) in [
        (
            "extern function int f();",
            "function int $unit::G::none(); return 1; endfunction",
            "`$unit::G` declares no method `none` for the declaration outside the class to give a body ($unit::G::none)",
        ),
        (
            "extern function int f();",
            "task $unit::G::f(); endtask",
            "the prototype of `f` in `$unit::G` is a function and `$unit::G::f` a task; the declaration outside the class shall match the prototype ($unit::G::f)",
        ),
        (
            "extern function int f();",
            "function int G::f(); return 1; endfunction function int $unit::G::f(); return 2; endfunction",
            "`$unit::G::f` is declared outside the class again: the first declaration is at 2:1 ($unit::G::f)",
        ),
    ] {
        let program = format!("class G; {class_member} endclass\n{outside}\n");
        one_error(
            &resolve(&program),
            &[&format!(
                "t.sv:2:{}: error: {message}",
                outside.rfind("$unit::").unwrap() + 1
            )],
        );
    }
}

// `$unit ::` names the compilation-unit scope before a type and as the
// base of an `extends` clause (IEEE 1800 §3.12.1, §8.13, A.1.9, A.2.1.1):
// each name is read in the compilation unit, where a package's name is
// read in the package, and the base of the `extends` clause is the class
// the unit declares.
#[test]
fn a_type_and_a_base_class_are_named_through_the_unit() {
    let design = resolve(concat!(
        "parameter W = 4;\n",
        "typedef logic [W-1:0] T;\n",
        "class G; int p = W; endclass\n",
        "class D extends $unit::G;\n",
        "  $unit::T q = '0;\n",
        "  function int f(); return p; endfunction\n",
        "endclass\n",
        "$unit::T y;\n",
        "module top($unit::T a, input $unit::T b);\n",
        "  $unit::T x = '1;\n",
        "  wire $unit::T w = '0;\n",
        "  input $unit::T r;\n",
        "  function $unit::T f($unit::T c); return c; endfunction\n",
        "  D d = new;\n",
        "  initial $display(x, w, a, b, r, f(y), d.p, d.q);\n",
        "endmodule\n",
    ));
    clean(&design);
    let names = design.symbols_of(design.unit());
    assert!(
        matches!(design.symbol(names["T"]).kind, SymbolKind::Typedef { .. }),
        "`T` is not a typedef"
    );
    let types: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "$unit::T")
        .collect();
    assert_eq!(types.len(), 9, "every `$unit::T` is a reference");
    for reference in types {
        assert_eq!(reference.target, Some(Target::Symbol(names["T"])));
    }
    // The base of the `extends` clause is the class the unit declares, so
    // a member of it is read in the derived class.
    let g = named_element(&design, "G");
    assert_eq!(
        reference(&design, "$unit::G").target,
        Some(Target::Scope(design.element_by_id(g).scope))
    );
    assert_eq!(
        design.element_by_id(named_element(&design, "D")).base,
        Some(g)
    );
    assert_eq!(
        target(&design, "p"),
        Target::Symbol(design.symbols_of(body(&design, "G"))["p"])
    );
}

// A nested class has no handle to an instance of its outer class: a bare
// name of a non-static property of the outer class is an error, and a
// static property or a property through a handle is not (IEEE 1800 §8.23).
#[test]
fn a_nested_class_does_not_read_an_instance_property_of_its_outer_class_by_name() {
    let message =
        "`q` is a property of the class `C`, which a nested class reads through an object";
    one_error_at(
        concat!(
            "class C;\n",
            "  int q = 1;\n",
            "  class D;\n",
            "    extern function int m();\n",
            "  endclass\n",
            "  function int D::m();\n",
            "    return q;\n",
            "  endfunction\n",
            "endclass\n",
        ),
        7,
        "q;",
        &[message.to_owned()],
    );
    one_error_at(
        concat!(
            "class C;\n",
            "  int q = 1;\n",
            "  class D; function int f(); return q; endfunction endclass\n",
            "endclass\n",
        ),
        3,
        "q;",
        &[message.to_owned()],
    );
    clean(&resolve(concat!(
        "class C;\n",
        "  int q = 1;\n",
        "  static int s = 2;\n",
        "  class D;\n",
        "    C outer;\n",
        "    function int f(); return outer.q + s; endfunction\n",
        "  endclass\n",
        "  function int g(); return q; endfunction\n",
        "endclass\n",
        "class B; int q; endclass\n",
        "class E extends B; class F; endclass function int h(); return q; endfunction endclass\n",
    )));
}

// The receiver check applies where the member is bound: a first segment of
// a longer path, a property inherited by the outer class and a method.
#[test]
fn a_nested_class_does_not_reach_an_outer_instance_member_through_a_path_or_a_method() {
    let message = |name: &str, what: &str, class: &str| {
        format!("`{name}` is a {what} of the class `{class}`, which a nested class reads through an object")
    };
    for (outer, body, name, what, class) in [
        (
            "class P; int v; endclass\nclass C; P p; class D; function int m(); return p.v; endfunction endclass endclass\n",
            "p.v;",
            "p",
            "property",
            "C",
        ),
        (
            "class B; int q; endclass\nclass C extends B; class D; function int m(); return q; endfunction endclass endclass\n",
            "q;",
            "q",
            "property",
            "C",
        ),
        (
            "class C;\n  function int h(); return 1; endfunction\n  class D; function int m(); return h(); endfunction endclass\nendclass\n",
            "h()",
            "h",
            "method",
            "C",
        ),
    ] {
        let line = outer.lines().enumerate().filter(|(_, l)| l.contains("return ") && l.contains(body)).last().unwrap().0 + 1;
        one_error_at(outer, line, body, &[message(name, what, class)]);
    }
    clean(&resolve(concat!(
        "class P; int v; endclass\n",
        "class B; int q; endclass\n",
        "class C;\n",
        "  static function int sg(); return 1; endfunction\n",
        "  class D extends B;\n",
        "    C outer;\n",
        "    function int m(); return outer.p.v + q + sg(); endfunction\n",
        "  endclass\n",
        "  P p;\n",
        "endclass\n",
    )));
}

// A nested class can read a static outer member by name (§8.9, §8.10,
// §8.23). A constant property can carry the qualifier after `const`
// (A.1.9). After `var`, `function` or `task`, `static` gives the lifetime
// (§6.21, A.2.1.1, A.1.4).
#[test]
fn a_static_lifetime_does_not_make_a_member_of_an_outer_class_static() {
    let nested = |member: &str, body: &str| {
        format!(
            "class C; {member}\n  class D; function int f(); {body} endfunction endclass endclass\n"
        )
    };
    let through = |name: &str, what: &str| {
        format!(
            "`{name}` is a {what} of the class `C`, which a nested class reads through an object: a nested class has no handle to an instance of its outer class, so a name that is not static does not name it ({name})"
        )
    };
    let lifetime =
        "`g` is a method of the class `C`, which cannot have a static lifetime: `static` after `function` or `task` is the lifetime, and the `static` of a static method stands before it (g)";
    // The qualifier: each member is static, and the nested class reads it by
    // its name.
    for (program, name) in [
        (
            nested(
                "static function int g(); return 1; endfunction",
                "return g();",
            ),
            "g",
        ),
        (nested("static task g(); endtask", "g(); return 1;"), "g"),
        (nested("static int q;", "return q;"), "q"),
        (nested("static var int q;", "return q;"), "q"),
        (nested("const static int q = 1;", "return q;"), "q"),
        (nested("local static int q;", "return q;"), "q"),
    ] {
        let design = resolve(&program);
        clean(&design);
        let member = design.symbols_of(body(&design, "C"))[name];
        assert_eq!(target(&design, name), Target::Symbol(member), "{program}");
    }
    // The lifetime after `function` or `task`: the method is not static, so
    // the call by name is reported, and the lifetime itself is (§6.21).
    for (program, call) in [
        (
            nested(
                "function static int g(); return 1; endfunction",
                "return g();",
            ),
            "g();",
        ),
        (nested("task static g(); endtask", "g(); return 1;"), "g();"),
    ] {
        let declared = program.lines().next().unwrap().find("static").unwrap() + 1;
        let called = program.lines().nth(1).unwrap().find(call).unwrap() + 1;
        let design = resolve(&program);
        assert_eq!(
            rendered(&design),
            [
                format!("t.sv:1:{declared}: error: {lifetime}"),
                format!("t.sv:2:{called}: error: {}", through("g", "method")),
            ],
            "{program}"
        );
    }
    // An `automatic` lifetime is legal and is no qualifier either.
    one_error_at(
        &nested(
            "function automatic int g(); return 1; endfunction",
            "return g();",
        ),
        2,
        "g();",
        &[through("g", "method")],
    );
    // After `var`, the lifetime applies even when the declaration starts with `const`.
    for property in ["var static int q = 1;", "const var static int q = 1;"] {
        one_error_at(
            &nested(property, "return q;"),
            2,
            "q;",
            &[through("q", "property")],
        );
    }
}

// A method of a class does not take a static lifetime (IEEE 1800 §6.21):
// `static` after `function` or `task` is reported at the lifetime, in a
// declaration, in a constructor and in an `extern` prototype. The same
// lifetime is legal in a task or a function of a module, and `automatic` is
// legal in a class.
#[test]
fn a_method_of_a_class_cannot_have_a_static_lifetime() {
    let message = |name: &str, class: &str| {
        format!(
            "`{name}` is a method of the class `{class}`, which cannot have a static lifetime: `static` after `function` or `task` is the lifetime, and the `static` of a static method stands before it ({name})"
        )
    };
    for (program, at, name, class) in [
        (
            "class C; function static int g(); return 1; endfunction endclass\n",
            "static",
            "g",
            "C",
        ),
        (
            "class C; task static g(); endtask endclass\n",
            "static",
            "g",
            "C",
        ),
        (
            "class C; function static new(); endfunction endclass\n",
            "static",
            "new",
            "C",
        ),
        (
            "class C; extern function static int g(); endclass\n",
            "static",
            "g",
            "C",
        ),
        // The qualifier before `function` does not excuse the lifetime after it.
        (
            "class C; static function static int g(); return 1; endfunction endclass\n",
            "static int g",
            "g",
            "C",
        ),
        (
            "class C; class D; task static t(); endtask endclass endclass\n",
            "static",
            "t",
            "D",
        ),
    ] {
        one_error_at(program, 1, at, &[message(name, class)]);
    }
    clean(&resolve(concat!(
        "module top; function static int g(); static int n = 0; return n; endfunction\n",
        "task static t(); endtask endmodule\n",
    )));
    clean(&resolve(concat!(
        "class C; function automatic int g(); return 1; endfunction endclass\n",
        "class D; static function automatic int g(); return 1; endfunction endclass\n",
    )));
}

// An escaped nested class name is the name its symbol is declared under.
#[test]
fn an_escaped_nested_class_name_is_named_through_its_outer_class() {
    clean(&resolve(concat!(
        "class C; class \\D ; int field; endclass endclass\n",
        "module top; C::D d; initial $display(d.field); endmodule\n",
    )));
}

#[test]
fn a_method_declared_outside_a_nested_class_is_checked_against_its_prototype() {
    for (prototype, outside, message) in [
        (
            "extern function int m();",
            "function int D::none(); return 1; endfunction",
            "`D` declares no method `none` for the declaration outside the class to give a body (D::none)",
        ),
        (
            "function int m(); return 1; endfunction",
            "function int D::m(); return 2; endfunction",
            "the method `m` of `D` has its body in the class, and `D::m` declares it again (D::m)",
        ),
        (
            "extern function int m();",
            "task D::m(); endtask",
            "the prototype of `m` in `D` is a function and `D::m` a task; the declaration outside the class shall match the prototype (D::m)",
        ),
        (
            "extern function int m(int i);",
            "function int D::m(int i, int j); return j; endfunction",
            "`D::m` declares 2 arguments where the prototype of `m` declares 1; the declaration outside the class shall match the prototype (D::m)",
        ),
        (
            "extern function int m();",
            "function int D::m(); return 1; endfunction function int D::m(); return 2; endfunction",
            "`D::m` is declared outside the class again: the first declaration is at 2:1 (D::m)",
        ),
    ] {
        let design = resolve(&format!(
            "class C; class D; {prototype} endclass\n{outside} endclass"
        ));
        one_error(
            &design,
            &[&format!(
                "t.sv:2:{}: error: {message}",
                outside.rfind("D::").unwrap() + 1
            )],
        );
    }
    // Each name before the method is a class declared in the class before it.
    for members in ["", "int E;"] {
        one_error_at(
            &format!(
                "class C; class D; extern function int m(); endclass {members} endclass\n\
                 function int C::E::m(); return 1; endfunction"
            ),
            2,
            "C::E::m",
            &[
                "`C::E::m` names `E`, which the class `C` does not declare as a class: \
                 a declaration outside the class names the class that declares the method \
                 (C::E::m)"
                    .to_owned(),
            ],
        );
    }
    // The outer class is found in the scope of the declaration, and the
    // declaration follows it.
    one_error_at(
        concat!(
            "function int C::D::m(); return 1; endfunction\n",
            "class C; class D; extern function int m(); endclass endclass\n",
        ),
        1,
        "C::D::m",
        &[
            "`C::D::m` is declared before the class `C`: a declaration outside the class \
             shall follow the class declaration (C::D::m)"
                .to_owned(),
        ],
    );
    one_error_at(
        concat!(
            "module mod; class C; class D; extern function int m(); endclass endclass endmodule\n",
            "function int C::D::m(); return 1; endfunction\n",
        ),
        2,
        "C::D::m",
        &[
            "`C::D::m` is declared in another scope than the class `C`: a declaration \
             outside the class shall be in the scope of the class (C::D::m)"
                .to_owned(),
        ],
    );
}

// The types in the header of a declaration outside the class: the type
// before the name is read where the declaration is, so a type the class
// declares is written in the scope of the class, `function C::T C::f()`;
// the arguments and the body are read in the class (IEEE 1800 §8.24, A.1.4,
// A.2.2.2).
#[test]
fn a_type_of_the_class_is_written_in_its_scope_in_a_declaration_outside_the_class() {
    let design = resolve(concat!(
        "class C;\n",
        "  typedef int T;\n",
        "  class D;\n",
        "    typedef int U;\n",
        "    extern function U m();\n",
        "  endclass\n",
        "  extern function T f();\n",
        "  extern function D g();\n",
        "  function D::U D::m(); return 2; endfunction\n",
        "endclass\n",
        "function C::T C::f(); return 1; endfunction\n",
        "function C::D C::g(); C::D d; return d; endfunction\n",
        "module top; initial $display(1); endmodule",
    ));
    clean(&design);
    let class = body(&design, "C");
    let c = design.symbols_of(class);
    let d = nested_class(&design, class, "D");
    let nested = design.symbols_of(design.element_by_id(d).scope);
    assert_eq!(
        reference(&design, "C::T").target,
        Some(Target::Symbol(c["T"]))
    );
    assert_eq!(
        reference(&design, "D::U").target,
        Some(Target::Symbol(nested["U"]))
    );
    // The nested class is a type of the class: as the type of what `g`
    // returns and as the type of a variable of its body.
    assert_eq!(
        nth_reference(&design, "C::D", 0),
        Some(Target::Scope(design.element_by_id(d).scope))
    );
    assert_eq!(
        nth_reference(&design, "C::D", 1),
        Some(Target::Symbol(c["D"]))
    );
    assert_eq!(
        design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "C::D")
            .count(),
        2
    );
    // A type the class does not declare is reported at its name.
    one_error_at(
        concat!(
            "class C; extern function int f(); endclass\n",
            "function C::T C::f(); return 1; endfunction\n",
        ),
        2,
        "T C::f",
        &[
            "t.sv:2:13: error:".to_owned(),
            "`T` is not declared in class `C` (C::T)".to_owned(),
        ],
    );
    // The type before the name is not read in the class: `T` is reported
    // where the declaration is, and `C::T` is the form that names it.
    let design = resolve(concat!(
        "class C; typedef int T; extern function T f(); endclass\n",
        "function T C::f(); return 1; endfunction\n",
    ));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 1, "{}", rendered.join("\n"));
    assert!(
        rendered[0].starts_with("t.sv:2:10: error:"),
        "{}",
        rendered[0]
    );
    // The types of the arguments are read in the class, written with or
    // without its scope, and the body too.
    clean(&resolve(concat!(
        "class C; class D; typedef int T; extern function int f(T x, D d);\n",
        "  extern function int g(D::T x); endclass\n",
        "  function int D::f(T x, D d); T y = x; return y; endfunction\n",
        "  function int D::g(D::T x); return x; endfunction\n",
        "endclass\n",
    )));
}

#[test]
fn the_class_lists_blocks_declared_in_its_external_methods() {
    let design = resolve(concat!(
        "class C; extern task t(); endclass\n",
        "task C::t(); begin : b int x; end endtask",
    ));
    clean(&design);
    let class = design.element("C").unwrap();
    let method = design
        .symbol(design.symbols_of(class.scope)["t"])
        .members
        .unwrap();
    let block = design
        .scopes()
        .iter()
        .position(|s| s.name.as_deref() == Some("b"))
        .unwrap();
    assert_eq!(design.scopes()[block].parent, Some(method));
    assert_eq!(class.scopes, [class.scope, method, block]);
}

#[test]
fn external_methods_match_argument_directions_and_written_defaults() {
    for (prototype, definition, message) in [
        ("input int x", "output int x", "direction"),
        ("output int x, y", "output int x, input int y", "direction"),
        ("const ref int x", "ref int x", "direction"),
        ("int x = 1", "int x = 2", "default"),
        ("int x", "int x = 1", "default"),
        ("int x = 1 + 1", "int x = 2", "default"),
    ] {
        let design = resolve(&format!(
            "class C; extern task t({prototype}); endclass\ntask C::t({definition}); endtask"
        ));
        one_error(&design, &["t.sv:2:6:", "C::t", message]);
    }

    for (prototype, definition) in [
        ("int x = 2", "input int x"),
        ("input int x = const'(1)", "int x"),
        ("int x = 1 + 1", "int x = 1/*same expression*/+1"),
        ("output int x, y", "output int x, output int y"),
        ("input int x", "int x"),
    ] {
        clean(&resolve(&format!(
            "class C; extern task t({prototype}); endclass\ntask C::t({definition}); endtask"
        )));
    }
}

#[test]
fn external_methods_match_plain_and_escaped_formal_names() {
    let design = resolve(concat!(
        "class C; extern function int f(input int x); extern task t(input int \\x ); endclass\n",
        "function int C::f(input int \\x ); return x; endfunction\n",
        "task C::t(input int x); $display(x); endtask",
    ));
    clean(&design);
    let class = design.symbols_of(body(&design, "C"));
    for (index, method) in ["f", "t"].into_iter().enumerate() {
        let scope = design.symbol(class[method]).members.unwrap();
        assert_eq!(
            nth_reference(&design, "x", index),
            Some(Target::Symbol(design.symbols_of(scope)["x"]))
        );
    }
}

#[test]
fn repeated_external_method_defaults_resolve_to_the_same_declarations() {
    for (prototype, definition) in [
        (
            "extern function int f(int x = V);",
            "function int C::f(int x = V); return x; endfunction",
        ),
        ("extern task f(int x = V);", "task C::f(int x = V); endtask"),
    ] {
        let source = format!(
            "parameter int V = 1;\nmodule top;\nclass C; {prototype} endclass\n\
             int V = 2;\n{definition}\nendmodule"
        );
        one_error_at(
            &source,
            5,
            "C::f",
            &[
                "default for argument `x`".to_owned(),
                "different declaration".to_owned(),
            ],
        );
        let same_binding = source.replace("int V = 2;", "");
        clean(&resolve(&same_binding));
        clean(&resolve(&same_binding.replacen("= V", "= \\V ", 1)));
    }

    let source = concat!(
        "class Box; int value; endclass\n",
        "Box holder;\n",
        "module top;\n",
        "class C; extern function int f(int x = holder.value); endclass\n",
        "Box holder;\n",
        "function int C::f(int x = holder.value); return x; endfunction\n",
        "endmodule",
    );
    one_error_at(
        source,
        6,
        "C::f",
        &["`holder.value` resolves to a different declaration".to_owned()],
    );
}

#[test]
fn a_method_declared_outside_its_class_is_checked_against_its_prototype() {
    for (prototype, outside, message) in [
        (
            "extern function int m();",
            "function int C::none(); return 1; endfunction",
            "`C` declares no method `none` for the declaration outside the class to give a body (C::none)",
        ),
        (
            "function int m(); return 1; endfunction",
            "function int C::m(); return 2; endfunction",
            "the method `m` of `C` has its body in the class, and `C::m` declares it again (C::m)",
        ),
        (
            "extern function int m();",
            "task C::m(); endtask",
            "the prototype of `m` in `C` is a function and `C::m` a task; the declaration outside the class shall match the prototype (C::m)",
        ),
        (
            "extern function int m(int i, int j);",
            "function int C::m(int i, int n); return n; endfunction",
            "`C::m` declares the argument `n` where the prototype of `m` declares `j`; the declaration outside the class shall match the prototype (C::m)",
        ),
        (
            "extern function int m(int i);",
            "function int C::m(int i, int j); return j; endfunction",
            "`C::m` declares 2 arguments where the prototype of `m` declares 1; the declaration outside the class shall match the prototype (C::m)",
        ),
        (
            "extern function int m();",
            "function int C::m(); return 1; endfunction function int C::m(); return 2; endfunction",
            "`C::m` is declared outside the class again: the first declaration is at 2:1 (C::m)",
        ),
    ] {
        one_error(
            &resolve(&format!("class C; {prototype} endclass\n{outside}")),
            &[&format!("t.sv:2:{}: error: {message}", outside.rfind("C::").unwrap() + 1)],
        );
    }
    // The declaration follows the class, in the scope of the class.
    one_error(
        &resolve(concat!(
            "function int C::m(); return 1; endfunction\n",
            "class C; extern function int m(); endclass\n",
        )),
        &["t.sv:1:14: error: `C::m` is declared before the class `C`: a declaration outside the class shall follow the class declaration (C::m)"],
    );
    one_error(
        &resolve(concat!(
            "module mod; class C; extern function int m(); endclass endmodule\n",
            "function int C::m(); return 1; endfunction\n",
        )),
        &["t.sv:2:14: error: `C::m` is declared in another scope than the class `C`: a declaration outside the class shall be in the scope of the class (C::m)"],
    );
    // The same compilation unit in two files: the body may follow the class
    // in a later file, and a second one names the file of the first.
    let design = Design::resolve(vec![
        SourceFile::systemverilog("a.sv", "class C; extern function int m(); endclass\n"),
        SourceFile::systemverilog("b.sv", "function int C::m(); return 1; endfunction\n"),
        SourceFile::systemverilog("c.sv", "function int C::m(); return 2; endfunction\n"),
    ]);
    one_error(&design, &["c.sv:1:14: error: `C::m` is declared outside the class again: the first declaration is at b.sv:1:1 (C::m)"]);
}

#[test]
fn hierarchical_descent_requires_one_single_index_per_dimension() {
    let design = resolve(concat!(
        "module leaf; wire s; endmodule interface bus; logic s; endinterface\n",
        "module reader(bus p[2][3], q[2]); initial $display(p[0][1].s, p[0].s, p[0][0+:1].s, q[1:0].s, q[0][1].s, q[1].s); endmodule\n",
        "module top; leaf u[1:0](); for(genvar i=0;i<1;i++) begin : g wire s; end\n",
        "initial $display(u[1:0].s, u[0][0].s, u[0].s, g[1-:1].s, g[0][0].s, g[0].s); endmodule",
    ));
    let messages = rendered(&design);
    assert_eq!(messages.len(), 8, "{}", design.render());
    for (path, error) in [
        ("u[1:0].s", "range select"),
        ("u[0][0].s", "requires 1"),
        ("g[1-:1].s", "range select"),
        ("g[0][0].s", "requires 1"),
        ("p[0].s", "requires 2"),
        ("q[1:0].s", "range select"),
        ("q[0][1].s", "requires 1"),
        ("p[0][0+:1].s", "range select"),
    ] {
        assert!(
            messages
                .iter()
                .any(|message| message.contains(error) && message.ends_with(&format!("({path})"))),
            "{path}: {messages:?}"
        );
        assert_eq!(reference(&design, path).target, None);
    }
    for path in ["p[0][1].s", "q[1].s"] {
        assert_eq!(
            target(&design, path),
            Target::Symbol(design.symbols_of(body(&design, "bus"))["s"])
        );
    }
    assert_eq!(
        target(&design, "u[0].s"),
        Target::Symbol(design.symbols_of(body(&design, "leaf"))["s"])
    );
    assert!(matches!(target(&design, "g[0].s"), Target::Symbol(_)));
}

#[test]
fn modport_items_bind_to_the_interface_declarations() {
    let design = resolve(concat!(
        "interface bus; modport m(input a, import t, clocking cb);\n",
        "logic a; task t(); endtask clocking cb @(posedge a); endclocking endinterface",
    ));
    clean(&design);
    let interface = design.symbols_of(body(&design, "bus"));
    for name in ["a", "t", "cb"] {
        assert_eq!(target(&design, name), Target::Symbol(interface[name]));
    }
}

#[test]
fn modport_diagnoses_duplicate_and_unresolved_items_at_the_name() {
    for (member, column, message) in [
        ("input a, output a", 27, "duplicate member `a`"),
        ("input .v(a), output v", 31, "duplicate member `v`"),
        ("input missing", 17, "`missing`, which is not a signal"),
        (
            "import missing",
            18,
            "`missing`, which is not a task or function",
        ),
        (
            "clocking missing",
            20,
            "`missing`, which is not a clocking block",
        ),
        ("import a", 18, "`a`, which is not a task or function"),
    ] {
        let design = resolve(&format!(
            "int missing; interface bus; logic a;\nmodport m({member}); endinterface"
        ));
        one_error(&design, &[&format!("t.sv:2:{column}:"), message]);
    }
}

#[test]
fn generate_dependent_recursion_reports_the_elaboration_limit() {
    for text in [
        "module top; if (0) begin : g top u(); end endmodule",
        "module top #(parameter N=2); if (N>0) top #(.N(N-1)) u(); endmodule",
        "module a; b v(); endmodule module b; if (0) a u(); endmodule",
        "module b; if (0) a u(); endmodule module a; b v(); endmodule",
        "module top; for(genvar i=0;i<0;i++) begin : g top u(); end endmodule",
    ] {
        let design = resolve(text);
        one_error(&design, &["`u`", "requires generate elaboration"]);
        let start = design.diagnostics()[0].range.start.as_usize();
        assert!(text[start..].starts_with("u()"));
    }
    let design = resolve("module top; if (0) top maybe(); top always_here(); endmodule");
    let errors = rendered(&design);
    assert_eq!(errors.len(), 2);
    assert!(errors[0].contains("requires generate elaboration"));
    assert!(errors[1].contains("an element cannot contain itself"));
}

#[test]
fn a_class_declared_in_a_package_is_built_once() {
    let design = resolve("package p; class A; int x; endclass endpackage module top; endmodule");
    clean(&design);
}

#[test]
fn a_qualified_base_class_is_resolved_from_the_whole_path() {
    let design = resolve("package p; class A; endclass endpackage module top; class B extends p::A; endclass endmodule");
    clean(&design);
    let design = resolve(
        "package p; class A; int x; endclass endpackage module top; class B extends p::A; function int f(); return x; endfunction endclass endmodule",
    );
    clean(&design);
    let design =
        resolve("package p; endpackage module top; class B extends p::Missing; endclass endmodule");
    assert_eq!(rendered(&design).len(), 1, "{}", design.render());
}

#[test]
fn an_implicit_named_port_connection_reads_the_signal_in_the_instantiating_scope() {
    let design =
        resolve("module child(input logic x); endmodule module top; child u(.x); endmodule");
    one_error(&design, &["`x` is not declared"]);
    let design = resolve(
        "module child(input logic x); endmodule module top; logic x; child u(.x); endmodule",
    );
    clean(&design);
    assert!(matches!(target(&design, "x"), Target::Symbol(_)));
    let design =
        resolve("module child(input logic x); endmodule module top; child u(.x()); endmodule");
    clean(&design);
}

#[test]
fn a_wildcard_port_connection_binds_each_port_to_the_same_name_in_scope() {
    let child = "module child(input logic x, output logic y); endmodule ";
    let design = resolve(&format!(
        "{child}module top; logic x, y; child u(.*); endmodule"
    ));
    clean(&design);
    let bound = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == ".*")
        .filter(|reference| matches!(reference.target, Some(Target::Symbol(_))))
        .count();
    assert_eq!(bound, 2, "{}", design.render());
    let design = resolve(&format!(
        "{child}module top; logic x; child u(.*); endmodule"
    ));
    one_error(&design, &["`.*` finds no `y` in scope"]);
    let design = resolve(&format!(
        "{child}module top; logic x; child u(.*, .y()); endmodule"
    ));
    clean(&design);
}

#[test]
fn a_named_port_connection_the_element_does_not_declare_is_reported() {
    let design = resolve(
        "module child(input logic x); endmodule module top; logic w; child u(.z(w)); endmodule",
    );
    one_error(&design, &["port `z` is not declared by `child`"]);
    let design = resolve(
        "module child(input logic x); endmodule module top; logic w; child u(.x(w)); endmodule",
    );
    clean(&design);
}

#[test]
fn a_named_parameter_override_the_element_does_not_declare_is_reported() {
    let leaf = "module leaf #(parameter int P = 1) (); endmodule ";
    let design = resolve(&format!("{leaf}module top; leaf #(.Q(3)) u(); endmodule"));
    one_error(&design, &["parameter `Q` is not declared by `leaf`"]);
    let design = resolve(&format!("{leaf}module top; leaf #(.P(3)) u(); endmodule"));
    clean(&design);
}

#[test]
fn a_module_definition_is_not_a_value() {
    let design = resolve("module leaf; endmodule module top; leaf u(); wire z = leaf; endmodule");
    one_error(&design, &["`leaf` is not declared"]);
    let design = resolve(
        "module leaf; endmodule module top; wire leaf = 1'b0; leaf u(); wire z = leaf; endmodule",
    );
    assert!(
        !rendered(&design)
            .iter()
            .any(|line| line.contains("`leaf` is not declared")),
        "{}",
        design.render()
    );
}

#[test]
fn renamed_ports_expose_the_header_name_and_bind_the_backing_expression() {
    let child = "module child(.ext(inner), plain); input inner, plain; endmodule\n";
    let design = resolve(&format!(
        "{child}module top; wire w, ext, plain; child u(.ext(w), .plain()), v(.*); endmodule"
    ));
    clean(&design);
    let child_scope = body(&design, "child");
    let top_scope = body(&design, "top");
    let Target::Symbol(alias) = target(&design, "ext") else {
        panic!("expected the external port declaration");
    };
    assert_eq!(design.symbol(alias).scope, child_scope);
    assert_eq!(design.symbol(alias).name, "ext");
    assert_eq!(
        target(&design, "inner"),
        Target::Symbol(design.symbols_of(child_scope)["inner"])
    );
    assert!(design.lookup(child_scope, "ext").is_none());
    for name in ["ext", "plain"] {
        let actual = design.symbols_of(top_scope)[name];
        assert!(design.references().iter().any(|reference| {
            reference.node.text() == ".*" && reference.target == Some(Target::Symbol(actual))
        }));
    }

    let design = resolve(&format!(
        "{child}module top; wire w; child u(.inner(w)); endmodule"
    ));
    one_error(&design, &["port `inner` is not declared by `child`"]);

    // An explicit ANSI port name is independent of the following port's type.
    let design = resolve(concat!(
        "module child(input .ext(inner), x); wire inner; endmodule\n",
        "module top; wire ext, x; child u(.*); endmodule",
    ));
    clean(&design);
}

#[test]
fn named_connections_bind_formals_and_actuals_in_their_respective_scopes() {
    let design = resolve(concat!(
        "module child #(parameter P=1) (input x); endmodule\n",
        "module top; localparam P=0; wire x, w; child #(.P(3)) u(.x(w)), v(.x); endmodule",
    ));
    clean(&design);
    let formals = design.symbols_of(body(&design, "child"));
    let actuals = design.symbols_of(body(&design, "top"));
    assert_eq!(target(&design, "P"), Target::Symbol(formals["P"]));
    assert_eq!(target(&design, "w"), Target::Symbol(actuals["w"]));
    let targets: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "x")
        .map(|reference| reference.target)
        .collect();
    assert_eq!(targets.len(), 3);
    assert_eq!(
        targets
            .iter()
            .filter(|t| **t == Some(Target::Symbol(formals["x"])))
            .count(),
        2
    );
    assert!(targets.contains(&Some(Target::Symbol(actuals["x"]))));
}

#[test]
fn type_parameters_are_types_and_can_be_overridden_by_name() {
    let design = resolve(concat!(
        "module child #(parameter type T=logic, U=int, parameter P=2) (); T x; U y; endmodule\n",
        "module top; child #(.T(int)) u(); endmodule",
    ));
    clean(&design);
    let child = body(&design, "child");
    for name in ["T", "U"] {
        let symbol = design.symbols_of(child)[name];
        assert!(design.references().iter().any(|reference| {
            reference.scope == child
                && reference.node.text() == name
                && reference.target == Some(Target::Symbol(symbol))
        }));
    }
    let top = body(&design, "top");
    assert!(design.references().iter().any(|reference| {
        reference.scope == top
            && reference.node.text() == "T"
            && reference.target == Some(Target::Symbol(design.symbols_of(child)["T"]))
    }));
    let design = resolve("module m #(parameter type T=int, parameter P=2) (); P x; endmodule");
    one_error(&design, &["`P` is a parameter", "not a type"]);
}

#[test]
fn body_parameter_overrides_depend_on_the_presence_of_a_parameter_port_list() {
    for header in ["#(parameter P=1)", "#()"] {
        let design = resolve(&format!(
            "module child {header} (); parameter Q=2; endmodule\nmodule top; child #(.Q(3)) u(); endmodule"
        ));
        one_error(&design, &["t.sv:2:22:", "local parameter `Q`"]);
    }
    let design = resolve(concat!(
        "module child (); parameter Q=2; localparam L=1; endmodule\n",
        "module top; child #(.Q(3), .L(3)) u(); endmodule",
    ));
    one_error(&design, &["local parameter `L`"]);
    assert_eq!(
        target(&design, "Q"),
        Target::Symbol(design.symbols_of(body(&design, "child"))["Q"])
    );
}

#[test]
fn a_repeated_port_connection_is_reported_at_the_second_name_in_each_instance() {
    let design = resolve(concat!(
        "module child(input x); endmodule\n",
        "module top; wire a,b; child u(.x(a), .x(b)), v(.x(b)); endmodule",
    ));
    one_error(
        &design,
        &["t.sv:2:39:", "port `x` is connected more than once"],
    );
}

#[test]
fn a_non_ansi_interface_port_is_an_interface_port_not_an_instance() {
    let design = resolve(concat!(
        "interface bus; logic s; endinterface\n",
        "module child(p); bus p; endmodule\n",
        "module top; bus b(); child u(.p(b)); endmodule",
    ));
    clean(&design);
    let child = body(&design, "child");
    let port = design.symbols_of(child)["p"];
    assert!(matches!(
        design.symbols()[port].kind,
        SymbolKind::InterfacePort { .. }
    ));
    let names: Vec<_> = design
        .instances()
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    assert!(!names.contains(&"p"), "{names:?}");
}

#[test]
fn a_value_is_not_a_type_parameter_actual() {
    let design = resolve(concat!(
        "module child #(parameter type T=int) (); T x; endmodule\n",
        "module top; localparam int BAD=1; child #(.T(BAD)) u(); endmodule",
    ));
    one_error(&design, &["t.sv:2:", "`BAD`", "not a type"]);
    let design = resolve(concat!(
        "module child #(parameter type T=int) (); T x; endmodule\n",
        "module top; typedef int GOOD; child #(.T(GOOD)) u(); endmodule",
    ));
    clean(&design);
}

#[test]
fn names_in_type_parameter_dimensions_are_value_references() {
    for actual in ["logic [W-1:0]", "type(W)"] {
        let design = resolve(&format!(
            "module child #(parameter type T=int) (); T x; endmodule\n\
             module top; localparam int W=4; child #(.T({actual})) u(); endmodule"
        ));
        clean(&design);
        assert_eq!(
            target(&design, "W"),
            Target::Symbol(design.symbols_of(body(&design, "top"))["W"])
        );
    }
}

#[test]
fn qualified_type_parameter_actuals_must_name_types() {
    let source = concat!(
        "package p; localparam int BAD=1; typedef int GOOD; endpackage\n",
        "module child #(parameter type T=int) (); T x; endmodule\n",
        "module top; child #(.T(p::GOOD)) u(); endmodule",
    );
    let design = resolve(source);
    clean(&design);
    assert_eq!(
        target(&design, "p::GOOD"),
        Target::Symbol(design.symbols_of(body(&design, "p"))["GOOD"])
    );
    let design = resolve(&source.replace("p::GOOD", "p::BAD"));
    one_error(&design, &["t.sv:3:27:", "`p::BAD`", "not a type"]);
    assert_eq!(reference(&design, "p::BAD").target, None);
    let design = resolve(&source.replace("p::GOOD", "p::BAD + 1"));
    one_error(&design, &["t.sv:3:24:", "override requires a type"]);
    assert_eq!(
        target(&design, "p::BAD"),
        Target::Symbol(design.symbols_of(body(&design, "p"))["BAD"])
    );
}

#[test]
fn named_subprogram_arguments_bind_to_the_formals() {
    let source =
        "module t; task show(input int a); $display(a); endtask initial show(.a(1)); endmodule";
    clean(&resolve(source));
    let design = resolve(&source.replace(".a(1)", ".miss(1)"));
    one_error(&design, &["argument `miss`", "`show`"]);
}

#[test]
fn named_subprogram_arguments_exclude_locals() {
    for (declaration, call, callee) in [
        (
            "task show(input int a=0); int hidden; $display(a); endtask",
            "show(.a(1));",
            "show",
        ),
        (
            "function int read; input int a; int hidden; return a; endfunction",
            "$display(read(.a(1)));",
            "read",
        ),
    ] {
        let source = format!("module top; {declaration} initial {call} endmodule");
        let design = resolve(&source);
        clean(&design);
        let subprogram = design.symbols_of(body(&design, "top"))[callee];
        let formals = design.symbol(subprogram).members.unwrap();
        let formal = design.symbols_of(formals)["a"];
        let spelling = source.rfind(".a(1)").unwrap() + 1;
        let argument = design
            .references()
            .iter()
            .find(|reference| reference.node.text_range().start.as_usize() == spelling)
            .expect("the named argument should have a reference");
        assert_eq!(argument.target, Some(Target::Symbol(formal)));

        let design = resolve(&source.replace(".a(1)", ".hidden(1)"));
        one_error(&design, &["argument `hidden`", callee]);
        assert_eq!(reference(&design, "hidden").target, None);
    }
}

#[test]
fn a_header_name_needs_a_port_declaration() {
    let design = resolve(concat!(
        "module child(a); wire a; endmodule\n",
        "module top; wire a; child u(.a(a)); endmodule",
    ));
    one_error(&design, &["port `a` is not declared by `child`"]);
    let design = resolve(concat!(
        "module child(a); input a; endmodule\n",
        "module top; wire a; child u(.a(a)); endmodule",
    ));
    clean(&design);
}

#[test]
fn a_non_ansi_typedef_variable_needs_a_port_direction() {
    for connection in [".a(a)", ".*"] {
        let source = format!(
            "module child(a); typedef logic bit_t; bit_t a; endmodule\n\
             module top; wire a; child u({connection}); endmodule"
        );
        let design = resolve(&source);
        let diagnostics = rendered(&design);
        assert!(diagnostics
            .iter()
            .any(|message| message.contains("non-ANSI port `a` requires a port direction")));
        let child = body(&design, "child");
        assert_eq!(
            design.symbol(design.symbols_of(child)["a"]).kind,
            SymbolKind::Var
        );
        if connection == ".*" {
            assert!(!design
                .references()
                .iter()
                .any(|reference| reference.node.text() == ".*"));
        } else {
            let top = body(&design, "top");
            let formal = design
                .references()
                .iter()
                .find(|reference| reference.scope == top && reference.node.text() == "a")
                .expect("the named port should have a reference");
            assert_eq!(formal.target, None);
        }

        let directed = resolve(&source.replace("bit_t a;", "input bit_t a;"));
        clean(&directed);
        let (connected, scope) = if connection == ".*" {
            (".*", "top")
        } else {
            ("a", "child")
        };
        assert_eq!(
            target(&directed, connected),
            Target::Symbol(directed.symbols_of(body(&directed, scope))["a"])
        );
    }
}

#[test]
fn a_declared_primitive_is_an_instantiation_target() {
    let design = resolve(concat!(
        "primitive inv(o,i); output o; input i; table 0:1; 1:0; endtable endprimitive\n",
        "module top; wire i,o; inv u(o,i); endmodule",
    ));
    clean(&design);
}

#[test]
fn the_enum_name_method_resolves_and_a_misspelling_does_not() {
    let source = concat!(
        "module t; typedef enum {RED, BLUE} color_t; color_t color;\n",
        "initial $display(color.name()); endmodule",
    );
    clean(&resolve(source));
    one_error(
        &resolve(&source.replace("name()", "nam()")),
        &["no member `nam`"],
    );
}

#[test]
fn a_generate_branch_a_constant_condition_does_not_take_has_no_instances() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module child; wire z; assign z = l.q; endmodule ",
        "module top; if (1) begin : live leaf l(); child c(); end ",
        "if (0) begin : dead child c(); end endmodule",
    ));
    clean(&design);
    assert_eq!(reference(&design, "l.q").sites.len(), 1);
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module child; wire z; assign z = l.q; endmodule ",
        "module top; if (0) begin : dead leaf l(); end else begin : live child c(); end endmodule",
    ));
    one_error(&design, &["`l` is not declared: "]);
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module child; wire z; assign z = l.q; endmodule ",
        "module top; case (2) 1: begin : one child c(); end 2: begin : two leaf l(); child c(); end ",
        "default: begin : other child d(); end endcase endmodule",
    ));
    clean(&design);
}

#[test]
fn a_generate_case_uses_case_equality_to_choose_lookup_sites() {
    for (selector, label) in [("4'shf", "4'hf"), ("4'b10xz", "4'b10xz")] {
        let design = resolve(&format!(
            "module leaf; wire q; endmodule
             module child; wire z = l.q; endmodule
             module top;
               case ({selector})
                 {label}: begin : bad child c(); end
                 default: begin : unused leaf l(); child c(); end
               endcase
             endmodule"
        ));
        one_error(&design, &["`l` is not declared", "(l.q)"]);
        let sites = &reference(&design, "l.q").sites;
        assert_eq!(sites.len(), 1);
        assert_eq!(
            design
                .scope(design.instance(sites[0].instance).scope)
                .name
                .as_deref(),
            Some("bad")
        );
        assert_eq!(sites[0].target, None);
    }
}

#[test]
fn inactive_generated_children_do_not_contribute_lookup_sites() {
    for inactive in [
        "if (OFF) begin : dead child c(); end",
        "for (genvar i=0; i<OFF; i++) begin : dead child c(); end",
    ] {
        let design = resolve(&format!(
            "module leaf; wire q; endmodule
             module child; wire z = l.q; endmodule
             module top; localparam OFF = 0;
               if (1) begin : live leaf l(); child c(); end
               {inactive}
             endmodule"
        ));
        clean(&design);
        let sites = &reference(&design, "l.q").sites;
        assert_eq!(sites.len(), 1);
        assert!(sites[0].target.is_some());
    }
}

#[test]
fn a_parameter_override_selects_the_child_lookup_sites() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule module child; wire z = l.q; endmodule ",
        "module parent #(parameter COUNT=0); for (genvar i=0; i<COUNT; ++i) child c(); endmodule ",
        "module top; if (1) begin : live leaf l(); parent #(.COUNT(1)) a(); end ",
        "parent b(); endmodule",
    ));
    clean(&design);
    let sites = &reference(&design, "l.q").sites;
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].instance, instance_at(&design, "top.a.c"));
    assert!(sites[0].target.is_some());
}

#[test]
fn upward_lookup_uses_only_instances_with_an_active_reference() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module child #(parameter ON=0); if (ON) begin : g function int f(); return l.q; endfunction end endmodule ",
        "module good; leaf l(); child #(.ON(1)) c(); endmodule ",
        "module other; child c(); endmodule ",
        "module top; other a(); good b(); endmodule",
    ));
    clean(&design);
    let sites = &reference(&design, "l.q").sites;
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].instance, instance_at(&design, "top.b.c"));
    assert!(sites[0].target.is_some());
}

#[test]
fn an_inactive_reference_and_an_uninstantiated_module_have_no_lookup_sites() {
    for source in [
        "module child; if (0) begin : dead wire z = missing.q; end endmodule
         module top; child a(); child b(); endmodule",
        "module child; wire z = missing.q; endmodule
         module top; if (0) begin : gone child c(); end endmodule",
    ] {
        let design = resolve(source);
        clean(&design);
        let found = reference(&design, "missing.q");
        assert!(found.sites.is_empty());
        assert_eq!(found.target, None);
    }
}

#[test]
fn a_declared_interface_instance_uses_its_active_generate_scopes() {
    let design = resolve(concat!(
        "interface bus; localparam OFF=0; if (OFF) begin : dead wire z=missing.q; end endinterface ",
        "module top; bus b; endmodule",
    ));
    clean(&design);
    assert!(reference(&design, "missing.q").sites.is_empty());
}

#[test]
fn an_unevaluable_generate_control_reports_its_location() {
    let source = "module child; wire z = missing.q; endmodule
                  package p; parameter ON = 1; endpackage
                  module top; if (p::ON) child c(); endmodule";
    let design = resolve(source);
    one_error(&design, &["cannot determine the active generate scopes"]);
    let range = design.diagnostics()[0].range;
    assert_eq!(
        source[range.start.as_usize()..range.end.as_usize()].trim(),
        "p::ON"
    );
}

#[test]
fn a_string_literal_generate_condition_selects_the_arm_its_vector_value_decides() {
    // A string literal in an expression is an unsigned vector of eight bits
    // a character, and a generate condition is true when it is nonzero
    // (IEEE 1800-2017 §5.9, §11.4.7, §27.5).
    let design = resolve(concat!(
        "module top; wire w; ",
        "if (\"abc\") begin : g wire y; end ",
        "assign w = g.y; endmodule",
    ));
    clean(&design);
    let Target::Symbol(symbol) = target(&design, "g.y") else {
        panic!("`g.y` does not name a declaration");
    };
    let top = body(&design, "top");
    let block = design
        .scopes()
        .iter()
        .enumerate()
        .find(|(_, scope)| scope.parent == Some(top) && scope.name.as_deref() == Some("g"))
        .map(|(id, _)| id)
        .expect("the generate block `g`");
    assert_eq!(design.symbol(symbol).scope, block);

    // An empty string is a zero vector, so the else arm is the active one.
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module child; wire z; assign z = l.q; endmodule ",
        "module top; if (\"\") begin : gone leaf l(); child c(); end ",
        "else begin : live child c(); end endmodule",
    ));
    one_error(&design, &["`l` is not declared"]);
    let sites = &reference(&design, "l.q").sites;
    assert_eq!(sites.len(), 1);
    assert_eq!(
        design
            .scope(design.instance(sites[0].instance).scope)
            .name
            .as_deref(),
        Some("live")
    );
}

#[test]
fn an_unnamed_generate_block_identifies_the_failing_instance() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule module child; wire z = l.q; endmodule ",
        "module top; if (1) begin leaf l(); child c(); end ",
        "if (1) begin child c(); end endmodule",
    ));
    one_error(
        &design,
        &["`l` is not declared in the instance `top.genblk2.c`"],
    );
}

#[test]
fn a_failing_generated_instance_is_named_through_its_generate_blocks() {
    let design = resolve(concat!(
        "module leaf; wire q; endmodule ",
        "module child; wire z; assign z = l.q; endmodule ",
        "module top; if (1) begin : live leaf l(); child c(); end ",
        "if (1) begin : dead child c(); end endmodule",
    ));
    one_error(
        &design,
        &["`l` is not declared in the instance `top.dead.c`: "],
    );
}

#[test]
fn a_member_every_parent_lacks_is_reported_once() {
    let design = resolve(concat!(
        "module leaf; wire r; endmodule ",
        "module parent; leaf l(); child c(); endmodule ",
        "module top; parent a(); parent b(); endmodule ",
        "module child; wire z; assign z = l.q; endmodule",
    ));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 1, "{}", rendered.join("\n"));
    assert_eq!(reference(&design, "l.q").sites.len(), 2);
}

#[test]
fn named_arguments_are_bound_for_each_upward_callee() {
    let source = concat!(
        "module leaf1; function int f(int x); return x; endfunction endmodule ",
        "module leaf2; function int f(int y); return y; endfunction endmodule ",
        "module p1; leaf1 l(); child c(); endmodule ",
        "module p2; leaf2 l(); child c(); endmodule ",
        "module child; int z; initial z = l.f(.x(1)); endmodule ",
    );
    for top in [
        "module top; p1 a(); p2 b(); endmodule",
        "module top; p2 a(); p1 b(); endmodule",
    ] {
        let design = resolve(&format!("{source}{top}"));
        let rendered = rendered(&design);
        assert_eq!(rendered.len(), 1, "{}", rendered.join("\n"));
        assert!(
            rendered[0].contains("argument `x` is not declared by `f`"),
            "{}",
            rendered[0]
        );
    }
}

#[test]
fn a_forbidden_hop_is_refused_when_the_receiving_port_is_open() {
    // The receiving port is never used, so no downstream use masks the hop.
    for top in [
        "holder h[2](); leaf u(h.p);",
        "holder h[2](); leaf u(h[0].p);",
        "if (1) begin : g holder h(); end leaf u(g.h.p);",
        "for (genvar i = 0; i < 2; i++) begin : g holder h(); end leaf u(g[0].h.p);",
    ] {
        let program = format!(
            "module holder(interface p); endmodule\nmodule leaf(interface q); endmodule\nmodule top; {top} endmodule\n"
        );
        let rendered = rendered(&resolve(&program));
        assert_eq!(rendered.len(), 1, "{top}: {}", rendered.join("\n"));
        assert!(
            rendered[0].contains("resolves through"),
            "{top}: {}",
            rendered[0]
        );
    }
}

#[test]
fn an_unindexed_array_keeps_the_first_forbidden_hop_to_a_nested_interface() {
    let design = "interface bus_a; endinterface\n\
                  interface wrapper; bus_a a(); endinterface\n\
                  module leaf(interface p); endmodule\n";
    for top in [
        "if (1) begin : g wrapper h[2](); end leaf u(g.h.a);",
        "if (1) begin : g wrapper h[2](); end leaf u(g.h[0].a);",
        "wrapper h[2](); leaf u(h.a);",
        "wrapper h[2](); leaf u(h[0].a);",
    ] {
        let program = format!("{design}module top; {top} endmodule\n");
        let rendered = rendered(&resolve(&program));
        assert_eq!(rendered.len(), 1, "{top}: {}", rendered.join("\n"));
        assert!(
            rendered[0].contains("resolves through"),
            "{top}: {}",
            rendered[0]
        );
        assert!(
            !rendered[0].contains("requires an index"),
            "{top}: {}",
            rendered[0]
        );
    }
}

#[test]
fn a_path_through_an_interface_array_reports_the_first_generate_block() {
    for (wrapper, member) in [
        ("if (1) begin : inner bus a(); end", "inner.a"),
        ("", "p"),
        ("wire x; modport m(input x);", "m"),
    ] {
        for array in ["h", "h[0]"] {
            let actual = format!("outer.{array}.{member}");
            let program = format!(
                "interface bus; endinterface\n\
                 interface wrapper(bus p); {wrapper} endinterface\n\
                 module leaf(interface q); endmodule\n\
                 module top; bus b(); if (1) begin : outer wrapper h[2](b); end\n\
                 leaf u({actual}); endmodule"
            );
            one_error_at(
                &program,
                5,
                "outer",
                &[resolves_through(
                    &actual,
                    "generate block `outer`",
                    "q",
                    "leaf",
                )],
            );
        }
    }
}

// A qualified method name the parser recovers from has no class to look up;
// name resolution leaves it to the syntax diagnostic and does not stop.
#[test]
fn an_incomplete_qualified_method_name_does_not_stop_name_resolution() {
    for program in [
        "class C; extern function int f(); endclass\nfunction int ::f(); return 1; endfunction\n",
        "class C; extern function int f(); endclass\nfunction int C::(); return 1; endfunction\n",
        "class C; extern function int f(); endclass\nfunction int ::::f(); return 1; endfunction\n",
        "class C; class D; extern function int m(); endclass endclass\nfunction int C::::m(); return 1; endfunction\n",
    ] {
        let _ = resolve(program);
    }
}

// ---- bind directives (§23.11)

/// The references of `name` written in `scope`.
fn read_in_scope(design: &Design, scope: usize, name: &str) -> Vec<Option<Target>> {
    design
        .references()
        .iter()
        .filter(|reference| reference.scope == scope && reference.node.text() == name)
        .map(|reference| reference.target)
        .collect()
}

#[test]
fn a_bind_names_a_target_scope_and_its_instance_is_in_every_instance_of_it() {
    let design = resolve(concat!(
        "program fpu_props(input a, b, c); endprogram\n",
        "module cpu; logic a, b, c; endmodule\n",
        "module top; cpu cpu1(); cpu cpu2(); endmodule\n",
        "bind cpu fpu_props fpu_rules_1(a, b, c);\n",
    ));
    clean(&design);
    let cpu = element(&design, "cpu");
    let fpu_props = element(&design, "fpu_props");
    let Some(Target::Symbol(named)) = read_in(&design, design.unit(), "cpu") else {
        panic!("the target of the bind does not resolve");
    };
    assert_eq!(design.symbol(named).kind, SymbolKind::Element(cpu));
    for (port, name) in ["a", "b", "c"].iter().zip(["a", "b", "c"]) {
        let symbol = *design.symbols_of(body(&design, "cpu")).get(name).unwrap();
        assert_eq!(
            read_in_scope(&design, body(&design, "cpu"), port),
            vec![Some(Target::Symbol(symbol))]
        );
    }
    assert_eq!(
        declared(&design, cpu, "fpu_rules_1"),
        SymbolKind::Instance {
            target: Some(fpu_props),
            gate: false
        }
    );
    for path in ["top.cpu1.fpu_rules_1", "top.cpu2.fpu_rules_1"] {
        let instance = instance_at(&design, path);
        assert_eq!(design.instance(instance).element, Some(fpu_props));
    }
}

#[test]
fn the_names_of_a_bind_are_read_from_the_viewpoint_of_its_target() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic a; logic q; cpu c(); endmodule\n",
        "bind cpu sub s(q);\n",
    ));
    one_error(
        &design,
        &["`q` is not declared: a `bind` directive reads its names in its target scope"],
    );
    // The same name in the scope of the directive and in the target binds
    // to the declaration of the target.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic a; cpu c(); endmodule\n",
        "bind cpu sub s(a);\n",
    ));
    clean(&design);
    let cpu = *design.symbols_of(body(&design, "cpu")).get("a").unwrap();
    assert_eq!(
        read_in_scope(&design, body(&design, "cpu"), "a"),
        vec![Some(Target::Symbol(cpu))]
    );
    // The instance is as at the very end of the target scope: a
    // declaration written after the directive is visible to it.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; bind cpu sub s(a); logic a; endmodule\n",
        "module top; cpu c(); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_declaration_of_the_compilation_unit_is_not_seen_by_a_bind() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "logic q;\n",
        "module cpu; endmodule\n",
        "module top; cpu c(); endmodule\n",
        "bind cpu sub s(q);\n",
    ));
    one_error(
        &design,
        &["`q` is declared in the compilation unit: a `bind` directive reads its names in its target scope, which does not see the declarations of `$unit`"],
    );
}

#[test]
fn a_bind_target_scope_is_a_module_or_an_interface() {
    for (target, expected) in [
        (
            "program prog; logic a; endprogram\nbind prog sub s(a);",
            "`prog` is a program: a bind target scope shall be a module or an interface (§23.11)",
        ),
        (
            "package pk; logic a; endpackage\nbind pk sub s(a);",
            "`pk` is a package, not a module or an interface: a bind target scope shall be one of them (§23.11)",
        ),
        (
            "logic v;\nmodule top; endmodule\nbind v sub s(1);",
            "`v` is a variable, not an instance of a module or an interface: a bind target instance shall be one (§23.11)",
        ),
        (
            "bind nosuch sub s(a);",
            "`nosuch` is not declared: a bind shall name a target scope, a module or an interface, or a target instance",
        ),
    ] {
        let design = resolve(&format!(
            "module sub(input x); endmodule\nmodule cpu; logic a; endmodule\n{target}\n"
        ));
        one_error(&design, &[expected]);
    }
    let design = resolve(concat!(
        "interface sub(input x); logic y; endinterface\n",
        "interface bus; logic a; endinterface\n",
        "module top; bus b(); endmodule\n",
        "bind bus sub s(a);\n",
    ));
    clean(&design);
}

#[test]
fn an_interface_is_bound_an_interface_or_a_checker() {
    for (instantiation, expected) in [
        (
            "module sub(input x); endmodule\n",
            "`sub` is a module: a bind into an interface shall instantiate an interface or a checker (§23.11)",
        ),
        (
            "program sub(input logic x); endprogram\n",
            "`sub` is a program: a bind into an interface shall instantiate an interface or a checker (§23.11)",
        ),
    ] {
        let design = resolve(&format!(
            "{instantiation}interface bus; logic a; endinterface\n\
             module top; bus b(); endmodule\nbind bus sub s(a);\n"
        ));
        one_error(&design, &[expected]);
    }
    let design = resolve(concat!(
        "checker chk(input x); a1: assert #0 (x == 0); endchecker\n",
        "interface bus; logic a; endinterface\n",
        "module top; bus b(); endmodule\n",
        "bind bus chk k(a);\n",
    ));
    clean(&design);
    // "If ... the bind_target_instance is an interface_instance_identifier,
    // then the bind_instantiation shall be an interface_instantiation or a
    // checker_instantiation" (Syntax 23-9).
    for (instantiation, expected) in [
        (
            "module sub(input x); endmodule\n",
            "`sub` is a module: a bind into an interface shall instantiate an interface or a checker (§23.11)",
        ),
        (
            "program sub(input logic x); endprogram\n",
            "`sub` is a program: a bind into an interface shall instantiate an interface or a checker (§23.11)",
        ),
    ] {
        let design = resolve(&format!(
            "{instantiation}interface bus; logic a; endinterface\n\
             module top; bus b(); bind b sub s(a); endmodule\n"
        ));
        one_error(&design, &[expected]);
    }
    let design = resolve(concat!(
        "checker chk(input x); a1: assert #0 (x == 0); endchecker\n",
        "interface bus; logic a; endinterface\n",
        "module top; bus b(); bind b chk k(a); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_bind_instantiation_clashes_with_a_name_of_its_target() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; logic s; endmodule\n",
        "module top; cpu c(); endmodule\n",
        "bind cpu sub s(a);\n",
    ));
    one_error(
        &design,
        &["`s` clashes with a variable in the module name space of `cpu`: a bind instantiation shall not introduce an instance name that clashes with another name there (§23.11)"],
    );
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c(); endmodule\n",
        "bind cpu sub s(a);\nbind cpu sub s(a);\n",
    ));
    one_error(
        &design,
        &["t.sv:5:14: error: `s` clashes with an instance in the module name space of `cpu`"],
    );
    // A name of the scope the directive is written in is not in the module
    // name space of the target.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic s; cpu c(); endmodule\n",
        "bind cpu sub s(a);\n",
    ));
    clean(&design);
    // The target scope of a directive that names target instances is the
    // scope of each instance it binds into.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; logic s; endmodule\n",
        "module top; logic s; cpu c(); bind c sub s(a); endmodule\n",
    ));
    one_error(
        &design,
        &["`s` clashes with a variable in the module name space of `cpu`: a bind instantiation shall not introduce an instance name that clashes with another name there (§23.11)"],
    );
    assert!(!has_instance(&design, "top.c.s"));
    // A clash in one target does not prevent placement in another.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(a); bind cpu: c1, c2 sub s(a); endmodule\n",
    ));
    one_error(
        &design,
        &["`s` clashes with an instance in the module name space of `cpu`"],
    );
    assert!(has_instance(&design, "top.c1.s"));
    assert!(has_instance(&design, "top.c2.s"));
}

#[test]
fn a_bind_is_in_a_module_an_interface_or_the_compilation_unit() {
    for (place, expected) in [
        (
            "program pg; bind cpu sub s(a); endprogram\n",
            "a `bind` directive shall be in a module, an interface or the compilation unit (§23.11)",
        ),
        (
            "package pk; bind cpu sub s(a); endpackage\n",
            "a `bind` directive shall be in a module, an interface or the compilation unit (§23.11)",
        ),
    ] {
        let design = resolve(&format!(
            "module sub(input x); endmodule\nmodule cpu; logic a; endmodule\n\
             module top; cpu c(); endmodule\n{place}"
        ));
        one_error(&design, &[expected]);
    }
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; bind cpu sub s(a); endmodule\n",
        "module top; cpu c(); endmodule\n",
    ));
    clean(&design);
    let design = resolve(concat!(
        "interface sub(input x); endinterface\n",
        "interface bus; logic a; bind bus sub s(a); endinterface\n",
        "module top; bus b(); endmodule\n",
    ));
    clean(&design);
}

/// Whether the design has an instance at `path`, written `a.b.c` from
/// `$root`.
fn has_instance(design: &Design, path: &str) -> bool {
    design
        .instances()
        .iter()
        .enumerate()
        .any(|(id, _)| design.instance_path(id).join(".") == path)
}

/// The instances in which the name `text` is read, by path.
fn read_in_instances(design: &Design, text: &str) -> Vec<String> {
    reference(design, text)
        .sites
        .iter()
        .map(|site| design.instance_path(site.instance).join("."))
        .collect()
}

#[test]
fn a_bind_names_the_instances_of_its_target_scope_that_it_lists() {
    let design = resolve(concat!(
        "program fpu_props(input a, b, c); endprogram\n",
        "module cpu; logic a, b, c; endmodule\n",
        "module top; cpu cpu1(), cpu2(), cpu3();\n",
        "  bind cpu: cpu1, cpu2 fpu_props fpu_rules_1(a, b, c);\n",
        "endmodule\n",
    ));
    clean(&design);
    let cpu = element(&design, "cpu");
    let fpu_props = element(&design, "fpu_props");
    assert_eq!(
        declared(&design, cpu, "fpu_rules_1"),
        SymbolKind::Instance {
            target: Some(fpu_props),
            gate: false
        }
    );
    for path in ["top.cpu1.fpu_rules_1", "top.cpu2.fpu_rules_1"] {
        assert_eq!(
            design.instance(instance_at(&design, path)).element,
            Some(fpu_props)
        );
    }
    assert!(!has_instance(&design, "top.cpu3.fpu_rules_1"));
    for port in ["a", "b", "c"] {
        let symbol = *design.symbols_of(body(&design, "cpu")).get(port).unwrap();
        assert_eq!(
            read_in_scope(&design, body(&design, "cpu"), port),
            vec![Some(Target::Symbol(symbol))]
        );
    }
    // A listed instance is a hierarchical identifier, `$root` included.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); endmodule\n",
        "bind cpu: top.c1, $root.top.c2 sub s(a);\n",
    ));
    clean(&design);
    assert!(has_instance(&design, "top.c1.s"));
    assert!(has_instance(&design, "top.c2.s"));
    // Only the instances the directive names are bound.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); endmodule\n",
        "bind cpu: top.c1 sub s(a);\n",
    ));
    clean(&design);
    assert!(has_instance(&design, "top.c1.s"));
    assert!(!has_instance(&design, "top.c2.s"));
}

#[test]
fn an_instance_a_bind_lists_is_an_instance_of_its_target_scope() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module other; endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c(); other u(); bind cpu: top.c, top.u sub s(a); endmodule\n",
    ));
    one_error(
        &design,
        &[
            "`top.u` is an instance of `other`, not of `cpu`, the target scope: an instance in the list of a bind directive shall be an instance of the target scope (§23.11)",
        ],
    );
    // The instance that is one of the target scope is still bound.
    assert!(has_instance(&design, "top.c.s"));
}

#[test]
fn the_second_form_of_bind_binds_into_the_instance_its_name_resolves_to() {
    let design = resolve(concat!(
        "program fpu_props(input a, b, c); endprogram\n",
        "module cpu; logic a, b, c; endmodule\n",
        "module top; cpu cpu1(), cpu2(); bind cpu1 fpu_props fpu_rules_1(a, b, c); endmodule\n",
    ));
    clean(&design);
    let cpu = element(&design, "cpu");
    let fpu_props = element(&design, "fpu_props");
    assert_eq!(
        declared(&design, cpu, "fpu_rules_1"),
        SymbolKind::Instance {
            target: Some(fpu_props),
            gate: false
        }
    );
    assert!(has_instance(&design, "top.cpu1.fpu_rules_1"));
    assert!(!has_instance(&design, "top.cpu2.fpu_rules_1"));
    assert!(matches!(
        target(&design, "cpu1"),
        Target::Instance(id) if design.instance_path(id) == ["top", "cpu1"]
    ));
    // The instance is named by a hierarchical identifier from where the
    // directive is written, `$root` included.
    for name in ["top.cpu1", "$root.top.cpu1"] {
        let design = resolve(&format!(
            "module sub(input x); endmodule\nmodule cpu; logic a; endmodule\n\
             module top; cpu cpu1(), cpu2(); endmodule\nbind {name} sub s(a);\n"
        ));
        clean(&design);
        assert!(has_instance(&design, "top.cpu1.s"), "{name}");
        assert!(!has_instance(&design, "top.cpu2.s"), "{name}");
    }
}

#[test]
fn an_instance_bound_into_one_instance_is_in_no_other() {
    let design = resolve(concat!(
        "module sub(input x); wire y; endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(a); wire w = c1.s.y; endmodule\n",
        "module other; wire z = top.c1.s.y; endmodule\n",
    ));
    clean(&design);
    assert!(matches!(target(&design, "c1.s.y"), Target::Symbol(_)));
    assert!(matches!(target(&design, "top.c1.s.y"), Target::Symbol(_)));
    let design = resolve(concat!(
        "module sub(input x); wire y; endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(a); wire w = c2.s.y; endmodule\n",
    ));
    one_error(
        &design,
        &["`s` is not an instance in `c2`: a `bind` directive binds it into the instances it names (c2.s.y)"],
    );
}

#[test]
fn a_name_that_is_both_an_instance_and_a_module_names_the_instance() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module other; logic a; endmodule\n",
        "module cpu; logic q; endmodule\n",
        "module top; other cpu(); bind cpu sub s(a); endmodule\n",
    ));
    clean(&design);
    let sub = element(&design, "sub");
    // "binding shall only occur to the specified instance": the instance
    // `cpu` of `other`, not the module `cpu`.
    assert!(has_instance(&design, "top.cpu.s"));
    assert!(design.symbols_of(body(&design, "cpu")).get("s").is_none());
    assert_eq!(
        declared(&design, element(&design, "other"), "s"),
        SymbolKind::Instance {
            target: Some(sub),
            gate: false
        }
    );
    let a = *design.symbols_of(body(&design, "other")).get("a").unwrap();
    assert_eq!(
        read_in_scope(&design, body(&design, "other"), "a"),
        vec![Some(Target::Symbol(a))]
    );
    // By the upward search as well: the top-level instance is named after
    // its module, so binding to it binds to the instance.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "bind cpu sub s(a);\n",
    ));
    clean(&design);
    assert!(matches!(
        target(&design, "cpu"),
        Target::Instance(id) if design.instance_path(id) == ["cpu"]
    ));
    assert!(has_instance(&design, "cpu.s"));
}

#[test]
fn a_target_instance_is_read_as_a_hierarchical_name_written_at_the_directive() {
    // In each instance of the element the directive is written in.
    let design = resolve(concat!(
        "module other(input x); endmodule\n",
        "module sub; wire w; endmodule\n",
        "module leaf; sub u(); bind u other s(w); endmodule\n",
        "module top; leaf l1(), l2(); endmodule\n",
    ));
    clean(&design);
    assert!(has_instance(&design, "top.l1.u.s"));
    assert!(has_instance(&design, "top.l2.u.s"));
    // Upward through the instance that encloses the directive.
    let design = resolve(concat!(
        "module other(input x); endmodule\n",
        "module cpu; wire c; endmodule\n",
        "module leaf; bind c other x(); endmodule\n",
        "module top; cpu c(); leaf u(); endmodule\n",
    ));
    clean(&design);
    assert!(has_instance(&design, "top.c.x"));
    // Lexical lookup reaches $unit before searching the enclosing instances.
    for target in ["c", "cpu: c"] {
        let design = resolve(&format!(
            "logic c;\nmodule other; endmodule\nmodule cpu; endmodule\n\
             module leaf; bind {target} other x(); endmodule\n\
             module top; cpu c(); leaf u(); endmodule\n"
        ));
        one_error(
            &design,
            &["`c` is a variable, not an instance of a module or an interface"],
        );
        assert!(!has_instance(&design, "top.c.x"));
    }
    // Through a generate block and as a whole instance array.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c[2](); if (1) begin : g cpu u(); end\n",
        "  bind cpu: g.u, c sub s(a);\n",
        "endmodule\n",
    ));
    clean(&design);
    assert!(has_instance(&design, "top.u.s"));
    assert!(has_instance(&design, "top.c.s"));
    // An index that selects no element is reported as any instance select
    // is (§23.6).
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c[2](); bind c[2] sub s(a); endmodule\n",
    ));
    one_error(&design, &["index 2 of instance array `c` is out of range"]);
}

#[test]
fn a_bind_target_instance_is_an_instance_of_a_module_or_an_interface() {
    let preamble = "module sub(input x); endmodule\nmodule cpu; logic a; endmodule\n";
    for (program, at, expected) in [
        (
            format!("{preamble}module top; cpu c1(), c2(); endmodule\nbind c9 sub s(1);\n"),
            "c9 sub",
            "`c9` is not declared: a bind shall name a target scope, a module or an interface, or a target instance, an instance of a module or an interface visible from the directive (§23.11)",
        ),
        (
            format!("{preamble}module top; logic q; cpu c1(), c2(); bind q sub s(1); endmodule\n"),
            "q sub",
            "`q` is a variable, not an instance of a module or an interface: a bind target instance shall be one (§23.11)",
        ),
        (
            format!("{preamble}logic q;\nmodule top; cpu c1(), c2(); endmodule\nbind q sub s(1);\n"),
            "q sub",
            "`q` is a variable, not an instance of a module or an interface: a bind target instance shall be one (§23.11)",
        ),
        (
            format!("{preamble}program pg; endprogram\nmodule top; cpu c1(), c2(); endmodule\nbind pg sub s(1);\n"),
            "pg sub",
            "`pg` is a program: a bind target scope shall be a module or an interface (§23.11)",
        ),
        (
            format!("{preamble}program pg; endprogram\nmodule top; cpu c1(), c2(); pg p(); endmodule\nbind top.p sub s(1);\n"),
            "top.p sub",
            "`top.p` is an instance of a program: a bind target instance shall be an instance of a module or an interface (§23.11)",
        ),
        (
            format!("{preamble}module top; cpu c1(), c2(); endmodule\nbind top.c1.zzz sub s(1);\n"),
            "zzz",
            "`zzz` is not declared in `c1` (top.c1.zzz)",
        ),
    ] {
        let line = program.trim_end().lines().count();
        one_error_at(&program, line, at, &[expected.to_owned()]);
    }
}

#[test]
fn the_names_of_a_bind_that_names_target_instances_are_read_in_those_instances() {
    // From the viewpoint of the target instance, not of the directive.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic q; cpu c1(), c2(); bind c1 sub s(q); endmodule\n",
    ));
    one_error(
        &design,
        &["`q` is not declared: a `bind` directive reads its names in its target scope"],
    );
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(q); endmodule\n",
        "logic q;\n",
    ));
    one_error(
        &design,
        &["`q` is declared in the compilation unit: a `bind` directive reads its names in its target scope"],
    );
    // A hierarchical name is read from the target instance, in each
    // instance the directive binds into and in no other.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic z; cpu c1(), c2(); bind c1 sub s(top.z); endmodule\n",
    ));
    clean(&design);
    assert_eq!(read_in_instances(&design, "top.z"), vec!["top.c1"]);
    // The other instance of `cpu` has no generate block `g`, and is not
    // read.
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu #(parameter W = 1)();\n",
        "  if (W == 1) begin : g logic x; end\n",
        "endmodule\n",
        "module top; cpu #(.W(1)) c1(); cpu #(.W(2)) c2(); bind c1 sub s(g.x); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_bind_that_no_instance_reads_binds_nothing() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c(); if (0) begin : g bind c sub s(a); end endmodule\n",
    ));
    clean(&design);
    assert!(!has_instance(&design, "top.c.s"));
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c(); if (0) begin : g bind cpu sub s(a); end endmodule\n",
    ));
    clean(&design);
    assert!(!has_instance(&design, "top.c.s"));
}

#[test]
fn a_directive_in_an_element_bound_into_one_instance_is_read_in_that_instance() {
    let design = resolve(concat!(
        "module other; endmodule\n",
        "module sub; bind c2 other x(); endmodule\n",
        "module cpu; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(); endmodule\n",
    ));
    clean(&design);
    // `sub` exists as `top.c1.s` alone, from where `c2` is the instance
    // `top.c2`: the directive binds there and not into `top.c1`.
    assert!(has_instance(&design, "top.c2.x"));
    assert!(!has_instance(&design, "top.c1.x"));
}

#[test]
fn a_bind_processes_readers_created_by_later_directives() {
    let reader = "module reader; bind c sub s(); endmodule";
    let top = "module top; cpu c(); reader r(); holder h(); bind h reader extra(); endmodule";
    for modules in [[reader, top], [top, reader]] {
        let design = resolve(&format!(
            "module cpu; endmodule\nmodule sub; endmodule\nmodule holder; cpu c(); endmodule\n{}",
            modules.join("\n")
        ));
        clean(&design);
        for path in ["top.c.s", "top.h.extra", "top.h.c.s"] {
            assert!(has_instance(&design, path), "{path}");
        }
        assert_eq!(read_in_instances(&design, "c"), ["top.h.extra", "top.r"]);
    }
}

#[test]
fn disjoint_bind_targets_can_declare_the_same_name() {
    for prefix in ["", "cpu: "] {
        let design = resolve(&format!(
            "module left; wire x; endmodule\nmodule right; wire y; endmodule\nmodule cpu; endmodule\n\
             module top; cpu a(), b(); bind {prefix}a left s(); bind {prefix}b right s();\n\
             wire x = a.s.x; wire y = b.s.y; endmodule"
        ));
        clean(&design);
        for (path, module) in [("top.a.s", "left"), ("top.b.s", "right")] {
            assert_eq!(
                design.instance(instance_at(&design, path)).element,
                Some(element(&design, module))
            );
        }
    }
    // The second declaration has its own connections as well as its own type.
    let design = resolve(concat!(
        "interface bus; endinterface\nmodule sub(bus p); endmodule\n",
        "module cpu; bus good(); endmodule\nmodule top; cpu a(), b();\n",
        "bind a sub s(good); bind b sub s(42); endmodule",
    ));
    one_error(&design, &["`42` is not an interface instance"]);
}

#[test]
fn repeated_bind_targets_place_each_child_once() {
    for directives in [
        "module top; cpu c(); bind cpu: c, c sub s(); endmodule",
        "module binder; bind top.c sub s(); endmodule module top; binder p(), q(); cpu c(); endmodule",
    ] {
        let design = resolve(&format!(
            "module sub; wire y; endmodule\nmodule cpu; endmodule\n{directives}\n\
             module probe; wire y = top.c.s.y; endmodule"
        ));
        clean(&design);
        let children = (0..design.instances().len())
            .filter(|&id| design.instance_path(id) == ["top", "c", "s"]);
        assert_eq!(children.count(), 1);
    }
}

#[test]
fn an_indexed_bind_target_reports_the_select_without_placing_a_child() {
    for prefix in ["", "cpu: "] {
        for (index, expected) in [
            ("I", "indexed bind target"),
            ("MISSING", "`MISSING` is not declared"),
        ] {
            for path in [
                format!("c[{index}]"),
                format!("h[{index}].u"),
                format!("g[{index}].u"),
            ] {
                let source = format!(
                    "module sub; endmodule\nmodule cpu; endmodule\nmodule holder; cpu u(); endmodule\n\
                     module top; parameter I = 0; cpu c[2](); holder h[2]();\n\
                     for (genvar n = 0; n < 2; n++) begin : g cpu u(); end\n\
                     bind {prefix}{path} sub s(); endmodule"
                );
                let design = resolve(&source);
                let at = if index == "I" { "[" } else { "MISSING" };
                let column = source.lines().last().unwrap().find(at).unwrap() + 1;
                one_error(&design, &[&format!("t.sv:6:{column}: error:"), expected]);
                assert!(design
                    .instances()
                    .iter()
                    .all(|instance| instance.name != "s"));
                if index == "I" {
                    assert!(matches!(target(&design, "I"), Target::Symbol(_)));
                }
            }
        }
    }
}

#[test]
fn a_bound_checker_name_is_visible_only_in_its_targets() {
    let design = resolve(concat!(
        "checker prop; endchecker\nmodule cpu; endmodule\n",
        "module top; cpu a(), b(); bind a prop s(); initial $display(a.s, b.s); endmodule"
    ));
    one_error(&design, &["`s` is not an instance in `b`", "b.s"]);
    assert!(
        matches!(target(&design, "a.s"), Target::Symbol(id) if matches!(design.symbol(id).kind, SymbolKind::CheckerInstance { .. }))
    );
    let design = resolve(concat!(
        "checker prop; endchecker\nmodule cpu; initial $display(s); endmodule\n",
        "module top; cpu a(), b(); bind a prop s(); endmodule",
    ));
    one_error(&design, &["`s` is not declared in the instance `top.b`"]);
}

#[test]
fn the_instances_a_bind_places_are_in_the_order_of_the_tree() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; sub2 t(); endmodule\n",
        "module sub2; endmodule\n",
        "module wide; if (1) begin : g logic q; end endmodule\n",
        "module top; wide a(); cpu c1(), c2(); if (1) begin : g sub2 aa(); end endmodule\n",
        "bind cpu sub s(a);\n",
        "bind top.c1 sub2 u();\n",
    ));
    clean(&design);
    // Each parent before its children, and the instances of one scope in
    // the order of their names, those a directive places included.
    assert_eq!(
        design
            .instances()
            .iter()
            .enumerate()
            .map(|(id, _)| design.instance_path(id).join("."))
            .collect::<Vec<_>>(),
        vec![
            "", "top", "top.a", "top.c1", "top.c1.s", "top.c1.t", "top.c1.u", "top.c2", "top.c2.s",
            "top.c2.t", "top.aa",
        ]
    );
}

#[test]
fn a_bind_does_not_bind_underneath_another_bind_instantiation() {
    let design = resolve(concat!(
        "module sub; endmodule\nmodule other; endmodule\nmodule cpu; endmodule\n",
        "bind cpu sub s();\nbind sub other x();\n",
        "module top; cpu c(); endmodule\n",
    ));
    one_error(
        &design,
        &[
            "t.sv:5:1: error: a bind statement shall not bind an instantiation underneath the scope of another bind instantiation (§23.11)",
        ],
    );
    assert!(!has_instance(&design, "top.c.s.x"));
    // A directive written in a module that is bound is read where it binds.
    let design = resolve(concat!(
        "module sub; endmodule\nmodule other; endmodule\nmodule cpu; endmodule\n",
        "bind cpu sub s();\nbind cpu other x();\n",
        "module top; cpu c(); endmodule\n",
    ));
    clean(&design);
    // A directive that names, as its target, an instance a directive binds
    // or one underneath it.
    let design = resolve(concat!(
        "module sub; sub2 u(); endmodule\nmodule sub2; endmodule\nmodule other; endmodule\n",
        "module cpu; endmodule\n",
        "module top; cpu c1(); bind c1 sub s(); bind c1.s other x(); bind c1.s.u other y(); endmodule\n",
    ));
    assert_eq!(
        rendered(&design),
        vec![
            "t.sv:5:45: error: a bind statement shall not bind an instantiation underneath the scope of another bind instantiation (§23.11)",
            "t.sv:5:66: error: a bind statement shall not bind an instantiation underneath the scope of another bind instantiation (§23.11)",
        ]
    );
    assert!(has_instance(&design, "top.c1.s"));
    assert!(has_instance(&design, "top.c1.s.u"));
    assert!(!has_instance(&design, "top.c1.s.x"));
    assert!(!has_instance(&design, "top.c1.s.u.y"));
    // A directive written inside an instance a directive binds into, and
    // naming an instance that is not underneath it.
    let design = resolve(concat!(
        "module sub; bind c2 sub2 t(); endmodule\nmodule sub2; endmodule\nmodule cpu; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(); endmodule\n",
    ));
    clean(&design);
    assert!(has_instance(&design, "top.c2.t"));
}

#[test]
fn a_bind_reads_the_parameters_and_the_imports_of_its_target() {
    let design = resolve(concat!(
        "module sub #(parameter W = 1)(input x); endmodule\n",
        "package p; logic V; endpackage\n",
        "module cpu; parameter P = 4; import p::*; logic V; endmodule\n",
        "module top; parameter P = 8; cpu #(.P(2)) c(); endmodule\n",
        "bind cpu sub #(.W(P)) s(V);\n",
    ));
    clean(&design);
    let cpu = body(&design, "cpu");
    let parameter = *design.symbols_of(cpu).get("P").unwrap();
    let logic = *design.symbols_of(cpu).get("V").unwrap();
    assert_eq!(
        read_in_scope(&design, cpu, "P"),
        vec![Some(Target::Symbol(parameter))]
    );
    assert_eq!(
        read_in_scope(&design, cpu, "V"),
        vec![Some(Target::Symbol(logic))]
    );
    let sub = body(&design, "sub");
    let width = *design.symbols_of(sub).get("W").unwrap();
    assert_eq!(
        read_in_scope(&design, cpu, "W"),
        vec![Some(Target::Symbol(width))]
    );
}

#[test]
fn a_hierarchical_name_of_a_bind_is_read_from_the_target() {
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic z; cpu c(); endmodule\n",
        "bind cpu sub s(top.z);\n",
    ));
    clean(&design);
    assert!(matches!(
        read_in(&design, body(&design, "cpu"), "top.z"),
        Some(Target::Symbol(_))
    ));
    let design = resolve(concat!(
        "module sub(input x); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c(); endmodule\n",
        "bind cpu sub s(top.z);\n",
    ));
    assert!(
        rendered(&design).iter().all(|line| line.contains("`z`")),
        "{}",
        design.render()
    );
}

#[test]
fn the_connections_of_a_bind_are_checked_as_any_instantiation() {
    for (connections, expected) in [
        (
            ".y(a)",
            "port `y` is not declared by `sub`",
        ),
        (
            "a, .x(a)",
            "positional and named port connections shall not be mixed in one instantiation of `sub`",
        ),
        (
            "a, a",
            "has no port",
        ),
    ] {
        let design = resolve(&format!(
            "module sub(input x); endmodule\nmodule cpu; logic a; endmodule\n\
             module top; cpu c(); endmodule\nbind cpu sub s({connections});\n"
        ));
        one_error(&design, &[expected]);
    }
    let design = resolve(concat!(
        "module sub #(parameter W = 1)(); endmodule\nmodule cpu; endmodule\n",
        "module top; cpu c(); endmodule\nbind cpu sub #(.Z(1)) s();\n",
    ));
    one_error(&design, &["parameter `Z` is not declared by `sub`"]);
    // As is a directive that names its target instance.
    let design = resolve(concat!(
        "module sub(input x); endmodule\nmodule cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub s(a, a); endmodule\n",
    ));
    one_error(&design, &["ordered connection 2 (`a`) has no port"]);
    let design = resolve(concat!(
        "module sub #(parameter W = 1)(); endmodule\nmodule cpu; endmodule\n",
        "module top; cpu c1(), c2(); bind c1 sub #(.Z(1)) s(); endmodule\n",
    ));
    one_error(&design, &["parameter `Z` is not declared by `sub`"]);
}

#[test]
fn a_checker_is_bound_into_every_instance_of_its_target() {
    let design = resolve(concat!(
        "checker chk(input x); a1: assert #0 (x == 0); endchecker\n",
        "module cpu; logic a; endmodule\n",
        "module top; cpu c1(), c2(); endmodule\n",
        "bind cpu chk k(a);\n",
    ));
    clean(&design);
    let chk = element(&design, "chk");
    assert_eq!(
        declared(&design, element(&design, "cpu"), "k"),
        SymbolKind::CheckerInstance { target: chk }
    );
    assert!(design
        .instances()
        .iter()
        .all(|instance| instance.name != "k"));
    assert_eq!(read_in_scope(&design, body(&design, "cpu"), "a").len(), 1);
}

#[test]
fn a_name_of_a_bound_element_is_read_through_the_instance_it_is_bound_in() {
    let design = resolve(concat!(
        "module sub(input x); wire y = c.a; initial $display(top.q); endmodule\n",
        "module cpu; logic a; endmodule\n",
        "module top; logic q; cpu c(); endmodule\n",
        "bind cpu sub s(a);\n",
    ));
    clean(&design);
    assert!(matches!(target(&design, "top.q"), Target::Symbol(_)));
    assert!(matches!(target(&design, "c.a"), Target::Symbol(_)));
}

// ---- covergroup review findings (§19.5–§19.10)

#[test]
fn an_unnamed_coverpoint_keeps_the_scope_and_the_context_of_its_bins() {
    clean(&resolve(concat!(
        "module top; int a, b;\n",
        "  covergroup cg;\n",
        "    coverpoint a + b { bins evens[] = {[0:7]} with (item % 2 == 0); }\n",
        "  endgroup\n",
        "endmodule\n",
    )));
    clean(&resolve(concat!(
        "module top; int a, b;\n",
        "  covergroup cg;\n",
        "    pa: coverpoint a; pb: coverpoint b;\n",
        "    cross pa, pb { bins low = binsof(pa); }\n",
        "  endgroup\n",
        "endmodule\n",
    )));
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    coverpoint a + 1 { bins lo = {1}; bins lo = {2}; }\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "lo = {2}",
        &["`lo` is already declared in this scope as a bins"],
    );
}

#[test]
fn a_cross_filter_reads_the_crossed_values_by_their_labels() {
    clean(&resolve(concat!(
        "module top; int a, b;\n",
        "  covergroup cg;\n",
        "    pa: coverpoint a; pb: coverpoint b;\n",
        "    X: cross pa, pb {\n",
        "      bins pos = X with (pa > pb);\n",
        "      bins q = binsof(pa) with (pa > pb);\n",
        "    }\n",
        "  endgroup\n",
        "endmodule\n",
    )));
}

#[test]
fn item_in_a_filter_is_the_head_of_a_path() {
    clean(&resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg;\n",
        "    pa: coverpoint a { bins x[] = pa with (item[0] == 1); }\n",
        "  endgroup\n",
        "endmodule\n",
    )));
    clean(&resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg;\n",
        "    \\pa : coverpoint a { bins x[] = \\pa  with (\\item  > 1); }\n",
        "  endgroup\n",
        "endmodule\n",
    )));
}

#[test]
fn an_imported_variable_crossed_is_a_coverpoint_a_hierarchical_name_reaches() {
    for import in ["import p::x;", "import p::*;"] {
        clean(&resolve(&format!(
            concat!(
                "package p; int x; endpackage\n",
                "module top; {} int y;\n",
                "  covergroup cg; py: coverpoint y; X: cross x, py; endgroup\n",
                "  cg c = new();\n",
                "  initial c.x.get_coverage();\n",
                "endmodule\n",
            ),
            import
        )));
    }
}

#[test]
fn a_cross_lists_coverpoints_and_variables_only() {
    error_at(
        concat!(
            "module top; int a, b;\n",
            "  covergroup cg;\n",
            "    pa: coverpoint a; pb: coverpoint b;\n",
            "    ab: cross pa, pb;\n",
            "    bad: cross ab, pb;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        5,
        "ab",
        &["`ab` is a cross of covergroup `cg`"],
    );
    error_at(
        concat!(
            "module top; parameter P = 1; int b;\n",
            "  covergroup cg;\n",
            "    pb: coverpoint b;\n",
            "    bad: cross P, pb;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        4,
        "P",
        &["`P` is a parameter; a cross of covergroup `cg` lists its coverpoints and variables"],
    );
}

#[test]
fn a_member_of_option_is_checked_on_a_hierarchical_path() {
    for (written, member) in [
        ("c.option.unknown_option = 0;", "unknown_option"),
        ("c.pa.option.unknown_option = 0;", "unknown_option"),
        ("cg::type_option.unknown_option = 0;", "unknown_option"),
        ("c.pa.option.name = \"x\";", "name"),
    ] {
        let program = format!(
            concat!(
                "module top; int a;\n",
                "  covergroup cg; pa: coverpoint a; endgroup\n",
                "  cg c = new();\n",
                "  initial begin {} end\n",
                "endmodule\n",
            ),
            written
        );
        error_at(&program, 4, member, &["option"]);
    }
    clean(&resolve(concat!(
        "module top; int a;\n",
        "  covergroup cg; pa: coverpoint a; endgroup\n",
        "  cg c = new();\n",
        "  initial begin\n",
        "    c.option.weight = 1; c.pa.option.auto_bin_max = 2;\n",
        "    cg::type_option.strobe = 1; c.option.name = \"x\";\n",
        "  end\n",
        "endmodule\n",
    )));
}

#[test]
fn the_type_and_the_label_of_a_typed_coverpoint_are_checked() {
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    bit [3:0] coverpoint a;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "bit",
        &["a coverpoint with a data type is named by its label"],
    );
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    bit [BAD:0] pa: coverpoint a;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "BAD",
        &["`BAD` is not declared"],
    );
    error_at(
        concat!(
            "module top; int a;\n",
            "  covergroup cg;\n",
            "    absent_t pa: coverpoint a;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        3,
        "absent_t",
        &["`absent_t` is not declared"],
    );
}

#[test]
fn the_whole_argument_of_binsof_is_checked_and_names_are_canonical() {
    for (argument, shown) in [
        ("pa.lo.missing", "pa.lo.missing"),
        ("pa + nowhere", "pa + nowhere"),
    ] {
        let program = format!(
            concat!(
                "module top; int a, b;\n",
                "  covergroup cg;\n",
                "    pa: coverpoint a {{ bins lo = {{1}}; }} pb: coverpoint b;\n",
                "    X: cross pa, pb {{ bins z = binsof({}); }}\n",
                "  endgroup\n",
                "endmodule\n",
            ),
            argument
        );
        error_at(&program, 4, "(", &[shown]);
    }
    clean(&resolve(concat!(
        "module top; int a, b;\n",
        "  covergroup cg;\n",
        "    pa: coverpoint a { bins lo = {1}; } pb: coverpoint b;\n",
        "    cross \\pa , pb { bins z = binsof(pa.lo); }\n",
        "  endgroup\n",
        "endmodule\n",
    )));
}

#[test]
fn a_comment_inside_the_parentheses_of_binsof_is_white_space() {
    // A comment separates tokens as white space does (§5.3), wherever it
    // falls in the argument.
    for (argument, written, bin) in [
        ("pa /* c */", "pa", false),
        ("/* c */ pa", "pa", false),
        ("pa // c\n", "pa", false),
        ("\\pa /* c */", "\\pa", false),
        ("pa /* c */ . /* c */ lo", "pa /* c */ . /* c */ lo", true),
    ] {
        let design = resolve(&format!(
            concat!(
                "module top; int a, b;\n",
                "  covergroup cg;\n",
                "    pa: coverpoint a {{ bins lo = {{1}}; }} pb: coverpoint b;\n",
                "    X: cross pa, pb {{ bins z = binsof({argument}); }}\n",
                "  endgroup\n",
                "endmodule\n",
            ),
            argument = argument
        ));
        clean(&design);
        let pa = coverage_item(&design, "pa").unwrap();
        let expected = if bin {
            let bins = design.symbol(pa).members.unwrap();
            Target::Member(design.symbols_of(bins)["lo"])
        } else {
            Target::Symbol(pa)
        };
        assert!(
            design
                .references()
                .iter()
                .filter(|reference| reference.node.text() == written)
                .any(|reference| reference.target == Some(expected)),
            "binsof({argument}): {written} does not resolve to {expected:?}"
        );
    }
    // What is not a coverpoint and a bin of one is still refused, comment or no comment.
    for (argument, shown) in [
        ("pa /* c */ + nowhere", "pa /* c */ + nowhere"),
        ("(pa /* c */)", "pa /* c */"),
        ("pa /* c */, pb", "pa /* c */, pb"),
    ] {
        let program = format!(
            concat!(
                "module top; int a, b;\n",
                "  covergroup cg;\n",
                "    pa: coverpoint a {{ bins lo = {{1}}; }} pb: coverpoint b;\n",
                "    X: cross pa, pb {{ bins z = binsof({argument}); }}\n",
                "  endgroup\n",
                "endmodule\n",
            ),
            argument = argument
        );
        error_at(&program, 4, "(", &[shown]);
    }
}

#[test]
fn a_duplicate_coverage_name_is_reported_at_the_second_declaration() {
    error_at(
        concat!(
            "module top; int a, b;\n",
            "  covergroup cg;\n",
            "    X: cross a, b;\n",
            "    X: coverpoint a;\n",
            "  endgroup\n",
            "endmodule\n",
        ),
        4,
        "X",
        &["`X` is already a cross of this covergroup"],
    );
}

// ---- parameterized classes (§8.25, §8.25.1)

#[test]
fn a_member_of_a_value_whose_type_is_a_type_parameter_is_read_in_the_specialization() {
    let design = resolve(concat!(
        "class D; int m; endclass\n",
        "class B #(int K = 1); int q; endclass\n",
        "class F #(type V = D); V z; endclass\n",
        "class C #(type T = int, int W = 1); T x; T y[2]; endclass\n",
        "module top;\n",
        "  C #(.T(D)) a;\n",
        "  C #(D, 2) b;\n",
        "  C #(B #(3)) c;\n",
        "  typedef C #(D) CD_t;\n",
        "  CD_t e;\n",
        "  F f;\n",
        "  initial $display(a.x.m, b.x.m, c.x.q, e.x.m, a.y[0].m, f.z.m);\n",
        "endmodule\n",
    ));
    clean(&design);
    for (path, owner, member) in [
        ("a.x.m", "D", "m"),
        ("b.x.m", "D", "m"),
        ("c.x.q", "B", "q"),
        ("e.x.m", "D", "m"),
        ("a.y[0].m", "D", "m"),
        ("f.z.m", "D", "m"),
    ] {
        let Target::Member(symbol) = target(&design, path) else {
            panic!("{path} must resolve to a member: {}", design.render());
        };
        assert_eq!(design.symbol(symbol).name, member);
        assert_eq!(design.symbol(symbol).scope, body(&design, owner));
    }
}

#[test]
fn a_member_the_specialization_does_not_declare_is_reported_at_the_member() {
    let design = resolve(concat!(
        "class E; int n; endclass\n",
        "class C #(type T = int); T x; endclass\n",
        "module top; C #(.T(E)) a; initial $display(a.x.m); endmodule\n",
    ));
    one_error(
        &design,
        &["`x` is a variable and has no member `m` (a.x.m)"],
    );
    let design = resolve(concat!(
        "class C #(type T = int); T x; endclass\n",
        "module top; C #(int) b; initial $display(b.x.m); endmodule\n",
    ));
    one_error(
        &design,
        &["`x` is a variable and has no member `m` (b.x.m)"],
    );
}

#[test]
fn a_class_parameter_assignment_names_the_parameters_of_the_class() {
    let head = concat!(
        "class C #(type T = int, int W = 1); T x; endclass\n",
        "class K #(localparam int q = 1, type T = int); T x; endclass\n",
    );
    for (declaration, at, expected) in [
        (
            "C #(.X(1)) a;",
            "X(1)",
            "parameter `X` is not declared by `C`",
        ),
        (
            "C #(.T(1)) b;",
            "1)",
            "a type parameter override requires a type",
        ),
        ("C #(.T(Q)) c;", "Q)", "`Q` is a parameter, not a type"),
        (
            "K #(.q(2)) d;",
            "q(2)",
            "local parameter `q` of `K` cannot be overridden",
        ),
    ] {
        let program = format!("{head}module top; parameter Q = 1; {declaration} endmodule\n");
        error_at(&program, 3, at, &[expected]);
    }
    let design = resolve(concat!(
        "class C #(type T = int, int W = 1); T x; endclass\n",
        "module top; parameter Q = 2; C #(.W(Q), .T(int)) a; C #(int, Q) b; C #(C #(int), 1) c;\n",
        "  C #() d; C e; initial $display(a.x, b.x, c.x, d.x, e.x); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_class_with_no_default_specialization_is_not_a_type_by_its_name_alone() {
    let head = concat!(
        "class D #(int p, int q = 1); int r; endclass\n",
        "class E #(int s = 1); int t; endclass\n",
    );
    for (declaration, at) in [
        ("D obj;", "D"),
        ("D #() o2;", "D #()"),
        ("D #(.q(2)) o3;", "D #(.q(2))"),
        ("typedef D D_t;", "D"),
    ] {
        let program =
            format!("{head}module top;\n  {declaration}\n  initial $display(1);\nendmodule\n");
        error_at(
            &program,
            4,
            at,
            &["`D` has no default specialization: parameter `p` has no default value"],
        );
    }
    let design = resolve(concat!(
        "class D #(int p, int q = 1); int r; endclass\n",
        "class E #(int s = 1); int t; endclass\n",
        "module top; D #(2) a; D #(.p(2)) b; E c; E #() d; typedef E E_t; E_t e;\n",
        "  initial $display(a.r, b.r, c.t, d.t, e.t); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_parameterized_class_is_not_named_by_its_bare_name_before_the_scope_operator_outside_it() {
    let class = concat!(
        "class C #(int p = 1, type T = int); int x = C::p; T y;\n",
        "  function int f(); return C::p + C::W; endfunction\n",
        "  localparam int W = 5;\n",
        "  extern function int g();\n",
        "endclass\n",
        "function int C::g(); return C::p; endfunction\n",
    );
    let design = resolve(&format!(
        "{class}module top; int a = C#()::p; int b = C#(3)::p; typedef C C_t; int c = C_t::p; endmodule\n"
    ));
    clean(&design);
    let class_scope = body(&design, "C");
    assert_eq!(
        target(&design, "C#(3)::p"),
        Target::Symbol(design.symbols_of(class_scope)["p"])
    );
    assert_eq!(
        target(&design, "C_t::p"),
        Target::Symbol(design.symbols_of(class_scope)["p"])
    );
    let program = format!("{class}module top; int a = C::p; endmodule\n");
    error_at(
        &program,
        7,
        "C::p",
        &[
            "`C` is a parameterized class; outside the class, `::` needs a specialization, `C#()` or `C#(...)` (C::p)",
        ],
    );
}

// The rule holds wherever the name is written outside the class: after a
// package, after `$unit` or after the class that declares a nested one
// (§8.25.1). A typedef names the default specialization, as it does by a
// first name, and the unadorned name is a type where no `::` follows.
#[test]
fn a_bare_parameterized_class_is_not_a_prefix_of_the_scope_operator_after_a_qualifier() {
    let design = resolve(concat!(
        "package pk;\n",
        "  class C #(int p = 1); int own = C::p; endclass\n",
        "  typedef C C_t;\n",
        "endpackage\n",
        "class Outer #(type T = int);\n",
        "  class Inner #(int q = 2); int own = Inner::q; endclass\n",
        "endclass\n",
        "module top;\n",
        "  int a = pk::C#()::p;\n",
        "  int b = $unit::Outer#()::Inner#()::q;\n",
        "  int c = pk::C_t::p;\n",
        "  pk::C d;\n",
        "endmodule\n",
    ));
    clean(&design);
    let class = |name: &str| {
        let id = design
            .elements()
            .iter()
            .position(|element| element.name == name)
            .unwrap_or_else(|| panic!("no class {name:?}"));
        design.element_by_id(id).scope
    };
    let p = design.symbols_of(class("C"))["p"];
    assert_eq!(target(&design, "pk::C#()::p"), Target::Symbol(p));
    assert_eq!(target(&design, "pk::C_t::p"), Target::Symbol(p));
    let inner = nested_class(&design, class("Outer"), "Inner");
    let q = design.symbols_of(design.element_by_id(inner).scope)["q"];
    assert_eq!(
        target(&design, "$unit::Outer#()::Inner#()::q"),
        Target::Symbol(q)
    );
    for (program, line, at, name) in [
        (
            concat!(
                "package pk; class C #(int p = 1); endclass endpackage\n",
                "module top;\n",
                "  int a = pk::C::p;\n",
                "endmodule\n",
            ),
            3,
            "C::p",
            "C",
        ),
        (
            concat!(
                "class C #(int p = 1); endclass\n",
                "module top;\n",
                "  int a = $unit::C::p;\n",
                "endmodule\n",
            ),
            3,
            "C::p",
            "C",
        ),
        (
            concat!(
                "class Outer; class Inner #(int q = 2); endclass endclass\n",
                "module top;\n",
                "  int a = Outer::Inner::q;\n",
                "endmodule\n",
            ),
            3,
            "Inner::q",
            "Inner",
        ),
        (
            concat!(
                "class Outer #(type T = int); class Inner #(int q = 2); endclass endclass\n",
                "module top;\n",
                "  int a = Outer#()::Inner::q;\n",
                "endmodule\n",
            ),
            3,
            "Inner::q",
            "Inner",
        ),
        (
            concat!(
                "class Outer; class Inner #(int q = 2); endclass\n",
                "  function int f(); return Inner::q; endfunction\n",
                "endclass\n",
                "module top; endmodule\n",
            ),
            2,
            "Inner::q",
            "Inner",
        ),
    ] {
        error_at(
            program,
            line,
            at,
            &[
                format!(
                    "`{name}` is a parameterized class; outside the class, `::` needs a specialization, `{name}#()` or `{name}#(...)`"
                )
                .as_str(),
            ],
        );
    }
}

// A scoped constructor creates the object (§8.8). An ordinary method called
// through a class name needs a compatible implicit receiver (§8.10, §8.23).
#[test]
fn scoped_constructor_creates_its_receiver() {
    let design = resolve(concat!(
        "class B; function new(int n); endfunction endclass\n",
        "class D; endclass\n",
        "module top; B b = B::new(5); D d = D::new(); endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "B::new"),
        Target::Symbol(design.symbols_of(body(&design, "B"))["new"])
    );
    assert_eq!(target(&design, "D::new"), Target::Builtin);
}

// A class that declares no constructor has an implicit one (§8.7), which
// `super.new()` names in the base class of the constructor it is written
// in, as `C::new()` names it after `::`: the implicit constructor of the
// base, a parameterized one included, not a constructor a further
// ancestor declares.
#[test]
fn super_new_names_the_implicit_constructor_of_a_base_that_declares_none() {
    let design = resolve(concat!(
        "class Base; int id; endclass\n",
        "class Derived extends Base;\n",
        "  function new(); super.new(); endfunction\n",
        "endclass\n",
        "class Box #(type T = int); T item; endclass\n",
        "class Packed extends Box#(byte);\n",
        "  function new(); super.new(); endfunction\n",
        "endclass\n",
        "class A; int n; function new(); n = 1; endfunction endclass\n",
        "class Middle extends A; endclass\n",
        "class Leaf extends Middle;\n",
        "  function new(); super.new(); endfunction\n",
        "endclass\n",
        "module top; Derived d = new; Packed p = new; Leaf l = new; endmodule\n",
    ));
    clean(&design);
    for index in 0..3 {
        assert_eq!(
            nth_reference(&design, "super.new", index),
            Some(Target::Builtin),
            "super.new #{index}"
        );
    }
    assert_eq!(nth_reference(&design, "super.new", 3), None);
}

#[test]
fn super_new_resolves_to_the_constructor_the_base_declares() {
    let design = resolve(concat!(
        "class Base; int id; function new(int n); id = n; endfunction endclass\n",
        "class Derived extends Base;\n",
        "  function new(); super.new(3); endfunction\n",
        "endclass\n",
        "module top; Derived d = new; initial $display(d.id); endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "super.new"),
        Target::Symbol(design.symbols_of(body(&design, "Base"))["new"])
    );
}

#[test]
fn a_member_the_base_lacks_is_reported_after_super() {
    error_at(
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base;\n",
            "  function new(); super.new(); endfunction\n",
            "  function int f(); return super.missing; endfunction\n",
            "endclass\n",
            "module top; endmodule\n",
        ),
        4,
        "missing",
        &["`missing` is not declared in class `Base` (super.missing)"],
    );
}

// A `super.new()` call is the first statement executed in a constructor
// (§8.15), after its declarations. A call a statement precedes is reported
// at the call, in the body of the constructor as in a block of it; a
// statement that is neither the call nor a sequential block is executed
// first, so a call within it is reported as well.
#[test]
fn a_super_new_after_a_statement_is_reported_at_the_call() {
    let constructor = |statements: &str| {
        format!(
            concat!(
                "class Base; int id; endclass\n",
                "class D extends Base;\n",
                "  int x;\n",
                "  function new();\n",
                "    int y;\n",
                "{statements}",
                "  endfunction\n",
                "endclass\n",
                "module top; D d = new; endmodule\n",
            ),
            statements = statements,
        )
    };
    let reported = [
        "`super.new()` shall be the first statement executed in the constructor of the class `D`, after its declarations, and a statement is executed before this one (§8.15)",
    ];
    error_at(
        &constructor(concat!("    x = 1;\n", "    super.new();\n",)),
        7,
        "super.new",
        &reported,
    );
    error_at(
        &constructor(concat!(
            "    begin\n",
            "      x = 1;\n",
            "      super.new();\n",
            "    end\n",
        )),
        8,
        "super.new",
        &reported,
    );
    error_at(
        &constructor("    if (x) super.new();\n"),
        6,
        "super.new",
        &reported,
    );
    error_at(
        &constructor(concat!("    x = 1;\n", "    super.new;\n",)),
        7,
        "super.new",
        &reported,
    );
    clean(&resolve(&constructor(concat!(
        "    super.new;\n",
        "    x = y;\n",
    ))));
}

// The first statement of a constructor is the call after its
// declarations, and the first statement of a sequential block that is the
// first statement: each is read, and the call names the constructor of the
// base, an implicit one included.
#[test]
fn a_super_new_after_the_declarations_of_a_constructor_is_read() {
    let design = resolve(concat!(
        "class Base; int id; endclass\n",
        "class D extends Base;\n",
        "  int x;\n",
        "  function new();\n",
        "    int y = 0;\n",
        "    super.new();\n",
        "    x = y;\n",
        "  endfunction\n",
        "endclass\n",
        "class E extends Base;\n",
        "  int x;\n",
        "  function new();\n",
        "    begin\n",
        "      super.new();\n",
        "      x = 1;\n",
        "    end\n",
        "  endfunction\n",
        "endclass\n",
        "module top; D d = new; E e = new; endmodule\n",
    ));
    clean(&design);
    for index in 0..2 {
        assert_eq!(
            nth_reference(&design, "super.new", index),
            Some(Target::Builtin),
            "super.new #{index}"
        );
    }
    assert_eq!(nth_reference(&design, "super.new", 2), None);
}

// A constructor whose body is declared outside its class (§8.24) is read
// the same way: a call a statement precedes is reported at the call, and
// one after the declarations is not.
#[test]
fn a_super_new_after_a_statement_in_a_constructor_outside_its_class_is_reported() {
    let outside = |statements: &str| {
        format!(
            concat!(
                "class Base; int id; endclass\n",
                "class D extends Base;\n",
                "  int x;\n",
                "  extern function new();\n",
                "endclass\n",
                "function D::new();\n",
                "{statements}",
                "endfunction\n",
                "module top; D d = new; endmodule\n",
            ),
            statements = statements,
        )
    };
    error_at(
        &outside(concat!("  x = 1;\n", "  super.new();\n",)),
        8,
        "super.new",
        &[
            "`super.new()` shall be the first statement executed in the constructor of the class `D`, after its declarations, and a statement is executed before this one (§8.15)",
        ],
    );
    clean(&resolve(&outside(concat!(
        "  int y;\n",
        "  super.new();\n",
        "  x = y;\n",
    ))));
}

// A `super.new()` call is the call of the constructor of the base class,
// which is the first statement executed in a constructor (§8.15). A method
// that is not a constructor has no first statement of a constructor for the
// call to be, so every call in it is reported at the call: with an
// argument list and without one, first in the method as after a statement,
// within a block and under a condition, in a function as in a task. The
// constructor of the same class is read as before.
#[test]
fn a_super_new_in_a_method_that_is_not_a_constructor_is_reported_at_the_call() {
    const IN_F: &str = "`super.new()` shall be the first statement executed in a constructor of the class `D`, and `f` is not a constructor (§8.15)";
    const IN_T: &str = "`super.new()` shall be the first statement executed in a constructor of the class `D`, and `t` is not a constructor (§8.15)";
    let method = |header: &str, footer: &str, statements: &str| {
        format!(
            concat!(
                "class Base; int id; endclass\n",
                "class D extends Base;\n",
                "  int x;\n",
                "  {header};\n",
                "{statements}",
                "  {footer}\n",
                "endclass\n",
                "module top; D d = new; endmodule\n",
            ),
            header = header,
            footer = footer,
            statements = statements,
        )
    };
    let f = |statements: &str| method("function void f()", "endfunction", statements);
    let t = |statements: &str| method("task t()", "endtask", statements);
    error_at(
        &f(concat!("    x = 1;\n", "    super.new();\n")),
        6,
        "super.new",
        &[IN_F],
    );
    error_at(
        &f(concat!("    x = 1;\n", "    super.new;\n")),
        6,
        "super.new",
        &[IN_F],
    );
    error_at(&f("    super.new();\n"), 5, "super.new", &[IN_F]);
    error_at(&f("    super.new;\n"), 5, "super.new", &[IN_F]);
    error_at(
        &f(concat!(
            "    begin\n",
            "      x = 1;\n",
            "      super.new();\n",
            "    end\n",
        )),
        7,
        "super.new",
        &[IN_F],
    );
    error_at(&f("    if (x) super.new();\n"), 5, "super.new", &[IN_F]);
    error_at(
        &t(concat!("    x = 1;\n", "    super.new();\n")),
        6,
        "super.new",
        &[IN_T],
    );
    error_at(&t("    super.new();\n"), 5, "super.new", &[IN_T]);
}

// A method whose body is declared outside its class (§8.24) is read the
// same way: a `super.new()` call in it is reported at the call, in the
// body outside the class, in a function as in a task.
#[test]
fn a_super_new_in_a_method_outside_its_class_that_is_not_a_constructor_is_reported() {
    let outside = |prototype: &str, body: &str, footer: &str, statements: &str| {
        format!(
            concat!(
                "class Base; int id; endclass\n",
                "class D extends Base;\n",
                "  int x;\n",
                "  {prototype};\n",
                "endclass\n",
                "{body};\n",
                "{statements}",
                "{footer}\n",
                "module top; D d = new; endmodule\n",
            ),
            prototype = prototype,
            body = body,
            footer = footer,
            statements = statements,
        )
    };
    let f = |statements: &str| {
        outside(
            "extern function void f()",
            "function void D::f()",
            "endfunction",
            statements,
        )
    };
    let t = |statements: &str| outside("extern task t()", "task D::t()", "endtask", statements);
    error_at(
        &f(concat!("  x = 1;\n", "  super.new();\n")),
        8,
        "super.new",
        &["`super.new()` shall be the first statement executed in a constructor of the class `D`, and `f` is not a constructor (§8.15)"],
    );
    error_at(
        &f(concat!("  x = 1;\n", "  super.new;\n")),
        8,
        "super.new",
        &["`super.new()` shall be the first statement executed in a constructor of the class `D`, and `f` is not a constructor (§8.15)"],
    );
    error_at(
        &t(concat!("  x = 1;\n", "  super.new();\n")),
        8,
        "super.new",
        &["`super.new()` shall be the first statement executed in a constructor of the class `D`, and `t` is not a constructor (§8.15)"],
    );
}

// A constructor and a method of the same class: the call first in the
// constructor is read, and the call first in the method is reported at
// that call alone.
#[test]
fn a_super_new_in_a_method_is_reported_and_one_in_the_constructor_is_not() {
    error_at(
        concat!(
            "class Base; int id; endclass\n",
            "class D extends Base;\n",
            "  int x;\n",
            "  function new();\n",
            "    super.new();\n",
            "    x = 1;\n",
            "  endfunction\n",
            "  function void f();\n",
            "    super.new();\n",
            "  endfunction\n",
            "endclass\n",
            "module top; D d = new; endmodule\n",
        ),
        9,
        "super.new",
        &["`super.new()` shall be the first statement executed in a constructor of the class `D`, and `f` is not a constructor (§8.15)"],
    );
}

#[test]
fn scoped_outer_method_needs_an_outer_object() {
    let program = |qualifier: &str| {
        format!(
            "class Outer;
  {qualifier}function int f(); return 1; endfunction
  class Inner;
    function int g(); return Outer::f(); endfunction
  endclass
endclass
module top; Outer::Inner i = new; initial $display(i.g()); endmodule
"
        )
    };
    error_at(
        &program(""),
        4,
        "f()",
        &["`f` is a method of the class `Outer` that is not static"],
    );
    clean(&resolve(&program("static ")));
}

#[test]
fn scoped_instance_method_requires_the_receivers_specialization() {
    let program = |qualifier: &str, objects: &str| {
        format!(
            "class C #(int N = 1);
  function int f(); return N; endfunction
  function int g(); return {qualifier}::f(); endfunction
endclass
module top; {objects} initial $display(c.g()); endmodule
"
        )
    };
    let other = ["different specialization of class `C`"];
    for qualifier in ["C#(3)", "C#(.N(3))", "C#()", "C#(N + 1)"] {
        error_at(&program(qualifier, "C#(2) c = new;"), 3, "f()", &other);
    }
    clean(&resolve(&program("C#(3)", "C#(3) c = new;")));
    // A scope prefix can use the specialization without declaring a handle.
    let only_constructor = "class C #(int N = 1);
  function int f(); return N; endfunction
  function int g(); return C#(3)::f(); endfunction
endclass
module top; initial void'(C#(2)::new()); endmodule";
    error_at(only_constructor, 3, "f()", &other);
    error_at(
        &program("C#(3)", "localparam int M = 2; C#(M) c = new;"),
        3,
        "f()",
        &other,
    );
    clean(&resolve(&program("C#()", "C c = new;")));
    clean(&resolve(&program("C#(N)", "C#(2) c = new; C#(3) d = new;")));
    error_at(
        &program("C#(3)", "C#(3) c = new; C#(2) d = new;"),
        3,
        "f()",
        &other,
    );
    clean(&resolve(&program("C#(N + 0)", "C#(2) c = new;")));
    let typed = |qualifier: &str| {
        format!(
            "class G #(type T = int); typedef G#(T) Self_t;
  function int f(); return 1; endfunction
  function int g(); return {qualifier}::f(); endfunction
endclass
module top; G#(bit) c = new; initial $display(c.g()); endmodule"
        )
    };
    clean(&resolve(&typed("G#(T)")));
    clean(&resolve(&typed("Self_t")));
    error_at(
        &typed("G#(int)"),
        3,
        "f()",
        &["different specialization of class `G`"],
    );
    let derived = |qualifier: &str| {
        format!(
            "class B #(int N = 1); function int f(); return N; endfunction endclass
class D extends B#(2);
  function int g(); return {qualifier}::f(); endfunction
endclass
module top; D d = new; initial $display(d.g()); endmodule"
        )
    };
    clean(&resolve(&derived("B#(2)")));
    error_at(
        &derived("B#(3)"),
        3,
        "f()",
        &["different specialization of class `B`"],
    );
}

#[test]
fn scoped_inherited_method_uses_the_derived_qualifiers_arguments() {
    let typed = |argument: &str| {
        format!(
            "class B #(type T = int); function int f(); return 1; endfunction endclass
class D #(type U = int) extends B#(U);
  function int g(); return D#({argument})::f(); endfunction
endclass
module top; D#(bit) d = new; initial $display(d.g()); endmodule"
        )
    };
    clean(&resolve(&typed("U")));
    clean(&resolve(&typed("bit")));
    error_at(
        &typed("int"),
        3,
        "f()",
        &["different specialization of class `B`"],
    );

    let valued = |argument: &str| {
        format!(
            "class B #(int N = 1); function int f(); return N; endfunction endclass
class D #(int M = 1) extends B#(M);
  function int g(); return D#({argument})::f(); endfunction
endclass
module top; D#(2) d = new; initial $display(d.g()); endmodule"
        )
    };
    clean(&resolve(&valued("M")));
    clean(&resolve(&valued("2")));
    error_at(
        &valued("1"),
        3,
        "f()",
        &["different specialization of class `B`"],
    );
}

#[test]
fn scoped_nested_method_uses_the_enclosing_specialization() {
    let program = |requested: &str, outer: i32| {
        format!(
            "class Outer #(int N = 1);
  class Inner;
    function int f(); return N; endfunction
    function int g(); return Outer#({requested})::Inner::f(); endfunction
  endclass
endclass
module top; Outer#({outer})::Inner c = new; initial $display(c.g()); endmodule"
        )
    };
    clean(&resolve(&program("3", 3)));
    clean(&resolve(&program("N", 2)));
    clean(&resolve(&program("", 1)));
    for requested in ["3", ""] {
        error_at(
            &program(requested, 2),
            4,
            "f()",
            &["different specialization of class `Inner`"],
        );
    }
}

#[test]
fn scoped_method_compares_type_aliases_and_named_enums() {
    let program = |actual: &str, requested: &str| {
        format!(
            "typedef int my_t;
typedef my_t alias_t;
typedef enum {{ A, B }} first_t;
typedef enum {{ X, Y }} second_t;
typedef first_t same_t;
class C #(type T = int);
  function int f(); return 1; endfunction
  function int g(); return C#({requested})::f(); endfunction
endclass
module top; C#({actual}) c = new; initial $display(c.g()); endmodule"
        )
    };
    for (actual, requested) in [("int", "alias_t"), ("my_t", "int"), ("first_t", "same_t")] {
        clean(&resolve(&program(actual, requested)));
    }
    for (actual, requested) in [("bit", "my_t"), ("alias_t", "bit"), ("first_t", "second_t")] {
        error_at(
            &program(actual, requested),
            8,
            "f()",
            &["different specialization of class `C`"],
        );
    }
}

#[test]
fn scoped_method_evaluates_packed_type_arguments_in_their_own_scope() {
    let program = |upper: i32| {
        format!(
            "class C #(int N = 2, type T = bit);
  function int f(); return 1; endfunction
  function int g(); return C#(N, bit [N-1:0])::f(); endfunction
endclass
module top; localparam int N = {upper}; C#(2, bit [N:0]) c = new;
  initial $display(c.g());
endmodule"
        )
    };
    clean(&resolve(&program(1)));
    error_at(
        &program(2),
        3,
        "f()",
        &["different specialization of class `C`"],
    );
}

#[test]
fn scoped_instance_method_needs_an_object_in_a_property_initializer() {
    let program = |method: &str, property: &str| {
        format!(
            "class C;
  {method}function int f(); return 1; endfunction
  {property}int x = C::f();
endclass
module top; C c = new; endmodule"
        )
    };
    clean(&resolve(&program("", "")));
    clean(&resolve(&program("static ", "static ")));
    error_at(
        &program("", "static "),
        3,
        "f()",
        &["`f` is a method of the class `C` that is not static"],
    );
}

// Outside the class, `::` after the name of a class reaches a class
// parameter, a typedef, a nested class and a static property, function or
// task (§8.7, §8.10). A property or a method that is not static belongs to
// an object, so `D::x`, `D::f` and `D::t` are reported at the member,
// through a typedef, a derived class and a qualifier as directly. The body
// of a method declared outside the class is read in the class (§8.24), so
// `F::x` there is not reported.
#[test]
fn a_member_that_is_not_static_is_not_reached_after_the_scope_operator_outside_the_class() {
    let classes = concat!(
        "package pk;\n",
        "  class D #(int p = 1);\n",
        "    static int s = 1;\n",
        "    int x = 2;\n",
        "    static function int g(); return 3; endfunction\n",
        "    function int f(); return 4; endfunction\n",
        "    task t(); $display(\"t\"); endtask\n",
        "    static task u(); $display(\"u\"); endtask\n",
        "    typedef int T;\n",
        "    class N; endclass\n",
        "    function int own(); return D::s + D::g() + D::f(); endfunction\n",
        "  endclass\n",
        "endpackage\n",
        "class E extends pk::D; endclass\n",
        "class Outer;\n",
        "  class Inner; function int f(); return 5; endfunction endclass\n",
        "endclass\n",
        "class F; int x; static int s = 6; extern function int f(); endclass\n",
        "function int F::f(); return F::x; endfunction\n",
        "class H; extern static function int g(); endclass\n",
        "function int H::g(); return 7; endfunction\n",
    );
    let design = resolve(&format!(
        "{classes}module top;\n  typedef pk::D#(2) D_t;\n  int a = pk::D#()::s + pk::D#()::p + D_t::s;\n  int b = E::s + E::p;\n  int c = pk::D#()::g() + D_t::g() + E::g();\n  int d = F::s;\n  int e = H::g();\n  initial pk::D#()::u();\n  pk::D#()::T v;\n  pk::D#()::N n;\n  $display(a, b, c, d, e, v, n);\nendmodule\n"
    ));
    clean(&design);
    let class = |name: &str| {
        let id = design
            .elements()
            .iter()
            .position(|element| element.name == name)
            .unwrap_or_else(|| panic!("no class {name:?}"));
        design.element_by_id(id).scope
    };
    let d = class("D");
    assert_eq!(
        target(&design, "D::s"),
        Target::Symbol(design.symbols_of(d)["s"])
    );
    assert_eq!(
        target(&design, "pk::D#()::p"),
        Target::Symbol(design.symbols_of(d)["p"])
    );
    assert_eq!(
        target(&design, "D_t::s"),
        Target::Symbol(design.symbols_of(d)["s"])
    );
    assert_eq!(
        target(&design, "E::p"),
        Target::Symbol(design.symbols_of(d)["p"])
    );
    let line = classes.lines().count() + 3;
    let message = |member: &str, what: &str, owner: &str, how: &str, text: &str| {
        format!(
            "`{member}` is a {what} of the class `{owner}` that is not static, so it is {how} through an object, not after `::` outside the class ({text})"
        )
    };
    for (statement, at, path, member, what, owner, how) in [
        (
            "int v = pk::D#()::x;",
            "x;",
            "pk::D#()::x",
            "x",
            "property",
            "D",
            "read",
        ),
        (
            "int v = D_t::x;",
            "x;",
            "D_t::x",
            "x",
            "property",
            "D",
            "read",
        ),
        ("int v = E::x;", "x;", "E::x", "x", "property", "D", "read"),
        (
            "int v = pk::D#()::f();",
            "f();",
            "pk::D#()::f",
            "f",
            "method",
            "D",
            "called",
        ),
        (
            "int v = D_t::f() + 1;",
            "f()",
            "D_t::f",
            "f",
            "method",
            "D",
            "called",
        ),
        (
            "int v = E::f() + 1;",
            "f()",
            "E::f",
            "f",
            "method",
            "D",
            "called",
        ),
        (
            "initial pk::D#()::t();",
            "t();",
            "pk::D#()::t",
            "t",
            "method",
            "D",
            "called",
        ),
        (
            "int v = Outer::Inner::f();",
            "f();",
            "Outer::Inner::f",
            "f",
            "method",
            "Inner",
            "called",
        ),
    ] {
        error_at(
            &format!("{classes}module top;\n  typedef pk::D#(2) D_t;\n  {statement}\nendmodule\n"),
            line,
            at,
            &[message(member, what, owner, how, path).as_str()],
        );
    }
    // A class does not hold an object of the class it declares either.
    error_at(
        concat!(
            "class Outer; class Inner; function int f(); return 2; endfunction endclass\n",
            "  function int g(); return Inner::f(); endfunction\n",
            "endclass\n",
            "module top; endmodule\n",
        ),
        2,
        "f()",
        &[message("f", "method", "Inner", "called", "Inner::f").as_str()],
    );
}

// A member declared `local` is available only to methods of the class that
// declares it, and one declared `protected` also to a class derived from it
// (§8.18). After `::`, through a handle, after `this` or `super` and by
// name, `B::s` is read in `B` alone, and `B::t` in `B` and in `D` for
// `D extends B`. A name is read in the class it is written in, a nested
// class of that class included, and in the body of a method of it declared
// outside the class (§8.24). A constructor is a member too.
#[test]
fn a_local_member_is_read_in_its_class_alone_and_a_protected_member_also_in_a_derived_class() {
    let base = concat!(
        "class B;\n",
        "  local static int s = 1;\n",
        "  protected static int t = s + B::s + 2;\n",
        "  local int x = 3;\n",
        "  protected int y = 4;\n",
        "  local static function int f(); return 5; endfunction\n",
        "  protected static function int g(); return 6; endfunction\n",
        "  extern function int outside();\n",
        "  function int own();\n",
        "    B b = new;\n",
        "    return s + t + x + y + B::s + B::t + B::f() + B::g() + f() + g() + this.x + b.x + b.y;\n",
        "  endfunction\n",
        "  class N;\n",
        "    local static int n = B::s + s + B::t;\n",
        "    class M; int m = B::s; endclass\n",
        "  endclass\n",
        "endclass\n",
        "function int B::outside(); return B::s + B::t + s + t; endfunction\n",
    );
    let classes = format!(
        "{base}\
         class D extends B;\n  \
           function int own();\n    \
             B b = new;\n    \
             return t + y + B::t + D::t + B::g() + D::g() + g() + this.y + super.y + b.y + b.g();\n  \
           endfunction\n  \
           class N; int q = t + B::t + D::t + B::g(); endclass\n\
         endclass\n\
         package pk; class P; local static int s = 1; int u = P::s + s; endclass endpackage\n\
         class C #(int p = 1); local static int s = 1; int u = C::s + s; endclass\n\
         class E; protected function new(); endfunction endclass\n\
         class F extends E; function new(); E e = E::new(); endfunction endclass\n"
    );
    let design = resolve(&format!(
        "{classes}module top;\n  B b = new;\n  D d = new;\n  initial $display(b.own(), d.own());\nendmodule\n"
    ));
    clean(&design);
    let class = |name: &str| {
        let id = design
            .elements()
            .iter()
            .position(|element| element.name == name)
            .unwrap_or_else(|| panic!("no class {name:?}"));
        design.element_by_id(id).scope
    };
    let b = class("B");
    assert_eq!(
        target(&design, "B::s"),
        Target::Symbol(design.symbols_of(b)["s"])
    );
    assert_eq!(
        target(&design, "B::t"),
        Target::Symbol(design.symbols_of(b)["t"])
    );
    assert_eq!(
        target(&design, "b.y"),
        Target::Member(design.symbols_of(b)["y"])
    );
    target(&design, "super.y");
    let hidden = |member: &str, qualifier: &str, owner: &str, written: &str, text: &str| {
        let allowed = if qualifier == "local" {
            "in that class alone"
        } else {
            "in that class and in a class derived from it"
        };
        format!(
            "`{member}` is `{qualifier}` in the class `{owner}`, so it is read {allowed}, and this name is written in {written} ({text})"
        )
    };
    let top = classes.lines().count() + 2;
    for (statement, at, path, member, qualifier, owner) in [
        ("int v = B::s;", "s;", "B::s", "s", "local", "B"),
        ("int v = B::t;", "t;", "B::t", "t", "protected", "B"),
        ("int v = B::f();", "f();", "B::f", "f", "local", "B"),
        ("int v = B::g();", "g();", "B::g", "g", "protected", "B"),
        ("int v = B::N::n;", "n;", "B::N::n", "n", "local", "N"),
        ("B b = new; int v = b.x;", "x;", "b.x", "x", "local", "B"),
        (
            "B b = new; int v = b.y;",
            "y;",
            "b.y",
            "y",
            "protected",
            "B",
        ),
        (
            "B b = new; int v = b.f();",
            "f();",
            "b.f",
            "f",
            "local",
            "B",
        ),
        (
            "B b = new; int v = b.g();",
            "g();",
            "b.g",
            "g",
            "protected",
            "B",
        ),
        (
            "typedef B T; int v = T::s;",
            "s;",
            "T::s",
            "s",
            "local",
            "B",
        ),
        ("int v = pk::P::s;", "s;", "pk::P::s", "s", "local", "P"),
        ("int v = C#(2)::s;", "s;", "C#(2)::s", "s", "local", "C"),
        (
            "class U; function int f(); return B::s; endfunction endclass",
            "s;",
            "B::s",
            "s",
            "local",
            "B",
        ),
        (
            "class U; function int f(); B b = new; return b.t; endfunction endclass",
            "t;",
            "b.t",
            "t",
            "protected",
            "B",
        ),
    ] {
        let written = if statement.starts_with("class U") {
            "the class `U`"
        } else {
            "module `top`"
        };
        error_at(
            &format!("{classes}module top;\n  {statement}\nendmodule\n"),
            top,
            at,
            &[hidden(member, qualifier, owner, written, path).as_str()],
        );
    }
    // A class derived from the declaring one reads a `protected` member and
    // does not read a `local` one, whichever name it reaches it by.
    let line = classes.lines().count() + 3;
    for (body, at, path, member) in [
        ("return s;", "s;", "s", "s"),
        ("return B::s;", "s;", "B::s", "s"),
        ("return G::s;", "s;", "G::s", "s"),
        ("return f();", "f();", "f", "f"),
        ("return B::f();", "f();", "B::f", "f"),
        ("return super.x;", "x;", "super.x", "x"),
        ("B b = new; return b.x;", "x;", "b.x", "x"),
        ("B b = new; return b.f();", "f();", "b.f", "f"),
    ] {
        error_at(
            &format!(
                "{classes}class G extends B;\n  function int read();\n    {body}\n  endfunction\nendclass\nmodule top; endmodule\n"
            ),
            line,
            at,
            &[hidden(member, "local", "B", "the class `G`", path).as_str()],
        );
    }
    for (program, line, at, member, qualifier, owner, written, path) in [
        (
            concat!(
                "class B; class N; local static int n = 7; endclass\n",
                "  function int f(); return N::n; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            2,
            "n;",
            "n",
            "local",
            "N",
            "the class `B`",
            "N::n",
        ),
        (
            concat!(
                "class B; local static int s = 1; endclass\n",
                "class U; class N; function int f(); return B::s; endfunction endclass endclass\n",
                "module top; endmodule\n",
            ),
            2,
            "s;",
            "s",
            "local",
            "B",
            "the class `N`",
            "B::s",
        ),
        (
            concat!(
                "class B; local static int s = 1; endclass\n",
                "class D extends B; endclass\n",
                "class E extends D;\n",
                "  function int f(); return s; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            4,
            "s;",
            "s",
            "local",
            "B",
            "the class `E`",
            "s",
        ),
        (
            concat!(
                "class B; local static int s = 1; endclass\n",
                "int v = B::s;\n",
                "module top; endmodule\n",
            ),
            2,
            "s;",
            "s",
            "local",
            "B",
            "the compilation unit",
            "B::s",
        ),
        (
            concat!(
                "class B; local static int s = 1; endclass\n",
                "class U; typedef B T; int v = T::s; endclass\n",
                "module top; endmodule\n",
            ),
            2,
            "s;",
            "s",
            "local",
            "B",
            "the class `U`",
            "T::s",
        ),
        (
            concat!(
                "class C; local function new(); endfunction endclass\n",
                "module top; C c = C::new(); endmodule\n",
            ),
            2,
            "new();",
            "new",
            "local",
            "C",
            "module `top`",
            "C::new",
        ),
        (
            concat!(
                "class C; protected function new(); endfunction endclass\n",
                "module top; C c = C::new(); endmodule\n",
            ),
            2,
            "new();",
            "new",
            "protected",
            "C",
            "module `top`",
            "C::new",
        ),
        (
            concat!(
                "class C; local function new(); endfunction endclass\n",
                "class D extends C;\n",
                "  function new();\n",
                "    C c = C::new();\n",
                "  endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            4,
            "new();",
            "new",
            "local",
            "C",
            "the class `D`",
            "C::new",
        ),
    ] {
        error_at(
            program,
            line,
            at,
            &[hidden(member, qualifier, owner, written, path).as_str()],
        );
    }
    // The class that declares a constructor reads it.
    clean(&resolve(concat!(
        "class C; local function new(); endfunction\n",
        "  function C make(); C c = C::new(); return c; endfunction\n",
        "endclass\nmodule top; initial $display(1); endmodule\n",
    )));
}

#[test]
fn a_constructor_declared_local_or_protected_is_called_only_where_its_class_reads_it() {
    let hidden = |qualifier: &str, owner: &str, written: &str, text: &str| {
        let allowed = if qualifier == "local" {
            "in that class alone"
        } else {
            "in that class and in a class derived from it"
        };
        format!(
            "`new` is `{qualifier}` in the class `{owner}`, so it is called {allowed}, and this `new` is written in {written} ({text})"
        )
    };
    let local = "class C; local function new(); endfunction endclass\n";
    let protected = "class C; protected function new(int a); endfunction endclass\n";
    for (program, line, at, message) in [
        // The declaration a `new` initializes names the class (§8.7).
        (
            format!("{local}module top; C c = new; endmodule\n"),
            2,
            "new;",
            hidden("local", "C", "module `top`", "c = new"),
        ),
        (
            format!("{protected}module top; initial begin C c; c = new(1); end endmodule\n"),
            2,
            "new(1);",
            hidden("protected", "C", "module `top`", "c = new(1)"),
        ),
        // Through a typedef, a handle's member and an element of an array.
        (
            format!("{local}typedef C T;\nmodule top; T t = new; endmodule\n"),
            3,
            "new;",
            hidden("local", "C", "module `top`", "t = new"),
        ),
        (
            concat!(
                "class C; local function new(); endfunction endclass\n",
                "class H; C h; endclass\n",
                "module top; initial begin H hh = new; hh.h = new; end endmodule\n",
            )
            .to_owned(),
            3,
            "new; end endmodule",
            hidden("local", "C", "module `top`", "hh.h = new"),
        ),
        (
            format!("{local}module top; C c[2]; initial c[0] = new; endmodule\n"),
            2,
            "new;",
            hidden("local", "C", "module `top`", "c[0] = new"),
        ),
        // Where the `new` is written: another class, a task, the compilation unit.
        (
            concat!(
                "class C; local function new(); endfunction endclass\n",
                "class D; C c; function void f(); c = new; endfunction endclass\n",
                "module top; endmodule\n",
            )
            .to_owned(),
            2,
            "new;",
            hidden("local", "C", "the class `D`", "c = new"),
        ),
        (
            format!("{local}module top; task t(C c); c = new; endtask endmodule\n"),
            2,
            "new;",
            hidden("local", "C", "module `top`", "c = new"),
        ),
        (
            format!("{local}typedef C T;\nC g = new;\n"),
            3,
            "new;",
            hidden("local", "C", "the compilation unit", "g = new"),
        ),
        // A constructor declared outside its class keeps its qualifier (§8.24).
        (
            concat!(
                "class C; extern local function new(); endclass\n",
                "function C::new(); endfunction\n",
                "module top; C c = new; endmodule\n",
            )
            .to_owned(),
            3,
            "new;",
            hidden("local", "C", "module `top`", "c = new"),
        ),
        // A `protected` constructor is called in the class alone when no
        // class derived from it is where the `new` is written.
        (
            format!("{protected}module top; C c = new(1); endmodule\n"),
            2,
            "new(1);",
            hidden("protected", "C", "module `top`", "c = new(1)"),
        ),
    ] {
        error_at(&program, line, at, &[&message]);
    }
    // The class that declares the constructor, and a class derived from a
    // `protected` one, call it.
    clean(&resolve(concat!(
        "class C; local function new(); endfunction\n",
        "  static function C make(); C c = new; return c; endfunction\n",
        "endclass\nmodule top; C c = C::make(); endmodule\n",
    )));
    clean(&resolve(concat!(
        "class C; protected function new(); endfunction endclass\n",
        "class D extends C; function D make(); D d = new; return d; endfunction endclass\n",
        "module top; endmodule\n",
    )));
    // A constructor anyone can call, and a class that declares none.
    clean(&resolve(
        "class C; function new(); endfunction endclass\nmodule top; C c = new; endmodule\n",
    ));
    clean(&resolve(
        "class C; endclass\nmodule top; C c = new; endmodule\n",
    ));
    // A derived class whose own constructor is implicit is not the base's.
    clean(&resolve(concat!(
        "class C; protected function new(); endfunction endclass\n",
        "class D extends C; endclass\n",
        "module top; initial begin D d = new; end endmodule\n",
    )));
    // `new[3]` allocates an array; no constructor is called.
    clean(&resolve(
        "module top; initial begin int a[] = new[3]; int b[] = new[3](7); end endmodule\n",
    ));
    // A shallow copy calls no constructor (§8.12), in either context.
    for class in [local, protected] {
        clean(&resolve(&format!(
            "{class}module top; C a; C b = new a; endmodule\n"
        )));
        clean(&resolve(&format!(
            "{class}module top; C a, b; initial b = new a; endmodule\n"
        )));
    }
    // A factory can return the handle of an object it constructed in its class.
    clean(&resolve(concat!(
        "class C; local function new(); endfunction\n",
        "  static function C gen(); C c = new; return c; endfunction endclass\n",
        "module top; initial begin C c; c = C::gen(); end endmodule\n",
    )));
}

#[test]
fn a_constructor_is_read_in_the_specialization_a_handle_gives_its_member() {
    let box_ = "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\n";
    // The member's type is what the handle's specialization gives `T`.
    clean(&resolve(&format!(
        "{box_}class Box #(type T=Hidden); T item; endclass\nmodule top;\n  Box#(Public) box = new;\n  initial box.item = new;\nendmodule\n"
    )));
    error_at(
        &format!(
            "{box_}class Box #(type T=int); T item; endclass\nmodule top;\n  Box#(Hidden) box = new;\n  initial box.item = new;\nendmodule\n"
        ),
        6,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // A protected constructor is held for the specialization its reader
    // extends and no other (§8.18, §8.25).
    let derived = |arg| {
        format!(
            "class B #(int P=0);\n  protected function new(); endfunction\nendclass\nclass D extends B#(1);\n  static function void f();\n    B#({arg}) b = new;\n  endfunction\nendclass\nmodule top; initial D::f(); endmodule\n"
        )
    };
    clean(&resolve(&derived(1)));
    error_at(
        &derived(2),
        6,
        "new;",
        &[
            "`new` is `protected` in the class `B`",
            "different specialization",
        ],
    );
}

/// A `new` written in a generic class constructs the class each
/// specialization of it that the design uses gives the type parameter
/// (IEEE 1800 §8.7, §8.18, §8.25). The default decides nothing it is not
/// used for, a specialization whose class may be constructed does not hide
/// one whose may not, and a class no specialization of which is used is not
/// read.
#[test]
fn a_new_in_a_generic_class_is_read_in_each_specialization_the_design_uses() {
    let classes =
        "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\n";
    let class = |default: &str, top: &str| {
        format!("{classes}class Box #(type T={default});\n  T item = new;\nendclass\nmodule top; {top} endmodule\n")
    };
    // The default cannot be constructed; the specialization used can.
    clean(&resolve(&class(
        "Hidden",
        "Box#(Public) b = new; initial $display(b.item);",
    )));
    // A public default; the specialization used cannot.
    error_at(
        &class("Public", "Box#(Hidden) b = new; initial $display(b.item);"),
        4,
        "new;",
        &[
            "`new` is `local` in the class `Hidden`, so it is called in that class alone",
            "this `new` is written in the class `Box` (item = new)",
        ],
    );
    // A `protected` constructor is called in a class that does not derive
    // from its class nowhere else.
    let protected = classes.replace("local function new", "protected function new");
    error_at(
        &format!("{protected}class Box #(type T=Public);\n  T item = new;\nendclass\nmodule top; Box#(Hidden) b = new; endmodule\n"),
        4,
        "new;",
        &["`new` is `protected` in the class `Hidden`, so it is called in that class and in a class derived from it"],
    );
    // The default specialization, used by the name of the class, is read.
    error_at(
        &class("Hidden", "Box b = new;"),
        4,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // Several specializations, each legal.
    let others = format!("{classes}class Other; function new(); endfunction endclass\n");
    clean(&resolve(&format!(
        "{others}class Box #(type T=Hidden);\n  T item = new;\nendclass\nmodule top; Box#(Public) a = new; Box#(Other) b = new; endmodule\n"
    )));
    // A specialization whose class may be constructed does not hide one
    // whose may not.
    error_at(
        &class("Public", "Box#(Public) a = new; Box#(Hidden) b = new;"),
        4,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // Each class that may not be constructed from there is named.
    let two = "class A; local function new(); endfunction endclass\nclass B; protected function new(); endfunction endclass\nclass Box #(type T=A);\n  T item = new;\nendclass\nmodule top; Box#(B) b = new; Box#(A) c = new; endmodule\n";
    let design = resolve(two);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 2, "{}", design.render());
    for fragment in [
        "t.sv:4:12: error: `new` is `local` in the class `A`",
        "t.sv:4:12: error: `new` is `protected` in the class `B`",
    ] {
        assert!(
            reported.iter().any(|line| line.starts_with(fragment)),
            "{reported:?}"
        );
    }
    // A class no specialization of which is used is not read.
    clean(&resolve(&class("Hidden", "initial $display(1);")));
    // Assigned by name in a method of the class.
    let method = |default: &str, top: &str| {
        format!("{classes}class Box #(type T={default});\n  T item;\n  function void f(); item = new; endfunction\nendclass\nmodule top; {top} endmodule\n")
    };
    clean(&resolve(&method(
        "Hidden",
        "Box#(Public) b = new; initial b.f();",
    )));
    error_at(
        &method("Public", "Box#(Hidden) b = new; initial b.f();"),
        5,
        "new;",
        &[
            "`new` is `local` in the class `Hidden`",
            "this `new` is written in the class `Box` (item = new)",
        ],
    );
}

/// A member read through a value whose type a type parameter of the
/// enclosing generic class gives is read in each specialization of the
/// class that the design uses (IEEE 1800 §8.25, §8.18): it is reported at
/// the member where a specialization's type lacks it or hides it, and the
/// default decides nothing it is not used for.
#[test]
fn a_member_read_through_a_type_parameter_is_read_in_each_specialization_the_design_uses() {
    let classes =
        "class Hidden; int only_hidden; endclass\nclass Public; int only_public; endclass\n";
    let class = |default: &str, read: &str, top: &str| {
        format!("{classes}class Box #(type T={default});\n  T item;\n  function void g(); {read} endfunction\nendclass\nmodule top; {top} endmodule\n")
    };
    let missing = "`item` is a variable and has no member `only_public` where `T` is `Hidden` (item.only_public)";
    // The default lacks the member; the specialization used has it.
    let design = resolve(&class(
        "Hidden",
        "item.only_public = 1;",
        "Box#(Public) b = new; initial b.g();",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "item.only_public"),
        Target::Member(design.symbols_of(body(&design, "Public"))["only_public"])
    );
    // A public default; the specialization used lacks it.
    error_at(
        &class(
            "Public",
            "item.only_public = 1;",
            "Box#(Hidden) b = new; initial b.g();",
        ),
        5,
        "only_public",
        &[missing],
    );
    // The default specialization, used by the name of the class, is read.
    error_at(
        &class(
            "Hidden",
            "item.only_public = 1;",
            "Box b = new; initial b.g();",
        ),
        5,
        "only_public",
        &[missing],
    );
    // Several specializations, each legal; then one that is not among them.
    let others = format!("{classes}class Other; int only_public; endclass\n");
    let read = |top: &str| {
        format!("{others}class Box #(type T=Hidden);\n  T item;\n  function void g(); item.only_public = 1; endfunction\nendclass\nmodule top; {top} endmodule\n")
    };
    clean(&resolve(&read(
        "Box#(Public) a = new; Box#(Other) b = new; initial begin a.g(); b.g(); end",
    )));
    error_at(
        &read("Box#(Public) a = new; Box#(Other) b = new; Box#(Hidden) c = new; initial begin a.g(); b.g(); c.g(); end"),
        6,
        "only_public",
        &[missing],
    );
    // After `this`, and through a typedef of the parameter.
    clean(&resolve(&class(
        "Hidden",
        "this.item.only_public = 1;",
        "Box#(Public) b = new; initial b.g();",
    )));
    let typedef = |default: &str, top: &str| {
        format!("{classes}class Box #(type T={default});\n  typedef T Alias;\n  Alias item;\n  function void g(); item.only_public = 1; endfunction\nendclass\nmodule top; {top} endmodule\n")
    };
    clean(&resolve(&typedef(
        "Hidden",
        "Box#(Public) b = new; initial b.g();",
    )));
    error_at(
        &typedef("Public", "Box#(Hidden) b = new; initial b.g();"),
        6,
        "only_public",
        &[missing],
    );
    // A class nested in the generic one reads the specialization of it.
    let nested = |default: &str, top: &str| {
        format!("{classes}class Outer #(type T={default});\n  class Inner;\n    T item;\n    function void g(); item.only_public = 1; endfunction\n  endclass\nendclass\nmodule top; {top} endmodule\n")
    };
    clean(&resolve(&nested(
        "Hidden",
        "Outer#(Public) o = new; initial $display(o);",
    )));
    error_at(
        &nested("Public", "Outer#(Hidden) o = new; initial $display(o);"),
        6,
        "only_public",
        &[missing],
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&class(
        "Hidden",
        "item.only_public = 1;",
        "initial $display(1);",
    )));
    // A value of a built-in type has no member.
    error_at(
        "class C #(type T = int); T x; function int g(); return x.a; endfunction endclass\nmodule top; C#(bit [7:0]) a = new; initial $display(a.g()); endmodule\n",
        1,
        "a; endfunction",
        &["`x` is a variable and has no member `a` where `T` is `bit [7:0]` (x.a)"],
    );
    // A member the default's class hides is read where the used
    // specialization's class declares it for anyone, and one that class
    // hides is reported.
    let hidden = "class Hidden; local int x; endclass\nclass Public; int x; endclass\n";
    clean(&resolve(&format!(
        "{hidden}class Box #(type T=Hidden);\n  T item;\n  function void f(); item.x = 1; endfunction\nendclass\nmodule top; Box#(Public) b = new; initial b.f(); endmodule\n"
    )));
    let closed = "class Open; int x; endclass\nclass Closed; local int x; endclass\n";
    error_at(
        &format!("{closed}class Box #(type T=Open);\n  T item;\n  function void f(); item.x = 1; endfunction\nendclass\nmodule top; Box#(Closed) b = new; initial b.f(); endmodule\n"),
        5,
        "x = 1",
        &[
            "`x` is `local` in the class `Closed`, so it is read in that class alone, and this name is written in the class `Box` (item.x)",
        ],
    );
}

/// Return types, nested actuals and concrete extends clauses also select
/// specializations, even with no handle directly declared of that type.
#[test]
fn dependent_class_uses_are_checked_for_every_concrete_type_use() {
    let constructor = "class Hidden; local function new(); endfunction endclass\nclass Box #(type T=Hidden); T item=new; endclass\n";
    for use_of_box in [
        "module top; function automatic Box#(Hidden) f(); return null; endfunction initial $display(f()); endmodule",
        "class Outer #(type U=int); endclass\nmodule top; Outer#(Box#(Hidden)) o = new; endmodule",
        "class Derived extends Box#(Hidden); endclass\nmodule top; endmodule",
        "module leaf #(type U=int); endmodule\nmodule top; leaf#(Box#(Hidden)) u(); endmodule",
    ] {
        error_at(
            &format!("{constructor}{use_of_box}"),
            2,
            "new;",
            &["`new` is `local` in the class `Hidden`"],
        );
    }
    clean(&resolve(&format!(
        "{constructor}module leaf #(type U=Box#(Hidden)); endmodule\nmodule top; leaf#(int) u(); endmodule"
    )));
    error_at(
        &format!("{constructor}module leaf #(type U=Box#(Hidden)); endmodule\nmodule top; leaf u(); endmodule"),
        2, "new;", &["`new` is `local` in the class `Hidden`"],
    );
    let member = "class Hidden; endclass\nclass Public; int x; endclass\nclass Box #(type T=Public); T item; function void f(); item.x = 1; endfunction endclass\n";
    for use_of_box in [
        "module top; function automatic Box#(Hidden) f(); return null; endfunction initial $display(f()); endmodule",
        "class Outer #(type U=int); endclass\nmodule top; Outer#(Box#(Hidden)) o = new; endmodule",
        "class Derived extends Box#(Hidden); endclass\nmodule top; endmodule",
        "module leaf #(type U=int); endmodule\nmodule top; leaf#(Box#(Hidden)) u(); endmodule",
    ] {
        error_at(
            &format!("{member}{use_of_box}"),
            3,
            "x = 1",
            &["has no member `x` where `T` is `Hidden`"],
        );
    }
}

#[test]
fn type_queries_select_class_specializations() {
    let program = |default: &str, body: &str, query: &str| {
        format!(
            "class Hidden; local function new(); endfunction endclass\n\
             class Public; int x; endclass\n\
             class Box #(type T={default}); {body} endclass\n\
             module top; initial $display({query}); endmodule"
        )
    };
    for (body, at, message) in [
        (
            "T item = new;",
            "new;",
            "`new` is `local` in the class `Hidden`",
        ),
        (
            "T item; function void g(); item.x = 1; endfunction",
            "x = 1",
            "has no member `x` where `T` is `Hidden`",
        ),
    ] {
        for query in ["$typename", "$bits"] {
            let legal = program("Hidden", body, &format!("{query}(Box#(Public))"));
            assert!(iapyx_syntax::parse_systemverilog(&legal).is_ok());
            clean(&resolve(&legal));
            error_at(
                &program("Public", body, &format!("{query}(Box#(Hidden))")),
                3,
                at,
                &[message],
            );
            error_at(
                &program("Hidden", body, &format!("{query}(Box)")),
                3,
                at,
                &[message],
            );
        }
        clean(&resolve(&program("Hidden", body, "1")));
    }
    // A query in an unused generic class does not instantiate its operand.
    // Once the caller is used, its argument is forwarded to the queried type.
    let query_in_caller = |uses: &str| {
        format!(
            "class Hidden; local function new(); endfunction endclass\n\
             class Public; endclass\n\
             class Box #(type T=Public); T item = new; endclass\n\
             class Caller #(type U=Hidden); function string f(); return $typename(Box#(U)); endfunction endclass\n\
             module top; {uses} endmodule"
        )
    };
    clean(&resolve(&query_in_caller("")));
    clean(&resolve(&query_in_caller("Caller#(Public) c;")));
    error_at(
        &query_in_caller("Caller#(Hidden) c;"),
        3,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // Both the qualifier and the final type are uses, even though they
    // start at the same offset.
    let nested = "class Hidden; local function new(); endfunction endclass\n\
     class Outer #(type T=int); T item = new; class Inner #(type U=int); endclass endclass\n\
     module top; initial $display($typename(Outer#(Hidden)::Inner#(int))); endmodule";
    error_at(
        nested,
        2,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
}

#[test]
fn inherited_type_parameters_follow_the_used_derived_specialization() {
    for (base_item, derived_body, at, message) in [
        (
            "",
            "T item = new;",
            "new;",
            "`new` is `local` in the class `Hidden`",
        ),
        (
            "T item;",
            "function void g(); item = new; endfunction",
            "new;",
            "`new` is `local` in the class `Hidden`",
        ),
        (
            "",
            "T item; function void g(); item.x = 1; endfunction",
            "x = 1",
            "has no member `x` where `T` is `Hidden`",
        ),
        (
            "T item;",
            "function void g(); item.x = 1; endfunction",
            "x = 1",
            "has no member `x` where `T` is `Hidden`",
        ),
    ] {
        let program = |default: &str, uses: &str| {
            format!(
                "class Hidden; local function new(); endfunction endclass\n\
                 class Public; int x; endclass\n\
                 class Base #(type T={default}); {base_item} endclass\n\
                 class Box #(type U={default}) extends Base#(U);\n  {derived_body}\n\
                 endclass\n\
                 module top; {uses} endmodule"
            )
        };
        let design = resolve(&program("Hidden", "Box#(Public) b = new;"));
        clean(&design);
        if at == "x = 1" {
            assert_eq!(
                target(&design, "item.x"),
                Target::Member(design.symbols_of(body(&design, "Public"))["x"])
            );
        }
        error_at(
            &program("Public", "Box#(Hidden) b = new;"),
            5,
            at,
            &[message],
        );
        error_at(
            &program("Public", "Box#(Public) a; Box#(Hidden) b;"),
            5,
            at,
            &[message],
        );
        clean(&resolve(&program("Hidden", "")));
    }
    // A non-generic derived class already selects its inherited type,
    // even with no handle, including through an intermediate base.
    let concrete = |actual: &str| {
        format!(
            "class Hidden; local function new(); endfunction endclass\n\
             class Public; endclass\n\
             class Base #(type T=Public); T item; endclass\n\
             class Middle #(type U=Public) extends Base#(U); endclass\n\
             class Derived extends Middle#({actual}); function void g(); item = new; endfunction endclass\n\
             module top; endmodule"
        )
    };
    clean(&resolve(&concrete("Public")));
    error_at(
        &concrete("Hidden"),
        5,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // A concrete base can itself be qualified by a specialized outer class.
    let nested_base = "class Hidden; local function new(); endfunction endclass\n\
     class Public; endclass\n\
     class Outer #(type T=Hidden); class Base; T item = new; endclass endclass\n\
     class D extends Outer#(Public)::Base; endclass\n\
     module top; endmodule";
    clean(&resolve(nested_base));
    // A nested derived class reads its extends argument in the used outer class.
    let nested_derived = |default: &str, actual: &str| {
        format!(
            "class Hidden; local function new(); endfunction endclass\n\
             class Public; endclass\n\
             class Base #(type T={default}); endclass\n\
             class Outer #(type U={default}); class Inner extends Base#(U); T item = new; endclass endclass\n\
             module top; Outer#({actual}) o; endmodule"
        )
    };
    clean(&resolve(&nested_derived("Hidden", "Public")));
    error_at(
        &nested_derived("Public", "Hidden"),
        4,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // An enum method selected through the inherited type needs no parentheses.
    let enum_method = concat!(
        "class Plain; int name; endclass\n",
        "typedef enum {IDLE} E;\n",
        "class Base #(type T=Plain); T item; endclass\n",
        "class D #(type U=Plain) extends Base#(U); function string g(); return item.name; endfunction endclass\n",
        "module top; D#(E) d; endmodule"
    );
    let design = resolve(enum_method);
    clean(&design);
    assert_eq!(target(&design, "item.name"), Target::Builtin);
}

#[test]
fn named_arguments_of_dependent_members_use_the_selected_method() {
    let program = |default: &str, uses: &str| {
        format!(
            "class Hidden; function void f(int other); endfunction endclass\nclass Public; function void f(int x); endfunction endclass\nclass Box #(type T={default}); T item; function void g(); item.f(.x(1)); endfunction endclass\nmodule top; {uses} endmodule"
        )
    };
    let design = resolve(&program("Hidden", "Box#(Public) b = new; initial b.g();"));
    clean(&design);
    let method = design.symbols_of(body(&design, "Public"))["f"];
    assert_eq!(target(&design, "item.f"), Target::Member(method));
    let formals = design.symbol(method).members.unwrap();
    assert_eq!(
        target(&design, "x"),
        Target::Symbol(design.symbols_of(formals)["x"])
    );
    for uses in [
        "Box#(Hidden) b = new; initial b.g();",
        "Box#(Public) a = new; Box#(Hidden) b = new; initial begin a.g(); b.g(); end",
    ] {
        error_at(
            &program("Public", uses),
            3,
            "x(1)",
            &["argument `x` is not declared by `f`"],
        );
    }
}

#[test]
fn dependent_protected_access_compares_omitted_and_explicit_defaults() {
    for (declaration, read, at, diagnostic) in [
        (
            "protected function new(); endfunction",
            "T item=new;",
            "new;",
            "`new` is `protected`",
        ),
        (
            "protected int x;",
            "T item; function void f(); item.x = 1; endfunction",
            "x = 1",
            "`x` is `protected`",
        ),
    ] {
        let program = |actual: &str| {
            format!(
                "class B #(int P=0); {declaration} endclass\nclass D #(type T=B#(1)) extends B#(1); {read} endclass\nmodule top; D#({actual}) d = new; endmodule"
            )
        };
        clean(&resolve(&program("B#(1)")));
        for actual in ["B", "B#()", "B#(0)"] {
            error_at(
                &program(actual),
                2,
                at,
                &[diagnostic, "different specialization"],
            );
        }
    }
}

#[test]
fn dependent_class_uses_read_class_types_forwarded_by_module_instances() {
    let member = |default: &str, actual: &str, instantiation: &str| {
        let middle = if instantiation == "middle" {
            format!("module middle #(type V={default}); leaf#(.U(V)) l(); endmodule\n")
        } else {
            String::new()
        };
        format!(
            "class Hidden; endclass\nclass Public; int x; endclass\nclass Box #(type T={default}); T item; function void f(); item.x = 1; endfunction endclass\nmodule leaf #(type U={default}); Box#(U) b = new; initial b.f(); endmodule\n{middle}module top; {instantiation}#({actual}) u(); endmodule"
        )
    };
    for instantiation in ["leaf", "middle"] {
        clean(&resolve(&member("Hidden", "Public", instantiation)));
        error_at(
            &member("Public", "Hidden", instantiation),
            3,
            "x = 1",
            &["has no member `x` where `T` is `Hidden`"],
        );
    }
    let constructor = |default: &str, actual: &str| {
        format!(
            "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\nclass Box #(type T={default}); T item=new; endclass\nmodule leaf #(type U={default}); Box#(U) b = new; endmodule\nmodule top; leaf#(.U({actual})) u(); endmodule"
        )
    };
    clean(&resolve(&constructor("Hidden", "Public")));
    error_at(
        &constructor("Public", "Hidden"),
        3,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    let defaults = member("Public", "Public", "leaf").replace("leaf#(Public) u()", "leaf u()");
    clean(&resolve(&defaults));
    let mixed = member("Public", "Public", "leaf")
        .replace("leaf#(Public) u()", "leaf#(Public) u(); leaf#(Hidden) v()");
    error_at(
        &mixed,
        3,
        "x = 1",
        &["has no member `x` where `T` is `Hidden`"],
    );

    // The type argument retains its declaration even when another package
    // declares a class with the same simple name.
    let package_types = concat!(
        "package a; class C; int x; endclass endpackage\n",
        "package b; class C; endclass endpackage\n",
        "class Box #(type T=b::C); T item; function void f(); item.x = 1; endfunction endclass\n",
        "module leaf #(type U=b::C); Box#(U) box = new; initial box.f(); endmodule\n",
        "module top; leaf#(.U(a::C)) u(); endmodule"
    );
    let design = resolve(package_types);
    clean(&design);
    let Target::Member(field) = target(&design, "item.x") else {
        panic!("expected a class member");
    };
    let class = design.scopes()[design.symbol(field).scope].element.unwrap();
    let package = design.scopes()[design.element_by_id(class).scope]
        .parent
        .unwrap();
    assert_eq!(package, body(&design, "a"));
}

#[test]
fn hidden_members_require_the_declaring_specialization() {
    for visibility in ["local", "protected"] {
        let hidden = format!("`s` is `{visibility}` in the class `C`");
        for (parameter, actual, different) in
            [("int P = 3", "1", "2"), ("type P = int", "bit", "int")]
        {
            for (handle, read, arg) in [
                ("", "C::s", "P"),
                ("", "C#(ARG)::s", "P"),
                ("", "C#(ARG)::s", different),
                ("C#(ARG) other;", "other.s", actual),
                ("C#(ARG) other;", "other.s", "P"),
                ("C#(ARG) other;", "other.s", different),
            ] {
                let handle = handle.replace("ARG", arg);
                let read = read.replace("ARG", arg);
                let program = format!(
                    "class C #({parameter}); {visibility} static int s;
  static function int f(); {handle} return {read}; endfunction
endclass
module top; initial $display(C#({actual})::f()); endmodule"
                );
                if arg == different {
                    error_at(&program, 2, "s;", &[&hidden, "different specialization"]);
                } else {
                    clean(&resolve(&program));
                }
            }
        }
    }
    let chain = |arg| {
        format!(
            "class Box #(type Item = int); Item item; endclass
class C #(type P = int); local int s;
  function int f(); Box#(C#({arg})) box; return box.item.s; endfunction
endclass
module top; C#(bit) c = new; initial $display(c.f()); endmodule"
        )
    };
    clean(&resolve(&chain("P")));
    error_at(
        &chain("int"),
        3,
        "s;",
        &["`s` is `local`", "different specialization"],
    );
    let derived = |arg| {
        format!(
            "class B #(int P); protected static int x; endclass
class D extends B#(1);
  static function int f(); return B#({arg})::x; endfunction
endclass
module top; initial $display(D::f()); endmodule"
        )
    };
    clean(&resolve(&derived(1)));
    error_at(
        &derived(2),
        3,
        "x;",
        &[
            "`x` is `protected` in the class `B`",
            "different specialization",
        ],
    );
}

#[test]
fn recursive_specializations_report_the_member_access_limit() {
    let text = "class C #(int P = 1); local static int s = 1;
  C#(P+1) h;
  function int f(); return C#(P)::s; endfunction
endclass
module top; C#(1) c = new; initial $display(c.f()); endmodule";
    let design = resolve(text);
    one_error(
        &design,
        &[
            "cannot finish checking member access in class `C`",
            "recursive class references exceed 256 distinct specializations",
        ],
    );
    let start = design.diagnostics()[0].range.start.as_usize();
    assert!(text[start..].starts_with("class C"));
    // Without the recursive qualifier the same read is checked in full.
    clean(&resolve(
        "class C #(int P = 1); local static int s = 1;
  function int f(); return C#(P)::s; endfunction
endclass
module top; C#(1) c = new; initial $display(c.f()); endmodule",
    ));
}

#[test]
fn hidden_members_use_the_specialization_forwarded_by_each_caller() {
    let class = "class C #(int P); local static int s;
  static function int f(); return C#(2)::s; endfunction
endclass";
    let forward =
        "class Forward #(int Q); static function int go(); return C#(Q)::f(); endfunction endclass";
    for (caller, matching, mixed) in [
        (
            forward,
            "initial $display(Forward#(2)::go());",
            "initial $display(Forward#(2)::go(), Forward#(1)::go());",
        ),
        (
            "module leaf #(int Q = 1); initial $display(C#(Q)::f()); endmodule",
            "leaf #(2) a();",
            "leaf #(2) a(); leaf #(1) b();",
        ),
    ] {
        let program = |uses: &str| format!("{class}\n{caller}\nmodule top; {uses} endmodule");
        clean(&resolve(&program(matching)));
        error_at(
            &program(mixed),
            2,
            "s;",
            &[
                "`s` is `local` in the class `C`",
                "different specialization",
            ],
        );
    }
    // A parameter can travel through both kinds of caller, with an expression
    // and an override at different sites along the way.
    let through_both = |q| {
        format!("{class}\n{forward}\nmodule leaf #(int Q=0); initial $display(Forward#(Q+1)::go()); endmodule\nmodule top; leaf #(.Q({q})) u(); endmodule")
    };
    clean(&resolve(&through_both(1)));
    error_at(
        &through_both(0),
        2,
        "s;",
        &["`s` is `local`", "different specialization"],
    );
    let generated = |n| {
        format!("{class}\nmodule leaf #(int N=1); for (genvar i=0; i<N; i++) begin : g initial $display(C#(2-i)::f()); end endmodule\nmodule top; leaf #({n}) u(); endmodule")
    };
    clean(&resolve(&generated(1)));
    error_at(
        &generated(2),
        2,
        "s;",
        &["`s` is `local`", "different specialization"],
    );
    let inherited = |q| {
        format!("{class}\n{forward}\nclass D extends Forward#({q}); endclass\nmodule top; initial $display(D::go()); endmodule")
    };
    clean(&resolve(&inherited(2)));
    error_at(
        &inherited(1),
        2,
        "s;",
        &["`s` is `local`", "different specialization"],
    );
    // An unused generic caller supplies no receiver for its body.
    clean(&resolve(&format!(
        "{class}\n{forward}\nmodule top; endmodule"
    )));
}

#[test]
fn module_type_parameters_forward_the_elaborated_type() {
    let program = |argument| {
        format!(
            "class C #(type T); local static int s;
  static function int f(); return C#(int)::s; endfunction
endclass
module leaf #(type Q = bit); initial $display(C#(Q)::f()); endmodule
module top; leaf #({argument}) u(); endmodule"
        )
    };
    clean(&resolve(&program("int")));
    error_at(
        &program("bit"),
        2,
        "s;",
        &["`s` is `local`", "different specialization"],
    );
}

// A static method has no object of its class, so a property or a method of
// the class that is not static is read or called through an object only
// (§8.10): by name, after `::`, after `this` and after `super`, the member
// is reported at the name, in a block of the body, in a task and in a
// method declared outside the class. A static member, a local, an argument,
// a member of a handle, a constructor after `::` and a name no method
// encloses are not.
#[test]
fn a_static_method_does_not_read_a_member_that_is_not_static_by_name() {
    let design = resolve(concat!(
        "class B; int x = 1; static int w = 6; function int f(); return 2; endfunction endclass\n",
        "class C extends B;\n",
        "  int y = x + f();\n",
        "  static int z = x + 1;\n",
        "  static int s = 3;\n",
        "  static function int g();\n",
        "    int k = 4;\n",
        "    begin : b int m = s + w + B::w; end\n",
        "    return k + s + g() + C::s + C::g() + B::w;\n",
        "  endfunction\n",
        "  static function int of(C c); return c.x + c.f() + c.y; endfunction\n",
        "  static function C build(); return C::new(); endfunction\n",
        "  function int own(); return x + f() + y + this.x + C::x + super.x; endfunction\n",
        "endclass\n",
        "class O;\n",
        "  static int s = 5;\n",
        "  class N; static function int g(); return s + O::s; endfunction endclass\n",
        "endclass\n",
        "module top;\n",
        "  C c = new;\n",
        "  initial $display(c.own(), C::g(), C::of(c), C::build(), O::N::g());\n",
        "endmodule\n",
    ));
    clean(&design);
    let without = |member: &str, what: &str, owner: &str, method: &str, verb: &str, text: &str| {
        format!(
            "`{member}` is a {what} of the class `{owner}` that is not static, so the static method `{method}` does not {verb} it without an object ({text})"
        )
    };
    for (program, line, at, member, what, owner, method, verb, text) in [
        (
            concat!(
                "class C;\n  int x = 1;\n",
                "  static function int g(); return x; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x;",
            "x",
            "property",
            "C",
            "g",
            "read",
            "x",
        ),
        (
            concat!(
                "class C;\n  function int f(); return 2; endfunction\n",
                "  static function int g(); return f(); endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "f();",
            "f",
            "method",
            "C",
            "g",
            "call",
            "f",
        ),
        (
            concat!(
                "class B; int x = 1; endclass\n",
                "class C extends B;\n",
                "  static function int g(); return x; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x;",
            "x",
            "property",
            "B",
            "g",
            "read",
            "x",
        ),
        (
            concat!(
                "class B; function int f(); return 2; endfunction endclass\n",
                "class C extends B;\n",
                "  static function int g(); return f(); endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "f();",
            "f",
            "method",
            "B",
            "g",
            "call",
            "f",
        ),
        (
            concat!(
                "class C;\n  int x = 1;\n",
                "  static function int g(); return C::x; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x;",
            "x",
            "property",
            "C",
            "g",
            "read",
            "C::x",
        ),
        (
            concat!(
                "class C;\n  int x = 1;\n",
                "  static function int g(); return this.x; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x;",
            "x",
            "property",
            "C",
            "g",
            "read",
            "this.x",
        ),
        (
            concat!(
                "class B; int x = 1; endclass\n",
                "class C extends B;\n",
                "  static function int g(); return super.x; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x;",
            "x",
            "property",
            "B",
            "g",
            "read",
            "super.x",
        ),
        (
            concat!(
                "class C;\n  int x;\n",
                "  static function void g(); x = 1; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x =",
            "x",
            "property",
            "C",
            "g",
            "read",
            "x",
        ),
        (
            concat!(
                "class C;\n  int x = 1;\n  static function int g();\n",
                "    int m = 0;\n",
                "    begin : b m = x; end\n",
                "    return m;\n",
                "  endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            5,
            "x;",
            "x",
            "property",
            "C",
            "g",
            "read",
            "x",
        ),
        (
            concat!(
                "class C;\n  int x = 1;\n",
                "  static task t(); $display(x); endtask\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "x)",
            "x",
            "property",
            "C",
            "t",
            "read",
            "x",
        ),
        (
            concat!(
                "class C;\n  int x = 1;\n  extern static function int g();\nendclass\n",
                "function int C::g(); return x; endfunction\n",
                "module top; endmodule\n",
            ),
            5,
            "x;",
            "x",
            "property",
            "C",
            "g",
            "read",
            "x",
        ),
        (
            concat!(
                "class C;\n  function int f(); return 2; endfunction\n",
                "  static function int g(); return this.f(); endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "f();",
            "f",
            "method",
            "C",
            "g",
            "call",
            "this.f",
        ),
        (
            concat!(
                "class C;\n  function int f(); return 2; endfunction\n",
                "  static function int g(); return C::f(); endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "f();",
            "f",
            "method",
            "C",
            "g",
            "call",
            "C::f",
        ),
        (
            concat!(
                "class C;\n  task t(); $display(\"t\"); endtask\n",
                "  static function int g(); t(); return 1; endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "t();",
            "t",
            "method",
            "C",
            "g",
            "call",
            "t",
        ),
        (
            concat!(
                "class B; function int f(); return 2; endfunction endclass\n",
                "class C extends B;\n",
                "  static function int g(); return super.f(); endfunction\n",
                "endclass\nmodule top; endmodule\n",
            ),
            3,
            "f();",
            "f",
            "method",
            "B",
            "g",
            "call",
            "super.f",
        ),
    ] {
        error_at(
            program,
            line,
            at,
            &[without(member, what, owner, method, verb, text).as_str()],
        );
    }
}

// The return type of an out-of-block method is read in the scope of its
// declaration (§8.24), but the declaration is exempt from the requirement
// to specialize a parameterized class before `::` (§8.25.1).
#[test]
fn a_parameterized_class_names_its_types_in_external_method_return_types() {
    let class = concat!(
        "class C #(int p = 1);\n",
        "  typedef int T;\n",
        "  class D; endclass\n",
        "  extern function T f();\n",
        "  extern function D g();\n",
        "endclass\n",
    );
    let design = resolve(&format!(
        "{class}function C::T C::f(); return 1; endfunction\nfunction C::D C::g(); return null; endfunction\n"
    ));
    clean(&design);
    let class_scope = body(&design, "C");
    assert_eq!(
        target(&design, "C::T"),
        Target::Symbol(design.symbols_of(class_scope)["T"])
    );
    let nested = nested_class(&design, class_scope, "D");
    assert_eq!(
        target(&design, "C::D"),
        Target::Scope(design.element_by_id(nested).scope)
    );

    // The exception belongs to C's methods. The leading type of a method
    // of another class still requires a specialization of C.
    let unrelated = format!(
        "{class}class E; extern function int f(); endclass\nfunction C::T E::f(); return 1; endfunction\n"
    );
    error_at(
        &unrelated,
        8,
        "C::T",
        &["`C` is a parameterized class; outside the class, `::` needs a specialization"],
    );
}

// The type actual may be qualified, and an explicit non-class type
// overrides a class default just as another class does (§8.25).
#[test]
fn class_type_arguments_preserve_qualified_types_and_explicit_builtin_overrides() {
    let classes = concat!(
        "package pk; class D; int m; endclass endpackage\n",
        "class D; int other; endclass\n",
        "class C #(type T = pk::D); T x; endclass\n",
        "class F #(type T = D); T x; endclass\n",
    );
    let design = resolve(&format!(
        "{classes}module top; F #(.T(pk::D)) a; C b; C #(.T()) c; initial $display(a.x.m, b.x.m, c.x.m); endmodule\n"
    ));
    clean(&design);
    let Target::Member(explicit) = target(&design, "a.x.m") else {
        panic!("expected a class member");
    };
    assert_eq!(target(&design, "b.x.m"), Target::Member(explicit));
    assert_eq!(target(&design, "c.x.m"), Target::Member(explicit));
    assert_eq!(design.symbol(explicit).name, "m");
    one_error(
        &resolve(&format!(
            "{classes}module top; C #(int) a; initial $display(a.x.m); endmodule\n"
        )),
        &["`x` is a variable and has no member `m`"],
    );
    one_error(
        &resolve(&format!(
            "{classes}module top; F #(int) a; initial $display(a.x.other); endmodule\n"
        )),
        &["`x` is a variable and has no member `other`"],
    );
}

// ---- aggregate types given to type parameters (§8.25, §7.2, §7.3, §6.19)

// Any type can be supplied as a type parameter (§8.25), an aggregate
// written in place included. Its members are read as a declaration's are
// (§7.2, §7.3): by name, by position, in the default of the parameter,
// through a typedef of one, and through a field of a named type.
#[test]
fn a_member_of_a_value_whose_type_parameter_is_given_an_aggregate_in_place_is_read() {
    let design = resolve(concat!(
        "class D; int m; endclass\n",
        "typedef struct packed {bit [7:0] b;} N;\n",
        "class C #(type T = int); T x; T y; endclass\n",
        "class F #(type V = struct packed {int a; N n;}); V z; endclass\n",
        "module top;\n",
        "  parameter W = 8;\n",
        "  C #(.T(struct packed {int a; bit [W-1:0] b;})) s;\n",
        "  C #(union packed {bit [7:0] a; bit [7:0] c;}) u;\n",
        "  typedef struct {int q; D d;} S;\n",
        "  C #(S) t;\n",
        "  F f;\n",
        "  initial $display(s.x.a, s.x.b, s.y.b, u.x.c, t.x.q, t.x.d.m, f.z.a, f.z.n.b);\n",
        "endmodule\n",
    ));
    clean(&design);
    for (path, member) in [
        ("s.x.a", "a"),
        ("s.x.b", "b"),
        ("s.y.b", "b"),
        ("u.x.c", "c"),
        ("t.x.q", "q"),
        ("t.x.d.m", "m"),
        ("f.z.a", "a"),
        ("f.z.n.b", "b"),
    ] {
        let Target::Member(symbol) = target(&design, path) else {
            panic!("{path} must resolve to a member: {}", design.render());
        };
        assert_eq!(design.symbol(symbol).name, member, "{path}");
    }
    // The aggregate declares its members once: `x` and `y` have one type.
    assert_eq!(target(&design, "s.x.b"), target(&design, "s.y.b"));
    // A member of a class is declared in the class, and a member of a
    // typedef in the typedef.
    let Target::Member(member) = target(&design, "t.x.d.m") else {
        panic!("`t.x.d.m` must resolve to a member");
    };
    assert_eq!(design.symbol(member).scope, body(&design, "D"));
    let Target::Member(member) = target(&design, "f.z.n.b") else {
        panic!("`f.z.n.b` must resolve to a member");
    };
    let inner = design.symbols_of(design.unit())["N"];
    assert_eq!(
        design.symbol(member).scope,
        design.symbol(inner).members.unwrap()
    );
}

#[test]
fn a_member_an_aggregate_given_to_a_type_parameter_does_not_declare_is_reported_at_the_member() {
    let classes = concat!(
        "class D; int m; endclass\n",
        "typedef struct packed {bit [7:0] b;} N;\n",
        "typedef struct packed {int a;} S;\n",
        "class C #(type T = int); T x; endclass\n",
        "class F #(type V = struct packed {int a;}); V z; endclass\n",
    );
    for (declaration, read, owner, member) in [
        ("C #(struct packed {int a;}) s; ", "s.x.q", "x", "q"),
        (
            "C #(union packed {bit [7:0] a; bit [7:0] c;}) u; ",
            "u.x.q",
            "x",
            "q",
        ),
        ("C #(S) t; ", "t.x.q", "x", "q"),
        ("C #(struct packed {N n;}) n; ", "n.x.n.q", "n", "q"),
        ("C #(struct {D d;}) d; ", "d.x.d.q", "d", "q"),
        ("F f; ", "f.z.q", "z", "q"),
    ] {
        let program =
            format!("{classes}module top; {declaration}initial $display({read}); endmodule\n");
        error_at(
            &program,
            6,
            &format!("{member});"),
            &[&format!(
                "`{owner}` is a variable and has no member `{member}` ({read})"
            )],
        );
    }
}

// The aggregate is read where it is written: the type of a field is a type
// there, and a field is declared once in it.
#[test]
fn the_names_inside_an_aggregate_given_to_a_type_parameter_are_read_where_it_is_written() {
    let classes = "class C #(type T = int); T x; endclass\n";
    let program = format!("{classes}module top; C #(struct packed {{Q q; int a;}}) s; endmodule\n");
    error_at(&program, 2, "Q q", &["`Q` is not declared"]);
    let program =
        format!("{classes}module top; wire w; C #(struct packed {{w a; int b;}}) s; endmodule\n");
    error_at(&program, 2, "w a", &["`w` is a net, not a type"]);
    let program =
        format!("{classes}module top; C #(struct packed {{int a; int a;}}) s; endmodule\n");
    error_at(
        &program,
        2,
        "a;})",
        &[
            "`a` is already declared in this scope as a variable",
            "the first declaration is at 2:",
        ],
    );
    // A field of a named type keeps the type's members.
    let design = resolve(concat!(
        "class C #(type T = int); T x; endclass\n",
        "typedef struct packed {bit [7:0] b;} N;\n",
        "module top; C #(struct packed {N n; int a;}) s; initial $display(s.x.a, s.x.n.b); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn inline_aggregate_fields_use_the_enclosing_type_override() {
    let declarations = concat!(
        "typedef struct packed {int a;} S;\n",
        "class C #(type T = int); T x; endclass\n",
    );
    let program = |default, actual| {
        format!(
            "{declarations}class Outer #(type U = {default}); C #(struct packed {{U field;}}) value; endclass\n\
             module top; Outer #({actual}) v; initial $display(v.value.x.field.a); endmodule\n"
        )
    };
    let design = resolve(&program("int", "S"));
    clean(&design);
    let s = design.symbols_of(design.unit())["S"];
    let member = design.symbols_of(design.symbol(s).members.unwrap())["a"];
    assert_eq!(target(&design, "v.value.x.field.a"), Target::Member(member));
    error_at(
        &program("S", "int"),
        4,
        "a);",
        &["`field` is a variable and has no member `a` (v.value.x.field.a)"],
    );
}

#[test]
fn inline_aggregate_defaults_and_nested_fields_keep_the_enclosing_specialization() {
    let design = resolve(concat!(
        "typedef struct packed {int a;} S;\n",
        "class C #(type U = int, type T = struct packed {struct packed {U field;} nested;});\n",
        "  T x; endclass\n",
        "module top; C #(S) v; initial $display(v.x.nested.field.a); endmodule\n",
    ));
    clean(&design);
    let s = design.symbols_of(design.unit())["S"];
    let member = design.symbols_of(design.symbol(s).members.unwrap())["a"];
    assert_eq!(
        target(&design, "v.x.nested.field.a"),
        Target::Member(member)
    );
}

#[test]
fn inline_aggregate_fields_keep_the_specialization_for_local_member_access() {
    let program = |actual| {
        format!(
            "class Box #(type T = int); T x; endclass\n\
             class C #(type P = int); local int s;\n\
             function int f(); Box #(struct {{C #({actual}) obj;}}) b; return b.x.obj.s; endfunction\n\
             endclass\n\
             module top; C #(bit) c; initial $display(c.f()); endmodule\n"
        )
    };
    clean(&resolve(&program("P")));
    error_at(
        &program("int"),
        3,
        "s;",
        &["`s` is `local`", "different specialization"],
    );
}

#[test]
fn nested_inline_aggregate_type_arguments_resolve_their_field_types() {
    let classes = concat!(
        "class Inner #(type T = int); T x; endclass\n",
        "class Outer #(type T = int); T x; endclass\n",
    );
    let bad = format!(
        "{classes}module top; wire w; Outer #(struct {{Inner #(struct {{w d;}}) inner;}}) outer; endmodule\n"
    );
    error_at(&bad, 3, "w d;", &["`w` is a net, not a type"]);
    let design = resolve(&format!(
        "{classes}class D; int a; endclass\n\
         module top; Outer #(struct {{Inner #(struct {{D d;}}) inner;}}) outer;\n\
         initial $display(outer.x.inner.x.d.a); endmodule\n"
    ));
    clean(&design);
    let member = design.symbols_of(body(&design, "D"))["a"];
    assert_eq!(
        target(&design, "outer.x.inner.x.d.a"),
        Target::Member(member)
    );
}

// A built-in type has no member, and the names of an enum are declared in
// the scope the enum is written in (§6.19), not in a value of its type.
#[test]
fn a_value_of_a_built_in_or_an_enum_type_given_to_a_type_parameter_has_no_member() {
    let classes = concat!(
        "class C #(type T = int); T x; endclass\n",
        "typedef enum {RED, GREEN} E;\n",
    );
    for (argument, member, expected) in [
        ("int", "m", "`x` is a variable and has no member `m`"),
        ("bit [7:0]", "m", "`x` is a variable and has no member `m`"),
        (
            "enum {RED, GREEN}",
            "RED",
            "use `RED` from its declaring scope",
        ),
        ("E", "GREEN", "use `GREEN` from its declaring scope"),
    ] {
        let program = format!(
            "{classes}module top; C #({argument}) a; initial $display(a.x.{member}); endmodule\n"
        );
        error_at(
            &program,
            3,
            &format!("{member})"),
            &[&format!("{expected} (a.x.{member})")],
        );
    }
    error_at(
        concat!(
            "class C #(type T = int); T x; endclass\n",
            "typedef C #(enum {RED, GREEN}) TD;\n",
            "class X extends TD; endclass\n",
            "module top; TD e; initial $display(RED, e.x.RED); endmodule\n",
        ),
        4,
        "RED);",
        &["use `RED` from its declaring scope (e.x.RED)"],
    );
    clean(&resolve(concat!(
        "class C #(type T = int); T x; endclass\n",
        "module top; C #(enum {RED, GREEN}) e; initial $display(e.x == RED, e.x == GREEN, e.x.next(), e.x.name()); endmodule\n",
    )));
    clean(&resolve(concat!(
        "class G #(type T = enum {ON, OFF}); T x; function void f(); x = ON; endfunction endclass\n",
        "module top; G g; initial $display(g.x.name()); endmodule\n",
    )));
    error_at(
        "class G #(type T = enum {ON, OFF}); T x; endclass\nmodule top; G g; initial $display(ON); endmodule\n",
        2,
        "ON",
        &["`ON` is not declared"],
    );
}

// A method of the generic class reads the member in the aggregate that is
// the default of the parameter.
#[test]
fn a_member_of_a_value_of_a_type_parameter_is_read_in_the_aggregate_that_is_its_default() {
    let classes = concat!(
        "typedef struct packed {bit [7:0] b;} N;\n",
        "class C #(type T = struct packed {int a; N n;});\n",
        "  T x;\n",
        "  function int f(); return x.a + x.n.b; endfunction\n",
        "endclass\n",
    );
    let design = resolve(&format!(
        "{classes}module top; C c; initial $display(c.x.a, c.f()); endmodule\n"
    ));
    clean(&design);
    for (path, member) in [("x.a", "a"), ("x.n.b", "b"), ("c.x.a", "a")] {
        let Target::Member(symbol) = target(&design, path) else {
            panic!("{path} must resolve to a member: {}", design.render());
        };
        assert_eq!(design.symbol(symbol).name, member, "{path}");
    }
    let design = resolve(concat!(
        "class C #(type T = struct packed {int a;}); T x;\n",
        "  function int f(); return x.q; endfunction\n",
        "endclass\n",
        "module top; C c; initial $display(c.f()); endmodule\n",
    ));
    one_error(
        &design,
        &[
            "`x` is a variable and has no member `q`",
            "where `T` is `struct packed {int a;}` (x.q)",
        ],
    );
}

// A type is read again where it is first met: an `extends` clause binds
// the base a typedef names before the typedef's own type is read. The
// aggregate it gives the parameter declares its members once, and the names
// inside it are read once.
#[test]
fn an_aggregate_given_to_a_type_parameter_declares_its_members_once() {
    let classes = concat!(
        "class C #(type T = int); T x; endclass\n",
        "typedef C #(struct packed {int a;}) CD_t;\n",
        "class X extends CD_t; endclass\n",
    );
    let design = resolve(&format!(
        "{classes}module top; CD_t e; X v; initial $display(e.x.a, v.x.a); endmodule\n"
    ));
    clean(&design);
    assert_eq!(target(&design, "e.x.a"), target(&design, "v.x.a"));
    let declared: Vec<_> = design
        .symbols()
        .iter()
        .filter(|symbol| symbol.name == "a")
        .collect();
    assert_eq!(declared.len(), 1, "the field is declared once");
    let scopes = design
        .scopes()
        .iter()
        .filter(|scope| scope.kind == ScopeKind::Struct)
        .count();
    assert_eq!(scopes, 1, "the aggregate has one scope of members");
    let design = resolve(concat!(
        "class C #(type T = int); T x; endclass\n",
        "typedef C #(struct packed {Q q;}) CD_t;\n",
        "class X extends CD_t; endclass\n",
        "module top; X v; initial $display(v.x.q); endmodule\n",
    ));
    one_error(&design, &["`Q` is not declared"]);
}

// A type argument of a module instantiation is read with the names of the
// instantiation, once the instance tree stands: the names inside the
// aggregate are read where it is written, once. A member of a value of that
// type is read in each instance of the module, in the type the
// instantiation gives the parameter there.
#[test]
fn an_aggregate_given_to_a_type_parameter_of_a_module_is_read_once() {
    let program =
        "module leaf #(type T = int); endmodule\nmodule top; leaf #(.T(struct packed {Q q; int a;})) u(); endmodule\n";
    error_at(program, 2, "Q q", &["`Q` is not declared"]);
    let program =
        "module leaf #(type T = int); endmodule\nmodule top; leaf #(.T(struct packed {int a; int a;})) u(); endmodule\n";
    error_at(
        program,
        2,
        "a;}))",
        &["`a` is already declared in this scope as a variable"],
    );
    let program = concat!(
        "class C #(type T = int); T x; endclass\n",
        "module leaf #(type T = int); C #(T) c; initial $display(c.x.a); endmodule\n",
        "typedef struct packed {int a;} S;\n",
        "module top; leaf #(S) u(); leaf #(.T(struct packed {int a;})) v(); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let member = reference(&design, "c.x.a");
    assert_eq!(member.sites.len(), 2, "one reading for each instance");
    let named = members_of(&design, "S")["a"];
    let inline = design
        .symbols()
        .iter()
        .position(|symbol| symbol.name == "a" && symbol.scope != design.symbol(named).scope)
        .expect("the field of the aggregate written in place");
    for (instance, field) in [
        ("top.u", Some(Target::Member(named))),
        ("top.v", Some(Target::Member(inline))),
    ] {
        assert!(
            member
                .sites
                .iter()
                .any(|site| site.instance == instance_at(&design, instance) && site.target == field),
            "{instance}"
        );
    }
}

// A default referring to another type parameter is evaluated in the
// specialization's bindings (§8.25).
#[test]
fn dependent_class_type_defaults_use_the_specialization() {
    let classes = concat!(
        "class D; int m; endclass\n",
        "class E; int n; endclass\n",
        "class B #(type V = int); V z; endclass\n",
        "class C #(type T = D, type U = T); U x; B #(U) y; endclass\n",
    );
    let design = resolve(&format!(
        "{classes}module top; C #(E) a; C b; initial $display(a.x.n, b.x.m, a.y.z.n, b.y.z.m); endmodule\n"
    ));
    clean(&design);
    for (path, owner) in [
        ("a.x.n", "E"),
        ("b.x.m", "D"),
        ("a.y.z.n", "E"),
        ("b.y.z.m", "D"),
    ] {
        let Target::Member(member) = target(&design, path) else {
            panic!("expected a class member");
        };
        assert_eq!(design.symbol(member).scope, body(&design, owner));
    }
    one_error(
        &resolve(&format!(
            "{classes}module top; C #(E) a; initial $display(a.x.m); endmodule\n"
        )),
        &["`x` is a variable and has no member `m`"],
    );
    one_error(
        &resolve(&format!(
            "{classes}module top; C #(int) a; initial $display(a.y.z.m); endmodule\n"
        )),
        &["`z` is a variable and has no member `m`"],
    );
}

// Local parameters are skipped by ordered assignments (§8.25, §6.20.4).
#[test]
fn ordered_class_arguments_skip_local_parameters() {
    let classes = concat!(
        "class D; int m; endclass\n",
        "class C #(localparam int L = 1, parameter type T = int); T x; endclass\n",
    );
    let design = resolve(&format!(
        "{classes}module top; C #(D) a; initial $display(a.x.m); endmodule\n"
    ));
    clean(&design);
    let Target::Member(member) = target(&design, "a.x.m") else {
        panic!("expected a class member");
    };
    assert_eq!(design.symbol(member).scope, body(&design, "D"));
    one_error(
        &resolve(&format!("{classes}module top; C #(D, 2) a; endmodule\n")),
        &["its assignment gives more"],
    );
}

// Every explicit specialization, including a type argument and a
// qualifier of a scoped name, must supply required parameters (§8.25).
#[test]
fn class_specializations_require_parameters_in_nested_types_and_scope_prefixes() {
    let classes = concat!(
        "class N #(int P); int m; endclass\n",
        "class C #(type T = int); T x; endclass\n",
        "class K #(int P = 1); endclass\n",
        "package pk; class Q #(int P); endclass endpackage\n",
    );
    for declaration in [
        "C #(N) a;",
        "C #(N#()) a;",
        "N #(.P()) a;",
        "int x = N#()::P;",
        "int x = N#(.P())::P;",
    ] {
        let design = resolve(&format!("{classes}module top; {declaration} endmodule\n"));
        one_error(
            &design,
            &["`N` has no default specialization: parameter `P` has no default value"],
        );
    }
    one_error(
        &resolve(&format!(
            "{classes}module top; int x = pk::Q#()::P; endmodule\n"
        )),
        &["`Q` has no default specialization: parameter `P` has no default value"],
    );
    one_error(
        &resolve(&format!(
            "{classes}module top; int x = K#(.BAD(2))::P; endmodule\n"
        )),
        &["parameter `BAD` is not declared by `K`"],
    );
    clean(&resolve(&format!(
        "{classes}module top; C #(N#(2)) a; N #(.P(2)) b; int x = N#(2)::P; int y = K#(.P())::P; int z = pk::Q#(2)::P; initial $display(a.x.m, b.m); endmodule\n"
    )));
}

const SPECIALIZED: &str = concat!(
    "class D; int m; endclass\n",
    "class E; int n; endclass\n",
    "class C #(type T = E); typedef T elem_t; static T s; T x; endclass\n",
    "package pk; class P #(type T = E); T x; endclass endpackage\n",
);

fn reported(program: &str) -> Vec<String> {
    rendered(&resolve(program))
}

#[test]
fn a_type_named_through_a_specialization_is_read_in_that_specialization() {
    // `C#(D)::elem_t` is `D`, not the default `E` (§8.25.1).
    clean(&resolve(&format!(
        "{SPECIALIZED}module top; C#(D)::elem_t a; typedef C#(D)::elem_t alias_t; alias_t c; C#(C#(D)::elem_t) d; initial $display(a.m, c.m, d.x.m, C#(D)::s.m); endmodule\n"
    )));
    for member in ["a.n", "c.n", "d.x.n", "C#(D)::s.n"] {
        let errors = reported(&format!(
            "{SPECIALIZED}module top; C#(D)::elem_t a; typedef C#(D)::elem_t alias_t; alias_t c; C#(C#(D)::elem_t) d; initial $display({member}); endmodule\n"
        ));
        assert_eq!(errors.len(), 1, "{member}: {errors:?}");
        assert!(errors[0].contains("no member `n`"), "{member}: {errors:?}");
    }
}

#[test]
fn a_type_parameter_and_a_static_member_are_read_in_the_specialization_written() {
    // `C#(D)::T` and `CD::s` with `typedef C#(D) CD` read `T` as `D`, not as
    // the default `E` (§8.25.1).
    let prefix =
        format!("{SPECIALIZED}class F #(type T = E); static T s; endclass typedef C#(D) CD; ");
    clean(&resolve(&format!(
        "{prefix}module top; C#(D)::T v; initial $display(v.m, CD::s.m); endmodule\n"
    )));
    for member in ["v.n", "CD::s.n"] {
        let errors = reported(&format!(
            "{prefix}module top; C#(D)::T v; initial $display({member}); endmodule\n"
        ));
        assert_eq!(errors.len(), 1, "{member}: {errors:?}");
        assert!(errors[0].contains("no member `n`"), "{member}: {errors:?}");
    }
}

#[test]
fn an_inherited_member_is_read_in_the_specialization_the_extends_clause_writes() {
    clean(&resolve(&format!(
        "{SPECIALIZED}class Child extends C#(D); endclass class Far extends pk::P#(D); endclass class Deep extends Child; endclass module top; Child b; Far f; Deep g; initial $display(b.x.m, f.x.m, g.x.m, b.s.m); endmodule\n"
    )));
    for member in ["b.x.n", "f.x.n", "g.x.n"] {
        let errors = reported(&format!(
            "{SPECIALIZED}class Child extends C#(D); endclass class Far extends pk::P#(D); endclass class Deep extends Child; endclass module top; Child b; Far f; Deep g; initial $display({member}); endmodule\n"
        ));
        assert_eq!(errors.len(), 1, "{member}: {errors:?}");
        assert!(errors[0].contains("no member `n`"), "{member}: {errors:?}");
    }
}

#[test]
fn an_extends_clause_reads_a_nested_base_in_the_specialization_its_qualifier_writes() {
    // `C#(D)::Inner` is `Inner` read in `C#(D)` (§8.25.1, §8.23), in an
    // `extends` clause as in a declaration. Verilator 5.054 faults on the
    // clause (`Extended class is unresolved`), so the standard decides.
    let classes = "class D; int m; endclass class E; int n; endclass class C #(type T = E); class Inner; T x; static T s; endclass endclass class X extends C#(D)::Inner; endclass ";
    clean(&resolve(&format!(
        "{classes}module top; C#(D)::Inner decl; X ext; initial $display(decl.x.m, ext.x.m, X::s.m); endmodule\n"
    )));
    for member in ["decl.x.n", "ext.x.n", "X::s.n"] {
        let errors = reported(&format!(
            "{classes}module top; C#(D)::Inner decl; X ext; initial $display({member}); endmodule\n"
        ));
        assert_eq!(errors.len(), 1, "{member}: {errors:?}");
        assert!(errors[0].contains("no member `n`"), "{member}: {errors:?}");
    }
}

#[test]
fn a_derived_class_can_forward_its_type_parameter_to_its_base() {
    // The actual in the extends clause names the derived class's parameter
    // (§8.25, §8.26). Each specialization supplies its own inherited type.
    for (base, path) in [("C#(U)", "x"), ("pk::P#(.T(U))", "x"), ("C#(C#(U))", "x.x")] {
        let classes = format!(
            "{SPECIALIZED}package derived; class Mid #(type U = D) extends {base}; endclass endpackage\n"
        );
        let module = "module top; derived::Mid a; derived::Mid#(E) b;";
        clean(&resolve(&format!(
            "{classes}{module} initial $display(a.{path}.m, b.{path}.n); endmodule\n"
        )));
        one_error(
            &resolve(&format!(
                "{classes}{module} initial $display(b.{path}.m); endmodule\n"
            )),
            &["no member `m`"],
        );
    }
}

#[test]
fn an_extends_clause_is_checked_as_a_class_type() {
    let named = reported("class C #(int P = 1); endclass class X extends C#(.NOPE(2)); endclass\n");
    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].contains("NOPE"), "{named:?}");
    let bare = reported("class C #(int P); endclass class X extends C; endclass\n");
    assert_eq!(bare.len(), 1, "{bare:?}");
    assert!(bare[0].contains("no default specialization"), "{bare:?}");
    // A name the clause misses is reported once, not once per reading.
    let undeclared =
        reported("class C #(type T = int); endclass class X extends C#(Nope); endclass\n");
    assert_eq!(undeclared.len(), 1, "{undeclared:?}");
    clean(&resolve(
        "class C #(int P); endclass class X extends C#(2); endclass class Y extends C#(.P(3)); endclass\n",
    ));
}

#[test]
fn a_base_class_an_extends_clause_cannot_bind_is_reported_once() {
    // The clause is read when its base is bound and again when the class is
    // walked (§8.26). A name neither reading binds is reported once, at
    // the name in the clause, whichever way the lookup fails: not declared,
    // in the compilation unit and inside a module, declared after the
    // clause, or ambiguous between two wildcard imports.
    let not_declared = "`Missing` is not declared: no declaration in this scope, its enclosing scopes, `$unit` or a package import";
    for (program, line, name, message) in [
        (
            "class X extends Missing; endclass\nmodule top; endmodule\n",
            1,
            "Missing",
            not_declared,
        ),
        (
            "module top; class X extends Missing; endclass endmodule\n",
            1,
            "Missing",
            not_declared,
        ),
        (
            "class A extends B;\nendclass\nclass B extends A;\nendclass\nmodule top; endmodule\n",
            1,
            "B",
            "`B` is used before its declaration: the design element is declared at 3:1",
        ),
        (
            "package p; class A; endclass endpackage\npackage q; class A; endclass endpackage\nimport p::*;\nimport q::*;\nclass X extends A;\nendclass\nmodule top; endmodule\n",
            5,
            "A",
            "`A` is ambiguous: it is exported by `p` and `q`",
        ),
    ] {
        error_at(program, line, name, &[message]);
    }
    // Two clauses that miss the same name are each reported once, at
    // their own name.
    assert_eq!(
        reported(
            "class X extends Missing; endclass\nclass Y extends Missing; endclass\nmodule top; endmodule\n"
        ),
        [
            format!("t.sv:1:17: error: {not_declared}"),
            format!("t.sv:2:17: error: {not_declared}"),
        ]
    );
    // A later base of an interface class that misses is reported once, at
    // its own name, as the first base is (§8.26).
    error_at(
        "interface class Root; endclass\ninterface class A extends Root, Missing; endclass\nmodule top; endmodule\n",
        2,
        "Missing",
        &[not_declared],
    );
    assert_eq!(
        reported(
            "interface class Root; endclass\ninterface class A extends Root, Missing; endclass\nmodule top; endmodule\n"
        ),
        [format!("t.sv:2:33: error: {not_declared}")]
    );
    // A base that binds and is refused for another reason is reported
    // once, as before.
    error_at(
        "typedef int T;\nclass X extends T; endclass\nmodule top; endmodule\n",
        2,
        "T",
        &["`T` is not a class and cannot be extended"],
    );
}

#[test]
fn an_interface_array_is_distributed_over_an_array_of_instances() {
    // Each instance of an array takes one element of the interface array
    // connected to its port, by position as by name (§23.3.3.5, §25.3).
    for connection in ["a", ".p(a)"] {
        let design = resolve(&format!(
            "interface bus; wire x; endinterface\nmodule leaf(bus p); wire w = p.x; endmodule\nmodule top; bus a[4](); leaf u[4]({connection}); endmodule"
        ));
        clean(&design);
        assert_eq!(
            target(&design, "p.x"),
            interface_member(&design, "bus", "x")
        );
    }
    // The dimensions may be two, and each may be written as a size or as a
    // range.
    for (array, instances) in [("[2][2]", "[2][2]"), ("[0:3]", "[4]"), ("[3:0]", "[3:0]")] {
        clean(&resolve(&format!(
            "interface bus; wire x; endinterface\nmodule leaf(bus p); wire w = p.x; endmodule\nmodule top; bus a{array}(); leaf u{instances}(a); endmodule"
        )));
    }
    // An actual with the dimensions of the port goes to every instance: a
    // scalar interface, one element of an array, or a subarray of one.
    for (array, actual) in [
        ("", "a"),
        ("[2]", "a[0]"),
        ("[2]", "a[0:1]"),
        ("[2][2]", "a[0]"),
        ("[2][2]", "a[1][0:1]"),
        ("[2][2]", "a[0:1][0]"),
    ] {
        clean(&resolve(&format!(
            "interface bus; wire x; endinterface\nmodule leaf(bus p); wire w = p.x; endmodule\nmodule top; bus a{array}(); leaf u[2](.p({actual})); endmodule"
        )));
    }
    // An array of interface ports takes one subarray to each instance, and
    // a whole array where the port alone has its dimensions.
    for (formal, reads, array, instances, connection) in [
        ("bus p[2]", "wire w = p[0].x;", "[2][2]", "[2]", "a"),
        ("bus p[2]", "wire w = p[0].x;", "[2][2]", "[2]", ".p(a)"),
        (
            "bus p[2]",
            "wire w = p[0].x;",
            "[2][2][2]",
            "[2][2]",
            ".p(a)",
        ),
        ("bus p[2]", "wire w = p[0].x;", "[2]", "[2]", ".p(a)"),
        (
            "bus p[2]",
            "wire w = p[0].x;",
            "[2][2][2]",
            "[2]",
            ".p(a[0])",
        ),
    ] {
        clean(&resolve(&format!(
            "interface bus; wire x; endinterface\nmodule leaf({formal}); {reads} endmodule\nmodule top; bus a{array}(); leaf u{instances}({connection}); endmodule"
        )));
    }
    // A modport selects the view of each element (§25.5).
    let design = resolve(concat!(
        "interface bus; wire x; modport m (input x); endinterface\n",
        "module leaf(bus.m p); wire w = p.x; endmodule\n",
        "module top; bus a[2](); leaf u[2](a.m); endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "p.x"),
        interface_member(&design, "bus", "x")
    );
    let design = resolve(concat!(
        "interface bus; wire x, hidden; modport m (input x); endinterface\n",
        "module leaf(interface p); wire w = p.x, z = p.hidden; endmodule\n",
        "module top; bus a[2](); leaf u[2](.p(a.m)); endmodule\n",
    ));
    one_error(
        &design,
        &["`hidden` is not declared in modport `m` of interface `bus`, the port `p` names (p.hidden)"],
    );
    // A generic port, an interface port forwarded through an array port of
    // the instantiating element, an implicit `.name` connection, and a data
    // port beside the interface port.
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(interface p); wire w = p.x; endmodule\n",
        "module top; bus a[4](); leaf u[4](a); endmodule\n",
    )));
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p); wire w = p.x; endmodule\n",
        "module mid(bus q[2]); leaf u[2](q); endmodule\n",
        "module top; bus a[2](); mid v(.q(a)); endmodule\n",
    )));
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p, input logic c); wire w = p.x & c; endmodule\n",
        "module top; bus p[2](); logic c; leaf u[2](.p, .c(c)); endmodule\n",
    )));
    // A scalar interface port forwarded to each instance, and an ordered
    // connection in a generate block.
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p); wire w = p.x; endmodule\n",
        "module mid(bus q); leaf u[2](q); endmodule\n",
        "module top; bus a(); mid v(.q(a)); endmodule\n",
    )));
    clean(&resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p, input logic c); wire w = p.x & c; endmodule\n",
        "module top; if (1) begin : g bus a[2](); leaf u[2](a, 1'b0); end endmodule\n",
    )));
    // The other rules of a connection apply as before: the port takes its
    // interface only, an index needs a dimension, and the actual shall not
    // resolve through an arrayed instance (§25.3).
    one_error(
        &resolve(concat!(
            "interface bus_a; wire x; endinterface interface bus_b; wire x; endinterface\n",
            "module leaf(bus_a p); endmodule\n",
            "module top; bus_b b[2](); leaf u[2](.p(b)); endmodule\n",
        )),
        &["`b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
    );
    one_error(
        &resolve(concat!(
            "interface bus; wire x; endinterface\n",
            "module leaf(bus p); wire w = p.x; endmodule\n",
            "module top; bus a[2](); leaf u[2](.p(a[0][1])); endmodule\n",
        )),
        &["instance array `a` requires 1 index, found 2 (a[0][1])"],
    );
    one_error_at(
        concat!(
            "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
            "module holder; bus_a a(); endmodule\n",
            "module leaf(bus_a p); assign p.x = 1; endmodule\n",
            "module top; holder h[2](); leaf u[4](.p(h[0].a)); endmodule\n",
        ),
        4,
        "h[0]",
        &[resolves_through(
            "h[0].a",
            "arrayed instance `h`",
            "p",
            "leaf",
        )],
    );
}

#[test]
fn a_mismatch_between_an_interface_array_and_an_array_of_instances_is_reported() {
    // `@` marks the name the mismatch is reported at.
    let connect = |formal: &str, top: &str| {
        let column = format!("module top; {top}")
            .find('@')
            .map_or(0, |at| at + 1);
        let member = match formal.matches('[').count() {
            2 => "p[0][0].x",
            1 => "p[0].x",
            _ => "p.x",
        };
        let design = resolve(&format!(
            "interface bus; wire x; modport m (input x); endinterface\nmodule leaf({formal}); wire w = {member}; endmodule\nmodule top; {} endmodule\n",
            top.replace('@', "")
        ));
        (column, design)
    };
    // The actual has dimensions that neither the instance array nor the
    // port takes (§23.3.3.5).
    for (formal, top, written, dimensions, takes) in [
        (
            "bus p",
            "bus a[2][2](); leaf u[2](@a);",
            "a",
            "2 dimensions",
            "takes 1 dimension and the port `p` of `leaf` takes none",
        ),
        (
            "bus p",
            "bus a[2][2](); leaf u[2](.p(@a[0:1]));",
            "a[0:1]",
            "2 dimensions",
            "takes 1 dimension and the port `p` of `leaf` takes none",
        ),
        (
            "bus p",
            "bus a[2](); leaf u[2][2](@a);",
            "a",
            "1 dimension",
            "takes 2 dimensions and the port `p` of `leaf` takes none",
        ),
        (
            "bus p[2]",
            "bus a[2][2][2](); leaf u[2](@a);",
            "a",
            "3 dimensions",
            "takes 1 dimension and the port `p` of `leaf` takes 1 dimension",
        ),
        (
            "bus p[2]",
            "bus a[2][2][2](); leaf u[2](.p(@a[0:1]));",
            "a[0:1]",
            "3 dimensions",
            "takes 1 dimension and the port `p` of `leaf` takes 1 dimension",
        ),
        (
            "bus p[2][2]",
            "bus a[2][2][2](); leaf u[2][2](.p(@a));",
            "a",
            "3 dimensions",
            "takes 2 dimensions and the port `p` of `leaf` takes 2 dimensions",
        ),
    ] {
        let (column, design) = connect(formal, top);
        one_error(
            &design,
            &[&format!(
                "t.sv:3:{column}: error: `{written}` is an array of {dimensions}; the instance array `u` of `leaf` {takes} ({written})"
            )],
        );
    }
    // A dimension the instance array takes has another size than the
    // instance array's, as the elaboration plan reads their constant
    // expressions, a parameter's value included.
    for (top, written, elements, has) in [
        (
            "bus a[4](); leaf u[3](@a);",
            "a",
            "4 elements",
            "3 instances",
        ),
        (
            "bus a[2](); leaf u[4](@a);",
            "a",
            "2 elements",
            "4 instances",
        ),
        (
            "bus a[0:3](); leaf u[1:0](.p(@a));",
            "a",
            "4 elements",
            "2 instances",
        ),
        (
            "bus a[2](); leaf u[3](.p(@a[0:1]));",
            "a[0:1]",
            "2 elements",
            "3 instances",
        ),
        (
            "bus a[4](); leaf u[3](a.@m);",
            "a.m",
            "4 elements",
            "3 instances",
        ),
        (
            "bus a[2](); leaf u[3](.p(@a[0+:2]));",
            "a[0+:2]",
            "2 elements",
            "3 instances",
        ),
        (
            "parameter N = 3; bus a[4](); leaf u[N](@a);",
            "a",
            "4 elements",
            "3 instances",
        ),
        (
            "parameter M = 4; bus a[M](); leaf u[3](@a);",
            "a",
            "4 elements",
            "3 instances",
        ),
    ] {
        let (column, design) = connect("bus p", top);
        one_error(
            &design,
            &[&format!(
                "t.sv:3:{column}: error: `{written}` is an array of {elements}; the instance array `u` of `leaf` has {has} ({written})"
            )],
        );
    }
    // At an array port, only the dimensions the instance array takes are
    // compared, not those the port takes.
    let (column, design) = connect("bus p[2]", "bus a[4][2](); leaf u[2](.p(@a));");
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{column}: error: `a` is an array of 4 elements; the instance array `u` of `leaf` has 2 instances (a)"
        )],
    );
    // The sizes are read in each instance of the element that encloses the
    // instantiation, a parameter overridden there included; the instances
    // connected wrongly are named unless all of them are.
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p); wire w = p.x; endmodule\n",
        "module mid #(parameter N = 3); bus a[3](); leaf u[N](a); endmodule\n",
        "module p1; mid m(); endmodule\n",
        "module p2; mid #(.N(4)) m(); endmodule\n",
        "module top; p1 x(); p2 y(); endmodule\n",
    ));
    one_error(
        &design,
        &["t.sv:3:54: error: `a` is an array of 3 elements; the instance array `u` of `leaf` has 4 instances (a in the instance `top.y.m.u`)"],
    );
    // The sizes of a multidimensional array of instances are not compared:
    // the elaboration plan reads none yet, so the count is.
    for top in [
        "bus a[2][4](); leaf u[2][3](a);",
        "bus a[4][2](); leaf u[2][3](a[0:1]);",
    ] {
        let (_, design) = connect("bus p", top);
        clean(&design);
    }
    // A slice as wide as the instance array distributes over it.
    for (formal, top) in [
        ("bus p", "bus a[4](); leaf u[2](.p(a[0:1]));"),
        ("bus p", "bus a[4](); leaf u[2](.p(a[1-:2]));"),
        ("bus p", "bus a[-1:0](); leaf u[2](a);"),
        ("bus p[2]", "bus a[4][2](); leaf u[2](.p(a[0:1]));"),
    ] {
        let (_, design) = connect(formal, top);
        clean(&design);
    }
    // The dimensions the port itself takes are compared with their own
    // sizes, as at any array port.
    let (column, design) = connect("bus p[2]", "bus a[2][3](); leaf u[2](.p(@a));");
    one_error(
        &design,
        &[&format!(
            "t.sv:3:{column}: error: `a` is an array of 2x3 elements, of which the instance array `u` of `leaf` takes 1 dimension; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"
        )],
    );
    // Without the array of instances, the array still needs its index.
    let design = resolve(concat!(
        "interface bus; wire x; endinterface\n",
        "module leaf(bus p); wire w = p.x; endmodule\n",
        "module top; bus a[2](); leaf u(a); endmodule\n",
    ));
    one_error(
        &design,
        &["t.sv:3:32: error: instance array `a` requires an index (a)"],
    );
}

#[test]
fn a_hierarchical_interface_array_is_sized_in_its_declaring_instance() {
    for (actual, declaration) in [
        ("top.a", "bus a[N]();"),
        ("top.h.a", "holder #(.N(N)) h();"),
    ] {
        let program = |count| {
            format!(
                "interface bus; wire x; endinterface\n\
                 module leaf(bus p); wire w = p.x; endmodule\n\
                 module holder #(parameter N = 1); bus a[N](); endmodule\n\
                 module mid; localparam N = {count}; leaf u[N]({actual}); endmodule\n\
                 module top; localparam N = 4; {declaration} mid m(); endmodule"
            )
        };
        one_error_at(&program(3), 4, "a);", &[format!(
            "`{actual}` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances ({actual})"
        )]);
        clean(&resolve(&program(4)));
    }
    // One static sibling declaration has a different parameter value in
    // each generate iteration. Pair each connection with its own sibling.
    let program = |width| {
        format!(
            "interface bus; wire x; endinterface\n\
             module leaf(bus p); wire w = p.x; endmodule\n\
             module holder #(parameter N); bus a[N](); endmodule\n\
             module mid #(parameter N); leaf u[N](h.a); endmodule\n\
             module pair #(parameter N); holder #(.N(N)) h(); mid #(.N({width})) m(); endmodule\n\
             module top; for (genvar i = 3; i <= 4; i++) begin : g pair #(.N(i)) v(); end endmodule"
        )
    };
    clean(&resolve(&program("N")));
    one_error_at(&program("3"), 4, "a);", &[
        "`h.a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (h.a)".into()
    ]);
}

#[test]
fn an_upward_name_in_a_cell_override_is_read_through_the_configured_bindings() {
    // IEEE 1800-2017 §33.4.3: a name is read starting in the parent scope of
    // each instance, and §23.8 finds `s` in the instance that encloses it.
    // A binding that gives `s` another definition takes its `SIZE` away:
    // the name is reported at `SIZE`, in each parent scope that reads it.
    let program = concat!(
        "module sized; parameter SIZE=3; endmodule\n",
        "module empty; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "module left_m; leaf a(); endmodule\n",
        "module right_m; leaf b(); endmodule\n",
        "module top; sized s(); left_m l(); right_m r(); endmodule\n",
        "config cfg; design top;\n",
        "  cell leaf use leaf.W(s.SIZE);\n",
        "endconfig\n",
    );
    clean(&resolve(program));
    let missing = [
        "the configuration binds the instance `s` to module `empty`",
        "which does not declare `SIZE` (s.SIZE)",
        "(when read in module `left_m`, module `right_m`)",
    ];
    for binding in ["  instance top.s use empty;\n", "  cell sized use empty;\n"] {
        let bound = program.replace("endconfig", &format!("{binding}endconfig"));
        let expected: Vec<String> = missing.iter().map(ToString::to_string).collect();
        one_error_at(&bound, 8, "SIZE)", &expected);
    }
}

#[test]
fn an_upward_name_in_a_cell_override_is_read_only_in_the_configured_design() {
    // `design top;` excludes `spare`, so its instance of `left_m` is not read.
    let program = concat!(
        "module sized; parameter SIZE=3; endmodule\n",
        "module leaf #(parameter W=1) (); endmodule\n",
        "module left_m; leaf a(); endmodule\n",
        "module right_m; leaf b(); endmodule\n",
        "module top; sized s(); left_m l(); right_m r(); endmodule\n",
        "module spare; left_m l(); endmodule\n",
        "config cfg; design top;\n",
        "  cell leaf use leaf.W(s.SIZE);\n",
        "endconfig\n",
    );
    clean(&resolve(program));
}

#[test]
fn a_value_that_reads_alike_in_every_parent_is_checked_when_generate_activity_is_unknown() {
    // The activity of `g` cannot be established, but a literal, a local
    // parameter of the configuration and a type keyword read the same in
    // every parent (§33.4.3).
    let program = |decl: &str, value: &str| {
        format!(
            "module leaf #(parameter W=1, parameter type T=logic) (); endmodule\n\
             module mid #(parameter EN=0) (); if (EN) begin : g leaf b(); end endmodule\n\
             module top; leaf a(); mid m(); endmodule\n\
             config cfg; {decl}\n  design top;\n  instance top.m use .EN(1);\n  cell leaf use {value};\n\
             endconfig\n"
        )
    };
    clean(&resolve(&program("", "leaf.W(2)")));
    clean(&resolve(&program("localparam K=2;", "leaf.W(K)")));
    clean(&resolve(&program("", "leaf.T(int)")));
    // A name read in the parent depends on which parent is selected.
    let rendered = rendered(&resolve(&program("", "leaf.W(SIZE)")));
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("cannot determine generate activity")),
        "{rendered:#?}"
    );
}

#[test]
fn a_scope_qualifier_specializes_defaults_inherited_types_and_nested_classes() {
    // Each read selects `m` of `D` and rejects `n` of the default `E` (§8.25.1, §8.26).
    let forms = [
        // A default that names another parameter.
        (
            "class C #(type T = E, type U = T); endclass ",
            "C#(D)::U v; ",
            "v",
        ),
        // A type and a static property inherited through `extends Base#(U)`.
        (
            "class Base #(type T = E); static T s; typedef T elem_t; endclass \
             class C #(type U = E) extends Base#(U); endclass ",
            "C#(D)::elem_t v; ",
            "v",
        ),
        (
            "class Base #(type T = E); static T s; typedef T elem_t; endclass \
             class C #(type U = E) extends Base#(U); endclass ",
            "C#(D)::T v; ",
            "v",
        ),
        (
            "class Base #(type T = E); static T s; typedef T elem_t; endclass \
             class C #(type U = E) extends Base#(U); endclass ",
            "",
            "C#(D)::s",
        ),
        // A typedef keeps its specialization across a package qualifier.
        (
            "class C #(type T = E); typedef T elem_t; endclass \
             package p; typedef C#(D) CD; endpackage ",
            "p::CD::T v; ",
            "v",
        ),
        (
            "class C #(type T = E); typedef T elem_t; endclass \
             package p; typedef C#(D) CD; endpackage ",
            "typedef p::CD::elem_t elem_t; elem_t v; ",
            "v",
        ),
        // A nested class reached through the specialization.
        (
            "class C #(type T = E); class Inner; T x; endclass endclass ",
            "C#(D)::Inner v; ",
            "v.x",
        ),
    ];
    for (classes, declaration, value) in forms {
        clean(&resolve(&format!(
            "{SPECIALIZED_BASE}{classes}module top; {declaration}initial $display({value}.m); endmodule\n"
        )));
        let errors = reported(&format!(
            "{SPECIALIZED_BASE}{classes}module top; {declaration}initial $display({value}.n); endmodule\n"
        ));
        assert_eq!(errors.len(), 1, "{classes}{declaration}{value}: {errors:?}");
        assert!(errors[0].contains("no member `n`"), "{errors:?}");
    }
}

#[test]
fn nested_class_members_use_the_enclosing_specialization() {
    // A nested class belongs to the specialization of its outer class (§8.23, §8.25).
    let classes = "class C #(type T = E); \
                   class Inner; T x; static T s; endclass \
                   Inner i; typedef Inner Alias; Alias a; static Inner si; endclass";
    let top = format!("{SPECIALIZED_BASE}{classes} module top; C#(D) v;");
    for value in ["v.i.x", "v.a.x", "C#(D)::si.x", "C#(D)::Inner::s"] {
        let source = |member| format!("{top} initial $display({value}.{member}); endmodule");
        clean(&resolve(&source("m")));
        let errors = reported(&source("n"));
        assert_eq!(errors.len(), 1, "{value}: {errors:?}");
        assert!(errors[0].contains("no member `n`"), "{value}: {errors:?}");
    }
}

#[test]
fn nested_and_enclosing_classes_can_specialize_the_same_base_independently() {
    // The inherited property belongs to the specialization in the inner
    // class's extends clause (§8.23, §8.26).
    for base in ["B#(E)", "B#()"] {
        let top = format!(
            "{SPECIALIZED_BASE}class B #(type X=E); static X s; X x; endclass \
            class C #(type T=E) extends B#(T); class Inner extends {base}; endclass \
            Inner i; endclass module top; C#(D) v;"
        );
        for value in ["v.i.x", "C#(D)::Inner::s"] {
            let source = |member| format!("{top} initial $display({value}.{member}); endmodule");
            clean(&resolve(&source("n")));
            let errors = reported(&source("m"));
            assert_eq!(errors.len(), 1, "{value}: {errors:?}");
            assert!(errors[0].contains("no member `m`"), "{value}: {errors:?}");
        }
    }
}

// ---- a base class named through a typedef (§6.18, §8.26)

/// The element named `name`, wherever it is declared.
fn named_element(design: &Design, name: &str) -> usize {
    design
        .elements()
        .iter()
        .position(|element| element.name == name)
        .unwrap_or_else(|| panic!("no element {name:?}"))
}

#[test]
fn a_class_extends_a_typedef_of_a_class_type() {
    // A typedef of a class type is another name of that type (§6.18), so
    // the base an `extends` clause names through one is the class it names
    // (§8.26): by its simple name, through another typedef, as a nested
    // class and through its package.
    let head = concat!(
        "class D; int m; static int s; endclass\n",
        "class C; class Inner; int r; endclass endclass\n",
        "package p; class P; int q; endclass typedef P B; endpackage\n",
    );
    for (alias, clause, base, member) in [
        ("typedef D B;\n", "class X extends B;", "D", "m"),
        (
            "typedef D A; typedef A B;\n",
            "class X extends B;",
            "D",
            "m",
        ),
        ("typedef C::Inner B;\n", "class X extends B;", "Inner", "r"),
        ("", "class X extends p::B;", "P", "q"),
    ] {
        let program = format!(
            "{head}{alias}{clause} function int f(); return {member} + super.{member}; endfunction endclass\n\
             class Y extends X; endclass\n\
             module top; X v; Y w; initial $display(v.{member}, w.{member}, v.f()); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        let derived = named_element(&design, "X");
        let base = named_element(&design, base);
        assert_eq!(
            design.element_by_id(derived).base,
            Some(base),
            "{alias}{clause}"
        );
        assert_eq!(
            design.element_by_id(named_element(&design, "Y")).base,
            Some(derived),
            "{alias}{clause}"
        );
        let members = design.symbols_of(design.element_by_id(base).scope);
        for path in [format!("v.{member}"), format!("w.{member}")] {
            assert_eq!(
                target(&design, &path),
                Target::Member(members[member]),
                "{alias}{clause}: {path}"
            );
        }
        // The inherited member is read by name and through `super` in the
        // derived class as well.
        assert_eq!(
            target(&design, member),
            Target::Symbol(members[member]),
            "{alias}{clause}: {member}"
        );
        assert_eq!(
            target(&design, &format!("super.{member}")),
            Target::Symbol(members[member]),
            "{alias}{clause}: super.{member}"
        );
    }
    // A static property of the base is reached through the derived class.
    let design = resolve(concat!(
        "class D; static int s; endclass\n",
        "typedef D B;\n",
        "class X extends B; endclass\n",
        "module top; initial $display(X::s); endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "X::s"),
        Target::Symbol(
            design.symbols_of(design.element_by_id(named_element(&design, "D")).scope)["s"]
        )
    );
    // The typedef and the derived class declared in a module, where the
    // class is declared beside them or brought in by a wildcard import.
    for (head, class) in [
        ("module holder;\n", "class D; int m; endclass\n"),
        (
            "package q; class D; int m; endclass endpackage\nmodule holder; import q::*;\n",
            "",
        ),
    ] {
        let design = resolve(&format!(
            "{head}{class}\
             typedef D B;\n\
             class X extends B; int q; endclass\n\
             X v;\n\
             initial $display(v.m, v.q);\n\
             endmodule\n\
             module top; holder u(); endmodule\n"
        ));
        clean(&design);
        assert_eq!(
            design.element_by_id(named_element(&design, "X")).base,
            Some(named_element(&design, "D")),
            "{head}"
        );
    }
    // A class of a package extends a typedef of the package.
    let design = resolve(concat!(
        "package p;\n",
        "  class D; int m; endclass\n",
        "  typedef D B;\n",
        "  class X extends B; int q; endclass\n",
        "endpackage\n",
        "module top; p::X v; initial $display(v.m, v.q); endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        design.element_by_id(named_element(&design, "X")).base,
        Some(named_element(&design, "D"))
    );
    // A type the base declares is one the derived class declares with, and
    // a typedef the base declares names a base class in its turn.
    let design = resolve(concat!(
        "class D2; int r; endclass\n",
        "class D; typedef int T; typedef D2 U; endclass\n",
        "typedef D B;\n",
        "class X extends B; T v; endclass\n",
        "class Y extends X::U; endclass\n",
        "module top; X x; Y y; initial $display(x.v, y.r);\n",
    ));
    clean(&design);
    let d = design.element_by_id(named_element(&design, "D")).scope;
    assert_eq!(
        target(&design, "T"),
        Target::Symbol(design.symbols_of(d)["T"])
    );
    assert_eq!(
        target(&design, "X::U"),
        Target::Symbol(design.symbols_of(d)["U"])
    );
    assert_eq!(
        design.element_by_id(named_element(&design, "Y")).base,
        Some(named_element(&design, "D2"))
    );
    assert_eq!(
        target(&design, "y.r"),
        Target::Member(
            design.symbols_of(design.element_by_id(named_element(&design, "D2")).scope)["r"]
        )
    );
}

#[test]
fn a_class_extends_a_typedef_of_a_specialization() {
    // `typedef C#(D) B` names the specialization `C#(D)` (§6.18, §8.25), so
    // a class extending `B` inherits it: a member of a value whose type is
    // `T` is read in `D`, and one only the default `E` declares is reported
    // (§8.26). Each read selects `m` and rejects `n`.
    for (alias, clause) in [
        ("typedef C#(D) B;\n", "class X extends B; endclass\n"),
        (
            "typedef C#(D) A; typedef A B;\n",
            "class X extends B; endclass\n",
        ),
        (
            "package p; typedef C#(D) B; endpackage\n",
            "class X extends p::B; endclass\n",
        ),
        // A typedef of a parameterized class, named through the
        // specialization that gives its type parameter a class.
        (
            "class Outer #(type U = D); typedef C#(U) B; endclass\n",
            "class X extends Outer#(D)::B; endclass\n",
        ),
    ] {
        let classes = format!("{SPECIALIZED}{alias}{clause}class Y extends X; endclass\n");
        let module = "module top; X v; Y w;";
        clean(&resolve(&format!(
            "{classes}{module} initial $display(v.x.m, w.x.m, v.s.m, X::s.m, Y::s.m); endmodule\n"
        )));
        for member in ["v.x.n", "w.x.n", "v.s.n", "X::s.n", "Y::s.n"] {
            let errors = reported(&format!(
                "{classes}{module} initial $display({member}); endmodule\n"
            ));
            assert_eq!(errors.len(), 1, "{alias}{clause}{member}: {errors:?}");
            assert!(errors[0].contains("no member `n`"), "{member}: {errors:?}");
        }
    }
    // A nested class of a specialization, named through a typedef.
    let classes = format!(
        "{SPECIALIZED_BASE}class C #(type T = E); class Inner; T x; endclass endclass\n\
         typedef C#(D)::Inner B;\nclass X extends B; endclass\n"
    );
    clean(&resolve(&format!(
        "{classes}module top; X v; initial $display(v.x.m); endmodule\n"
    )));
    let errors = reported(&format!(
        "{classes}module top; X v; initial $display(v.x.n); endmodule\n"
    ));
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].contains("no member `n`"), "{errors:?}");
}

#[test]
fn a_nested_class_extends_a_typedef_in_the_specialization_of_its_outer_class() {
    // A typedef declared in a parameterized class names a type of each
    // specialization of that class (§8.25.1), so a nested class extending
    // it inherits the one its outer class is given (§8.23, §8.26).
    let classes = "class Outer #(type U = D); typedef C#(U) B; class Inner extends B; endclass Inner i; endclass ";
    let top = format!("{SPECIALIZED}{classes}module top; Outer#(D) a; Outer#(E) b;");
    for (value, member) in [("a.i.x", "m"), ("b.i.x", "n")] {
        clean(&resolve(&format!(
            "{top} initial $display({value}.{member}); endmodule\n"
        )));
    }
    for (value, member) in [("a.i.x", "n"), ("b.i.x", "m")] {
        let errors = reported(&format!(
            "{top} initial $display({value}.{member}); endmodule\n"
        ));
        assert_eq!(errors.len(), 1, "{value}.{member}: {errors:?}");
        assert!(
            errors[0].contains(&format!("no member `{member}`")),
            "{errors:?}"
        );
    }
}

#[test]
fn a_typedef_of_a_type_that_is_not_a_class_cannot_be_extended() {
    // `extends` takes a class type (§8.26). A typedef names the type it is
    // declared with (§6.18), and when that is no class the clause is
    // reported at the name it writes.
    for (alias, clause, line, name) in [
        ("typedef int B;\n", "class X extends B; endclass", 2, "B"),
        (
            "typedef struct { int q; } B;\n",
            "class X extends B; endclass",
            2,
            "B",
        ),
        (
            "typedef int A;\ntypedef A B;\n",
            "class X extends B; endclass",
            3,
            "B",
        ),
        (
            "package p; typedef int B; endpackage\n",
            "class X extends p::B; endclass",
            2,
            "p::B",
        ),
    ] {
        let program = format!("{alias}{clause}\nmodule top; initial $display(1); endmodule\n");
        error_at(
            &program,
            line,
            name,
            &[&format!("`{name}` is not a class and cannot be extended")],
        );
    }
}

const SPECIALIZED_BASE: &str = "class D; int m; endclass\nclass E; int n; endclass\n";

// ---- a class that extends itself or a class derived from it (§8.13)

/// `resolve(program)`, failing when name resolution has not returned in
/// time: a walk of the base classes that meets a cycle and does not stop
/// hangs instead of failing.
fn resolved(program: &str) -> Design {
    const LIMIT: Duration = Duration::from_secs(30);
    let program = program.to_owned();
    let (sent, received) = mpsc::channel();
    thread::spawn(move || {
        let _ = sent.send(resolve(&program));
    });
    received
        .recv_timeout(LIMIT)
        .expect("name resolution did not return")
}

#[test]
fn a_class_that_extends_itself_is_reported_at_the_name_in_the_clause() {
    // A derived class extends a class other than itself (§8.13). One whose
    // `extends` clause names itself is reported at the name in the clause:
    // by its simple name, as an interface class and through its package.
    for (program, line, at) in [
        (
            "class A extends A;\nendclass\nmodule top; endmodule\n",
            1,
            "A;",
        ),
        (
            "interface class A extends A; endclass\nmodule top; endmodule\n",
            1,
            "A;",
        ),
        (
            "package p; class A extends p::A; endclass endpackage\nmodule top; endmodule\n",
            1,
            "A;",
        ),
    ] {
        error_at(
            program,
            line,
            at,
            &["`A` extends itself: a class cannot be its own base class"],
        );
    }
    // A parameter assignment written on the name leaves the cycle.
    let cycle = "`A` extends itself: a class cannot be its own base class";
    let design = resolve("class A extends A#(1); endclass\nmodule top; endmodule\n");
    assert_eq!(
        rendered(&design)
            .iter()
            .filter(|line| line.contains(cycle))
            .collect::<Vec<_>>(),
        ["t.sv:1:17: error: `A` extends itself: a class cannot be its own base class"],
        "{design}"
    );
    // The base stays bound, and the name in the clause resolves.
    assert_eq!(
        design.element_by_id(named_element(&design, "A")).base,
        Some(named_element(&design, "A"))
    );
    assert!(matches!(target(&design, "A"), Target::Symbol(_)));
}

#[test]
fn a_cycle_of_extends_clauses_is_reported_once_naming_its_classes() {
    // A cycle of `extends` clauses has no base class (§8.13). It is reported
    // once, at the name in the clause of the class of the cycle that is
    // declared first, whichever of the two is written first.
    let two = "`A` extends `B`, which extends `A`: a class cannot extend a class derived from it";
    error_at(
        "module top;\n  class A extends B; endclass\n  class B extends A; endclass\nendmodule\n",
        2,
        "B;",
        &[two],
    );
    let reversed =
        "`B` extends `A`, which extends `B`: a class cannot extend a class derived from it";
    error_at(
        "module top;\n  class B extends A; endclass\n  class A extends B; endclass\nendmodule\n",
        2,
        "A;",
        &[reversed],
    );
    // The clause is reported at its last name, not at its qualifier.
    error_at(
        "package p; class B extends q::A; endclass endpackage\npackage q; class A extends p::B; endclass endpackage\nmodule top; endmodule\n",
        1,
        "A;",
        &[reversed],
    );
    // Nested classes.
    error_at(
        "module top;\n  class Outer;\n    class A extends B; endclass\n    class B extends A; endclass\n  endclass\nendmodule\n",
        3,
        "B;",
        &[two],
    );
    // Three classes across packages, and a class that extends one of the
    // cycle without being in it: the cycle is named, and `D` is not.
    let design = resolve(concat!(
        "package p; class A extends q::B; endclass endpackage\n",
        "package q; class B extends r::C; endclass endpackage\n",
        "package r; class C extends p::A; endclass endpackage\n",
        "class D extends p::A; endclass\n",
        "module top; endmodule\n",
    ));
    assert_eq!(
        rendered(&design),
        ["t.sv:1:31: error: `A` extends `B`, which extends `C`, which extends `A`: a class cannot extend a class derived from it"],
    );
    for (derived, base) in [("A", "B"), ("B", "C"), ("C", "A"), ("D", "A")] {
        assert_eq!(
            design.element_by_id(named_element(&design, derived)).base,
            Some(named_element(&design, base)),
            "{derived}"
        );
    }
    // Two cycles in one design are two reports.
    let design = resolve(concat!(
        "module top;\n",
        "  class A extends B; endclass\n  class B extends A; endclass\n",
        "  class C extends C; endclass\n",
        "endmodule\n"
    ));
    assert_eq!(rendered(&design).len(), 2, "{design}");
}

#[test]
fn an_interface_class_checks_every_extends_target_for_cycles() {
    // Each base in the list can close a cycle (§8.13, §8.26). Point at the
    // name on the cycle, including when its base is qualified or specialized.
    error_at(
        "interface class B; endclass\ninterface class A extends B, A; endclass\nmodule top; endmodule\n",
        2,
        "A;",
        &["`A` extends itself: a class cannot be its own base class"],
    );
    error_at(
        concat!(
            "package p; interface class B; endclass\n",
            "  interface class A #(type T = int) extends B, p::A#(int); endclass endpackage\n",
            "module top; endmodule\n",
        ),
        2,
        "A#(int)",
        &["`A` extends itself: a class cannot be its own base class"],
    );
    error_at(
        concat!(
            "module top;\n",
            "  interface class Root; endclass\n",
            "  interface class A extends Root, B; endclass\n",
            "  interface class B extends A; endclass\n",
            "endmodule\n",
        ),
        3,
        "B;",
        &["`A` extends `B`, which extends `A`: a class cannot extend a class derived from it"],
    );
}

#[test]
fn a_base_named_by_a_class_header_type_parameter_depends_on_the_specialization() {
    // T is the formal of I (§8.25), including when a class named T in the
    // enclosing scope would close a cycle. Its default can be overridden, so
    // it supplies no fixed base of the generic declaration. An interface
    // class shall not extend a type parameter, even if it resolves to an
    // interface class (§8.26.4), which is reported at the name; Verilator
    // 5.054 accepts the program.
    for outer in ["interface class T extends I#(Extra); endclass", ""] {
        for (bases, first_base) in [("Root, T", Some("Root")), ("T, Root", None)] {
            let design = resolve(&format!(
                "module top;\n\
                 interface class Root; endclass\n\
                 interface class Extra; endclass\n\
                 interface class I #(type T = Extra) extends {bases}; endclass\n\
                 {outer}\n\
                 I#(Extra) h;\n\
                 endmodule\n"
            ));
            let header = format!("interface class I #(type T = Extra) extends {bases}; endclass");
            let column = header.find("extends ").unwrap() + 8 + bases.find('T').unwrap() + 1;
            one_error(
                &design,
                &[
                    &format!("t.sv:4:{column}: error:"),
                    "`T` is a type parameter; a class shall not implement a type parameter, nor shall an interface class extend one, even if it resolves to an interface class (§8.26.4)",
                ],
            );
            let class = design.element_by_id(named_element(&design, "I"));
            assert_eq!(
                target(&design, "T"),
                Target::Symbol(design.symbols_of(class.scope)["T"])
            );
            assert_eq!(
                class.base,
                first_base.map(|name| named_element(&design, name))
            );
        }
    }
}

#[test]
fn a_value_parameter_in_the_class_header_cannot_name_a_base_class() {
    error_at(
        concat!(
            "module top;\n",
            "  interface class T; endclass\n",
            "  interface class I #(int T = 1) extends T; endclass\n",
            "endmodule\n",
        ),
        3,
        "T;",
        &["`T` is not a class and cannot be extended"],
    );
}

#[test]
fn a_diamond_of_specialized_interface_bases_is_legal() {
    // A shared ancestor is legal (§8.26). Each base has its own assignment.
    let design = resolve(concat!(
        "interface class Root; endclass\n",
        "interface class Left #(type L) extends Root; endclass\n",
        "interface class Right #(type R) extends Root; endclass\n",
        "interface class Leaf extends Left#(.L(int)), Right#(.R(int)); endclass\n",
        "module top; endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        design.element_by_id(named_element(&design, "Leaf")).base,
        Some(named_element(&design, "Left"))
    );
}

#[test]
fn overlapping_interface_extends_cycles_are_reported_once() {
    // The two paths from A to D close different cycles through one set of
    // classes (§8.13, §8.26). The set is reported once, at the class of it
    // that is declared first: a shortest cycle through that class, then each
    // class of the set the cycle does not name.
    let design = resolve(concat!(
        "module top;\n",
        "  interface class A extends B, C; endclass\n",
        "  interface class B extends D; endclass\n",
        "  interface class C extends D; endclass\n",
        "  interface class D extends A; endclass\n",
        "endmodule\n",
    ));
    assert_eq!(
        rendered(&design),
        ["t.sv:2:29: error: `A` extends `B`, which extends `D`, which extends `A`: a class cannot extend a class derived from it; `C` is in the same cycle"],
    );
    // The cycle named is the shortest, not the first a walk of the bases
    // finds: `B` is written before `C` in the clause of `A`.
    let design = resolve(concat!(
        "module top;\n",
        "  interface class A extends B, C; endclass\n",
        "  interface class B extends D; endclass\n",
        "  interface class C extends A; endclass\n",
        "  interface class D extends A; endclass\n",
        "endmodule\n"
    ));
    assert_eq!(
        rendered(&design),
        ["t.sv:2:32: error: `A` extends `C`, which extends `A`: a class cannot extend a class derived from it; `B` and `D` are in the same cycle"],
    );
}

#[test]
fn an_extends_cycle_qualifies_classes_with_the_same_name() {
    error_at(
        concat!(
            "package p; class A extends q::A; endclass endpackage\n",
            "package q; class A extends p::A; endclass endpackage\n",
            "module top; endmodule\n",
        ),
        1,
        "A;",
        &["`p::A` extends `q::A`, which extends `p::A`"],
    );
}

/// `k` interface classes of one package, each extending every other class
/// of it. At least (k - 1)! simple cycles run through the class declared
/// first alone.
fn cluster(k: usize) -> String {
    let names: Vec<String> = (0..k).map(|index| format!("C{index}")).collect();
    let mut program = String::from("package p;\n");
    for (index, name) in names.iter().enumerate() {
        let others = names
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != index)
            .map(|(_, other)| other.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        program.push_str(&format!(
            "  interface class {name} extends {others}; endclass\n"
        ));
    }
    program.push_str("endpackage\nmodule top; endmodule\n");
    program
}

#[test]
fn a_cluster_of_classes_that_extend_each_other_is_reported_once() {
    // Every class of a cluster in which each extends the others extends a
    // class derived from it (§8.13, §8.26): one mistake to its author,
    // however many simple cycles it closes. The cluster is one diagnostic,
    // whose count follows its classes and never its cycles: the shortest
    // cycle through the class declared first, then each other class.
    for k in 2..=12 {
        let errors = rendered(&resolved(&cluster(k)));
        assert_eq!(errors.len(), 1, "k = {k}: {errors:#?}");
        let others = (2..k)
            .map(|index| format!("`C{index}`"))
            .collect::<Vec<_>>();
        let same = match others.as_slice() {
            [] => String::new(),
            [only] => format!("; {only} is in the same cycle"),
            [head @ .., last] => format!("; {} and {last} are in the same cycle", head.join(", ")),
        };
        assert_eq!(
            errors[0],
            format!(
                "t.sv:2:30: error: `C0` extends `C1`, which extends `C0`: a class cannot extend a class derived from it{same}"
            ),
            "k = {k}"
        );
    }
}

#[test]
fn each_set_of_classes_that_extend_one_another_is_reported_once() {
    // Each set of classes that extend one another around a cycle is its own
    // report, at the class of the set that is declared first (§8.13, §8.26).
    // A class that extends into a set without being in it is not reported,
    // a class of a set that extends itself is reported as such, and names
    // written alike are qualified.
    let design = resolve(concat!(
        "module top;\n",
        "  class X extends A; endclass\n",
        "  class A extends B, A; endclass\n",
        "  class B extends A; endclass\n",
        "  interface class D; endclass\n",
        "  interface class E extends F; endclass\n",
        "  interface class F extends E, D; endclass\n",
        "endmodule\n",
        "package p; class C extends q::C; endclass endpackage\n",
        "package q; class C extends p::C; endclass endpackage\n",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:3:22: error: `A` is a second base class of `A`; a class or a virtual class extends at most one other class (§8.26.2)",
            "t.sv:3:22: error: `A` extends itself: a class cannot be its own base class; `B` is in the same cycle",
            "t.sv:6:29: error: `E` extends `F`, which extends `E`: a class cannot extend a class derived from it",
            "t.sv:9:31: error: `p::C` extends `q::C`, which extends `p::C`: a class cannot extend a class derived from it",
        ],
        "{design}"
    );
}

#[test]
fn a_chain_of_base_classes_that_is_no_cycle_is_not_reported() {
    // Each class of a chain extends the class declared before it (§8.13).
    let mut program = String::from("class C0; int m; endclass\n");
    for index in 1..=12 {
        program.push_str(&format!(
            "class C{index} extends C{}; endclass\n",
            index - 1
        ));
    }
    program.push_str("module top; C12 v; initial $display(v.m); endmodule\n");
    let design = resolve(&program);
    clean(&design);
    for index in 1..=12 {
        assert_eq!(
            design
                .element_by_id(named_element(&design, &format!("C{index}")))
                .base,
            Some(named_element(&design, &format!("C{}", index - 1))),
            "C{index}"
        );
    }
    assert!(matches!(target(&design, "v.m"), Target::Member(_)));
    // A nested class extending its outer class, and two classes extending
    // one base, are chains that meet, not cycles.
    clean(&resolve(concat!(
        "class Outer; int m; class Inner extends Outer; function int f(); return m; endfunction endclass endclass\n",
        "class Base; int q; endclass class Left extends Base; endclass class Right extends Base; endclass\n",
        "module top; initial $display(1); endmodule\n",
    )));
}

#[test]
fn every_walk_of_the_base_classes_terminates_on_a_cycle() {
    // The base of a class in a cycle stays bound (§8.13), so a walk of the
    // base classes meets the cycle again and stops by its own guard: a
    // member read by name, through `this`, through `super` and through a
    // variable, a member the cycle lacks, and a type parameter a class of
    // the cycle gives its base.
    let cycles = [
        "extends itself: a class cannot be its own base class",
        "a class cannot extend a class derived from it",
    ];
    for program in [
        concat!(
            "module top;\n",
            "  class A #(type T = int) extends A; int p; T x; class Inner; T y; endclass\n",
            "  function int f(); return p + this.p + super.p; endfunction\n",
            "  function int g(); return nope; endfunction\n",
            "endclass\n",
            "  A a;\n",
            "  initial $display(a.p, a.f(), a.nope);\n",
            "endmodule\n",
        ),
        concat!(
            "module top;\n",
            "  class A #(type T = int) extends B; int p; T x; class Inner; T y; endclass endclass\n",
            "  class B #(type U = int) extends A; int q; function int f(); return p + q + x.foo(); endfunction endclass\n",
            "  A a; B b;\n",
            "  initial $display(a.p, a.q, b.q, b.nope, b.f());\n",
            "endmodule\n",
        ),
        concat!(
            "package p; typedef q::B T; class A extends T; int p; endclass endpackage\n",
            "package q; class B extends p::A; int q; endclass endpackage\n",
            "module top; p::A a; initial $display(a.p, a.q, a.nope); endmodule\n",
        ),
    ] {
        let design = resolved(program);
        let errors = rendered(&design);
        let reported: Vec<&String> = errors
            .iter()
            .filter(|line| cycles.iter().any(|cycle| line.contains(cycle)))
            .collect();
        assert_eq!(reported.len(), 1, "{program}: {errors:?}");
    }
}

// ---- a long expression

/// Resolves `source` on a thread with a `stack`-byte stack, returns what
/// `check` makes of the design, and drops the design on that thread: a walk
/// that recursed once per level of nesting overflowed the stack there.
fn resolve_on_stack<T: Send + 'static>(
    source: String,
    stack: usize,
    check: impl FnOnce(&Design) -> T + Send + 'static,
) -> T {
    thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let design = resolve(&source);
            let checked = check(&design);
            drop(design);
            checked
        })
        .unwrap()
        .join()
        .unwrap()
}

/// `a op a op … op a` with `n` operators, so `n` + 1 operands. Operators of
/// one precedence are left-associative (§5.1), so the chain is one
/// `BINARY_EXPR` per operator, each nested in the next: valid input whose
/// tree is as deep as the chain is long, which the parser reads iteratively
/// and its depth limit never sees.
fn binary_chain(operator: &str, n: usize) -> String {
    format!("a{}", format!("{operator}a").repeat(n))
}

/// Fails unless every use of the name `text` resolved.
fn all_resolved(design: &Design, text: &str) {
    let uses: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == text)
        .collect();
    assert!(!uses.is_empty(), "no name {text:?} in the design");
    for reference in uses {
        assert!(
            reference.target.is_some(),
            "{text:?} at {:?} did not resolve:\n{}",
            reference.node.text_range(),
            design.render()
        );
    }
}

#[test]
fn a_long_binary_chain_resolves_on_a_small_stack() {
    // The resolver read the chain by recursion, one frame of the stack per
    // operator, and the 1 MiB thread overflowed its stack on a chain a
    // fraction of this length.
    let n = 50_000;
    let source = format!(
        "module m; int w, a; assign w = {}; endmodule\nmodule n; int q; assign r = 1; endmodule\n",
        binary_chain(" + ", n)
    );
    resolve_on_stack(source, 1 << 20, move |design| {
        // The name after the chain is read as the names of the chain are:
        // `r` is reported, and nothing else is.
        one_error(design, &["t.sv:2:", "`r` is not declared"]);
        all_resolved(design, "w");
        let operands = design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "a")
            .count();
        assert_eq!(operands, n + 1, "one use per operand");
        all_resolved(design, "a");
    });
}

#[test]
fn a_long_binary_chain_resolves_wherever_it_is_written() {
    // One walk reads a name wherever it is written, so a chain is as long
    // in each of these places as it is in a continuous assignment.
    let n = 10_000;
    let chain = binary_chain(" + ", n);
    for source in [
        format!("module m; int w, a; initial w = {chain}; endmodule\n"),
        format!("module m; int w, b, a = {chain}; endmodule\n"),
        format!("module m; int w, a; parameter P = {chain}; endmodule\n"),
        format!("module m; int w, a; int q[{chain}]; endmodule\n"),
        format!(
            "module m; int w, a; function int f(int x); f = x; endfunction\ninitial w = f({chain}); endmodule\n"
        ),
        format!("module m; int w, a, q[$];\ninitial w = q[{chain}]; endmodule\n"),
        format!(
            "module top; int a; m u(); defparam u.p = {chain}; endmodule\nmodule m; parameter p = 1; endmodule\n"
        ),
    ] {
        resolve_on_stack(source, 1 << 20, move |design| {
            clean(design);
            let operands = design
                .references()
                .iter()
                .filter(|reference| reference.node.text() == "a")
                .count();
            assert!(operands > n, "{operands} uses of `a`");
            all_resolved(design, "a");
        });
    }
}

#[test]
fn a_long_chain_of_members_after_a_call_resolves_on_a_small_stack() {
    // A member of the result of a call nests to the left as a binary chain
    // does, `f(1).a.a` being `f(1).a` selected by `.a`, so `f(1).a.a…` is a
    // tree as deep as it is long.
    let n = 50_000;
    let source = format!(
        "module m; int w; function int f(int x); f = x; endfunction assign w = f(1){}; endmodule\n",
        ".a".repeat(n)
    );
    resolve_on_stack(source, 1 << 20, |design| {
        all_resolved(design, "f");
        let nested: Vec<_> = design
            .diagnostics()
            .iter()
            .filter(|diagnostic| diagnostic.message.contains("nested"))
            .collect();
        assert!(nested.is_empty(), "{}", design.render());
    });
}

#[test]
fn a_long_binary_chain_in_the_value_of_an_override_resolves_on_a_small_stack() {
    // The value of an override names a parameter of the parent of the
    // instance (§33.4.3), so its names are read there, one walk of the
    // value for each.
    let n = 20_000;
    let chain = format!("{}1", " + 1".repeat(n));
    let source = format!(
        concat!(
            "parameter WIDTH = 13;\n",
            "config cfg;\n",
            "  design top;\n",
            "  instance top.a use .W(WIDTH + {chain});\n",
            "endconfig\n",
            "module top #(parameter type PT = int); parameter WIDTH = 8; leaf a(); sib s(); endmodule\n",
            "module leaf #(parameter W = 1, parameter type T = int) (); endmodule\n",
            "module sib #(parameter SIZE = 2) (); endmodule\n",
        ),
        chain = chain,
    );
    resolve_on_stack(source, 1 << 20, |design| {
        clean(design);
        assert_eq!(
            target(design, "WIDTH"),
            Target::Symbol(symbol_of(design, "top", "WIDTH"))
        );
    });
}

// The first name of a declaration outside the class is read where the
// declaration is (IEEE 1800 §8.24, §26.3): an import or a declaration that
// follows it does not hide the package it names.
#[test]
fn the_package_of_a_declaration_outside_its_class_is_read_where_it_is_written() {
    for trailing in ["import other::*;\n", "import other::pk;\n", "int pk;\n"] {
        clean(&resolve(&format!(
            "package other; int pk; endpackage\n\
             package pk;\n\
             class G; extern function int f(); endclass\n\
             function int pk::G::f(); return 1; endfunction\n\
             {trailing}\
             endpackage\n"
        )));
    }
}

// A declaration before the classes of its name is reported naming the first
// class it precedes, not the last (IEEE 1800 §8.24).
#[test]
fn a_declaration_before_a_nested_path_names_the_first_class_it_precedes() {
    one_error_at(
        concat!(
            "class C;\n",
            "  function int C::Middle::D::f(); return 1; endfunction\n",
            "  class Middle; class D; extern function int f(); endclass endclass\n",
            "endclass\n",
        ),
        2,
        "C::Middle::D::f",
        &["`C::Middle::D::f` is declared before the class `Middle`: \
             a declaration outside the class shall follow the class declaration \
             (C::Middle::D::f)"
            .to_owned()],
    );
}

// A later explicit import does not bypass a wildcard candidate already in
// scope at the external definition (§26.3, §8.24).
#[test]
fn an_external_definition_reads_the_earlier_wildcard_import() {
    for trailing in ["", "import other::pk;\n"] {
        one_error_at(
            &format!(
                "package other; class pk; endclass endpackage\n\
                 package pk;\n\
                 import other::*;\n\
                 class G; extern function int f(); endclass\n\
                 function int pk::G::f(); return 1; endfunction\n\
                 {trailing}endpackage\n"
            ),
            5,
            "pk::G::f",
            &["which the class `pk` does not declare as a class".to_owned()],
        );
    }
}

// Two wildcard imports that supply the first name leave it ambiguous at the
// definition, as at a type use, naming both packages (§26.3, §8.24).
#[test]
fn an_external_definition_reports_an_ambiguous_first_name() {
    one_error_at(
        "package a; class pk; endclass endpackage\n\
         package b; class pk; endclass endpackage\n\
         package pk;\n\
         import a::*;\n\
         import b::*;\n\
         class G; extern function int f(); endclass\n\
         function int pk::G::f(); return 1; endfunction\n\
         endpackage\n",
        7,
        "pk::G::f",
        &["`pk` is ambiguous: it is exported by `a` and `b`"].map(str::to_owned),
    );
}

#[test]
fn an_external_definition_reads_reexports_and_inherited_class_names() {
    one_error_at(
        "package other; class pk; endclass endpackage\n\
         package via; import other::pk; export other::pk; endpackage\n\
         package pk;\n\
         import via::*;\n\
         class G; extern function int f(); endclass\n\
         function int pk::G::f(); return 1; endfunction\n\
         endpackage\n",
        6,
        "pk::G::f",
        &["which the class `pk` does not declare as a class".to_owned()],
    );
    one_error_at(
        "package pk;\n\
         class B; class pk; endclass endclass\n\
         class C extends B;\n\
         class D; extern function int f(); endclass\n\
         function int pk::C::D::f(); return 1; endfunction\n\
         endclass endpackage\n",
        5,
        "pk::C::D::f",
        &["which the class `pk` does not declare as a class".to_owned()],
    );
}

// Attaching a definition during resolution also introduces its block scopes,
// local types, and the names actually imported by its body (§26.6).
#[test]
fn an_external_method_body_can_activate_a_wildcard_reexport() {
    clean(&resolve(
        "package types; typedef int T; endpackage\n\
         package pk;\n\
         import types::*;\n\
         class G; extern function int f(); endclass\n\
         function int pk::G::f();\n\
         begin T x = 1; return x; end\n\
         endfunction\n\
         export *::*;\n\
         endpackage\n\
         module top; pk::T t; endmodule\n",
    ));
}

// ---- a member read after a call (A.8.1, §13.4.1)

/// What the member that ends `chain` resolved to, the chain being written
/// once in `program`: `x` of `make().x`, or `q` of `make().d.q`.
fn after_call(program: &str, design: &Design, chain: &str) -> Option<Target> {
    let end = program.find(chain).expect("the chain is written") + chain.len();
    let name = chain.rsplit('.').next().unwrap().split('(').next().unwrap();
    let start = end - name.len();
    design
        .references()
        .iter()
        .find(|reference| reference.node.text_range().as_usize().0 == start)
        .map(|reference| reference.target)
        .unwrap_or_else(|| panic!("no name {name:?} written {chain:?}"))
}

#[test]
fn a_member_of_the_result_of_a_call_is_read_in_the_type_it_returns() {
    // A select may follow a function call (IEEE 1800 A.8.1), and the result
    // has the type the header of the function declares (§13.4.1): the
    // member is read in it as the member of a value is. A property, a
    // method called on the result, a method called on the result of a
    // method, the field of a struct, a type named through a typedef, a
    // function of a package, a static method after `::`, a method declared
    // outside its class, a struct written in place as the return type, a
    // select of a result and the member of a member.
    let program = concat!(
        "class D; int q; endclass\n",
        "class C;\n",
        "  int x;\n",
        "  D d;\n",
        "  function int m(int a); return x; endfunction\n",
        "  static function C again(); again = new; endfunction\n",
        "  extern function C once();\n",
        "endclass\n",
        "function C C::once(); once = new; endfunction\n",
        "package p; class P; int y; endclass function P make(); make = new; endfunction endpackage\n",
        "module top;\n",
        "  typedef C H;\n",
        "  typedef struct packed {int a; int b;} S;\n",
        "  typedef struct packed {int y;} T;\n",
        "  typedef struct packed {T x[2];} U;\n",
        "  function H make(); make = new; endfunction\n",
        "  function S pack(); pack = 0; endfunction\n",
        "  typedef S SA[2]; function SA packs(); endfunction\n",
        "  function U bundle(); endfunction\n",
        "  function struct packed {int c; int e;} inline(); endfunction\n",
        "  C c;\n",
        "  int i;\n",
        "  initial $display(make().x, make().m(1), c.once().d.q, C::again().x, p::make().y);\n",
        "  initial $display(pack().a, packs()[i].b, bundle().x[i].y, inline().e);\n",
        "endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let fields = |typedef: &str| match design.symbol(symbol_of(&design, "top", typedef)).kind {
        SymbolKind::Typedef { members } => members.expect("an aggregate typedef"),
        _ => panic!("`{typedef}` is a typedef"),
    };
    for (chain, member) in [
        ("make().x", symbol_of(&design, "C", "x")),
        ("make().m", symbol_of(&design, "C", "m")),
        ("c.once().d", symbol_of(&design, "C", "d")),
        ("c.once().d.q", symbol_of(&design, "D", "q")),
        ("C::again().x", symbol_of(&design, "C", "x")),
        (
            "p::make().y",
            design.symbols_of(design.element_by_id(named_element(&design, "P")).scope)["y"],
        ),
        ("pack().a", design.symbols_of(fields("S"))["a"]),
        ("packs()[i].b", design.symbols_of(fields("S"))["b"]),
        ("bundle().x[i].y", design.symbols_of(fields("T"))["y"]),
    ] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(member)),
            "{chain}"
        );
    }
    // The members of a struct written in place belong to the type of the
    // result, and to no other name of the function: a hierarchical name
    // still reads what the function declares.
    assert!(after_call(program, &design, "inline().e").is_some());
    let design = resolve(concat!(
        "function struct packed {int a; int b;} make(); int c; make.c = 1; endfunction\n",
        "module top; initial $display(make.c, make().a); endmodule\n",
    ));
    clean(&design);
}

#[test]
fn a_member_the_result_of_a_call_does_not_have_is_reported_at_the_name() {
    // What the call returns names the type in the diagnostic: the type the
    // header names, a built-in type as the header writes it, or that none
    // is written, which is a one-bit value (IEEE 1364-2005 §10.3.1).
    let class = concat!(
        "class C; int x; endclass\n",
        "function C make(); make = new; endfunction\n",
    );
    one_error_at(
        &format!("{class}module top; initial $display(make().y); endmodule\n"),
        3,
        "y)",
        &["`make()` returns `C`, which has no member `y` (make().y)"].map(str::to_owned),
    );
    // A member after a member is read in the type of that member, and
    // reported as the member of a value is when it lacks it.
    one_error_at(
        &format!("{class}module top; initial $display(make().x.y); endmodule\n"),
        3,
        "y)",
        &["`x` is a variable and has no member `y` (make().x.y)"].map(str::to_owned),
    );
    for (header, called, written) in [
        (
            "function int make(); make = 1; endfunction\n",
            "make()",
            "`int`",
        ),
        (
            "function [7:0] make(); make = 1; endfunction\n",
            "make()",
            "`[7:0]`",
        ),
        (
            "function signed [7:0] make(); make = 1; endfunction\n",
            "make()",
            "`signed [7:0]`",
        ),
        (
            "function string make(); make = \"a\"; endfunction\n",
            "make()",
            "`string`",
        ),
        (
            "function make(); make = 1; endfunction\n",
            "make()",
            "a one-bit value",
        ),
        // A lifetime keyword (IEEE 1800 §13.4.1) is the lifetime of the
        // function's variables, not part of the type of its result: it is
        // left out of the type the diagnostic names, and written alone it
        // still leaves the return type implicit.
        (
            "function automatic int make(); make = 1; endfunction\n",
            "make()",
            "`int`",
        ),
        (
            "function static int make(); make = 1; endfunction\n",
            "make()",
            "`int`",
        ),
        (
            "function automatic signed [7:0] make(); make = 1; endfunction\n",
            "make()",
            "`signed [7:0]`",
        ),
        (
            "function automatic bit [7:0] make(); make = 1; endfunction\n",
            "make()",
            "`bit [7:0]`",
        ),
        (
            "function automatic string make(); make = \"a\"; endfunction\n",
            "make()",
            "`string`",
        ),
        (
            "function automatic make(); make = 1; endfunction\n",
            "make()",
            "a one-bit value",
        ),
        (
            "function static make(); make = 1; endfunction\n",
            "make()",
            "a one-bit value",
        ),
    ] {
        one_error_at(
            &format!("{header}module top; initial $display(make().x); endmodule\n"),
            2,
            "x)",
            &[format!(
                "`{called}` returns {written}, which has no member `x` (make().x)"
            )],
        );
    }
    // A lifetime keyword before a type the header names leaves the name of
    // that type as the diagnostic writes it.
    one_error_at(
        concat!(
            "class C; int x; endclass\n",
            "function static C make(); make = new; endfunction\n",
            "module top; initial $display(make().y); endmodule\n",
        ),
        3,
        "y)",
        &["`make()` returns `C`, which has no member `y` (make().y)".to_owned()],
    );
    one_error_at(
        concat!(
            "module top;\n",
            "  typedef struct packed {int a; int b;} S;\n",
            "  function S make(); make = 0; endfunction\n",
            "  initial $display(make().c);\n",
            "endmodule\n",
        ),
        4,
        "c)",
        &["`make()` returns `S`, which has no member `c` (make().c)".to_owned()],
    );
    for (aggregate, kind) in [("struct", "a struct"), ("union", "a union")] {
        one_error_at(
            &format!(
                "module top;\n  function {aggregate} packed {{int a; int b;}} make(); make = 0; endfunction\n  initial $display(make().c);\nendmodule\n"
            ),
            3,
            "c)",
            &[format!("`make()` returns {kind} written in place, which has no member `c` (make().c)")],
        );
    }
    // A member of the result of a method is read in the type that method
    // returns.
    one_error_at(
        concat!(
            "class D; function int g(); return 1; endfunction endclass\n",
            "class C; D d; function D f(int a); return d; endfunction endclass\n",
            "module top; C u; initial $display(u.f(1).h()); endmodule\n",
        ),
        3,
        "h()",
        &["`f()` returns `D`, which has no member `h` (u.f(1).h())".to_owned()],
    );
    // A type the header names that resolved to none is reported at its
    // name alone, and the member of the result is not read.
    one_error_at(
        "module top; int v; function v f(); endfunction initial $display(f().x); endmodule\n",
        1,
        "v f",
        &["`v` is a variable, not a type".to_owned()],
    );
}

#[test]
fn a_member_of_the_result_of_a_task_or_of_a_void_function_is_reported() {
    // A task returns no value (IEEE 1800 §13.3), and neither does a function
    // declared `void` (§13.4.1), so a name read after the call is no member.
    one_error_at(
        "task t(); $display(\"t\"); endtask\nmodule top; initial $display(t().x); endmodule\n",
        2,
        "x)",
        &["`t()` is a call of a task, which returns no value, so it has no member `x` (t().x)"]
            .map(str::to_owned),
    );
    one_error_at(
        "function void f(); $display(\"f\"); endfunction\nmodule top; initial $display(f().x); endmodule\n",
        2,
        "x)",
        &["`f()` is declared `void`, which returns no value, so it has no member `x` (f().x)"]
            .map(str::to_owned),
    );
    // A lifetime before `void` does not hide it.
    one_error_at(
        "function automatic void f(); $display(\"f\"); endfunction\nmodule top; initial $display(f().x); endmodule\n",
        2,
        "x)",
        &["`f()` is declared `void`, which returns no value, so it has no member `x` (f().x)"]
            .map(str::to_owned),
    );
}

#[test]
fn a_member_of_the_result_follows_the_access_rules_of_its_class() {
    // The result is an object of the class the function returns, so a
    // member declared `local` or `protected` is read in the classes that
    // may read it alone (§8.18).
    for (qualifier, readers) in [
        ("local", "that class alone"),
        ("protected", "that class and in a class derived from it"),
    ] {
        one_error_at(
            &format!(
                "class B; {qualifier} int p; endclass\nfunction B make(); make = new; endfunction\nmodule top; initial $display(make().p); endmodule\n"
            ),
            3,
            "p)",
            &[format!(
                "`p` is `{qualifier}` in the class `B`, so it is read in {readers}, and this name is written in module `top` (make().p)"
            )],
        );
    }
    let program = concat!(
        "class C;\n",
        "  local int s;\n",
        "  function C make(); make = new; endfunction\n",
        "  function void f(); make().s = 1; endfunction\n",
        "endclass\n",
        "module top; initial $display(1); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    assert_eq!(
        after_call(program, &design, "make().s"),
        Some(Target::Member(symbol_of(&design, "C", "s")))
    );
}

#[test]
fn a_named_argument_of_a_method_called_on_a_result_names_its_formal() {
    // A method called on the result of a call is a call like another: a
    // named argument names a formal of that method (§13.5.2.1).
    let head = concat!(
        "class C; function int m(int a); return a; endfunction endclass\n",
        "function C make(); make = new; endfunction\n",
        "module top; int q;\n",
    );
    let design = resolve(&format!(
        "{head}  initial $display(make().m(.a(q)));\nendmodule\n"
    ));
    clean(&design);
    assert_eq!(
        target(&design, "q"),
        Target::Symbol(symbol_of(&design, "top", "q"))
    );
    one_error_at(
        &format!("{head}  initial $display(make().m(.b(q)));\nendmodule\n"),
        4,
        "b(",
        &["argument `b` is not declared by `m`".to_owned()],
    );
}

#[test]
fn a_member_of_a_result_whose_type_a_type_parameter_gives_is_read_in_each_specialization() {
    // What members the result has depends on what a type parameter of the
    // generic class enclosing the function is given (§8.25): the member is
    // read in each specialization the design uses, and one a specialization
    // lacks is reported for it alone.
    let class = concat!(
        "class G #(type T = int);\n",
        "  T x;\n",
        "  function T make();\n",
        "  endfunction\n",
        "  function void f(); make().a = 1; endfunction\n",
        "endclass\n",
    );
    let design = resolve(&format!(
        "{class}module top; G #(struct packed {{int a;}}) s; initial $display(1); endmodule\n"
    ));
    clean(&design);
    assert!(after_call(class, &design, "make().a").is_some());
    for instances in ["G g;", "G g; G #(struct packed {int a;}) s;"] {
        one_error_at(
            &format!("{class}module top; {instances} initial $display(1); endmodule\n"),
            5,
            "a = 1",
            &["`make()` is the result of a function call and has no member `a` where `T` is `int` (make().a)"]
                .map(str::to_owned),
        );
    }
}

#[test]
fn the_coverage_members_of_a_result_of_a_covergroup_type_are_read() {
    // The result of a function of a covergroup type has the built-in
    // structures of a covergroup (§19.7), as a variable of the type has.
    let design = resolve(concat!(
        "covergroup cg; endgroup\n",
        "function cg make(); make = new; endfunction\n",
        "module top; initial make().sample(); initial $display(make().get_coverage()); endmodule\n",
    ));
    clean(&design);
    assert_eq!(target(&design, "get_coverage"), Target::Builtin);
    one_error_at(
        concat!(
            "covergroup cg; endgroup\n",
            "function cg make(); make = new; endfunction\n",
            "module top; initial $display(make().nosuch()); endmodule\n",
        ),
        3,
        "nosuch",
        &["`make()` returns `cg`, which has no member `nosuch` (make().nosuch())".to_owned()],
    );
}

#[test]
fn a_member_after_a_call_of_no_function_is_not_read() {
    // Nothing is known of the result of a call that names no function of
    // the design, so the member after it is not read: the callee that did
    // not resolve is reported, and an instance called is left to the type
    // system.
    one_error_at(
        "module top; initial $display(nosuch().x); endmodule\n",
        1,
        "nosuch",
        &["`nosuch` is not declared".to_owned()],
    );
    let program =
        "module leaf(); endmodule\nmodule top; leaf u(); initial $display(u().x); endmodule\n";
    let design = resolve(program);
    clean(&design);
    assert_eq!(after_call(program, &design, "u().x"), None);
}

#[test]
fn a_long_chain_of_members_after_a_call_is_read_to_its_end_on_a_small_stack() {
    // Each member of the chain is read in the type of the one before it.
    // The chain is collected before it is read, from the call outward, so
    // no link costs a frame of the stack, and the diagnostic of each quotes
    // a text built link by link.
    let n = 20_000;
    let source = format!(
        "class C; C c; int x; endclass\nfunction C make(); make = new; endfunction\nmodule top; initial $display(make(){}.x); endmodule\n",
        ".c".repeat(n),
    );
    resolve_on_stack(source, 1 << 20, move |design| {
        clean(design);
        let members: Vec<_> = design
            .references()
            .iter()
            .filter(|reference| reference.node.kind() == iapyx_syntax::SyntaxKind::PATH_NAME)
            .collect();
        assert_eq!(members.len(), n + 1, "one name per link and the last");
        assert!(
            members.iter().all(|reference| reference.target.is_some()),
            "{}",
            design.render()
        );
    });
}

#[test]
fn call_result_uses_the_receivers_type_arguments() {
    let program = concat!(
        "class Item; int x; endclass\n",
        "class G #(type T = int); function T get(); endfunction endclass\n",
        "class Reader #(type U = int); G#(U) h; function void f(); $display(h.get().x); endfunction endclass\n",
        "module top; G#(Item) g; Reader#(Item) r; function G#(Item) make(); endfunction\n",
        "  initial $display(g.get().x, make().get().x); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for chain in ["g.get().x", "make().get().x", "h.get().x"] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(symbol_of(&design, "Item", "x"))),
            "{chain}"
        );
    }
    let unused = concat!(
        "class Item; endclass\n",
        "class G #(type T = int); function T get(); endfunction endclass\n",
        "class Reader #(type U = int); G#(Item) g; function int f(); return g.get().missing; endfunction endclass\n",
        "module top; endmodule\n",
    );
    one_error_at(unused, 3, "missing", &["has no member `missing`".into()]);
}

#[test]
fn call_result_uses_the_module_instances_type_argument() {
    for params in [
        "parameter type T = int",
        "parameter int N = 1, parameter type T = int",
        "parameter type T = int, parameter int N = 1",
    ] {
        let program = format!(
            "typedef struct packed {{ int x; }} Item;\n\
             module box #({params}) (); T v;\n\
               function automatic T get(); return v; endfunction\n\
               initial $display(get().x); endmodule\n\
             module middle #(type U = int); box#(.T(U)) b(); endmodule\n\
             module top; middle#(Item) m(); initial $display(m.b.get().x); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        let item = design.symbols_of(design.unit())["Item"];
        let fields = design.symbol(item).members.unwrap();
        let field = Some(Target::Member(design.symbols_of(fields)["x"]));
        assert_eq!(after_call(&program, &design, "get().x"), field);
        assert_eq!(after_call(&program, &design, "m.b.get().x"), field);
    }
}

#[test]
fn call_result_reports_only_the_module_instance_missing_the_field() {
    for params in [
        "parameter type T = Item",
        "parameter int N = 1, parameter type T = Item",
        "parameter type T = Item, parameter int N = 1",
    ] {
        let source = format!(
            "typedef struct packed {{ int x; }} Item;\n\
             typedef struct packed {{ int y; }} Other;\n\
             module box #({params}) (); T v;\n\
               function automatic T get(); return v; endfunction\n\
               initial $display(get().x); endmodule\n"
        );
        for instances in [
            "box good(); box#(.T(Other)) bad();",
            "box#(.T(Other)) bad(); box good();",
        ] {
            let program = format!("{source}module top; {instances} endmodule");
            let design = resolve(&program);
            one_error(&design, &["has no member `x`", "in the instance `top.bad`"]);
            let member = reference(&design, "x");
            assert_eq!(design.diagnostics()[0].range, member.node.text_range());
            let item = design.symbols_of(design.unit())["Item"];
            let fields = design.symbol(item).members.unwrap();
            let field = Some(Target::Member(design.symbols_of(fields)["x"]));
            assert_eq!(member.sites.len(), 2);
            for (path, target) in [("top.good", field), ("top.bad", None)] {
                assert!(member.sites.iter().any(|site| {
                    site.instance == instance_at(&design, path) && site.target == target
                }));
            }
        }
    }
}

#[test]
fn call_result_in_a_class_method_uses_the_enclosing_module_instances() {
    let source = concat!(
        "typedef struct packed { int x; } Item;\n",
        "typedef struct packed { int y; } Other;\n",
        "module box #(parameter type T = int) (); T v;\n",
        "  function automatic T get(); return v; endfunction\n",
        "  class Reader; function int read(); return get().x; endfunction endclass\n",
        "  Reader reader;\n",
        "  initial begin reader = new; $display(reader.read()); end\n",
        "endmodule\n",
    );
    let program = format!("{source}module top; box#(Item) b(); endmodule");
    let design = resolve(&program);
    clean(&design);
    let item = design.symbols_of(design.unit())["Item"];
    let fields = design.symbol(item).members.unwrap();
    assert_eq!(
        after_call(&program, &design, "get().x"),
        Some(Target::Member(design.symbols_of(fields)["x"]))
    );

    let source = source.replace("type T = int", "type T = Item");
    for instances in [
        "box good(); box#(Other) bad();",
        "box#(Other) bad(); box good();",
    ] {
        let program = format!("{source}module top; {instances} endmodule");
        let design = resolve(&program);
        one_error(&design, &["has no member `x`", "in the instance `top.bad`"]);
        let member = reference(&design, "x");
        assert_eq!(design.diagnostics()[0].range, member.node.text_range());
        let item = design.symbols_of(design.unit())["Item"];
        let fields = design.symbol(item).members.unwrap();
        let field = Some(Target::Member(design.symbols_of(fields)["x"]));
        assert_eq!(member.sites.len(), 2);
        for (path, target) in [("top.good", field), ("top.bad", None)] {
            assert!(member.sites.iter().any(|site| {
                site.instance == instance_at(&design, path) && site.target == target
            }));
        }
    }
}

#[test]
fn call_result_of_a_class_method_uses_the_enclosing_module_instances() {
    let source = concat!(
        "typedef struct packed { int x; } Item;\n",
        "typedef struct packed { int y; } Other;\n",
        "module box #(parameter type T = int) ();\n",
        "  class Reader;\n",
        "    T v;\n",
        "    function T get(); return v; endfunction\n",
        "    function int read(); return get().x; endfunction\n",
        "  endclass\n",
        "  Reader r;\n",
        "  initial begin r = new; $display(r.get().x, r.read()); end\n",
        "endmodule\n",
    );
    let program = format!("{source}module top; box#(Item) b(); endmodule");
    let design = resolve(&program);
    clean(&design);
    let item = design.symbols_of(design.unit())["Item"];
    let fields = design.symbol(item).members.unwrap();
    let field = Some(Target::Member(design.symbols_of(fields)["x"]));
    for call in ["return get().x", "r.get().x"] {
        assert_eq!(after_call(&program, &design, call), field, "{call}");
    }

    let source = source.replace("type T = int", "type T = Item");
    for instances in [
        "box good(); box#(Other) bad();",
        "box#(Other) bad(); box good();",
    ] {
        let design = resolve(&format!("{source}module top; {instances} endmodule"));
        assert_eq!(design.diagnostics().len(), 2, "{}", design.render());
        let item = design.symbols_of(design.unit())["Item"];
        let fields = design.symbol(item).members.unwrap();
        let field = Some(Target::Member(design.symbols_of(fields)["x"]));
        let good = instance_at(&design, "top.good");
        let bad = instance_at(&design, "top.bad");
        let members: Vec<_> = design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "x")
            .collect();
        assert_eq!(members.len(), 2);
        for member in members {
            assert_eq!(member.sites.len(), 2);
            assert!(member
                .sites
                .iter()
                .any(|site| site.instance == good && site.target == field));
            assert!(member
                .sites
                .iter()
                .any(|site| site.instance == bad && site.target.is_none()));
            let problem = design
                .diagnostics()
                .iter()
                .find(|problem| problem.range == member.node.text_range())
                .expect("the missing field is diagnosed at the selection");
            assert!(problem.message.contains("has no member `x`"));
            assert!(problem.message.contains("in the instance `top.bad`"));
        }
    }
}

#[test]
fn call_result_chain_uses_the_enclosing_module_instances_type_argument() {
    let source = concat!(
        "typedef struct packed { int x; } Item;\n",
        "typedef struct packed { int y; } Other;\n",
        "class Wrapper #(type R = int); R r; function R get(); return r; endfunction endclass\n",
        "module box #(parameter type T = int) ();\n",
        "  class Reader;\n",
        "    T v;\n",
        "    function T get(); return v; endfunction\n",
        "  endclass\n",
        "  Reader r;\n",
        "  Wrapper#(Reader) w;\n",
        "  function automatic Reader make(); return r; endfunction\n",
        "  function automatic Wrapper#(Reader) wrap(); return w; endfunction\n",
        "  initial begin r = new; $display(make().get().x, make().get.x, make().v.x); end\n",
        "  initial $display(wrap().get().v.x);\n",
        "endmodule\n",
    );
    let program = format!(
        "{source}module top; box#(Item) b(); initial $display(b.make().get().x); endmodule"
    );
    let design = resolve(&program);
    clean(&design);
    let item = design.symbols_of(design.unit())["Item"];
    let fields = design.symbol(item).members.unwrap();
    let field = Some(Target::Member(design.symbols_of(fields)["x"]));
    for chain in [
        "make().get().x",
        "make().get.x",
        "make().v.x",
        "b.make().get().x",
        "wrap().get().v.x",
    ] {
        assert_eq!(after_call(&program, &design, chain), field, "{chain}");
    }

    let source = source.replace("type T = int", "type T = Item");
    for instances in [
        "box good(); box#(Other) bad();",
        "box#(Other) bad(); box good();",
    ] {
        let design = resolve(&format!("{source}module top; {instances} endmodule"));
        assert_eq!(design.diagnostics().len(), 4, "{}", design.render());
        let item = design.symbols_of(design.unit())["Item"];
        let fields = design.symbol(item).members.unwrap();
        let field = Some(Target::Member(design.symbols_of(fields)["x"]));
        let good = instance_at(&design, "top.good");
        let bad = instance_at(&design, "top.bad");
        let members: Vec<_> = design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "x")
            .collect();
        assert_eq!(members.len(), 4);
        for member in members {
            assert_eq!(member.sites.len(), 2);
            assert!(member
                .sites
                .iter()
                .any(|site| site.instance == good && site.target == field));
            assert!(member
                .sites
                .iter()
                .any(|site| site.instance == bad && site.target.is_none()));
            let problem = design
                .diagnostics()
                .iter()
                .find(|problem| problem.range == member.node.text_range())
                .expect("the missing field is diagnosed at the selection");
            assert!(problem.message.contains("has no member `x`"));
            assert!(problem.message.contains("in the instance `top.bad`"));
        }
    }
}

#[test]
fn call_result_chain_continues_in_each_used_specialization() {
    let program = concat!(
        "class Leaf; int last; endclass\n",
        "class Item; Leaf x; endclass\n",
        "class Other; int x; endclass\n",
        "class G #(type T = int); function T get(); endfunction\n",
        "  function void f(); $display(get().x.last); endfunction endclass\n",
        "module top; G#(Item) good; G#(Other) bad; endmodule\n",
    );
    one_error_at(program, 5, "last", &["has no member `last`".into()]);
    let design = resolve(program);
    assert_eq!(
        after_call(program, &design, "get().x.last"),
        Some(Target::Member(symbol_of(&design, "Leaf", "last")))
    );
}

#[test]
fn call_result_of_a_chained_method_uses_its_return_type() {
    for (method, problem) in [
        (
            "function int value(int argument); return argument; endfunction",
            "returns `int`",
        ),
        (
            "function void value(int argument); endfunction",
            "declared `void`",
        ),
        ("task value(int argument); endtask", "call of a task"),
    ] {
        let program = format!("class C; {method} endclass\nfunction C make(); endfunction\nmodule top; initial $display(make().value(3).argument); endmodule\n");
        one_error_at(
            &program,
            3,
            "argument",
            &[problem.into(), "has no member `argument`".into()],
        );
    }
}

#[test]
fn call_result_parameterless_methods_use_their_return_type() {
    for child in ["child", "child()"] {
        // A parameterless method may omit its argument list (A.8.1). Its
        // result's members come from the declared return type (§13.4.1).
        let program = format!(
            concat!(
                "class D; int x; endclass\n",
                "class C; function D child(); int x; endfunction endclass\n",
                "function C make(); endfunction\n",
                "module top; initial $display(make().{}.x); endmodule\n",
            ),
            child
        );
        let design = resolve(&program);
        clean(&design);
        assert_eq!(
            after_call(&program, &design, &format!("make().{child}.x")),
            Some(Target::Member(symbol_of(&design, "D", "x")))
        );
        let missing = program.replace(&format!("{child}.x"), &format!("{child}.missing"));
        one_error_at(
            &missing,
            4,
            "missing",
            &["`child()` returns `D`, which has no member `missing`".into()],
        );
    }
    // The same selection is replayed when the receiver's type is deferred
    // until a generic class is specialized.
    let program = concat!(
        "class D; int x; endclass\n",
        "class C; function D child(); endfunction endclass\n",
        "class G #(type T = int); function T make(); endfunction\n",
        "  function int f(); return make().child.x; endfunction endclass\n",
        "module top; G#(C) g; endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    assert_eq!(
        after_call(program, &design, "make().child.x"),
        Some(Target::Member(symbol_of(&design, "D", "x")))
    );
}

#[test]
fn call_result_string_methods_resolve_to_builtins() {
    // The string methods taking no arguments may omit parentheses (§6.16).
    for method in [
        "len", "toupper", "tolower", "atoi", "atohex", "atooct", "atobin", "atoreal",
    ] {
        for suffix in ["", "()"] {
            for header in [
                "function string word(); endfunction",
                "typedef string S; function S word(); endfunction",
            ] {
                let program = format!(
                    "{header}\nmodule top; initial $display(word().{method}{suffix}); endmodule\n"
                );
                let design = resolve(&program);
                clean(&design);
                assert_eq!(target(&design, method), Target::Builtin, "{program}");
            }
        }
    }
    for suffix in ["", "()"] {
        let program = format!("function string word(); endfunction\nmodule top; initial $display(word().missing{suffix}); endmodule\n");
        one_error_at(
            &program,
            2,
            "missing",
            &["`word()` returns `string`, which has no member `missing`".into()],
        );
    }
}

#[test]
fn call_result_typedef_names_no_object() {
    // A typedef of the returned class names no object, as after any other
    // dotted name; the field is read through a value of the type (§7.2).
    let head = concat!(
        "class C; typedef struct packed {int x;} T; T value; endclass\n",
        "function C make(); endfunction\n",
    );
    let program = format!("{head}module top; initial $display(make().value.x); endmodule\n");
    let design = resolve(&program);
    clean(&design);
    assert!(matches!(
        after_call(&program, &design, "make().value.x"),
        Some(Target::Member(_))
    ));
    one_error_at(
        &format!("{head}module top; initial $display(make().T.x); endmodule\n"),
        3,
        "x)",
        &["`x` is not read after `T`, which names a type and no object".into()],
    );
    // The same check applies when the chain is replayed for each
    // specialization of a generic class.
    one_error_at(
        &format!(
            concat!(
                "{}class G #(type U = int); function U get(); endfunction\n",
                "  function int f(); return get().T.x; endfunction endclass\n",
                "module top; G#(C) g; endmodule\n",
            ),
            head
        ),
        4,
        "x;",
        &["`x` is not read after `T`, which names a type and no object".into()],
    );
}

#[test]
fn call_result_parameterless_builtin_methods_may_omit_parentheses() {
    // The array and coverage methods that take no argument may omit their
    // parentheses (A.8.2), as the string methods do.
    let cover = "covergroup cg; cp: coverpoint 1; endgroup\nfunction cg make(); endfunction\n";
    let queue = "typedef int Q[$];\nfunction Q make(); return {1, 2}; endfunction\n";
    let fixed = "typedef int A[3];\nfunction A make(); endfunction\n";
    for (head, method) in [
        (queue, "size"),
        (queue, "pop_front"),
        (queue, "reverse"),
        (fixed, "sum"),
        (fixed, "product"),
        (cover, "get_inst_coverage"),
        (cover, "get_coverage"),
    ] {
        for suffix in ["", "()"] {
            let program =
                format!("{head}module top; initial $display(make().{method}{suffix}); endmodule\n");
            let design = resolve(&program);
            clean(&design);
            assert_eq!(target(&design, method), Target::Builtin, "{program}");
        }
    }
    for (head, method) in [
        (queue, "sizee"),
        (fixed, "summ"),
        (cover, "get_inst_coverag"),
    ] {
        for suffix in ["", "()"] {
            let program =
                format!("{head}module top; initial $display(make().{method}{suffix}); endmodule\n");
            one_error_at(&program, 3, method, &[format!("has no member `{method}`")]);
        }
    }
}

#[test]
fn call_result_array_methods_keep_unpacked_dimensions_of_aggregate_elements() {
    let class_queue = concat!(
        "class C; int x; endclass\n",
        "typedef C CQ[$];\n",
        "function CQ make(); endfunction\n",
    );
    let struct_array = concat!(
        "typedef struct packed { int x; } S;\n",
        "typedef S SA[4];\n",
        "typedef SA Alias;\n",
        "function Alias make(); endfunction\n",
    );
    let member_queue = concat!(
        "class D; int x; endclass\n",
        "class C; D d[$]; endclass\n",
        "function C make(); endfunction\n",
    );
    for (head, receiver, method, misspelled) in [
        (class_queue, "make()", "size", "sizee"),
        (struct_array, "make()", "sum", "summ"),
        (member_queue, "make().d", "size", "sizee"),
    ] {
        for suffix in ["", "()"] {
            let program = format!(
                "{head}module top; initial $display({receiver}.{method}{suffix}); endmodule\n"
            );
            let design = resolve(&program);
            clean(&design);
            assert_eq!(target(&design, method), Target::Builtin, "{program}");

            let program = format!(
                "{head}module top; initial $display({receiver}.{misspelled}{suffix}); endmodule\n"
            );
            one_error_at(
                &program,
                head.lines().count() + 1,
                misspelled,
                &[format!("has no member `{misspelled}`")],
            );
        }
    }

    // A scalar class still needs a declaration for a name that merely
    // resembles an array method.
    one_error_at(
        concat!(
            "class C; int x; endclass\n",
            "function C make(); endfunction\n",
            "module top; initial $display(make().size); endmodule\n",
        ),
        3,
        "size",
        &["has no member `size`".into()],
    );
}

#[test]
fn call_result_array_fields_require_a_fully_indexed_element() {
    let head = concat!(
        "class Item; int x; endclass\n",
        "typedef Item Q[$]; function automatic Q makeq(Q q); return q; endfunction\n",
        "class Holder; Q q; endclass function automatic Holder makeh(Holder h); return h; endfunction\n",
        "typedef Item Grid[2][2]; function automatic Grid makeg(Grid g); return g; endfunction\n",
        "module top; Q q; Holder h; Grid g;\n",
    );
    for (array, element) in [
        ("makeq(q)", "makeq(q)[0]"),
        ("makeh(h).q", "makeh(h).q[0]"),
        ("makeg(g)[0]", "makeg(g)[0][0]"),
    ] {
        let program = format!("{head}  initial $display({array}.x); endmodule\n");
        one_error_at(&program, 6, "x)", &["has no member `x`".into()]);

        let program = format!("{head}  initial $display({element}.x); endmodule\n");
        let design = resolve(&program);
        clean(&design);
        assert_eq!(
            target(&design, "x"),
            Target::Member(symbol_of(&design, "Item", "x"))
        );
    }
}

#[test]
fn call_result_packed_array_fields_require_an_element_index() {
    let head = concat!(
        "typedef struct packed { int x; } S; typedef S [1:0] Pair;\n",
        "function Pair make(); endfunction\n",
        "class Holder; Pair pair; S [1:0] direct; endclass function Holder makeh(); endfunction\n",
        "typedef Pair Grid[2]; function Grid makeg(); endfunction\n",
    );
    for array in ["make()", "makeh().pair", "makeh().direct", "makeg()[0]"] {
        let program = format!("{head}module top; initial $display({array}.x); endmodule\n");
        one_error_at(&program, 5, "x)", &["has no member `x`".into()]);
        let program = format!("{head}module top; initial $display({array}[0].x); endmodule\n");
        let design = resolve(&program);
        clean(&design);
        let structure = design.symbols_of(design.unit())["S"];
        let members = design.symbol(structure).members.unwrap();
        assert_eq!(
            target(&design, "x"),
            Target::Member(design.symbols_of(members)["x"])
        );

        let bit = program.replace("[0].x", "[0][0].x");
        one_error_at(&bit, 5, "x)", &["has no member `x`".into()]);
    }
}

#[test]
fn call_result_packed_struct_bit_select_has_no_fields() {
    let head = concat!(
        "typedef struct packed { logic [7:0] x; } S;\n",
        "function S make(); endfunction\n",
        "class Holder; S s; endclass function Holder makeh(); endfunction\n",
        "function struct packed { logic [7:0] x; } inline_make(); endfunction\n",
    );
    for receiver in ["make()", "makeh().s", "inline_make()"] {
        let program = format!("{head}module top; initial $display({receiver}.x); endmodule\n");
        let design = resolve(&program);
        clean(&design);
        assert!(matches!(target(&design, "x"), Target::Member(_)));

        let bit = program.replace(".x)", "[0].x)");
        one_error_at(&bit, 5, "x)", &["has no member `x`".into()]);
    }
}

#[test]
fn call_result_array_of_enums_exposes_enum_methods_only_on_an_element() {
    let head = concat!(
        "typedef enum {RED, BLUE} Color; typedef Color Colors[$];\n",
        "function automatic Colors palette(Colors q); return q; endfunction\n",
        "module top; Colors q;\n",
    );
    let program = format!("{head}  initial $display(palette(q).name()); endmodule\n");
    one_error_at(
        &program,
        4,
        "name",
        &["returns `Colors`, which has no member `name`".into()],
    );
    let program = format!("{head}  initial $display(palette(q)[0].name()); endmodule\n");
    let design = resolve(&program);
    clean(&design);
    assert_eq!(target(&design, "name"), Target::Builtin);
}

#[test]
fn call_result_queue_methods_take_precedence_over_element_members() {
    let head = concat!(
        "class Item; local int size; endclass\n",
        "typedef Item Q[$]; function Q makeq(); endfunction\n",
        "class Holder; Q q; endclass function Holder makeh(); endfunction\n",
    );
    for receiver in ["makeq()", "makeh().q"] {
        let program = format!(
            "{head}module top; initial $display({receiver}.size, {receiver}.size()); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        for index in 0..2 {
            assert_eq!(nth_reference(&design, "size", index), Some(Target::Builtin));
        }
        let program =
            format!("{head}module top; initial $display({receiver}[0].size); endmodule\n");
        let design = resolve(&program);
        one_error_at(&program, 4, "size", &["local".into()]);
        assert_eq!(
            target(&design, "size"),
            Target::Member(symbol_of(&design, "Item", "size"))
        );
    }
}

#[test]
fn call_result_associative_traversal_methods_take_precedence_over_element_members() {
    // `first`, `last`, `next` and `prev` are methods of the array (§7.9),
    // answered before a same-named element field.
    let head = concat!(
        "class Item; local int first, last, next, prev; endclass\n",
        "typedef Item A[int]; function A makea(A a); return a; endfunction\n",
    );
    let program = format!(
        "{head}module top; A a; int i; initial begin\n  {}\nend endmodule\n",
        ["first", "last", "next", "prev"]
            .map(|method| format!("void'(makea(a).{method}(i));"))
            .join(" ")
    );
    let design = resolve(&program);
    clean(&design);
    for method in ["first", "last", "next", "prev"] {
        assert_eq!(nth_reference(&design, method, 0), Some(Target::Builtin));
    }
    let program =
        format!("{head}module top; A a; initial $display(makea(a)[0].first); endmodule\n");
    one_error_at(&program, 3, "first", &["local".into()]);
}

#[test]
fn call_result_of_a_typedef_of_a_covergroup_has_its_coverage_members() {
    // A typedef of a covergroup type carries the covergroup's scope to the
    // result of a call (§19.3, §19.7), as the direct type does.
    for (alias, name) in [("", "cg"), ("typedef cg Alias;\n", "Alias")] {
        let program = format!(
            "covergroup cg; cp: coverpoint 1; endgroup\n{alias}function {name} make({name} value); return value; endfunction\nmodule top; {name} c; initial begin make(c).sample(); $display(make(c).option.weight); end endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        assert_eq!(target(&design, "sample"), Target::Builtin);
        assert_eq!(target(&design, "weight"), Target::Builtin);
    }
}

#[test]
fn generic_call_result_array_shape_survives_specialization() {
    let head = concat!(
        "class Item; int x; endclass\n",
        "typedef Item Q[$]; typedef Q Alias;\n",
    );
    let external = format!(
        "{head}class G #(type T = int); function T get(); endfunction endclass\nmodule top; G#(Alias) g; initial $display(g.get().size, g.get().size(), g.get()[0].x); endmodule\n"
    );
    let deferred = format!(
        "{head}class G #(type T = int); function T get(); endfunction\nfunction int f(); return get().size + get().size() + get()[0].x; endfunction endclass\nmodule top; G#(Alias) g; endmodule\n"
    );
    for program in [external, deferred] {
        let design = resolve(&program);
        clean(&design);
        for index in 0..2 {
            assert_eq!(nth_reference(&design, "size", index), Some(Target::Builtin));
        }
        assert_eq!(
            target(&design, "x"),
            Target::Member(symbol_of(&design, "Item", "x"))
        );
        let unindexed = program.replace("get()[0].x", "get().x");
        one_error_at(&unindexed, 4, "x", &["has no member `x`".into()]);
    }
}

#[test]
fn call_result_associative_num_filter_and_covergroup_sample_are_implicit_calls() {
    let program = concat!(
        "class Item; int x; endclass\n",
        "typedef Item A[int]; function A makea(); endfunction\n",
        "typedef int Q[$]; function Q makeq(); endfunction\n",
        "covergroup cg; cp: coverpoint 1; endgroup\n",
        "function cg makec(); endfunction\n",
        "module top; Q filtered; initial begin\n",
        "  $display(makea().num, makea().num());\n",
        "  filtered = makeq().find with (1);\n",
        "  filtered = makeq().find() with (1);\n",
        "  makec().sample; makec().sample();\n",
        "end endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for method in ["num", "find", "sample"] {
        for index in 0..2 {
            assert_eq!(nth_reference(&design, method, index), Some(Target::Builtin));
        }
    }
}

#[test]
fn inline_enum_return_literals_belong_to_the_enclosing_scope() {
    let head = concat!(
        "module top;\n",
        "  function enum {RED, BLUE} f(); return RED; endfunction\n",
    );
    let program = format!("{head}  initial $display(RED, BLUE, f().name());\nendmodule\n");
    let design = resolve(&program);
    clean(&design);
    let red = symbol_of(&design, "top", "RED");
    assert_eq!(design.symbol(red).kind, SymbolKind::EnumLiteral);
    assert_eq!(
        design.symbol(symbol_of(&design, "top", "BLUE")).kind,
        SymbolKind::EnumLiteral
    );
    assert_eq!(nth_reference(&design, "RED", 0), Some(Target::Symbol(red)));
    assert_eq!(nth_reference(&design, "RED", 1), Some(Target::Symbol(red)));
    assert_eq!(target(&design, "name"), Target::Builtin);

    one_error_at(
        &format!("{head}  initial $display(f.RED);\nendmodule\n"),
        3,
        "RED",
        &["`RED` is not declared in `f`".into()],
    );
    one_error_at(
        &format!("{head}  initial $display(f().RED);\nendmodule\n"),
        3,
        "RED",
        &[
            "`f()` returns a value of an enum type and has no member `RED`".into(),
            "use `RED` from its declaring scope".into(),
        ],
    );
}

#[test]
fn call_result_visibility_compares_the_returned_specialization() {
    for value in [1, 2] {
        let program = format!("class C #(int N = 1); local int s;\n  function C#({value}) other(); endfunction\n  function int f(); return other().s; endfunction endclass\nmodule top; C#(1) c; endmodule\n");
        if value == 1 {
            clean(&resolve(&program));
        } else {
            one_error_at(&program, 3, "s;", &["different specialization".into()]);
        }
    }
}

#[test]
fn call_result_local_access_compares_array_type_arguments() {
    for (caller, returned, allowed) in [
        ("Item", "Item", true),
        ("Q", "Q", true),
        ("Q", "Alias", true),
        ("Fixed", "Same", true),
        ("Item", "Q", false),
        ("Q", "Fixed", false),
        ("Fixed", "Longer", false),
    ] {
        let program = format!(
            concat!(
                "class Item; endclass\n",
                "typedef Item Q[$]; typedef Q Alias; typedef Item Fixed[2];\n",
                "typedef Item Same[0:1]; typedef Item Longer[3];\n",
                "class G #(type T = Item); local int hidden; function G#({}) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#({}) g; endmodule\n",
            ),
            returned, caller
        );
        if allowed {
            clean(&resolve(&program));
        } else {
            one_error_at(&program, 5, "hidden", &["different specialization".into()]);
        }
    }
}

#[test]
fn call_result_local_access_compares_packed_type_arguments() {
    for (caller, returned, allowed) in [
        ("Nibble", "Nibble", true),
        ("Nibble", "Alias", true),
        ("Nibble", "Direct", true),
        ("Direct", "Nibble", true),
        ("Nibble", "ByteT", false),
        ("Nibble", "Grid", false),
        ("Nibble", "Ascending", false),
        ("Nibble", "Widths#(4)::Word", true),
        ("Nibble", "Widths#(8)::Word", false),
    ] {
        let program = format!(
            concat!(
                "typedef logic E; typedef E [3:0] Nibble; typedef E [7:0] ByteT;\n",
                "typedef E [1:0][1:0] Grid; typedef Nibble Alias; typedef logic [3:0] Direct;\n",
                "typedef E [0:3] Ascending; class Widths #(int W=4); typedef E [W-1:0] Word; endclass\n",
                "class G #(type T = E); local int hidden; function G#({}) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#({}) g; endmodule\n",
            ),
            returned, caller
        );
        if allowed {
            clean(&resolve(&program));
        } else {
            one_error_at(&program, 5, "hidden", &["different specialization".into()]);
        }
    }
}

#[test]
fn call_result_locator_predicate_binds_its_iterator() {
    let head = "typedef int Q[$]; function Q makeq(Q q); return q; endfunction\nmodule top; Q q; int limit;\n";
    for (method, iterator) in [("find", "item"), ("find()", "item"), ("find(n)", "n")] {
        let program =
            format!("{head}  initial q = makeq(q).{method} with ({iterator} > limit); endmodule\n");
        let design = resolve(&program);
        clean(&design);
        assert_eq!(target(&design, iterator), Target::Builtin);
        assert_eq!(
            target(&design, "limit"),
            Target::Symbol(symbol_of(&design, "top", "limit"))
        );
        let missing = program.replace("> limit", "> missing");
        one_error_at(
            &missing,
            3,
            "missing",
            &["`missing` is not declared".into()],
        );
    }
    let out_of_scope = format!("{head}  initial begin q = makeq(q).find(n) with (n > 0);\n    $display(n); end endmodule\n");
    one_error_at(&out_of_scope, 4, "n)", &["`n` is not declared".into()]);
}

#[test]
fn call_result_locator_predicate_resolves_element_members() {
    let head = concat!(
        "typedef struct { int x; } S; typedef S Q[$];\n",
        "function automatic Q makeq(Q q); return q; endfunction\n",
        "class Holder; Q q; endclass function Holder makeh(Holder h); return h; endfunction\n",
        "module top; Q q; Holder h;\n",
    );
    for receiver in ["makeq(q)", "makeh(h).q"] {
        for (method, iterator) in [("find", "item"), ("find()", "item"), ("find(n)", "n")] {
            let program = format!(
                "{head}  initial q = {receiver}.{method} with ({iterator}.x > 0); endmodule\n"
            );
            let design = resolve(&program);
            clean(&design);
            let structure = design.symbols_of(design.unit())["S"];
            let members = design.symbol(structure).members.unwrap();
            assert_eq!(
                target(&design, &format!("{iterator}.x")),
                Target::Member(design.symbols_of(members)["x"])
            );

            let missing = program.replace(".x >", ".missing >");
            one_error_at(&missing, 5, "missing", &["has no member `missing`".into()]);
        }
    }
}

#[test]
fn call_result_locator_predicate_uses_each_element_specialization() {
    let head = concat!(
        "typedef struct { int x; } Inner; typedef struct { Inner child; } S; typedef S Q[$];\n",
        "class G #(type T = int); function T get(); endfunction\n",
        "  function void f(); T q; q = get().find(n) with (n.child.x > 0); endfunction endclass\n",
        "module top; G#(Q) g; endmodule\n",
    );
    let design = resolve(head);
    clean(&design);
    let structure = design.symbols_of(design.unit())["Inner"];
    let members = design.symbol(structure).members.unwrap();
    assert_eq!(
        target(&design, "n.child.x"),
        Target::Member(design.symbols_of(members)["x"])
    );
    let missing = head.replace(".x >", ".missing >");
    one_error_at(&missing, 3, "missing", &["has no member `missing`".into()]);
}

#[test]
fn call_result_coverage_options_check_names_and_levels() {
    let head = "covergroup cg; cp: coverpoint 1; endgroup\nfunction cg make(); endfunction\n";
    for field in ["option.goal", "type_option.strobe", "cp.option.weight"] {
        clean(&resolve(&format!(
            "{head}module top; initial $display(make().{field}); endmodule"
        )));
    }
    for (field, at, problem) in [
        (
            "option.no_such_field",
            "no_such_field",
            "names no coverage option",
        ),
        (
            "type_option.no_such_field",
            "no_such_field",
            "names no coverage option",
        ),
        (
            "cp.type_option.strobe",
            "strobe",
            "not an option of a coverpoint",
        ),
    ] {
        one_error_at(
            &format!("{head}module top; initial $display(make().{field}); endmodule"),
            3,
            at,
            &[problem.into()],
        );
    }
}

#[test]
fn call_result_of_a_parameterized_static_call_keeps_the_callee() {
    let program = concat!(
        "class C; int x; endclass\n",
        "class G #(int P = 1); static function C make(); endfunction endclass\n",
        "module top; localparam N = 2; initial $display(G#(N)::make().missing); endmodule\n",
    );
    one_error_at(
        program,
        3,
        "missing",
        &["`make()` returns `C`, which has no member `missing`".into()],
    );
}

#[test]
fn call_result_keeps_each_upward_callees_members() {
    let source = concat!(
        "module leaf1; function struct packed {int x;} f(); endfunction endmodule\n",
        "module leaf2; function struct packed {int y;} f(); endfunction endmodule\n",
        "module p1; leaf1 l(); child c(); endmodule\n",
        "module p2; leaf2 l(); child c(); endmodule\n",
        "module child; int z; initial z = l.f().x; endmodule\n",
    );
    for instances in ["p1 a(); p2 b();", "p2 b(); p1 a();"] {
        let program = format!("{source}module top; {instances} endmodule");
        one_error_at(
            &program,
            5,
            "x;",
            &["has no member `x`".into(), "top.b.c".into()],
        );
        let design = resolve(&program);
        let sites = &reference(&design, "x").sites;
        assert_eq!(sites.len(), 2);
        assert_eq!(sites.iter().filter(|site| site.target.is_some()).count(), 1);
    }
}

#[test]
fn call_result_locator_predicate_reads_the_iterator_index() {
    for (element, method, iterator) in [
        ("int", "find", "item"),
        ("struct { int x; }", "find(n)", "n"),
    ] {
        let program = format!(
            "typedef {element} E; typedef E Q[$];\nfunction automatic Q make(Q q); return q; endfunction\nmodule top; Q q; initial q = make(q).{method} with ({iterator}.index > 0); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        assert_eq!(
            target(&design, &format!("{iterator}.index")),
            Target::Builtin
        );
        one_error_at(
            &program.replace(".index", ".missing"),
            3,
            "missing",
            &["has no member `missing`".into()],
        );
    }
}

#[test]
fn call_result_locator_predicate_distinguishes_scopes_from_the_iterator() {
    for owner in [
        "package n; parameter int x = 0; endpackage",
        "class n; static int x; endclass",
    ] {
        let program = format!(
            "{owner}\ntypedef struct {{ int x; }} S; typedef S Q[$];\nfunction automatic Q make(Q q); return q; endfunction\nmodule top; Q q; initial q = make(q).find(n) with (n.x > n::x); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        let structure = design.symbols_of(design.unit())["S"];
        let fields = design.symbol(structure).members.unwrap();
        assert_eq!(
            target(&design, "n.x"),
            Target::Member(design.symbols_of(fields)["x"])
        );
        assert_eq!(
            target(&design, "n::x"),
            Target::Symbol(symbol_of(&design, "n", "x"))
        );
    }
}

#[test]
fn call_result_local_access_compares_associative_key_types() {
    for (first, second, allow) in [
        ("int", "string", false),
        ("int", "I", true),
        ("int", "int", true),
        ("enum { P }", "enum { R }", false),
        ("enum { P }", "I", true),
        (
            "struct packed { int x; }",
            "struct packed { int x; }",
            false,
        ),
        ("struct packed { int x; }", "I", true),
        (
            "struct packed { Field x; }",
            "struct packed { Field x; }",
            false,
        ),
        ("struct packed { Field x; }", "I", true),
    ] {
        let program = format!(
            "typedef int Field; typedef {first} I; typedef {second} J;\ntypedef int A[I]; typedef int B[J];\nclass G #(type T = int); local int hidden;\n  function G#(A) other(); endfunction\n  function int f(); return other().hidden; endfunction endclass\nmodule top; G#(B) g; endmodule\n"
        );
        if allow {
            clean(&resolve(&program));
        } else {
            one_error_at(&program, 5, "hidden", &["different specialization".into()]);
        }
    }
}

#[test]
fn call_result_locator_iterator_shadows_wildcard_candidates() {
    for (method, iterator) in [("find(n)", "n"), ("find", "item")] {
        let program = format!(
            "package p; parameter int {iterator} = 1, limit = 1; endpackage\n\
             typedef int Q[$]; function automatic Q make(Q q); return q; endfunction\n\
             module top; import p::*; Q q;\n\
               initial q = make(q).{method} with ({iterator} > limit);\n\
               int {iterator}; endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        assert_eq!(target(&design, iterator), Target::Builtin);
        assert_eq!(
            target(&design, "limit"),
            Target::Symbol(symbol_of(&design, "p", "limit"))
        );

        // A genuine wildcard use inside the same predicate still imports its name.
        let conflicting = program.replace(
            &format!("int {iterator}; endmodule"),
            "int limit; endmodule",
        );
        one_error_at(&conflicting, 5, "limit", &["limit".into(), "import".into()]);
    }
}

#[test]
fn call_result_locator_index_members_use_the_associative_key() {
    for (method, iterator) in [("find", "item"), ("find(n)", "n")] {
        for receiver in ["make(m)", "holder(h).map", "g.get()", "make_rows(r)[0]"] {
            let program = format!(
                "typedef struct packed {{ int x; }} Key; typedef int Map[Key];\n\
                 function automatic Map make(Map m); return m; endfunction\n\
                 class H; int map[Key]; endclass function H holder(H h); return h; endfunction\n\
                 typedef Map Rows[2]; function automatic Rows make_rows(Rows r); return r; endfunction\n\
                 class G #(type T = int); function T get(); endfunction endclass\n\
                 module top; Map m; H h; G#(Map) g; Rows r; int q[$];\n\
                   initial q = {receiver}.{method} with ({iterator}.index.x > 0); endmodule\n"
            );
            let design = resolve(&program);
            clean(&design);
            let key = design.symbols_of(design.unit())["Key"];
            let fields = design.symbol(key).members.unwrap();
            assert_eq!(
                target(&design, &format!("{iterator}.index.x")),
                Target::Member(design.symbols_of(fields)["x"])
            );
            one_error_at(
                &program.replace(".index.x", ".index.missing"),
                7,
                "missing",
                &["has no member `missing`".into()],
            );
        }
    }
}

#[test]
fn call_result_locator_index_uses_the_specialized_key() {
    let program = concat!(
        "typedef struct packed { int x; } Key;\n",
        "class G #(type K = int); typedef int Map[K]; function Map get(); endfunction\n",
        "  function void f(); int q[$]; q = get().find with (item.index.x > 0); endfunction endclass\n",
        "module top; G#(Key) g; endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let key = design.symbols_of(design.unit())["Key"];
    let fields = design.symbol(key).members.unwrap();
    assert_eq!(
        target(&design, "item.index.x"),
        Target::Member(design.symbols_of(fields)["x"])
    );
    one_error_at(
        &program.replace("G#(Key)", "G#(int)"),
        3,
        "x >",
        &["has no member `x`".into()],
    );
    let expression = "item.index[7:4].x";
    one_error_at(
        &program.replace("item.index.x", expression),
        3,
        "x >",
        &[
            "the iterator index has no member `x` where `K` is".into(),
            format!("({expression})"),
        ],
    );
}

#[test]
fn call_result_class_random_state_methods_resolve_to_builtins() {
    let program = concat!(
        "class C; endclass function automatic C make(C c); return c; endfunction\n",
        "module top; C c; string s; initial begin\n",
        "  s = make(c).get_randstate(); make(c).set_randstate(s); make(c).srandom(1);\n",
        "end endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for name in ["get_randstate", "set_randstate", "srandom"] {
        assert_eq!(target(&design, name), Target::Builtin);
    }
    one_error_at(
        &program.replace("get_randstate", "no_such_method"),
        3,
        "no_such_method",
        &["has no member `no_such_method`".into()],
    );
}

#[test]
fn nested_array_predicates_bind_each_receivers_element() {
    let declarations = concat!(
        "typedef struct packed { int x; } A; typedef A As[$];\n",
        "typedef struct packed { int y; } B; typedef B Bs[$];\n",
        "function automatic As make(As a); return a; endfunction\n",
        "module top; As a, q; Bs b;\n",
    );
    for (outer, u, inner, v) in [
        ("find", "item", "sum", "item"),
        ("find(u)", "u", "sum(v)", "v"),
    ] {
        let program = format!("{declarations}  initial q = make(a).{outer} with ((b.{inner} with ({v}.y) + {u}.x) > 0); endmodule\n");
        let design = resolve(&program);
        clean(&design);
        for (ty, iterator, field) in [("A", u, "x"), ("B", v, "y")] {
            let ty = design.symbols_of(design.unit())[ty];
            let fields = design.symbol(ty).members.unwrap();
            assert_eq!(
                target(&design, &format!("{iterator}.{field}")),
                Target::Member(design.symbols_of(fields)[field])
            );
        }
        one_error_at(
            &program.replace(&format!("{v}.y"), &format!("{v}.x")),
            5,
            "x)",
            &["has no member `x`".into()],
        );
    }
    // A named outer iterator remains visible inside the inner predicate,
    // including when it supplies the inner array.
    let nested = concat!(
        "typedef struct packed { int y; } B; typedef B Bs[$];\n",
        "class A; int x; Bs values; endclass typedef A As[$];\n",
        "function automatic As make(As a); return a; endfunction\n",
        "module top; As a, q; initial q = make(a).find(u) with (u.values.sum(v) with (v.y + u.x) > 0); endmodule\n",
    );
    let design = resolve(nested);
    clean(&design);
    assert_eq!(
        target(&design, "u.x"),
        Target::Member(symbol_of(&design, "A", "x"))
    );
    let b = design.symbols_of(design.unit())["B"];
    let fields = design.symbol(b).members.unwrap();
    assert_eq!(
        target(&design, "v.y"),
        Target::Member(design.symbols_of(fields)["y"])
    );
}

#[test]
fn inline_associative_index_fields_bind_to_their_declaration() {
    for kind in ["struct", "union"] {
        let key = format!("{kind} packed {{ int x; }}");
        for (declaration, receiver) in [
            (format!("typedef int M[{key}];"), "make(m)"),
            (format!("class M; int a[{key}]; endclass"), "make(m).a"),
        ] {
            for (method, name) in [("find", "item"), ("find(k)", "k")] {
                let program = format!(
                    "{declaration}\n\
                     function automatic M make(M m); return m; endfunction\n\
                     module top; M m; int q[$];\n  initial q = {receiver}.{method} with ({name}.index.x > 0); endmodule\n"
                );
                let design = resolve(&program);
                clean(&design);
                let Target::Member(field) = target(&design, &format!("{name}.index.x")) else {
                    panic!("expected a declared key field");
                };
                let field = design.symbol(field);
                assert_eq!(field.name, "x");
                assert_eq!(
                    field.node.text_range().start.as_usize(),
                    program.find("x;").unwrap()
                );
                one_error_at(
                    &program.replace(".index.x", ".index.missing"),
                    4,
                    "missing",
                    &["has no member `missing`".into()],
                );
            }
        }
    }
}

#[test]
fn returned_class_randomization_methods_check_the_receiver() {
    let header = concat!(
        "class C; rand int x, arr[2]; randc bit y; int plain; constraint con { x > 0; } endclass\n",
        "function automatic C make(C c); return c; endfunction\n",
        "module top; C c; int r; initial begin\n",
    );
    for (statement, method) in [
        ("if (make(c).randomize) r = 1;", "randomize"),
        ("r = make(c).randomize();", "randomize"),
        ("make(c).constraint_mode(0);", "constraint_mode"),
        ("make(c).con.constraint_mode(0);", "constraint_mode"),
        ("r = make(c).con.constraint_mode();", "constraint_mode"),
        ("make(c).rand_mode(0);", "rand_mode"),
        ("make(c).x.rand_mode(0);", "rand_mode"),
        ("r = make(c).y.rand_mode();", "rand_mode"),
        ("make(c).arr.rand_mode(0);", "rand_mode"),
    ] {
        let design = resolve(&format!("{header}  {statement} end endmodule"));
        clean(&design);
        assert_eq!(target(&design, method), Target::Builtin);
    }
    for (receiver, method) in [
        ("make(c)", "no_such_method"),
        ("make(c).plain", "rand_mode"),
        ("make(c).x", "constraint_mode"),
        ("make(c).con", "rand_mode"),
    ] {
        one_error_at(
            &format!("{header}  r = {receiver}.{method}(); end endmodule"),
            4,
            method,
            &[format!("has no member `{method}`")],
        );
    }
}

// ---- a member read after parentheses or a cast (A.8.1, §6.24)

/// The members of the typedef `name` of the compilation unit, through its
/// declaration in the design.
fn members_of(design: &Design, name: &str) -> std::collections::BTreeMap<String, SymbolId> {
    match design.symbol(design.symbols_of(design.unit())[name]).kind {
        SymbolKind::Typedef { members } => design
            .symbols_of(members.expect("an aggregate typedef"))
            .clone(),
        _ => panic!("`{name}` is a typedef"),
    }
}

#[test]
fn a_member_after_parentheses_is_read_in_the_type_of_what_they_enclose() {
    // A parenthesized expression is the expression it encloses, so a member
    // after it is read as the member of the value that expression denotes
    // is: of a variable of a struct type, through nested parentheses, of an
    // indexed element of an array of structs, of a class handle a method is
    // called on, and of the result of a call (§13.4.1). A variable of the
    // module that has the name of the member does not supply it.
    let program = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "class D; int x; endclass\n",
        "class C; D d; function D f(); f = new; endfunction endclass\n",
        "function C make(); make = new; endfunction\n",
        "module top;\n",
        "  s_t v;\n",
        "  s_t arr[4];\n",
        "  C c;\n",
        "  int a, x;\n",
        "  initial $display((v).a, ((v)).b, (arr[0]).a, (c).f().x, (c).d, (make()).d.x);\n",
        "endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let s_t = members_of(&design, "s_t");
    for (chain, member) in [
        ("(v).a", s_t["a"]),
        ("((v)).b", s_t["b"]),
        ("(arr[0]).a", s_t["a"]),
        ("(c).f", symbol_of(&design, "C", "f")),
        ("(c).f().x", symbol_of(&design, "D", "x")),
        ("(c).d", symbol_of(&design, "C", "d")),
        ("(make()).d", symbol_of(&design, "C", "d")),
        ("(make()).d.x", symbol_of(&design, "D", "x")),
    ] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(member)),
            "{chain}"
        );
    }
    // The names in parentheses are read where they are written, as the
    // same names without parentheses are.
    for (name, symbol) in [("v", "v"), ("arr[0]", "arr"), ("c", "c")] {
        let Target::Symbol(found) = target(&design, name) else {
            panic!("{name} names its declaration");
        };
        assert_eq!(found, symbol_of(&design, "top", symbol), "{name}");
    }
}

#[test]
fn parentheses_preserve_the_specialization_of_a_dotted_name() {
    let program = concat!(
        "class D; int x; endclass\n",
        "class Box #(type T=int); T value; endclass\n",
        "module top; Box#(D) b; int x;\n",
        "  initial $display(b.value.x, (b).value.x, (b.value).x); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let field = Target::Member(symbol_of(&design, "D", "x"));
    assert_eq!(target(&design, "b.value.x"), field);
    for chain in ["(b).value.x", "(b.value).x"] {
        assert_eq!(after_call(program, &design, chain), Some(field), "{chain}");
    }
}

#[test]
fn parentheses_preserve_module_instance_bindings_of_a_dotted_name() {
    let source = concat!(
        "typedef struct packed { int x; } DefaultT;\n",
        "typedef struct packed { int x; } ActualT;\n",
        "class Box #(type E=int); E value; endclass\n",
        "module leaf #(parameter type T=DefaultT); Box#(T) b;\n",
        "  initial $display((b).value.x, (b.value).x); endmodule\n",
        "module top; leaf#(ActualT) u(); initial $display((u.b.value).x); endmodule\n",
    );
    for default in ["DefaultT", "int"] {
        let program = source.replace("T=DefaultT", &format!("T={default}"));
        let design = resolve(&program);
        clean(&design);
        let field = Some(Target::Member(members_of(&design, "ActualT")["x"]));
        for chain in ["(b).value.x", "(b.value).x", "(u.b.value).x"] {
            assert_eq!(after_call(&program, &design, chain), field, "{chain}");
        }
    }
    let program = source.replace("leaf#(ActualT) u();", "leaf#(ActualT) u(); leaf v();");
    for default in ["DefaultT", "int"] {
        let program = program.replace("T=DefaultT", &format!("T={default}"));
        let design = resolve(&program);
        if default == "DefaultT" {
            clean(&design);
        } else {
            assert_eq!(design.diagnostics().len(), 2, "{}", design.render());
        }
        for chain in ["(b).value.x", "(b.value).x"] {
            let start = program.find(chain).unwrap() + chain.len() - 1;
            let member = design
                .references()
                .iter()
                .find(|reference| reference.node.text_range().as_usize().0 == start)
                .unwrap();
            assert_eq!(member.sites.len(), 2);
            for (instance, ty) in [("top.u", "ActualT"), ("top.v", default)] {
                let field = (ty != "int").then(|| Target::Member(members_of(&design, ty)["x"]));
                assert!(
                    member.sites.iter().any(|site| {
                        site.instance == instance_at(&design, instance) && site.target == field
                    }),
                    "{chain} in {instance}"
                );
            }
            if default == "int" {
                assert!(design.diagnostics().iter().any(|diagnostic| {
                    diagnostic.range == member.node.text_range()
                        && diagnostic.message.contains("has no member `x`")
                        && diagnostic.message.contains("in the instance `top.v`")
                }));
            }
        }
    }
}

#[test]
fn a_dotted_name_is_read_in_each_module_instance_as_its_parenthesized_spelling_is() {
    // A member a plain dotted path reaches through a type parameter of a
    // module is read in each instance of the module, with the type arguments
    // of that instance (§6.20.3, §23.6): a member the type lacks is reported
    // in the instances whose type lacks it alone, and the spelling of the
    // receiver, dotted or parenthesized, changes only the text of the
    // diagnostic. The first argument of a system call may name a type
    // (§20.6), and a path there is read in each instance as a value is.
    let source = concat!(
        "typedef struct packed { int x; } ActualT;\n",
        "class Box #(type E=int); E value; endclass\n",
        "module leaf #(parameter type T=int);\n",
        "  Box#(T) b;\n",
        "  initial $display(b.value.x, (b).value.x, (b.value).x);\n",
        "endmodule\n",
    );
    for (instances, good, bad) in [
        ("leaf#(ActualT) u1(); leaf u2();", "top.u1", "top.u2"),
        ("leaf u2(); leaf#(ActualT) u1();", "top.u1", "top.u2"),
    ] {
        let program = format!("{source}module top; {instances} endmodule\n");
        let design = resolve(&program);
        let field = Some(Target::Member(members_of(&design, "ActualT")["x"]));
        assert_eq!(design.diagnostics().len(), 3, "{}", design.render());
        for chain in ["b.value.x", "(b).value.x", "(b.value).x"] {
            // The member `x` each spelling ends with: the reference of a
            // dotted name is the whole path and the one of a chain is the
            // member, so both are found by the name they end with.
            let display = program.lines().nth(4).unwrap();
            let at = display.find(chain).unwrap();
            let name = program.find(display).unwrap() + at + chain.len() - 1;
            let column = at + chain.len();
            let member = design
                .references()
                .iter()
                .find(|reference| {
                    let (start, end) = reference.node.text_range().as_usize();
                    start <= name && name < end
                })
                .unwrap();
            assert_eq!(member.sites.len(), 2, "{chain}");
            for (instance, target) in [(good, field), (bad, None)] {
                assert!(
                    member.sites.iter().any(|site| {
                        site.instance == instance_at(&design, instance) && site.target == target
                    }),
                    "{chain} in {instance}"
                );
            }
            let reported: Vec<String> = design
                .diagnostics()
                .iter()
                .filter(|diagnostic| {
                    let (start, end) = diagnostic.range.as_usize();
                    start <= name && name < end
                })
                .map(|diagnostic| design.render_diagnostic(diagnostic))
                .collect();
            // Each spelling reports the member once, in the instance whose
            // type lacks it alone. A hierarchical name names the instance
            // within the parentheses quoting the name, a chain of members
            // after them.
            let expected = if chain.starts_with('(') {
                format!(
                    "t.sv:5:{column}: error: `value` is a variable and has no member `x` ({chain}) in the instance `{bad}`"
                )
            } else {
                format!(
                    "t.sv:5:{column}: error: `value` is a variable and has no member `x` ({chain} in the instance `{bad}`)"
                )
            };
            assert_eq!(reported, vec![expected], "{chain}");
        }
    }
}

#[test]
fn class_qualified_fields_use_the_enclosing_module_instance() {
    for (class, receiver) in [
        ("class C; T v;", "this.v"),
        ("class B; T v; endclass class C extends B;", "super.v"),
    ] {
        let plain = format!("{receiver}.x");
        let parenthesized = format!("({receiver}).x");
        for instances in [
            "leaf#(S) good(); leaf bad();",
            "leaf bad(); leaf#(S) good();",
        ] {
            let program = format!(
                "typedef struct packed {{ int x; }} S;\n\
                 module leaf #(type T=int); {class}\n\
                   function int f(); return {plain} + {parenthesized}; endfunction\n\
                 endclass C c; initial begin c = new; $display(c.f()); end endmodule\n\
                 module top; {instances} endmodule\n"
            );
            let design = resolve(&program);
            let field = Some(Target::Member(members_of(&design, "S")["x"]));
            assert_eq!(design.diagnostics().len(), 2, "{}", design.render());
            // The dotted reference spans the whole path. The reference after
            // the closing parenthesis spans only the final field name.
            for (spelling, member) in [
                (&plain, reference(&design, &plain)),
                (&parenthesized, reference(&design, "x")),
            ] {
                assert_eq!(member.sites.len(), 2, "{spelling}");
                for (instance, target) in [("top.good", field), ("top.bad", None)] {
                    assert!(
                        member.sites.iter().any(|site| {
                            site.instance == instance_at(&design, instance) && site.target == target
                        }),
                        "{spelling} in {instance}"
                    );
                }
                let end = program.find(spelling).unwrap() + spelling.len();
                assert!(
                    design.diagnostics().iter().any(|diagnostic| {
                        diagnostic.range.as_usize() == (end - 1, end)
                            && diagnostic.message.contains("has no member `x`")
                            && diagnostic.message.contains("in the instance `top.bad`")
                    }),
                    "{}",
                    design.render()
                );
            }
        }
    }
}

#[test]
fn parentheses_preserve_iterator_key_types_of_index_calls_and_cast_arrays() {
    let head = concat!(
        "typedef struct packed { int k; } K; typedef int Map[K];\n",
        "module top; Map map; int q[$]; int k;\n",
    );
    for receiver in ["map", "Map'(map)", "(Map'(map))"] {
        for suffix in [
            "(item.index).k",
            "(item.index()).k",
            "(item).index().k",
            "((item).index()).k",
        ] {
            let program =
                format!("{head}  initial q = {receiver}.find() with ({suffix} > 0); endmodule\n");
            let design = resolve(&program);
            clean(&design);
            assert_eq!(
                after_call(&program, &design, suffix),
                Some(Target::Member(members_of(&design, "K")["k"])),
                "{receiver}: {suffix}"
            );
            one_error_at(
                &program.replace(".k >", ".missing >"),
                3,
                "missing",
                &["the iterator index has no member `missing`".into()],
            );
        }
    }
}

#[test]
fn casts_preserve_specialized_iterator_key_types() {
    let head = concat!(
        "typedef struct packed { int k; } K;\n",
        "class G #(type T=int); typedef int Map[T];\n",
        "  Map map; int q[$]; function void f();\n",
        "    q = Map'(map).find() with ((item.index()).k > 0);\n",
        "  endfunction endclass\n",
        "module top; G#(K) g; endmodule\n",
    );
    let design = resolve(head);
    clean(&design);
    assert_eq!(
        after_call(head, &design, "(item.index()).k"),
        Some(Target::Member(members_of(&design, "K")["k"]))
    );
    one_error_at(
        &head.replace("G#(K)", "G#(int)"),
        4,
        "k >",
        &["the iterator index has no member `k`".into()],
    );
}

#[test]
fn parentheses_preserve_array_iterator_element_and_key_types() {
    let head = concat!(
        "typedef struct packed { int x; } S; typedef S Queue[$];\n",
        "typedef S [1:0] Keys; typedef int Map[S];\n",
        "function automatic Queue make(Queue q); return q; endfunction\n",
        "function automatic Map make_map(Map m); return m; endfunction\n",
        "module top; Queue rows, good; Map map; int maps[Keys], keys[$]; int item, n, x;\n",
    );
    for (method, iterator) in [("find()", "item"), ("find(n)", "n")] {
        for (receiver, result, suffix) in [
            ("rows", "good", ""),
            ("make(rows)", "good", ""),
            ("map", "keys", ".index"),
            ("make_map(map)", "keys", ".index"),
            ("maps", "keys", ".index[0]"),
        ] {
            let mut expressions = vec![
                format!("({iterator}{suffix}).x"),
                format!("(({iterator}{suffix})).x"),
            ];
            if !suffix.is_empty() {
                expressions.extend([
                    format!("({iterator}){suffix}.x"),
                    format!("(({iterator}){suffix}).x"),
                ]);
            }
            for expression in expressions {
                let program = format!(
                    "{head}  initial {result} = {receiver}.{method} with ({expression} > 0); endmodule\n"
                );
                let design = resolve(&program);
                clean(&design);
                assert_eq!(
                    after_call(&program, &design, &expression),
                    Some(Target::Member(members_of(&design, "S")["x"])),
                    "{expression}"
                );
                if expression.contains(&format!("({iterator})")) {
                    assert_eq!(target(&design, iterator), Target::Builtin);
                    if !suffix.is_empty() {
                        assert_eq!(
                            after_call(&program, &design, &format!("({iterator}).index")),
                            Some(Target::Builtin)
                        );
                    }
                } else {
                    assert_eq!(
                        target(&design, &format!("{iterator}{suffix}")),
                        Target::Builtin
                    );
                }
                one_error_at(
                    &program.replace(".x >", ".missing >"),
                    6,
                    "missing",
                    &["has no member `missing`".into()],
                );
            }
        }
    }
}

#[test]
fn parenthesized_array_iterators_keep_class_specializations() {
    let head = concat!(
        "typedef struct packed { int x; } S; typedef S Queue[$];\n",
        "class G #(type T=int, type K=int);\n",
        "  typedef int Map[K]; function T rows(); endfunction function Map map(); endfunction\n",
        "  function void f(); T q; int keys[$];\n",
        "    q = rows().find(n) with ((n).x > 0);\n",
        "    keys = map().find() with ((item.index).x > 0);\n",
        "  endfunction endclass\n",
        "module top; G#(Queue, S) g; endmodule\n",
    );
    for key in ["(item.index).x", "(item).index.x", "((item).index).x"] {
        let program = head.replace("(item.index).x", key);
        let design = resolve(&program);
        clean(&design);
        let field = Some(Target::Member(members_of(&design, "S")["x"]));
        for expression in ["(n).x", key] {
            assert_eq!(after_call(&program, &design, expression), field);
        }
        one_error_at(
            &program.replace("G#(Queue, S)", "G#(Queue, int)"),
            6,
            "x >",
            &["the iterator index has no member `x`".into()],
        );
    }
}

#[test]
fn parentheses_preserve_array_iterator_selects() {
    let head = concat!(
        "typedef struct packed { int x, index; } S; typedef S [1:0] Pair;\n",
        "module top; Pair rows[$], good[$]; int map[Pair]; int keys[$];\n",
    );
    for (receiver, result, iterator) in [("rows", "good", "item"), ("map", "keys", "item.index")] {
        let expression = format!("({iterator}[0]).x");
        let program = format!(
            "{head}  initial {result} = {receiver}.find() with ({expression} > 0); endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        assert_eq!(
            after_call(&program, &design, &expression),
            Some(Target::Member(members_of(&design, "S")["x"]))
        );
        let field = format!("({iterator}[0]).index");
        let program_with_field = program.replace(&expression, &field);
        let design = resolve(&program_with_field);
        clean(&design);
        assert_eq!(
            after_call(&program_with_field, &design, &field),
            Some(Target::Member(members_of(&design, "S")["index"]))
        );
        let range = format!("({iterator}[0][7:4]).x");
        one_error_at(
            &program.replace(&expression, &range),
            3,
            "x >",
            &["has no member `x`".into(), range],
        );
    }
}

#[test]
fn a_parenthesized_type_name_still_names_no_object() {
    let types = "typedef struct packed {int x;} S; class C; int x; endclass";
    for (name, kind) in [("S", "a type"), ("C", "a class")] {
        one_error_at(
            &format!("{types}\nmodule top; initial $display(({name}).x); endmodule\n"),
            2,
            "x)",
            &[format!(
                "is not read after `{name}`, which names {kind} and no object"
            )],
        );
    }
}

#[test]
fn parentheses_continue_a_member_or_select_of_a_call_result() {
    let program = concat!(
        "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
        "class C; S p; endclass\n",
        "function C make(); endfunction function rows_t rows(); endfunction\n",
        "module top; initial $display((make().p).x, ((make()).p).x, (rows()[0]).x); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for chain in ["(make().p).x", "((make()).p).x", "(rows()[0]).x"] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(members_of(&design, "S")["x"])),
            "{chain}"
        );
    }
}

#[test]
fn a_member_the_value_in_parentheses_does_not_have_is_reported_at_the_name() {
    // What the parentheses enclose names the value in the diagnostic, as it
    // does without the parentheses.
    let head = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "class C; int x; endclass\n",
        "function C make(); make = new; endfunction\n",
    );
    for (body, member, expected) in [
        (
            "s_t v; initial $display((v).nope);",
            "nope)",
            "`v` is a variable and has no member `nope` ((v).nope)",
        ),
        (
            "int y; initial $display(((y)).a);",
            "a)",
            "`y` is a variable and has no member `a` (((y)).a)",
        ),
        (
            "C c; initial $display((c).nope);",
            "nope)",
            "`c` is a variable and has no member `nope` ((c).nope)",
        ),
        (
            "s_t arr[4]; initial $display((arr).a);",
            "a)",
            "`arr` is a variable and has no member `a` ((arr).a)",
        ),
        (
            "initial $display((make().x).bad);",
            "bad)",
            "`x` is a variable and has no member `bad` ((make().x).bad)",
        ),
        (
            "initial $display((make()).y);",
            "y)",
            "`make()` returns `C`, which has no member `y` ((make()).y)",
        ),
    ] {
        one_error_at(
            &format!("{head}module top; {body} endmodule\n"),
            4,
            member,
            &[expected.to_owned()],
        );
    }
}

#[test]
fn a_member_after_a_cast_is_read_in_the_type_the_cast_names() {
    // A cast has the type written before its apostrophe (§6.24), so a
    // member after it is read in that type as the member of a value of the
    // type is: a field of the struct, a field of a field's type, a method
    // of a class the typedef names, and the built-in methods of an enum
    // type. The cast in parentheses reads the same, and a variable of the
    // module named like the member does not supply it.
    let program = concat!(
        "typedef struct packed {int a; int b;} inner_t;\n",
        "typedef struct packed {int a; inner_t n;} s_t;\n",
        "typedef enum { RED, GREEN } color_t;\n",
        "class C; int x; function int m(); return x; endfunction endclass\n",
        "typedef C handle_t;\n",
        "module top #(parameter type T=s_t);\n",
        "  int y; C c; T v;\n",
        "  int a;\n",
        "  initial $display(s_t'(y).a, (s_t'(y)).n.b, s_t'((y)).n.a, color_t'(y).next(), handle_t'(y).m());\n",
        "  initial $display(C'(c).x, T'(v).a);\n",
        "endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let s_t = members_of(&design, "s_t");
    let inner = members_of(&design, "inner_t");
    for (chain, member) in [
        ("s_t'(y).a", s_t["a"]),
        ("(s_t'(y)).n", s_t["n"]),
        ("C'(c).x", symbol_of(&design, "C", "x")),
        ("T'(v).a", s_t["a"]),
        ("(s_t'(y)).n.b", inner["b"]),
        ("s_t'((y)).n", s_t["n"]),
        ("s_t'((y)).n.a", inner["a"]),
        ("handle_t'(y).m", symbol_of(&design, "C", "m")),
    ] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(member)),
            "{chain}"
        );
    }
    assert_eq!(
        after_call(program, &design, "color_t'(y).next"),
        Some(Target::Builtin)
    );
    // The name of the type is read where it is written.
    assert!(matches!(
        reference(&design, "s_t").target,
        Some(Target::Symbol(symbol)) if symbol == design.symbols_of(design.unit())["s_t"]
    ));
}

#[test]
fn a_cast_to_a_type_parameter_uses_the_selected_specialization() {
    let program = concat!(
        "typedef struct packed {int x;} S;\n",
        "class Box #(type T=int); T value; endclass\n",
        "class G #(type T=int); function int f(T y); return T'(y).value.x; endfunction endclass\n",
        "module leaf #(parameter type U=int); U v; initial $display(U'(v).x); endmodule\n",
        "module top; G#(Box#(S)) g; leaf#(S) u(); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let field = Some(Target::Member(members_of(&design, "S")["x"]));
    assert_eq!(after_call(program, &design, "T'(y).value.x"), field);
    assert_eq!(after_call(program, &design, "U'(v).x"), field);
}

#[test]
fn a_member_the_type_of_a_cast_does_not_have_is_reported_at_the_name() {
    // The diagnostic names the cast and its type, and points at the member.
    let head = "typedef struct packed {int a; int b;} s_t;\n";
    for (body, member, expected) in [
        (
            "int y; initial $display(s_t'(y).nope);",
            "nope)",
            "`s_t'(y)` casts to `s_t`, which has no member `nope` (s_t'(y).nope)",
        ),
        (
            "int y; initial $display((s_t'(y)).nope);",
            "nope)",
            "`s_t'(y)` casts to `s_t`, which has no member `nope` ((s_t'(y)).nope)",
        ),
        (
            "int y; initial $display(s_t'(y).a.nope);",
            "nope)",
            "`a` is a variable and has no member `nope` (s_t'(y).a.nope)",
        ),
        (
            "int y; initial $display(int'(y).a);",
            "a)",
            "`int'(y)` casts to `int`, which has no member `a` (int'(y).a)",
        ),
        (
            "class C; int x; endclass C c; initial $display(C'(c).missing);",
            "missing)",
            "`C'(c)` casts to `C`, which has no member `missing` (C'(c).missing)",
        ),
        (
            "parameter N=32; int i; initial $display(N'(i).bogus);",
            "bogus)",
            "`N'(i)` casts to a vector of `N` bits, which has no member `bogus` (N'(i).bogus)",
        ),
        (
            "int y; initial $display(32'(y).a);",
            "a)",
            "`32'(y)` casts to a vector of `32` bits, which has no member `a` (32'(y).a)",
        ),
        (
            "s_t v; initial $display(unsigned'(v).a);",
            "a)",
            "`unsigned'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` (unsigned'(v).a)",
        ),
    ] {
        one_error_at(
            &format!("{head}module top; {body} endmodule\n"),
            2,
            member,
            &[expected.to_owned()],
        );
    }
    // A type the cast names that is not declared is reported at its name,
    // and the member after the cast is not read.
    one_error_at(
        "module top; int y; initial $display(nosuch'(y).a); endmodule\n",
        1,
        "nosuch",
        &["`nosuch` is not declared".to_owned()],
    );
}

#[test]
fn a_member_after_a_signing_cast_is_reported_as_a_member_of_a_vector() {
    // A signing cast gives the value of its operand the signedness written
    // and keeps its size; IEEE 1800 §6.24.1 says no more of the result than
    // that, so it is read as a cast to a vector of the bits of the operand,
    // which has no member. A member after it is reported at the member as one
    // after a cast to a size is, whether the type of the operand declares
    // the member or the scope declares a name like it: by either signing,
    // in parentheses, within a constant cast and around one, after an
    // element of an array, as a call and with white space about the
    // apostrophe. A member of a chain after the first is not read.
    let head = "typedef struct packed {int a; int b;} s_t;\n";
    for (body, member, expected) in [
        (
            "s_t v; int a; initial $display(signed'(v).a);",
            "a)",
            "`signed'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` (signed'(v).a)",
        ),
        (
            "s_t v; int b; initial $display(unsigned'(v).b);",
            "b)",
            "`unsigned'(v)` casts to a vector of `$bits(v)` bits, which has no member `b` (unsigned'(v).b)",
        ),
        (
            "s_t v; initial $display((signed'(v)).a);",
            "a)",
            "`signed'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` ((signed'(v)).a)",
        ),
        (
            "s_t v; initial $display(const'(signed'(v)).a);",
            "a)",
            "`signed'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` (const'(signed'(v)).a)",
        ),
        (
            "s_t v; initial $display(signed'(const'(v)).a);",
            "a)",
            "`signed'(const'(v))` casts to a vector of `$bits(const'(v))` bits, which has no member `a` (signed'(const'(v)).a)",
        ),
        (
            "s_t v; initial $display((const'(unsigned'(v))).b);",
            "b)",
            "`unsigned'(v)` casts to a vector of `$bits(v)` bits, which has no member `b` ((const'(unsigned'(v))).b)",
        ),
        (
            "s_t arr[2]; initial $display(signed'(arr[1]).b);",
            "b)",
            "`signed'(arr[1])` casts to a vector of `$bits(arr[1])` bits, which has no member `b` (signed'(arr[1]).b)",
        ),
        (
            "s_t v; initial $display(signed'(v).a());",
            "a()",
            "`signed'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` (signed'(v).a())",
        ),
        (
            "s_t v; initial $display( unsigned ' ( v ) . b );",
            "b )",
            "`unsigned'(v)` casts to a vector of `$bits(v)` bits, which has no member `b` (unsigned'(v).b)",
        ),
        (
            "typedef enum { X, Y } e_t; e_t e; initial $display(signed'(e).nope);",
            "nope)",
            "`signed'(e)` casts to a vector of `$bits(e)` bits, which has no member `nope` (signed'(e).nope)",
        ),
        (
            "s_t v; initial $display(signed'(v).a.b);",
            "a.",
            "`signed'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` (signed'(v).a)",
        ),
    ] {
        one_error_at(
            &format!("{head}module top; {body} endmodule\n"),
            2,
            member,
            &[expected.to_owned()],
        );
    }
    // The operand is read where it is written, whether a member follows the
    // cast or none does.
    for body in [
        "s_t w; int a; initial $display(signed'(w).a);",
        "s_t w; int r; initial begin r = signed'(w); r = unsigned'(w); end",
    ] {
        let program = format!("{head}module top; {body} endmodule\n");
        let design = resolve(&program);
        let w = symbol_of(&design, "top", "w");
        let reads: Vec<_> = design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "w")
            .map(|reference| reference.target)
            .collect();
        assert!(!reads.is_empty(), "{body}");
        assert!(
            reads
                .iter()
                .all(|target| *target == Some(Target::Symbol(w))),
            "{body}: {reads:?}"
        );
    }
}

#[test]
fn a_member_after_an_expression_whose_type_is_not_computed_is_not_read() {
    // The type of a parenthesized expression that is neither a name nor a
    // call, and of a constant cast of an operand that is neither a name nor
    // a call, is unknown. A cast that gives the operand its own type by a
    // signing is `a_member_after_a_signing_cast_is_reported_as_a_member_of_a_vector`.
    let program = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "module top;\n",
        "  s_t v;\n",
        "  initial $display((v + v).a, (const'(v + v)).a);\n",
        "endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for chain in ["(v + v).a", "(const'(v + v)).a"] {
        assert_eq!(after_call(program, &design, chain), None, "{chain}");
    }
}

#[test]
fn a_member_after_a_constant_cast_is_read_in_the_type_of_its_operand() {
    // The constant cast gives the operand its own type (IEEE 1800 §6.24.2),
    // so a member after it is read as one after the operand in parentheses
    // is (A.8.1): in the value a variable denotes, through nested
    // parentheses, an indexed element of an array, a parameter, a name read
    // through an instance, the result of a call (§13.4.1) and the type
    // another cast names. A variable of the module that has the name of the
    // member does not supply it.
    let program = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "class D; int x; endclass\n",
        "class C; D d; function D f(); f = new; endfunction endclass\n",
        "function C make(); make = new; endfunction\n",
        "module leaf; s_t v; endmodule\n",
        "module top;\n",
        "  s_t v;\n",
        "  s_t arr[4];\n",
        "  localparam s_t P = s_t'(3);\n",
        "  int y;\n",
        "  C c;\n",
        "  int a, x;\n",
        "  leaf u1();\n",
        "  initial $display(const'(v).a, const'((v)).b, const'(arr[0]).a, const'(P).b, const'(u1.v).a);\n",
        "  initial $display(const'(c).f().x, const'(c).d, const'(make()).d.x, (const'(s_t'(y))).a);\n",
        "endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let s_t = members_of(&design, "s_t");
    for (chain, member) in [
        ("const'(v).a", s_t["a"]),
        ("const'((v)).b", s_t["b"]),
        ("const'(arr[0]).a", s_t["a"]),
        ("const'(P).b", s_t["b"]),
        ("const'(u1.v).a", s_t["a"]),
        ("const'(c).f", symbol_of(&design, "C", "f")),
        ("const'(c).f().x", symbol_of(&design, "D", "x")),
        ("const'(c).d", symbol_of(&design, "C", "d")),
        ("const'(make()).d", symbol_of(&design, "C", "d")),
        ("const'(make()).d.x", symbol_of(&design, "D", "x")),
        ("(const'(s_t'(y))).a", s_t["a"]),
    ] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(member)),
            "{chain}"
        );
    }
    // The names in the cast are read where they are written, once each, as
    // the same names in parentheses are.
    for (name, symbol) in [("v", "v"), ("arr[0]", "arr"), ("c", "c")] {
        let Target::Symbol(found) = target(&design, name) else {
            panic!("{name} names its declaration");
        };
        assert_eq!(found, symbol_of(&design, "top", symbol), "{name}");
    }
    // The operand is read once: the cast adds no reference of its own.
    let program = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "module top; s_t arr[2]; initial $display(const'(arr[0]).a, const'(arr[1]).b); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    assert_eq!(
        design
            .references()
            .iter()
            .filter(|reference| reference.node.text().starts_with("arr["))
            .count(),
        2,
        "each operand `arr` is read once"
    );
    // The built-in methods of an enum resolve on the cast of a value of it.
    let program = concat!(
        "typedef enum { RED, GREEN } color_t;\n",
        "module top; color_t e; initial $display(const'(e).next(), const'(e).num()); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for chain in ["const'(e).next", "const'(e).num"] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Builtin),
            "{chain}"
        );
    }
    // A chain in the constant cast is read as the chain in parentheses is:
    // a member of a member of the result of a call, and of a select of it.
    let program = concat!(
        "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
        "class C; S p; endclass\n",
        "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
        "module top; initial $display(const'(make().p).x, const'(rows()[0]).x,\n",
        "  const'(const'(make().p)).x, const'(const'(rows()[0])).x, const'((const'(make().p))).x); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let field = Some(Target::Member(members_of(&design, "S")["x"]));
    for chain in [
        "const'(make().p).x",
        "const'(rows()[0]).x",
        "const'(const'(make().p)).x",
        "const'(const'(rows()[0])).x",
        "const'((const'(make().p))).x",
    ] {
        assert_eq!(after_call(program, &design, chain), field, "{chain}");
    }
}

#[test]
fn a_member_the_operand_of_a_constant_cast_does_not_have_is_reported_at_the_name() {
    // What the constant cast encloses names the value in the diagnostic, as
    // it does in parentheses, and a cast it encloses names the type.
    let head = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "typedef s_t alias_t;\n",
        "class C; int x; endclass\n",
        "function C make(); make = new; endfunction\n",
    );
    for (body, member, expected) in [
        (
            "s_t v; initial $display(const'(v).nope);",
            "nope)",
            "`v` is a variable and has no member `nope` (const'(v).nope)",
        ),
        (
            "int y; initial $display(const'((y)).a);",
            "a)",
            "`y` is a variable and has no member `a` (const'((y)).a)",
        ),
        (
            "C c; initial $display(const'(c).nope);",
            "nope)",
            "`c` is a variable and has no member `nope` (const'(c).nope)",
        ),
        (
            "s_t arr[4]; initial $display(const'(arr).a);",
            "a)",
            "`arr` is a variable and has no member `a` (const'(arr).a)",
        ),
        (
            "initial $display(const'(make()).y);",
            "y)",
            "`make()` returns `C`, which has no member `y` (const'(make()).y)",
        ),
        (
            "initial $display(const'(make().x).bad);",
            "bad)",
            "`x` is a variable and has no member `bad` (const'(make().x).bad)",
        ),
        (
            "int y; initial $display(const'(s_t'(y)).nope);",
            "nope)",
            "`s_t'(y)` casts to `s_t`, which has no member `nope` (const'(s_t'(y)).nope)",
        ),
    ] {
        one_error_at(
            &format!("{head}module top; {body} endmodule\n"),
            5,
            member,
            &[expected.to_owned()],
        );
    }
    // A second constant cast keeps the type of the chain it encloses, so a
    // member the type lacks is reported there too.
    for (body, member, expected) in [
        (
            "initial $display(const'(const'(make().p)).missing);",
            "missing)",
            "`p` is a variable and has no member `missing` (const'(const'(make().p)).missing)",
        ),
        (
            "initial $display((rows()[0]).missing);",
            "missing)",
            "`rows()` returns `rows_t`, which has no member `missing` ((rows()[0]).missing)",
        ),
        (
            "initial $display(const'(const'(rows()[0])).missing);",
            "missing)",
            "`rows()` returns `rows_t`, which has no member `missing` (const'(const'(rows()[0])).missing)",
        ),
    ] {
        one_error_at(
            &format!(
                "typedef struct packed {{int a;}} S; typedef S rows_t[2];\nclass C; S p; endclass\nfunction C make(); make = new; endfunction function rows_t rows(); endfunction\nmodule top; {body} endmodule\n"
            ),
            4,
            member,
            &[expected.to_owned()],
        );
    }
    // A range select of the bits of the operand leaves a vector, which has
    // no member (§11.5.1); the diagnostic names the cast as it is written.
    member_reported(
        &format!("{head}module top; s_t v; initial $display(const'(v[7:4]).a); endmodule\n"),
        5,
        "const'(v[7:4]).a",
        "a",
        range_select("const'(v[7:4])", "`s_t`", "a", "const'(v[7:4]).a"),
    );
    // An enum name is not a member of a value of the enum type, through the
    // cast as in parentheses: it is reported at the name.
    for cast in ["const'(e)", "(e)"] {
        one_error_at(
            &format!(
                "typedef enum {{ E0, E1 }} color_t;\nmodule top; color_t e; initial $display({cast}.E0); endmodule\n"
            ),
            2,
            "E0)",
            &[format!(
                "`e` is a value of the enum type `color_t` and has no member `E0`: use `E0` from its declaring scope ({cast}.E0)"
            )],
        );
    }
    // A name that denotes no value names no members: the name of a type
    // after the cast is reported as it is in parentheses.
    let reported =
        "`a` is not read after `alias_t`, which names a type and no object: a member is read through a value of the type";
    for (cast, text) in [
        ("(alias_t)", "(alias_t).a"),
        ("const'(alias_t)", "const'(alias_t).a"),
    ] {
        let program = format!("{head}module top; initial $display({cast}.a); endmodule\n");
        one_error_at(&program, 5, "a)", &[format!("{reported} ({text})")]);
    }
}

#[test]
fn a_member_after_a_constant_cast_of_a_chain_in_parentheses_is_read() {
    // Parentheses and constant casts around a chain change only its
    // spelling (IEEE 1800 §6.24.2, A.8.1), in either order and any number:
    // `(const'(make().p)).x` starts from `make().p`, as `const'(make().p).x`
    // and `(make().p).x` do. Before, the member after the parentheses was
    // not read. It is read in the type the chain gives: after a member of
    // the result of a call, a select of a result, an element of an array, a
    // member of a class handle, the result of a method and a value read
    // through an instance in the type its instantiation gives.
    let head = concat!(
        "typedef struct packed {int x; int y;} S; typedef S rows_t[2]; typedef S grid_t[2][2];\n",
        "class C; S p; function S f(); return S'(0); endfunction endclass\n",
        "class Box #(type T = int); T value; endclass\n",
        "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
        "function grid_t grid(); endfunction\n",
        "module leaf #(type T = int); Box #(T) b; endmodule\n",
        "module top;\n",
        "  S arr[2]; C c; leaf #(S) l(); int x, y;\n",
    );
    for chain in [
        "make().p",
        "rows()[0]",
        "grid()[1][0]",
        "arr[0]",
        "c.p",
        "c.f()",
        "l.b.value",
    ] {
        for written in [
            format!("({chain})"),
            format!("const'({chain})"),
            format!("(const'({chain}))"),
            format!("const'(({chain}))"),
            format!("(const'(({chain})))"),
            format!("((const'({chain})))"),
            format!("(const'(const'({chain})))"),
        ] {
            let program = format!("{head}  initial $display({written}.x);\nendmodule\n");
            let design = resolve(&program);
            clean(&design);
            assert_eq!(
                after_call(&program, &design, &format!("{written}.x")),
                Some(Target::Member(members_of(&design, "S")["x"])),
                "{written}.x"
            );
        }
    }
    // The names of the chain are read once each: the parentheses and the
    // cast add no reference of their own.
    let statement = "  initial $display((const'(make().p)).x, (const'((rows()[0]))).x);\n";
    let program = format!("{head}{statement}endmodule\n");
    let design = resolve(&program);
    clean(&design);
    let statement_at = program.find(statement).unwrap();
    for (name, count) in [("make", 1), ("rows", 1)] {
        assert_eq!(
            design
                .references()
                .iter()
                .filter(|reference| {
                    reference.node.text_range().as_usize().0 >= statement_at
                        && reference.node.text().starts_with(name)
                })
                .count(),
            count,
            "`{name}` is read once per use"
        );
    }
    // A specialization is kept through the parentheses and the cast: the
    // member is read in each specialization the design uses (§8.25).
    let program = concat!(
        "class D; int x; endclass\n",
        "class E; int x; endclass\n",
        "class Box #(type T=int); T value; endclass\n",
        "module top; Box#(D) b; Box#(E) e; int x;\n",
        "  initial $display((const'(b.value)).x, const'((e.value)).x); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    assert_eq!(
        after_call(program, &design, "(const'(b.value)).x"),
        Some(Target::Member(symbol_of(&design, "D", "x")))
    );
    assert_eq!(
        after_call(program, &design, "const'((e.value)).x"),
        Some(Target::Member(symbol_of(&design, "E", "x")))
    );
    // The built-in methods of an enum resolve on the cast in parentheses of
    // a member of a value of the enum type.
    let program = concat!(
        "typedef enum { RED, GREEN } color_t;\n",
        "class C; color_t e; endclass\n",
        "module top; C c; initial $display((const'(c.e)).next(), (const'(c.e)).num()); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    for chain in ["(const'(c.e)).next", "(const'(c.e)).num"] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Builtin),
            "{chain}"
        );
    }
}

#[test]
fn a_member_a_chain_in_parentheses_within_a_constant_cast_lacks_is_reported_at_the_name() {
    // A member the chain does not have is reported at the member, naming
    // the expression as it is written, parentheses and casts included; a
    // member inside the parentheses is reported as the chain names it.
    let head = concat!(
        "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
        "class C; S p; int x; endclass\n",
        "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
    );
    for (body, member, expected) in [
        (
            "initial $display((const'(make().p)).missing);",
            "missing)",
            "`p` is a variable and has no member `missing` ((const'(make().p)).missing)",
        ),
        (
            "initial $display((const'(make().p)).x.missing);",
            "missing)",
            "`x` is a variable and has no member `missing` ((const'(make().p)).x.missing)",
        ),
        (
            "initial $display(const'((make().p)).missing);",
            "missing)",
            "`p` is a variable and has no member `missing` (const'((make().p)).missing)",
        ),
        (
            "initial $display(((const'(make().p))).missing);",
            "missing)",
            "`p` is a variable and has no member `missing` (((const'(make().p))).missing)",
        ),
        (
            "initial $display((const'((make().p))).missing);",
            "missing)",
            "`p` is a variable and has no member `missing` ((const'((make().p))).missing)",
        ),
        (
            "initial $display((const'(const'(make().p))).missing);",
            "missing)",
            "`p` is a variable and has no member `missing` ((const'(const'(make().p))).missing)",
        ),
        (
            "initial $display((const'(rows()[0])).missing);",
            "missing)",
            "`rows()` returns `rows_t`, which has no member `missing` ((const'(rows()[0])).missing)",
        ),
        (
            "initial $display((const'(make().missing)).x);",
            "missing)",
            "`make()` returns `C`, which has no member `missing` (make().missing)",
        ),
    ] {
        one_error_at(
            &format!("{head}module top; {body} endmodule\n"),
            4,
            member,
            &[expected.to_owned()],
        );
    }
    // The access rules of the class apply to a member of the chain as they
    // do without the parentheses and the cast (§8.18).
    one_error_at(
        concat!(
            "typedef struct packed {int x;} S;\n",
            "class C; local S l; endclass\n",
            "module top; C c; initial $display((const'(c.l)).x); endmodule\n",
        ),
        3,
        "l)).x",
        &["`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (c.l)".to_owned()],
    );
    // A range select of the bits of the chain leaves a vector, which has no
    // member (§11.5.1); the diagnostic names the cast as it is written.
    for (expression, receiver) in [
        ("(const'(v[7:4])).a", "(const'(v[7:4]))"),
        ("(const'((v[7:4]))).a", "(const'((v[7:4])))"),
    ] {
        let program = format!(
            "typedef struct packed {{int a; int b;}} s_t;\nmodule top; s_t v; initial $display({expression}); endmodule\n"
        );
        member_reported(
            &program,
            2,
            expression,
            "a",
            range_select(receiver, "`s_t`", "a", expression),
        );
    }
}

#[test]
fn a_member_after_parentheses_names_what_the_name_in_them_denotes() {
    // A hierarchical name in parentheses is read through the instance as
    // the name alone is, and `this` and `super` in parentheses name the
    // object of the class the name is written in and the object of its
    // base (§8.11, §8.15); outside a class, `this` in parentheses is
    // reported as `this` is.
    let program = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "module leaf; s_t v; s_t arr[2]; endmodule\n",
        "class A; int p; endclass\n",
        "class B extends A;\n",
        "  int q;\n",
        "  function int f(); return (this).q + (super).p; endfunction\n",
        "endclass\n",
        "module top;\n",
        "  leaf u1();\n",
        "  B b;\n",
        "  int p, q;\n",
        "  initial $display((u1.v).a, (u1.arr[1]).b, (b).q);\n",
        "endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let s_t = members_of(&design, "s_t");
    for (chain, member) in [
        ("(u1.v).a", s_t["a"]),
        ("(u1.arr[1]).b", s_t["b"]),
        ("(b).q", symbol_of(&design, "B", "q")),
        ("(this).q", symbol_of(&design, "B", "q")),
        ("(super).p", symbol_of(&design, "A", "p")),
    ] {
        assert_eq!(
            after_call(program, &design, chain),
            Some(Target::Member(member)),
            "{chain}"
        );
    }
    one_error_at(
        "module top; initial $display((this).x); endmodule\n",
        1,
        "this)",
        &["`this` is used outside a class ((this).x)".to_owned()],
    );
}

// ---- a member read after a range select (§11.5.1)

/// The diagnostic of the member `member` read after the range select
/// `receiver` of a value whose type is written `typed`, in the expression
/// `text`.
fn range_select(receiver: &str, typed: &str, member: &str, text: &str) -> String {
    format!(
        "`{receiver}` is a range select of {typed} and has no member `{member}`: a range select selects bits, not members ({text})"
    )
}

/// Fails unless the only diagnostic of `program` is at the member `member`
/// written after a dot in `expression` on line `line`, and it is
/// `expected`.
fn member_reported(program: &str, line: usize, expression: &str, member: &str, expected: String) {
    let text = program.lines().nth(line - 1).expect("the line");
    let at = text.find(expression).expect("the expression");
    let column = at + expression.rfind(&format!(".{member}")).expect("the member") + 2;
    one_error(
        &resolve(program),
        &[&format!("t.sv:{line}:{column}: error:"), &expected],
    );
}

/// A packed struct with the fields `a` and `b`, a struct holding one, an
/// enum, a class, functions returning them and a module reading them.
const PACKED: &str = concat!(
    "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
    "typedef struct packed {s_t s; logic [3:0] c;} t_t;\n",
    "typedef enum logic [3:0] {E0, E1} e_t;\n",
    "class C; int x; function int m(); return 1; endfunction endclass\n",
    "function s_t f(); return s_t'(0); endfunction\n",
    "function t_t g(); return t_t'(0); endfunction\n",
    "function C make(); make = new; endfunction\n",
    "module top;\n",
);

#[test]
fn a_member_after_a_range_select_of_a_value_is_reported_at_the_member() {
    // A range select of a packed value selects bits of it (IEEE 1800
    // §11.5.1): what it gives is a vector, and a member is read in a value
    // of a struct type, not in bits of one. The member is reported at its
    // name, naming the receiver as it is written, and resolves to nothing.
    // A constant range, an indexed range, an element of an array and an
    // assignment to the member are alike.
    let head = format!("{PACKED}  s_t v;\n  s_t arr[2];\n  int i;\n  initial begin\n");
    for (statement, receiver, member) in [
        ("$display(v[7:4].a);", "v[7:4]", "a"),
        ("$display(v[7:0].b);", "v[7:0]", "b"),
        ("$display(v[i+:4].a);", "v[i+:4]", "a"),
        ("$display(v[i-:4].a);", "v[i-:4]", "a"),
        ("$display(arr[0][7:4].a);", "arr[0][7:4]", "a"),
        ("v[3:0].b = 1;", "v[3:0]", "b"),
    ] {
        let expression = format!("{receiver}.{member}");
        member_reported(
            &format!("{head}    {statement}\n  end\nendmodule\n"),
            13,
            &expression,
            member,
            range_select(receiver, "`s_t`", member, &expression),
        );
    }
    let design = resolve(&format!(
        "{head}    $display(v[7:4].a);\n  end\nendmodule\n"
    ));
    assert_eq!(reference(&design, "v[7:4].a").target, None);
}

#[test]
fn the_type_a_range_select_takes_bits_of_is_named_in_the_diagnostic() {
    // The diagnostic names the type the receiver has: a named type, a class,
    // an enum whose method is asked of bits of it (§6.19.5), a struct
    // written in place or a built-in type.
    for (declarations, expression, text, receiver, typed, member) in [
        ("s_t v;", "v[7:4].a", "v[7:4].a", "v[7:4]", "`s_t`", "a"),
        (
            "e_t e;",
            "e[3:0].name()",
            "e[3:0].name",
            "e[3:0]",
            "the enum type `e_t`",
            "name",
        ),
        ("C h;", "h[7:0].m()", "h[7:0].m", "h[7:0]", "`C`", "m"),
        (
            "struct packed {int a; int b;} w;",
            "w[7:4].a",
            "w[7:4].a",
            "w[7:4]",
            "a struct written in place",
            "a",
        ),
        (
            "logic [7:0] w;",
            "w[3:0].x",
            "w[3:0].x",
            "w[3:0]",
            "a built-in type",
            "x",
        ),
    ] {
        member_reported(
            &format!("{PACKED}  {declarations}\n  initial $display({expression});\nendmodule\n"),
            10,
            expression,
            member,
            range_select(receiver, typed, member, text),
        );
    }
}

#[test]
fn a_member_after_a_range_select_of_the_result_of_a_call_is_reported() {
    // A select may follow the argument list of a call (IEEE 1800 A.8.1),
    // and a range select of the result selects bits of it as of any value:
    // a member, a method called on it and a member of a member read after
    // it are reported. The range select alone is read.
    for (expression, receiver, typed, member) in [
        ("f()[7:4].a", "f()[7:4]", "`s_t`", "a"),
        ("make()[7:0].m()", "make()[7:0]", "`C`", "m"),
        ("g().s[7:0].a", "g().s[7:0]", "`s_t`", "a"),
    ] {
        member_reported(
            &format!("{PACKED}  initial $display({expression});\nendmodule\n"),
            9,
            expression,
            member,
            range_select(receiver, typed, member, expression),
        );
    }
    clean(&resolve(&format!(
        "{PACKED}  wire [3:0] w = f()[7:4];\n  initial $display(g().s[7:0], f()[1+:4]);\nendmodule\n"
    )));
}

#[test]
fn a_range_select_alone_is_read_and_a_range_of_a_packed_dimension_keeps_it() {
    // A range select with no member after it names the value it selects
    // from. A range select of a packed dimension selects a subarray and
    // keeps the dimension, as Verilator 5.054 reads `pa[3:2][1]` for `logic
    // [3:0][7:0] pa`, an element of 8 bits, so an index after it selects an
    // element of it and a member of that element is read; without the
    // index, the member of an array is reported as it is without the range
    // select.
    let design = resolve(concat!(
        "module top;\n",
        "  typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
        "  s_t v;\n",
        "  s_t [1:0] arr;\n",
        "  int i;\n",
        "  wire [3:0] w = v[7:4];\n",
        "  wire [3:0] x = arr[1:0][i].a;\n",
        "  initial $display(v[7:4], v[i+:4], arr[1:0][0].b);\n",
        "endmodule\n",
    ));
    clean(&design);
    let SymbolKind::Typedef {
        members: Some(fields),
    } = design.symbol(symbol_of(&design, "top", "s_t")).kind
    else {
        panic!("`s_t` is a typedef of a struct");
    };
    assert_eq!(
        target(&design, "arr[1:0][i].a"),
        Target::Member(design.symbols_of(fields)["a"])
    );
    assert_eq!(
        target(&design, "arr[1:0][0].b"),
        Target::Member(design.symbols_of(fields)["b"])
    );
    assert_eq!(
        target(&design, "v[7:4]"),
        Target::Symbol(symbol_of(&design, "top", "v"))
    );
    member_reported(
        concat!(
            "module top;\n",
            "  typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
            "  s_t [1:0] arr;\n",
            "  initial $display(arr[1:0].a);\n",
            "endmodule\n",
        ),
        4,
        "arr[1:0].a",
        "a",
        "`arr` is a variable and has no member `a` (arr[1:0].a)".to_owned(),
    );
}

#[test]
fn a_member_after_a_range_select_is_reported_through_each_instance() {
    // A hierarchical name reads a member of a value in another instance
    // (IEEE 1800 §23.6) after a range select of it as any other: reported
    // where the name is written, once for each instance it fails in.
    let head = concat!(
        "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
        "module child; s_t v; endmodule\n",
        "module top;\n",
        "  child u1(), u2();\n",
    );
    let design = resolve(&format!(
        "{head}  initial $display(u1.v[7:4].a, u2.v[7:0].b);\nendmodule\n"
    ));
    let found = rendered(&design);
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(
        found[0].contains(&range_select("v[7:4]", "`s_t`", "a", "u1.v[7:4].a")),
        "{found:#?}"
    );
    assert!(
        found[1].contains(&range_select("v[7:0]", "`s_t`", "b", "u2.v[7:0].b")),
        "{found:#?}"
    );
    member_reported(
        &format!("{head}  initial $display(u1.v[7:4].a, u2.v.a);\nendmodule\n"),
        5,
        "u1.v[7:4].a",
        "a",
        range_select("v[7:4]", "`s_t`", "a", "u1.v[7:4].a"),
    );
}

#[test]
fn a_member_after_a_range_select_is_reported_once_in_a_generic_class() {
    // What members a value of a type parameter of a generic class has is
    // read in each specialization the design uses (§8.25). A range select
    // of its bits leaves a vector whatever the parameter is given, so the
    // member is reported once; a class no specialization of which is used
    // is not read, as for any member of its values.
    let head = concat!(
        "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
        "typedef struct packed {logic [3:0] y; logic [3:0] z;} r_t;\n",
        "class G #(type T = s_t);\n",
        "  T v;\n",
        "  function int f(); return v[7:4].b; endfunction\n",
        "endclass\n",
    );
    member_reported(
        &format!(
            "{head}module top; G#(s_t) g; G#(r_t) h; G#(int) i; initial $display(g.f(), h.f(), i.f()); endmodule\n"
        ),
        5,
        "v[7:4].b",
        "b",
        range_select("v[7:4]", "`T`", "b", "v[7:4].b"),
    );
    clean(&resolve(&format!(
        "{head}module top; initial $display(1); endmodule\n"
    )));
}

#[test]
fn a_member_after_a_range_select_of_an_iterator_is_reported() {
    // The iterator of an array method's `with` clause denotes an element of
    // the array (§7.12.2), and a range select of it leaves bits as well.
    member_reported(
        concat!(
            "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
            "typedef s_t A[2];\n",
            "module top;\n",
            "  A arr;\n",
            "  initial $display(arr.find with (item[7:4].a > 0));\n",
            "endmodule\n",
        ),
        5,
        "item[7:4].a",
        "a",
        range_select("item[7:4]", "`A`", "a", "item[7:4].a"),
    );
}

#[test]
fn a_range_select_of_a_nested_iterator_field_names_its_receiver() {
    member_reported(
        concat!(
            "typedef struct packed { int x; } Field;\n",
            "typedef struct packed { Field field; } Element;\n",
            "module top; Element arr[2]; int q[$];\n",
            "  initial q = arr.find_index with (item.field[7:4].x > 0);\n",
            "endmodule\n",
        ),
        4,
        "item.field[7:4].x",
        "x",
        range_select("item.field[7:4]", "`Field`", "x", "item.field[7:4].x"),
    );
}

#[test]
fn iterator_index_selects_apply_to_the_associative_key() {
    let program = |key: &str, expression: &str| {
        format!(
            "typedef struct packed {{ int x; }} Key;\n\
             typedef Key [1:0] Keys;\n\
             module top; int m[{key}]; int q[$];\n\
               initial q = m.find with ({expression} > 0);\n\
             endmodule\n"
        )
    };
    for (key, expression) in [
        ("Key", "item.index[0].x"),
        ("Key", "item.index[7:4].x"),
        ("Keys", "item.index[0][7:4].x"),
    ] {
        member_reported(
            &program(key, expression),
            4,
            expression,
            "x",
            format!("the iterator index has no member `x` ({expression})"),
        );
    }

    let expression = "item.index[0].x";
    let design = resolve(&program("Keys", expression));
    clean(&design);
    let key = design.symbols_of(design.unit())["Key"];
    let fields = design.symbol(key).members.unwrap();
    assert_eq!(
        target(&design, expression),
        Target::Member(design.symbols_of(fields)["x"])
    );
}

#[test]
fn range_selects_preserve_their_effect_after_parentheses_or_a_cast() {
    // Parentheses preserve both element indices and bit ranges of a name.
    // A select in a result chain applies to the member it follows, including
    // when that chain starts with a parenthesized call or a cast.
    let head = format!("{PACKED}  s_t v, arr[2]; s_t [1:0] pa;\n");
    for (expression, receiver, member) in [
        ("(v[7:4]).a", "(v[7:4])", "a"),
        ("((arr[0][7:4])).b", "((arr[0][7:4]))", "b"),
        ("(g()).s[7:0].a", "(g()).s[7:0]", "a"),
        ("t_t'(0).s[7:0].b", "t_t'(0).s[7:0]", "b"),
    ] {
        let program = format!("{head}  initial $display({expression});\nendmodule\n");
        member_reported(
            &program,
            10,
            expression,
            member,
            range_select(receiver, "`s_t`", member, expression),
        );
        assert_eq!(after_call(&program, &resolve(&program), expression), None);
    }

    let expression = "(pa[1:0][0]).a";
    let program = format!("{head}  initial $display({expression});\nendmodule\n");
    let design = resolve(&program);
    clean(&design);
    assert_eq!(
        after_call(&program, &design, expression),
        Some(Target::Member(members_of(&design, "s_t")["a"]))
    );
}

// ---- a member read through an instance with type arguments (§6.20.3, §23.6, §8.25)

/// A packed struct with the fields `a` and `b`, and an element with the
/// parameters `params` in its header, the type parameter `T` among them,
/// whose value `v` has that type.
fn typed_leaf(params: &str) -> String {
    format!(
        "typedef struct packed {{int a; int b;}} s_t;\nmodule leaf #({params}); T v; endmodule\n"
    )
}

/// The member `name` of `s_t` declared at the compilation unit.
fn field(design: &Design, name: &str) -> Target {
    let item = design.symbols_of(design.unit())["s_t"];
    let fields = design.symbol(item).members.unwrap();
    Target::Member(design.symbols_of(fields)[name])
}

#[test]
fn a_member_of_a_value_of_an_instance_is_read_in_the_type_the_instantiation_gives() {
    // A value of a module is declared against the parameters of the module
    // (IEEE 1800 §6.20.3), and each instance reads the declaration with the
    // arguments its own instantiation gives (§23.3.2.1): a hierarchical name
    // that enters the instance (§23.6) reads a member of the value in the
    // type the instance gives the type parameter, by position as by name,
    // through a typedef, through an import, from `$root` and as the left
    // side of an assignment. Before, the member was read in the default of
    // the parameter, whatever the instantiation gave.
    for (params, declaration, read) in [
        ("type T = int", "leaf #(s_t) u()", "u.v.a"),
        ("type T = int", "leaf #(.T(s_t)) u()", "u.v.a"),
        ("type T = int", "leaf #(s_t) u[2]()", "u[1].v.a"),
        (
            "type T = int, parameter W = 3",
            "leaf #(.T(s_t)) u()",
            "u.v.a",
        ),
        (
            "parameter W = 3, type T = int",
            "leaf #(2, s_t) u()",
            "u.v.a",
        ),
        ("parameter type T = int", "leaf #(.T(s_t)) u()", "u.v.a"),
    ] {
        let program = format!(
            "{}module top; {declaration}; int y = {read}; endmodule\n",
            typed_leaf(params)
        );
        let design = resolve(&program);
        clean(&design);
        assert_eq!(target(&design, read), field(&design, "a"), "{declaration}");
    }
    for declarations in [
        "typedef struct packed {int a; int b;} s_t; typedef s_t alias_t;\nmodule top; leaf #(alias_t) u(); int y = u.v.a;",
        "package pk; typedef struct packed {int a; int b;} s_t; endpackage\nimport pk::*;\nmodule top; leaf #(s_t) u(); int y = u.v.a;",
    ] {
        let program = format!(
            "module leaf #(type T = int); T v; endmodule\n{declarations} endmodule\n"
        );
        let design = resolve(&program);
        clean(&design);
        let Target::Member(member) = target(&design, "u.v.a") else {
            panic!("expected the member `a`");
        };
        assert_eq!(design.symbol(member).name, "a");
    }
    let program = format!(
        "{}module top; leaf #(s_t) u(); int y = $root.top.u.v.a;\n  initial begin u.v.a = 1; $display(u.v.b); end endmodule\n",
        typed_leaf("type T = int")
    );
    let design = resolve(&program);
    clean(&design);
    assert_eq!(target(&design, "$root.top.u.v.a"), field(&design, "a"));
    assert_eq!(target(&design, "u.v.a"), field(&design, "a"));
    assert_eq!(target(&design, "u.v.b"), field(&design, "b"));
}

#[test]
fn each_instance_is_read_with_the_type_arguments_of_its_own_instantiation() {
    // The type the instantiation gives is read in that instance alone: an
    // instance given the struct reads its member, and one given `int`, or
    // one given nothing, reports the member at its name, naming that
    // instance.
    let program = format!(
        "{}module top;\n  leaf #(s_t) u();\n  leaf #(int) w();\n  leaf d();\n  int x = u.v.a;\n  int y = w.v.a;\n  int z = d.v.a;\nendmodule\n",
        typed_leaf("type T = int")
    );
    let design = resolve(&program);
    assert_eq!(
        rendered(&design),
        [
            "t.sv:8:15: error: `v` is a variable and has no member `a` (w.v.a)",
            "t.sv:9:15: error: `v` is a variable and has no member `a` (d.v.a)",
        ]
    );
    assert_eq!(target(&design, "u.v.a"), field(&design, "a"));
    assert_eq!(reference(&design, "w.v.a").target, None);
    assert_eq!(reference(&design, "d.v.a").target, None);
}

#[test]
fn a_type_parameter_is_read_through_the_instance_that_forwards_it() {
    // A type parameter of the instance may be given a type parameter of the
    // element that instantiates it: the member is read in the type the
    // outer instantiation gives that one, in each outer instance, and in its
    // default where the outer instantiation gives none.
    let program = |instantiations: &str, read: &str| {
        format!(
            "{}module middle #(type U = int); leaf #(U) u(); endmodule\nmodule top; {instantiations} int y = {read}; endmodule\n",
            typed_leaf("type T = int")
        )
    };
    for (instantiations, read) in [
        ("middle #(s_t) m();", "m.u.v.a"),
        ("middle #(s_t) m(); middle n();", "m.u.v.a"),
        ("middle n(); middle #(.U(s_t)) m();", "m.u.v.a"),
    ] {
        let design = resolve(&program(instantiations, read));
        clean(&design);
        assert_eq!(
            target(&design, read),
            field(&design, "a"),
            "{instantiations}"
        );
    }
    for (instantiations, read) in [
        ("middle m();", "m.u.v.a"),
        ("middle #(s_t) m(); middle n();", "n.u.v.a"),
        ("middle #(int) m();", "m.u.v.a"),
    ] {
        let program = program(instantiations, read);
        member_reported(
            &program,
            4,
            read,
            "a",
            format!("`v` is a variable and has no member `a` ({read})"),
        );
    }
}

#[test]
fn a_member_the_type_the_instance_gives_lacks_is_reported_at_the_member() {
    // A member the type of the instance lacks is reported as it is for a
    // value of that type written directly: naming the value, the member and
    // the hierarchical name. An enum given to the parameter keeps its
    // methods (§6.19.5) and its names are read by name (§6.19).
    let program = format!(
        "{}module top; leaf #(s_t) u(); int y = u.v.c; endmodule\n",
        typed_leaf("type T = int")
    );
    member_reported(
        &program,
        3,
        "u.v.c",
        "c",
        "`v` is a variable and has no member `c` (u.v.c)".to_owned(),
    );

    let enumeration = |member: &str| {
        format!(
            "typedef enum {{RED, BLUE}} e_t;\nmodule leaf #(type T = int); T v; endmodule\nmodule top; leaf #(e_t) u(); initial $display(u.v.{member}); endmodule\n"
        )
    };
    member_reported(
        &enumeration("RED"),
        3,
        "u.v.RED",
        "RED",
        "`v` is a value of the enum type `e_t` and has no member `RED`: use `RED` from its declaring scope (u.v.RED)".to_owned(),
    );
    member_reported(
        &enumeration("nope()"),
        3,
        "u.v.nope()",
        "nope()",
        "`v` is a value of the enum type `e_t` and has no member `nope`: the enum declares no literal `nope` (u.v.nope)".to_owned(),
    );
    for method in ["name()", "next()", "prev()", "first()", "last()", "num()"] {
        let design = resolve(&enumeration(method));
        clean(&design);
        assert!(
            matches!(
                target(&design, &format!("u.v.{}", method.trim_end_matches("()"))),
                Target::Builtin
            ),
            "{method}"
        );
    }
}

#[test]
fn a_member_read_through_a_class_handle_of_an_instance_is_read_in_the_specialization_of_that_instance(
) {
    // A class handle of the instance is a value of the specialization its
    // declared type names with the arguments of the instance (§8.25): its
    // members are read there, its methods are called with their named
    // arguments checked against their formals (§13.5.2.1), a member that is
    // `local` is reported as read outside the class (§8.18), and a member
    // the type lacks is reported naming the value.
    let source = concat!(
        "class C #(type T = int); T x; local int secret = 1;\n",
        "  function int f(int i = 0); return i; endfunction endclass\n",
        "module leaf #(type T = int); C #(T) c; endmodule\n",
        "module top; leaf #(s_t) u(); initial $display(u.c.x.a, u.c.f(.i(1))); endmodule\n",
    );
    let program = format!("typedef struct packed {{int a; int b;}} s_t;\n{source}");
    let design = resolve(&program);
    clean(&design);
    assert_eq!(target(&design, "u.c.x.a"), field(&design, "a"));
    let Target::Member(method) = target(&design, "u.c.f") else {
        panic!("expected the method `f` of `C`");
    };
    assert_eq!(design.symbol(method).name, "f");
    error_at(
        &program.replace("u.c.f(.i(1))", "u.c.f(.nope(1))"),
        5,
        "nope",
        &["argument `nope` is not declared by `f`"],
    );
    for (replacement, member, expected) in [
        (
            "u.c.x.a, u.c.secret,",
            "secret",
            "`secret` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (u.c.secret)",
        ),
        (
            "u.c.x.c,",
            "c",
            "`x` is a variable and has no member `c` (u.c.x.c)",
        ),
    ] {
        let program = program.replace("u.c.x.a,", replacement);
        member_reported(&program, 5, &replacement[..replacement.len() - 1], member, expected.to_owned());
    }
    member_reported(
        &program.replace("leaf #(s_t) u()", "leaf u()"),
        5,
        "u.c.x.a",
        "a",
        "`x` is a variable and has no member `a` (u.c.x.a)".to_owned(),
    );
}

#[test]
fn a_class_declared_in_the_element_is_read_through_its_instance() {
    // A class declared in the element captures the parameters of the element
    // (§8.25): a handle of that class in the instance is read with the
    // arguments of the instance, its properties and the result of its
    // methods alike, and in their default where the instantiation gives
    // none.
    let source = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "module leaf #(type T = int);\n",
        "  class C; T v; function T f(); return v; endfunction endclass\n",
        "  C c;\n",
        "endmodule\n",
        "module top; INSTANCES initial $display(READ); endmodule\n",
    );
    let program =
        |instances: &str, read: &str| source.replace("INSTANCES", instances).replace("READ", read);
    let typed = |read: &str| program("leaf #(s_t) u();", read);
    for read in ["u.c.v.a", "u.c.v.b"] {
        let design = resolve(&typed(read));
        clean(&design);
        assert_eq!(
            target(&design, read),
            field(&design, read.rsplit('.').next().unwrap()),
            "{read}"
        );
    }
    let call = "u.c.f().a";
    let design = resolve(&typed(call));
    clean(&design);
    assert_eq!(
        after_call(&typed(call), &design, call),
        Some(field(&design, "a"))
    );
    member_reported(
        &program("leaf #(s_t) u(); leaf w();", "w.c.v.a"),
        6,
        "w.c.v.a",
        "a",
        "`v` is a variable and has no member `a` (w.c.v.a)".to_owned(),
    );
}

#[test]
fn a_class_given_to_a_type_parameter_is_read_through_the_instance() {
    // A class the instantiation gives the type parameter is the class of the
    // value in that instance: its members are read, one that is `local` is
    // reported (§8.18), and a `new` assigning the value through the instance
    // calls that class's constructor, which shall be one the place it is
    // written in may call (§8.7, §8.18).
    let classes = concat!(
        "class Open; int x = 1; function new(); endfunction endclass\n",
        "class Hidden; local int x = 1; local function new(); endfunction endclass\n",
        "module leaf #(type T = int); T d; endmodule\n",
    );
    let program = |argument: &str, statement: &str| {
        format!("{classes}module top; leaf #({argument}) u(); initial {statement} endmodule\n")
    };
    for statement in ["$display(u.d.x);", "u.d = new;"] {
        let design = resolve(&program("Open", statement));
        clean(&design);
    }
    error_at(
        &program("Hidden", "u.d = new;"),
        4,
        "new",
        &[
            "`new` is `local` in the class `Hidden`, so it is called in that class alone, and this `new` is written in module `top` (u.d = new)",
        ],
    );
    member_reported(
        &program("Hidden", "$display(u.d.x);"),
        4,
        "u.d.x",
        "x",
        "`x` is `local` in the class `Hidden`, so it is read in that class alone, and this name is written in module `top` (u.d.x)".to_owned(),
    );
    let design = resolve(&program("Open", "u.d = new;"));
    let Target::Symbol(handle) = target(&design, "u.d") else {
        panic!("expected the handle `d`");
    };
    assert_eq!(design.symbol(handle).name, "d");
}

#[test]
fn an_aggregate_written_in_place_at_the_instantiation_is_read_through_the_instance() {
    // An aggregate given to the type parameter at the instantiation declares
    // its members where it is written (§7.2), and a member of the value is
    // read in it through the instance; an instance given nothing reads the
    // default.
    let program = concat!(
        "module leaf #(type T = int); T v; endmodule\n",
        "module top; leaf #(struct packed {int a; int b;}) u(); int y = u.v.a;\n",
        "  leaf w(); int z = w.v.a; endmodule\n",
    );
    let design = resolve(program);
    one_error(
        &design,
        &["t.sv:3:25: error: `v` is a variable and has no member `a` (w.v.a)"],
    );
    let Target::Member(member) = target(&design, "u.v.a") else {
        panic!("expected the member `a`");
    };
    assert_eq!(design.symbol(member).name, "a");
}

#[test]
fn an_instance_array_and_the_generate_blocks_of_an_instance_are_read_the_same_way() {
    // An element of an instance array, an instance a loop generate block
    // repeats and a generate block of the instance are each entered with
    // the arguments of the instantiation (§23.6, §27.4). The index of a loop
    // gives a value parameter another value in each iteration, which does
    // not change what the type parameter denotes.
    let program = format!(
        "{}module top;\n  leaf #(s_t) u[2]();\n  for (genvar i = 0; i < 2; i++) begin : g leaf #(s_t) w(); end\n  int a = u[1].v.a;\n  int b = g[0].w.v.a;\n  int c = g[1].w.v.b;\nendmodule\n",
        typed_leaf("type T = int")
    );
    let design = resolve(&program);
    clean(&design);
    for (read, name) in [("u[1].v.a", "a"), ("g[0].w.v.a", "a"), ("g[1].w.v.b", "b")] {
        assert_eq!(target(&design, read), field(&design, name), "{read}");
    }

    let inside = |declarations: &str| {
        format!(
            "typedef struct packed {{int a; int b;}} s_t;\nmodule leaf #(type T = int);\n  {declarations}\nendmodule\nmodule top; leaf #(s_t) u();\n  READS\nendmodule\n"
        )
    };
    for (declarations, reads) in [
        (
            "if (1) begin : g if (1) begin : h T v; end end",
            vec![("u.g.h.v.a", "a")],
        ),
        (
            "for (genvar i = 0; i < 2; i++) begin : g T v; end",
            vec![("u.g[0].v.a", "a"), ("u.g[1].v.b", "b")],
        ),
        (
            "case (1) 1: begin : g T v; end endcase",
            vec![("u.g.v.a", "a")],
        ),
    ] {
        let reads_text = reads
            .iter()
            .enumerate()
            .map(|(index, (read, _))| format!("int x{index} = {read};"))
            .collect::<Vec<_>>()
            .join(" ");
        let program = inside(declarations).replace("READS", &reads_text);
        let design = resolve(&program);
        clean(&design);
        for (read, name) in reads {
            assert_eq!(target(&design, read), field(&design, name), "{read}");
        }
    }
    let program = inside("for (genvar i = 0; i < 2; i++) begin : g T v; end")
        .replace("READS", "int y = u.g[1].v.c;");
    member_reported(
        &program,
        6,
        "u.g[1].v.c",
        "c",
        "`v` is a variable and has no member `c` (u.g[1].v.c)".to_owned(),
    );
}

#[test]
fn an_interface_and_a_program_are_read_through_their_instances_the_same_way() {
    // An interface and a program are instantiated elements as a module is:
    // a member of a value of one is read with the type arguments of the
    // instance.
    let program = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "interface ib #(type T = int); T v; endinterface\n",
        "program pg #(type T = int); T v; endprogram\n",
        "module top; ib #(s_t) i(); pg #(s_t) p(); ib j();\n",
        "  int x = i.v.a; int y = p.v.a; int z = j.v.a; endmodule\n",
    );
    let design = resolve(program);
    one_error(
        &design,
        &["t.sv:5:45: error: `v` is a variable and has no member `a` (j.v.a)"],
    );
    for read in ["i.v.a", "p.v.a"] {
        assert!(matches!(target(&design, read), Target::Member(_)), "{read}");
    }
}

#[test]
fn an_interface_port_is_read_in_the_interface_its_connection_gives_it_in_that_instance() {
    // A generic interface port has, in each instance of the element that
    // declares it, the interface its connection gives it there (§25.3.3):
    // a member of a value of that interface is read with the type arguments
    // of the interface instance connected in that instance, for a port that
    // names a modport as for one that does not, and for one forwarded
    // through a port of the instantiating element; it is reported in the
    // instance whose connection gives a type that lacks it.
    let source = |connections: &str| {
        format!(
            concat!(
                "typedef struct packed {{int a; int b;}} s_t;\n",
                "interface ib #(type T = int); T v; modport m(output v); endinterface\n",
                "module leaf(ib p); int y = p.v.a; endmodule\n",
                "module typed(ib.m p); int y = p.v.a; endmodule\n",
                "module mid(ib q); leaf u(.p(q)); endmodule\n",
                "module top; {connections}\n",
                "  typed c(.p(i)); mid m(.q(i)); endmodule\n",
            ),
            connections = connections,
        )
    };
    let program = source("ib #(s_t) i(); ib j(); leaf a(.p(i)); leaf b(.p(j));");
    let design = resolve(&program);
    one_error(
        &design,
        &["`v` is a variable and has no member `a` (p.v.a in the instance `top.b`)"],
    );
    let reads: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "p.v.a")
        .collect();
    assert_eq!(reads.len(), 2);
    for read in reads {
        assert!(read.target.is_some(), "{}", design.render());
    }
    let design = resolve(&source("ib i(); leaf a(.p(i)); leaf b(.p(i));"));
    let rendered = rendered(&design);
    assert_eq!(rendered.len(), 2, "{}", rendered.join("\n"));
    assert_eq!(
        rendered,
        [
            "t.sv:3:32: error: `v` is a variable and has no member `a` (p.v.a)",
            "t.sv:4:35: error: `v` is a variable and has no member `a` (p.v.a)",
        ]
    );
}

#[test]
fn a_member_is_read_through_an_instance_from_the_instances_that_enclose_the_name() {
    // An upward name reaches the instance through the instances that enclose
    // the name (§23.8): a sibling module reading the instance reads the
    // member with the arguments of its instantiation there.
    let program = format!(
        "{}module peek; int y = u.v.a; endmodule\nmodule top; leaf #(s_t) u(); peek p(); endmodule\n",
        typed_leaf("type T = int")
    );
    let design = resolve(&program);
    clean(&design);
    assert_eq!(target(&design, "u.v.a"), field(&design, "a"));
    let program = program.replace("leaf #(s_t) u();", "leaf u();");
    member_reported(
        &program,
        3,
        "u.v.a",
        "a",
        "`v` is a variable and has no member `a` (u.v.a)".to_owned(),
    );
}

#[test]
fn a_new_assigned_through_an_interface_port_is_checked_for_each_instance_that_runs_it() {
    // One `new` is executed in every instance of its module (§23.3), and
    // each gives the type parameter of the interface another class: the
    // constructor is checked in each (§8.18, §8.25), in either order of the
    // connections, and by a module instance as by an interface port.
    let classes = "class Open; function new(); endfunction endclass\nclass Hidden; local function new(); endfunction endclass\n";
    for tops in [
        "ib #(Hidden) i(); ib #(Open) j(); leaf a(i); leaf b(j);",
        "ib #(Open) j(); ib #(Hidden) i(); leaf a(j); leaf b(i);",
    ] {
        let program = format!(
            "{classes}interface ib #(type T = Open); T d; endinterface\nmodule leaf(ib p); initial p.d = new; endmodule\nmodule top; {tops} endmodule\n"
        );
        one_error(
            &resolve(&program),
            &["`new` is `local` in the class `Hidden`"],
        );
    }
    for tops in [
        "parent #(Hidden) a(); parent #(Open) b();",
        "parent #(Open) b(); parent #(Hidden) a();",
    ] {
        let program = format!(
            "{classes}module leaf #(type T = Open); T d; endmodule\nmodule parent #(type U = Open); leaf #(U) u(); initial u.d = new; endmodule\nmodule top; {tops} endmodule\n"
        );
        one_error(
            &resolve(&program),
            &["`new` is `local` in the class `Hidden`"],
        );
    }
    // Every instance may construct the class.
    let program = format!(
        "{classes}interface ib #(type T = Open); T d; endinterface\nmodule leaf(ib p); initial p.d = new; endmodule\nmodule top; ib #(Open) i(); ib #(Open) j(); leaf a(i); leaf b(j); endmodule\n"
    );
    clean(&resolve(&program));
}

#[test]
fn a_new_checks_the_field_declaration_selected_in_each_instance() {
    let classes = "class Open; function new(); endfunction endclass\nclass Hidden; local function new(); endfunction endclass\n";
    for (declarations, open, hidden, connections, assignment) in [
        (
            concat!(
                "class A; Open d; endclass\nclass B; Hidden d; endclass\n",
                "module leaf #(type T = A); T v; endmodule\n",
                "module parent #(type U = A); leaf #(U) u(); initial u.v.d = new; endmodule\n",
            ),
            "parent #(A)",
            "parent #(B)",
            "",
            "u.v.d = new",
        ),
        (
            concat!(
                "interface ia; Open d; endinterface\ninterface ib; Hidden d; endinterface\n",
                "module leaf(interface p); initial p.d = new; endmodule\n",
            ),
            "ia",
            "ib",
            "leaf l(a); leaf r(b);",
            "p.d = new",
        ),
    ] {
        for (first, second) in [(open, hidden), (hidden, open), (open, open)] {
            let program = format!(
                "{classes}{declarations}module top; {first} a(); {second} b(); {connections} endmodule\n"
            );
            if first == hidden || second == hidden {
                let line = program
                    .lines()
                    .position(|line| line.contains(assignment))
                    .unwrap()
                    + 1;
                one_error_at(
                    &program,
                    line,
                    "new;",
                    &[
                        "`new` is `local` in the class `Hidden`".into(),
                        assignment.into(),
                    ],
                );
            } else {
                clean(&resolve(&program));
            }
        }
    }
    // Both fields use a different formal. Only their own override makes
    // the constructor public; mixing either field with the other bindings
    // would spuriously check the hidden default.
    clean(&resolve(&format!(
        "{classes}class A #(type X=Hidden); X d; endclass\n\
         class B #(type Y=Hidden); Y d; endclass\n\
         module leaf #(type T=A); T v; endmodule\n\
         module parent #(type U=A); leaf #(U) u(); initial u.v.d = new; endmodule\n\
         module top; parent #(A#(Open)) a(); parent #(B#(Open)) b(); endmodule"
    )));
}

#[test]
fn a_member_through_a_generate_iteration_reads_the_type_that_iteration_gives() {
    // An index written in D reads D's IDX even when the module declares
    // the opposite value. Only the selected C specialization grants D
    // access to its protected member (§8.18, §8.25, §23.6, §27.4).
    for base in [0, 1] {
        for index in [0, 1] {
            for select in [index.to_string(), "IDX".into(), "IDX + 0".into()] {
                let outer = 1 - index;
                let program = format!(
                    "module leaf #(type T = int); T v; endmodule\nmodule top; localparam int IDX = {outer};\n  class C #(int P); protected int x; endclass\n  class D extends C#({base});\n    localparam int IDX = {index};\n    function int f(); return $root.top.g[{select}].u.v.x; endfunction\n  endclass\n  for (genvar i=0; i<2; i++) begin : g\n    leaf #(C#(i)) u();\n  end\n  D d; initial $display(d.f());\nendmodule\n"
                );
                if base == index {
                    clean(&resolve(&program));
                } else {
                    one_error_at(
                        &program,
                        6,
                        "x;",
                        &["this access selects a different specialization".into()],
                    );
                }
            }
        }
    }
}

/// An element with the type parameter `T` whose value `v` has that type,
/// which reads a member of the value in its own body.
fn body_leaf(kind: &str, params: &str, body: &str) -> String {
    format!(
        "typedef struct packed {{int a; int b;}} s_t;\n{kind} leaf #({params});\n  T v;\n  {body}\nend{kind}\n"
    )
}

/// A function of the body returning a member of `v`.
const BODY_READ: &str = "function int f; return v.a; endfunction";

#[test]
fn a_member_read_in_the_body_of_an_element_with_a_type_parameter_is_read_in_each_instantiation() {
    // A value of an element is declared against the parameters of the
    // element (IEEE 1800 §6.20.3), and each instance elaborates the body
    // with the arguments its own instantiation gives (§23.3.2.1): a member
    // of the value read in the body is read in the type each instance gives
    // the type parameter, by position as by name, through a typedef, beside
    // a value parameter, in a function, in a task and in a procedure of the
    // body, in a module, in an interface and in a program, for an instance
    // array and for an instance a loop generate block repeats. Before, the
    // body was read once, in the default of the parameter, whatever the
    // instantiations gave.
    let for_top = |program: &str| {
        let design = resolve(program);
        clean(&design);
        assert_eq!(target(&design, "v.a"), field(&design, "a"), "{program}");
    };
    for (params, declaration) in [
        ("type T = int", "leaf #(s_t) u();"),
        ("type T = int", "leaf #(.T(s_t)) u();"),
        ("type T = int", "leaf #(s_t) u[2]();"),
        ("W = 3, type T = int", "leaf #(.T(s_t)) u();"),
        ("W = 3, type T = int", "leaf #(2, s_t) u();"),
        ("type T = int", "typedef s_t alias_t; leaf #(alias_t) u();"),
        (
            "type T = int",
            "for (genvar i = 0; i < 2; i++) begin : g leaf #(s_t) u(); end",
        ),
    ] {
        for_top(&format!(
            "{}module top; {declaration} endmodule\n",
            body_leaf("module", params, BODY_READ)
        ));
    }
    for_top(&format!(
        "{}module top; leaf #(s_t) u(); leaf #(s_t) w(); endmodule\n",
        body_leaf("module", "type T = int", BODY_READ)
    ));
    // In a procedure of the body and in a task, as the left side of an
    // assignment and as an argument.
    for_top(&format!(
        "{}module top; leaf #(s_t) u(); endmodule\n",
        body_leaf(
            "module",
            "type T = int",
            "task automatic t; int y; y = v.b; endtask\n  initial begin t(); v.a = 1; $display(v.b, v.a); end",
        )
    ));
    // An interface and a program are instantiated elements as a module is.
    for kind in ["interface", "program"] {
        for_top(&format!(
            "{}module top; leaf #(s_t) u(); endmodule\n",
            body_leaf(kind, "type T = int", BODY_READ)
        ));
    }
    // A method of a class declared in the element reads the value in each
    // instance of the element.
    for_top(&format!(
        "{}module top; leaf #(s_t) u(); endmodule\n",
        body_leaf(
            "module",
            "type T = int",
            "class C; function int f(); return v.a; endfunction endclass\n  C c = new;"
        )
    ));
    // The top of the design is an instance: the default of its parameter
    // decides nothing it is not given.
    for_top(
        "typedef struct packed {int a; int b;} s_t;\nmodule top #(type T = s_t); T v; initial $display(v.a); endmodule\n",
    );
}

#[test]
fn a_member_in_the_body_keeps_each_instances_declaration() {
    let design = resolve(&format!(
        "{}typedef struct packed {{int a;}} r_t;\nmodule top; leaf #(s_t) a(); leaf #(r_t) b(); leaf #(s_t) c(); endmodule",
        body_leaf("module", "type T = int", BODY_READ),
    ));
    clean(&design);
    let a = field(&design, "a");
    let r = design.symbols_of(design.unit())["r_t"];
    let b = Target::Member(design.symbols_of(design.symbol(r).members.unwrap())["a"]);
    assert_ne!(a, b);
    assert_eq!(target(&design, "v.a"), a);
    assert_eq!(
        resolved_in(&design, "v.a"),
        [
            ("top.a".into(), Some(a)),
            ("top.b".into(), Some(b)),
            ("top.c".into(), Some(a))
        ]
    );
}

#[test]
fn a_member_in_the_body_distinguishes_scoped_typedefs() {
    let program = format!(
        "package p; typedef struct packed {{int x;}} item_t; endpackage\n\
         package q; typedef struct packed {{int y; int z;}} item_t; endpackage\n\
         {}module top; leaf #(p::item_t) a(); leaf #(q::item_t) b(); leaf #(p::item_t) c(); endmodule",
        body_leaf("module", "type T = int", BODY_READ),
    );
    let design = resolve(&program);
    let diagnostics = rendered(&design);
    assert_eq!(diagnostics.len(), 2, "{}", design.render());
    for name in ["p::item_t", "q::item_t"] {
        assert!(
            diagnostics
                .iter()
                .any(|d| d.contains(&format!("where `T` is `{name}` (v.a)"))),
            "{diagnostics:?}"
        );
    }
}

#[test]
fn a_member_in_the_body_of_a_bound_instance_uses_its_target_scope() {
    let leaf = body_leaf("module", "type T = int", BODY_READ);
    let holder = "module holder #(type U = int); endmodule";
    let program = format!(
        "{leaf}{holder}\nmodule top; holder #(s_t) h(); endmodule\nbind holder leaf probe();"
    );
    one_error(
        &resolve(&program),
        &["has no member `a` where `T` is `int`"],
    );
    let program = format!("{leaf}{holder}\nmodule top; holder bad(); holder #(s_t) good(); endmodule\nbind holder leaf #(.T(U)) probe();");
    let design = resolve(&program);
    one_error(&design, &["has no member `a` where `T` is `int`"]);
    assert_eq!(reference(&design, "v.a").target, None);
    assert_eq!(
        resolved_in(&design, "v.a"),
        [
            ("top.bad.probe".into(), None),
            ("top.good.probe".into(), Some(field(&design, "a"))),
        ]
    );
}

#[test]
fn a_new_in_the_body_of_a_bound_instance_checks_defaults_and_overrides() {
    for (default, actual, hidden) in [
        ("Hidden", "", true),
        ("Public", "#(U)", true),
        ("Hidden", "#(V)", false),
    ] {
        let program = format!(
            "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\n\
             module leaf #(type T = {default}); T v = new; endmodule\n\
             module holder #(type U = Hidden, type V = Public); endmodule\n\
             module top; leaf #(Public) good(); holder h(); endmodule\nbind holder leaf {actual} probe();"
        );
        let design = resolve(&program);
        if hidden {
            one_error(&design, &["`new` is `local` in the class `Hidden`"]);
        } else {
            clean(&design);
        }
    }
}

#[test]
fn a_member_read_in_the_body_is_reported_in_the_instantiations_whose_type_lacks_it() {
    // The type the instantiation gives is read in that instance alone: a
    // member the type lacks is reported once at its name, naming what the
    // parameter is given there, and a read that resolves in one instance
    // resolves to that member.
    let program = format!(
        "{}module top;\n  leaf #(s_t) u();\n  leaf #(int) w();\nendmodule\n",
        body_leaf("module", "type T = int", BODY_READ)
    );
    let design = resolve(&program);
    member_reported(
        &program,
        4,
        "v.a",
        "a",
        "`v` is a variable and has no member `a` where `T` is `int` (v.a)".to_owned(),
    );
    assert_eq!(target(&design, "v.a"), field(&design, "a"));
    // The default of the parameter, given by an instantiation that names
    // nothing.
    member_reported(
        &format!(
            "{}module top; leaf u(); endmodule\n",
            body_leaf("module", "type T = int", BODY_READ)
        ),
        4,
        "v.a",
        "a",
        "`v` is a variable and has no member `a` where `T` is `int` (v.a)".to_owned(),
    );
    // A member one of two aggregates lacks is reported in the instance given
    // that aggregate alone.
    let two = |read: &str, member: &str, given: &str| {
        let program = format!(
            "typedef struct packed {{int a; int b;}} s_t;\ntypedef struct packed {{int a; int c;}} r_t;\nmodule leaf #(type T = int);\n  T v;\n  function int f; return {read}; endfunction\nendmodule\nmodule top; leaf #(s_t) u(); leaf #(r_t) w(); endmodule\n"
        );
        member_reported(
            &program,
            5,
            read,
            member,
            format!(
                "`v` is a variable and has no member `{member}` where `T` is `{given}` ({read})"
            ),
        );
    };
    two("v.c", "c", "s_t");
    two("v.b", "b", "r_t");
    // An aggregate written in place at the instantiation is named as it is
    // written.
    member_reported(
        &format!(
            "{}module top; leaf #(struct packed {{int a; int c;}}) u(); endmodule\n",
            body_leaf("module", "type T = int", "function int f; return v.b; endfunction")
        ),
        4,
        "v.b",
        "b",
        "`v` is a variable and has no member `b` where `T` is `struct packed {int a; int c;}` (v.b)".to_owned(),
    );
    // A member every type given lacks is reported once per type.
    let program = format!(
        "{}module top; leaf #(s_t) u(); leaf #(.T(r_t)) w(); endmodule\n",
        body_leaf(
            "module",
            "type T = int",
            "function int f; return v.d; endfunction"
        )
    )
    .replace(
        "typedef struct packed {int a; int b;} s_t;\n",
        "typedef struct packed {int a; int b;} s_t;\ntypedef struct packed {int a; int c;} r_t;\n",
    );
    let design = resolve(&program);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 2, "{}", design.render());
    for given in ["s_t", "r_t"] {
        assert!(
            reported.iter().any(|line| line.contains(&format!(
                "error: `v` is a variable and has no member `d` where `T` is `{given}` (v.d)"
            ))),
            "{reported:?}"
        );
    }
}

#[test]
fn a_new_in_the_body_of_an_element_with_a_type_parameter_constructs_the_class_of_each_instantiation(
) {
    // A `new` initializing a value whose type a type parameter of the
    // element gives constructs the class each instantiation gives it, and
    // calls its constructor under §8.18 as it is called from the body: one
    // that is `local` in that class is reported at the `new`.
    let classes =
        "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\n";
    let leaf = |default: &str, body: &str, top: &str| {
        format!(
            "{classes}module leaf #(type T = {default});\n  T v;\n  {body}\nendmodule\nmodule top; {top} endmodule\n"
        )
    };
    let initializer = "T v2 = new;";
    for (default, top) in [
        ("Public", "leaf #(Public) u();"),
        ("Hidden", "leaf #(Public) u();"),
        ("Hidden", "leaf #(Public) a(); leaf #(Public) b();"),
    ] {
        clean(&resolve(&leaf(default, initializer, top)));
    }
    // A constructor that is `local` in the class of one instantiation.
    error_at(
        &leaf("Public", initializer, "leaf #(Hidden) w();"),
        5,
        "new;",
        &[
            "`new` is `local` in the class `Hidden`, so it is called in that class alone",
            "(v2 = new)",
        ],
    );
    // The default decides where an instantiation gives nothing.
    error_at(
        &leaf("Hidden", initializer, "leaf w();"),
        5,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // A specialization whose class may be constructed does not hide one
    // whose may not.
    error_at(
        &leaf(
            "Public",
            initializer,
            "leaf #(Public) a(); leaf #(Hidden) b();",
        ),
        5,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
    // Assigned in a function of the body.
    let assigned = "function void f(); v = new; endfunction";
    clean(&resolve(&leaf("Hidden", assigned, "leaf #(Public) u();")));
    error_at(
        &leaf("Public", assigned, "leaf #(Hidden) w();"),
        5,
        "new;",
        &["`new` is `local` in the class `Hidden`"],
    );
}

#[test]
fn a_member_read_through_a_member_a_type_parameter_gives_is_read_in_each_specialization() {
    // A member of a value whose type a type parameter of the generic class
    // gives is read in each specialization the design uses (§8.25), and so
    // is a member read through one of its members: `item.inner.y` reads `y`
    // after `inner`, in the type `inner` has in each specialization. Before,
    // the names after `inner` were read once, in the type the default gives:
    // a member the default's type declares hid one the used type lacks, and
    // one the default's type lacks was reported where the used type
    // declares it. The path stays one reference, to what its last name
    // denotes in the first specialization that resolves.
    let classes = |read: &str| {
        format!(
            "class I1; int x; int z; endclass\nclass I2; int x; int y; endclass\nclass D; I1 inner; endclass\nclass C; I2 inner; endclass\nclass G #(type T = D);\n  T item;\n  function void f(); $display({read}); endfunction\nendclass\n"
        )
    };
    let top = |uses: &str| format!("module top; {uses} initial g.f(); endmodule\n");
    let design = resolve(&format!("{}{}", classes("item.inner.y"), top("G #(C) g;")));
    clean(&design);
    assert_eq!(
        target(&design, "item.inner.y"),
        Target::Member(symbol_of(&design, "I2", "y"))
    );
    // A member the used type lacks is reported at the member, once for each
    // distinct report, whether the default's type declares it or not.
    member_reported(
        &format!("{}{}", classes("item.inner.z"), top("G #(C) g;")),
        7,
        "item.inner.z",
        "z",
        "`inner` is a variable and has no member `z` (item.inner.z)".to_owned(),
    );
    member_reported(
        &format!(
            "{}{}",
            classes("item.inner.x, item.inner.z"),
            top("G g; G #(C) c;")
        ),
        7,
        "item.inner.z",
        "z",
        "`inner` is a variable and has no member `z` (item.inner.z)".to_owned(),
    );
    // A member every type lacks is reported once.
    member_reported(
        &format!(
            "{}{}",
            classes("item.inner.x, item.inner.x.w"),
            top("G g; G #(C) c;")
        ),
        7,
        "item.inner.x.w",
        "w",
        "`x` is a variable and has no member `w` (item.inner.x.w)".to_owned(),
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&format!(
        "{}module top; initial $display(1); endmodule\n",
        classes("item.inner.nosuch")
    )));
    // Through a typedef of the type parameter, and an element of an array
    // the type declares.
    let typedef = concat!(
        "class X; int a; endclass\n",
        "typedef X arr_t[2];\n",
        "class D; int inner; endclass\n",
        "class C; arr_t inner; endclass\n",
        "class G #(type T = D);\n",
        "  typedef T TT;\n",
        "  TT item;\n",
        "  function void f(); $display(item.inner[0].a); endfunction\n",
        "endclass\n",
        "module top; G #(C) g; initial g.f(); endmodule\n"
    );
    let design = resolve(typedef);
    clean(&design);
    assert_eq!(
        target(&design, "item.inner[0].a"),
        Target::Member(symbol_of(&design, "X", "a"))
    );
    member_reported(
        &typedef.replace("item.inner[0].a", "item.inner[0].nosuch"),
        8,
        "item.inner[0].nosuch",
        "nosuch",
        "`inner` is a variable and has no member `nosuch` (item.inner[0].nosuch)".to_owned(),
    );
    // A class derived from the generic one reads the member in the
    // specialization its `extends` clause supplies, as it reads a member of
    // the value itself.
    let derived = concat!(
        "class I1; int z; endclass\n",
        "class I2; int y; endclass\n",
        "class D; I1 inner; endclass\n",
        "class C; I2 inner; endclass\n",
        "class G #(type T = D); T item; endclass\n",
        "class H extends G #(C);\n",
        "  function void f(); $display(item.inner.y, item.inner.z); endfunction\n",
        "endclass\n",
        "module top; H h; initial h.f(); endmodule\n"
    );
    let design = resolve(derived);
    assert_eq!(
        target(&design, "item.inner.y"),
        Target::Member(symbol_of(&design, "I2", "y"))
    );
    member_reported(
        derived,
        7,
        "item.inner.y, item.inner.z",
        "z",
        "`inner` is a variable and has no member `z` (item.inner.z)".to_owned(),
    );
}

#[test]
fn a_member_read_through_a_handle_written_with_a_type_parameter_is_read_in_each_specialization() {
    // A handle declared with a specialization written with a type parameter
    // of the generic class, `Box #(T) b`, has that specialization in each
    // one of the class (§8.25): a member of a member of the handle,
    // `b.item.x`, is read after `item` in the type it has there. Before, it
    // was read once, in the default's type. A module reads it in each
    // instance, as it reads any member of a value of the instance.
    let classes = |read: &str| {
        format!(
            "class C; int x; endclass\nclass Box #(type U = int); U item; endclass\nclass G #(type T = int);\n  Box #(T) b;\n  function void f(); $display({read}); endfunction\nendclass\n"
        )
    };
    let top = |uses: &str| format!("module top; {uses} initial g.f(); endmodule\n");
    let design = resolve(&format!("{}{}", classes("b.item.x"), top("G #(C) g;")));
    clean(&design);
    assert_eq!(
        target(&design, "b.item.x"),
        Target::Member(symbol_of(&design, "C", "x"))
    );
    for uses in ["G g;", "G #(C) c; G g;"] {
        member_reported(
            &format!("{}{}", classes("b.item.x"), top(uses)),
            5,
            "b.item.x",
            "x",
            "`item` is a variable and has no member `x` where `U` is `int` (b.item.x)".to_owned(),
        );
    }
    // A class no specialization of which is used is not read.
    clean(&resolve(&format!(
        "{}module top; initial $display(1); endmodule\n",
        classes("b.item.x")
    )));
    // The default of the type parameter is a class: the default
    // specialization reads the member there.
    let default = concat!(
        "class C; int x; endclass\n",
        "class Box #(type U = int); U item; endclass\n",
        "class G #(type T = C);\n",
        "  Box #(T) b;\n",
        "  function void f(); $display(b.item.x, b.item.nosuch); endfunction\n",
        "endclass\n",
        "module top; G g; initial g.f(); endmodule\n"
    );
    let design = resolve(&default.replace(", b.item.nosuch", ""));
    clean(&design);
    assert_eq!(
        target(&design, "b.item.x"),
        Target::Member(symbol_of(&design, "C", "x"))
    );
    member_reported(
        default,
        5,
        "b.item.nosuch",
        "nosuch",
        "`item` is a variable and has no member `nosuch` where `U` is `C` (b.item.nosuch)"
            .to_owned(),
    );
    // A longer path: a member of a member of the member.
    let longer = concat!(
        "class X; int q; endclass\n",
        "class I2; int y; endclass\n",
        "class C; X inner; endclass\n",
        "class D; I2 inner; endclass\n",
        "class Box #(type U = int); U item; endclass\n",
        "class G #(type T = int);\n",
        "  Box #(T) b;\n",
        "  function void f(); $display(b.item.inner.q, b.item.inner.nosuch); endfunction\n",
        "endclass\n",
        "module top; G #(C) g; initial g.f(); endmodule\n"
    );
    let design = resolve(&longer.replace(", b.item.inner.nosuch", ""));
    clean(&design);
    assert_eq!(
        target(&design, "b.item.inner.q"),
        Target::Member(symbol_of(&design, "X", "q"))
    );
    member_reported(
        longer,
        8,
        "b.item.inner.q, b.item.inner.nosuch",
        "nosuch",
        "`inner` is a variable and has no member `nosuch` (b.item.inner.nosuch)".to_owned(),
    );
}

#[test]
fn a_call_through_a_held_member_of_a_dotted_path_is_read_in_each_specialization() {
    // A method called through a member a dotted path holds for the
    // specializations of a generic class is found in each of them, its named
    // arguments name its formals there (§13.5.2.1), and a member or a method
    // after the call is read in the type it returns there (§13.4.1).
    let classes = |calls: &str| {
        format!(
            "class K; function void g(); endfunction endclass\nclass I1; int x; endclass\nclass I2; function K f(int a); endfunction endclass\nclass D; I1 inner; endclass\nclass C; I2 inner; endclass\nclass G #(type T = D);\n  T item;\n  function void h(); {calls} endfunction\nendclass\nmodule top; G #(C) g; initial g.h(); endmodule\n"
        )
    };
    let program = classes("item.inner.f(1).g();");
    let design = resolve(&program);
    clean(&design);
    // The path names the method called, and the member after the call is a
    // reference of its own, to the method it names in the type returned.
    assert_eq!(
        target(&design, "item.inner.f"),
        Target::Member(symbol_of(&design, "I2", "f"))
    );
    assert_eq!(
        after_call(&program, &design, "item.inner.f(1).g"),
        Some(Target::Member(symbol_of(&design, "K", "g")))
    );
    error_at(
        &classes("item.inner.f(1).nosuch();"),
        8,
        "nosuch",
        &["`f()` returns `K`, which has no member `nosuch` (item.inner.f(1).nosuch())"],
    );
    error_at(
        &classes("item.inner.f(.a(1), .b(2));"),
        8,
        "b(2)",
        &["argument `b` is not declared by `f`"],
    );
    error_at(
        &classes("item.inner.f(1).g(.p(1));"),
        8,
        "p(1)",
        &["argument `p` is not declared by `g`"],
    );
}

#[test]
fn a_new_assigned_through_a_held_member_of_a_dotted_path_constructs_the_class_of_each_specialization(
) {
    // A `new` assigned through the path constructs, in each specialization,
    // the class the type of its last name names there, and calls its
    // constructor under §8.18 as the specialization's class allows (§8.7).
    let classes = |handle: &str| {
        format!(
            "class Public; function new(); endfunction endclass\nclass Hidden; local function new(); endfunction endclass\nclass I1; Public handle; endclass\nclass I2; {handle} handle; endclass\nclass D; I1 inner; endclass\nclass C; I2 inner; endclass\nclass G #(type T = D);\n  T item;\n  function void g(); item.inner.handle = new; endfunction\nendclass\nmodule top; G #(C) g; initial g.g(); endmodule\n"
        )
    };
    clean(&resolve(&classes("Public")));
    error_at(
        &classes("Hidden"),
        9,
        "new;",
        &[
            "`new` is `local` in the class `Hidden`, so it is called in that class alone",
            "(item.inner.handle = new)",
        ],
    );
}

#[test]
fn a_locator_predicate_through_a_held_member_of_a_dotted_path_is_read_in_each_specialization() {
    // The iterator of a locator called through a member a dotted path holds
    // for the specializations of a generic class denotes an element of the
    // array in each of them: its fields are read in that element type
    // (§7.12.1).
    let program = concat!(
        "class E; int b; endclass\n",
        "class D; E inner[]; endclass\n",
        "class G #(type T = int);\n",
        "  T item;\n",
        "  function void g(); item.inner = item.inner.find(x) with (x.b > 0); endfunction\n",
        "endclass\n",
        "module top; G #(D) g; initial g.g(); endmodule\n"
    );
    clean(&resolve(program));
    error_at(
        &program.replace("x.b > 0", "x.a > 0"),
        5,
        "a > 0",
        &["`inner` is a variable and has no member `a` (x.a)"],
    );
}

// ---- virtual interfaces (§25.9, §25.5)

/// An interface `bus` with the signals `x`, `y` and `z`, a function `f` and
/// a task `t` its modport imports, a function `g` it does not, a clocking
/// block `cb` it names, a parameter `W`, and a modport `m` that reaches `x`,
/// `f`, `t` and `cb` alone.
const VIRTUAL_BUS: &str = concat!(
    "interface bus #(parameter W = 2);\n",
    "  logic x, y, z;\n",
    "  function void f(); endfunction\n",
    "  function void g(); endfunction\n",
    "  task t(); endtask\n",
    "  clocking cb @(posedge x); input y; endclocking\n",
    "  modport m(input x, import task t, import f, clocking cb);\n",
    "endinterface\n",
);

/// `module top; {body}` on the line after `VIRTUAL_BUS`, which ends with a
/// line break.
fn virtual_top(body: &str) -> String {
    format!("{VIRTUAL_BUS}module top; {body}\n")
}

/// The diagnostic of the only error of `program`, which writes its module
/// on its last line, at the first character of `at` in that line.
fn on_last_line(program: &str, at: &str) -> String {
    let line = program.lines().count();
    let column = program.lines().nth(line - 1).unwrap().find(at).unwrap() + 1;
    format!("t.sv:{line}:{column}: error:")
}

/// Fails unless the only diagnostic of `program` is at the first character
/// of `at` on its last line and contains `expected`.
fn last_line_error(program: &str, at: &str, expected: &str) {
    one_error(&resolve(program), &[&on_last_line(program, at), expected]);
}

/// [`member_reported`] on the last line of `program`.
fn last_line_member(program: &str, path: &str, member: &str, expected: &str) {
    member_reported(
        program,
        program.lines().count(),
        path,
        member,
        expected.to_owned(),
    );
}

#[test]
fn a_virtual_interface_is_a_variable_with_the_components_of_its_interface() {
    // A virtual interface is a variable that represents an interface
    // instance (§25.9): its declaration declares no instance, and the
    // components of the interface are reached through it by name, a
    // parameter included. The `interface` keyword may be written or not.
    // One the interface does not declare is reported at the member.
    for written in ["virtual bus vif;", "virtual interface bus vif;"] {
        let program = virtual_top(&format!("{written} initial $display(vif.x, vif.y, vif.W);"));
        let design = resolve(&program);
        clean(&design);
        assert_eq!(
            declared(&design, element(&design, "top"), "vif"),
            SymbolKind::Var
        );
        let members = design.symbols_of(body(&design, "bus"));
        for member in ["x", "y", "W"] {
            let read = format!("vif.{member}");
            assert_eq!(
                target(&design, &read),
                Target::Symbol(members[member]),
                "{read}"
            );
        }
        let top = design
            .children(ROOT)
            .find(|&id| design.instance(id).name == "top")
            .unwrap();
        assert!(
            design.children(top).next().is_none(),
            "a virtual interface declares no instance"
        );
    }
    last_line_member(
        &virtual_top("virtual bus vif; initial $display(vif.zz);"),
        "vif.zz",
        "zz",
        "`zz` is not declared in interface `bus`, of which `vif` is a virtual interface (vif.zz)",
    );
}

#[test]
fn a_modport_a_virtual_interface_selects_is_part_of_its_type() {
    // The modport a virtual interface declaration selects is part of its
    // type (§25.9), so the components reached through it are those the
    // modport reaches (§25.5): a signal it lists, a task or a function it
    // imports and a clocking block it names; a parameter is reached as
    // through an interface port. A signal, a function or a clocking block
    // outside it is reported at the member, naming the modport.
    clean(&resolve(&virtual_top(
        "virtual bus.m vif; initial begin $display(vif.x, vif.W, vif.cb); vif.t(); vif.f(); end",
    )));
    for (read, expected) in [
        (
            "vif.y",
            "`y` is not declared in modport `m` of interface `bus`, the type of `vif` names (vif.y)",
        ),
        (
            "vif.z",
            "`z` is not declared in modport `m` of interface `bus`, the type of `vif` names (vif.z)",
        ),
        (
            "vif.g",
            "`g` is not declared in modport `m` of interface `bus`, the type of `vif` names (vif.g)",
        ),
    ] {
        let program = virtual_top(&format!(
            "virtual bus.m vif; initial begin $display(vif.x, {read}); end"
        ));
        last_line_member(&program, read, read.trim_start_matches("vif."), expected);
    }
    // A clocking block the modport does not name is outside it too.
    let program = format!(
        "{VIRTUAL_BUS}interface bus2; logic x; clocking cb @(posedge x); input x; endclocking modport n(); endinterface\nmodule top; virtual bus2.n v; initial $display(v.cb);\n"
    );
    member_reported(
        &program,
        program.lines().count(),
        "v.cb",
        "cb",
        "`cb` is not declared in modport `n` of interface `bus2`, the type of `v` names (v.cb)"
            .to_owned(),
    );
}

#[test]
fn a_modport_the_interface_does_not_declare_is_reported_at_its_name() {
    // A virtual interface type names a modport of its interface; one the
    // interface does not declare is reported at the modport, and the
    // components of the interface are reached as without a modport.
    last_line_error(
        &virtual_top("virtual bus.nobody vif; initial $display(vif.x);"),
        "nobody",
        "interface `bus` has no modport `nobody`",
    );
}

#[test]
fn a_virtual_interface_is_read_through_a_typedef() {
    // A typedef of a virtual interface names the same type (§6.18), the
    // modport its declaration selects included, through a chain of typedefs.
    let head = format!(
        "{VIRTUAL_BUS}typedef virtual bus.m v1_t;\ntypedef v1_t v2_t;\ntypedef virtual bus plain_t;\n"
    );
    let module = |uses: &str| {
        format!("{head}module top; v2_t v; plain_t w; initial $display({uses}); endmodule\n")
    };
    clean(&resolve(&module("v.x, w.x, w.y")));
    last_line_member(
        &module("v.x, v.y"),
        "v.y",
        "y",
        "`y` is not declared in modport `m` of interface `bus`, the type of `v` names (v.y)",
    );
    last_line_member(
        &module("w.x, w.zz"),
        "w.zz",
        "zz",
        "`zz` is not declared in interface `bus`, of which `w` is a virtual interface (w.zz)",
    );
}

#[test]
fn a_virtual_interface_is_read_as_a_class_property_and_a_subprogram_argument() {
    // A class property, a subprogram argument, an element of an array and
    // the result of a function of a virtual interface type are read as a
    // variable of it is (§25.9): through the modport the type selects.
    let program = format!(
        "{VIRTUAL_BUS}class C;\n  virtual bus.m h;\n  function void run(); $display(h.x); endfunction\nendclass\n\
         module top;\n  bus b();\n  C c;\n  virtual bus.m arr[2];\n\
         task automatic t(virtual bus.m v); $display(v.x); endtask\n\
         function virtual bus.m pick(); return b; endfunction\n\
         initial begin\n    c = new(); c.run(); c.h.x; t(b); arr[0] = b; $display(arr[1].x, pick().x);\n  end\n\
         endmodule\n"
    );
    let design = resolve(&program);
    clean(&design);
    assert!(matches!(target(&design, "c.h.x"), Target::Symbol(_)));
    assert!(matches!(target(&design, "arr[1].x"), Target::Symbol(_)));
    for (read, broken, line, path, expected) in [
        (
            "$display(h.x); endfunction",
            "$display(h.y); endfunction",
            11,
            "h.y",
            "`y` is not declared in modport `m` of interface `bus`, the type of `h` names (h.y)",
        ),
        (
            "$display(v.x); endtask",
            "$display(v.y); endtask",
            17,
            "v.y",
            "`y` is not declared in modport `m` of interface `bus`, the type of `v` names (v.y)",
        ),
        (
            "$display(arr[1].x, pick().x);",
            "$display(arr[1].y, pick().x);",
            20,
            "arr[1].y",
            "`y` is not declared in modport `m` of interface `bus`, the type of `arr` names (arr[1].y)",
        ),
        (
            "$display(arr[1].x, pick().x);",
            "$display(arr[1].x, pick().y);",
            20,
            "pick().y",
            "`pick()` returns `bus`, which has no member `y` (pick().y)",
        ),
    ] {
        assert!(program.contains(read), "{read}");
        member_reported(
            &program.replace(read, broken),
            line,
            path,
            "y",
            expected.to_owned(),
        );
    }
}

#[test]
fn a_virtual_interface_is_not_a_port_an_interface_item_or_a_union_member() {
    // A virtual interface shall not be used as a port, as an interface
    // item or as a member of a union (§25.9), which is reported at the
    // declaration; a member of a struct is allowed.
    for header in [
        "module top(virtual bus vif); endmodule",
        "module top(virtual bus.m vif); endmodule",
        "module top(input virtual bus vif); endmodule",
    ] {
        let program = format!("{VIRTUAL_BUS}{header}\n");
        last_line_error(
            &program,
            "vif",
            "`vif` is a virtual interface of `bus`; a virtual interface shall not be used as a port (§25.9)",
        );
    }
    last_line_error(
        &format!("{VIRTUAL_BUS}interface other; virtual bus vif; endinterface\n"),
        "vif",
        "`vif` is a virtual interface of `bus`; a virtual interface shall not be used as an item of an interface (§25.9)",
    );
    for union in ["union packed", "union"] {
        let program = virtual_top(&format!("typedef {union} {{ virtual bus v; int i; }} u_t;"));
        last_line_error(
            &program,
            "v;",
            "`v` is a virtual interface of `bus`; a virtual interface shall not be used as a member of a union (§25.9)",
        );
    }
    clean(&resolve(&virtual_top(
        "typedef struct { virtual bus v; int i; } s_t; s_t s; initial $display(s.v.x);",
    )));
}

#[test]
fn a_virtual_interface_names_an_interface() {
    // The name a virtual interface type writes shall be an interface's
    // (A.2.2.1, §25.9): a module, a program, a class, a typedef or a type
    // parameter is reported at the name.
    for (program, line, at, expected) in [
        (
            "module m; endmodule\nmodule top; virtual m vm; endmodule\n",
            2,
            "m vm",
            "`m` is a module, not an interface; a virtual interface names an interface (§25.9)",
        ),
        (
            "program p; endprogram\nmodule top; virtual interface p vp; endmodule\n",
            2,
            "p vp",
            "`p` is a program, not an interface; a virtual interface names an interface (§25.9)",
        ),
        (
            "class C; endclass\nmodule top; virtual interface C vd; endmodule\n",
            2,
            "C vd",
            "`C` is a class, not an interface; a virtual interface names an interface (§25.9)",
        ),
        (
            "typedef int T;\nmodule top; virtual T v; endmodule\n",
            2,
            "T v",
            "`T` is a typedef, not an interface; a virtual interface names an interface (§25.9)",
        ),
        (
            "module leaf #(type T = int); virtual T v; endmodule\nmodule top; leaf #(int) u(); endmodule\n",
            1,
            "T v",
            "`T` is a type parameter, not an interface; a virtual interface names an interface (§25.9)",
        ),
    ] {
        error_at(program, line, at, &[expected]);
    }
}

#[test]
fn an_instance_the_interface_declares_is_read_through_a_virtual_interface() {
    // The components of the interface instance are reached through a
    // virtual interface by the dot notation (§25.9), an instance it
    // declares included: its members are read by its definition, as the
    // virtual interface denotes no one instance of it. An instance array
    // has no instance to index, which is reported at the member.
    let program = concat!(
        "interface inner; logic x; endinterface\n",
        "module leaf; int q; endmodule\n",
        "interface outer; logic y; inner sub(); leaf u(); inner arr[2](); endinterface\n",
        "module top; virtual outer vo; initial $display(vo.y, vo.sub.x, vo.u.q); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let inner = design.symbols_of(body(&design, "inner"));
    assert_eq!(target(&design, "vo.sub.x"), Target::Symbol(inner["x"]));
    member_reported(
        &program.replace("vo.sub.x", "vo.sub.zz"),
        4,
        "vo.sub.zz",
        "zz",
        "`zz` is not declared in interface `inner` (vo.sub.zz)".to_owned(),
    );
    member_reported(
        &program.replace("vo.u.q", "vo.u.r"),
        4,
        "vo.u.r",
        "r",
        "`r` is not declared in module `leaf` (vo.u.r)".to_owned(),
    );
    member_reported(
        &program.replace("vo.u.q", "vo.arr[0].x"),
        4,
        "vo.arr[0].x",
        "x",
        "`arr` is an instance unavailable in the static instance tree and has no accessible member `x` (vo.arr[0].x)".to_owned(),
    );
}

#[test]
fn a_virtual_interface_is_not_connected_to_an_interface_port() {
    // The actual of an interface port is an interface instance, a modport
    // of one or an interface port (§25.3); a virtual interface is a variable.
    let program = "interface bus; logic x; endinterface\nmodule leaf(bus p); wire w = p.x; endmodule\nmodule top; virtual bus vif; leaf u(.p(vif)); endmodule\n";
    let column = program.lines().nth(2).unwrap().find("(vif)").unwrap() + 2;
    one_error(
        &resolve(program),
        &[
            &format!("t.sv:3:{column}: error:"),
            "`vif` is a variable; the port `p` of `leaf` is an interface port (vif)",
        ],
    );
}

// ---- interface classes (§8.26)

#[test]
fn an_interface_class_contains_only_pure_virtual_methods_types_and_parameters() {
    // An interface class shall only contain pure virtual methods, type
    // declarations and parameter declarations (§8.26, Syntax 8-3): a
    // typedef, a local parameter, a parameter, a pure virtual function and
    // task and an empty item are read. A property, a method that is not pure
    // virtual, a constraint block, a covergroup, a nested class and a package
    // import are each reported at the item. Verilator 5.054 reports a
    // property, a method that is not pure virtual, a constraint block and a
    // covergroup, and reads a nested class. An event is a data type (§6.17),
    // so a declaration of one is a property, and an item of no class, a net
    // or a process, is reported as the item it is. A method is `pure virtual
    // method_prototype ;`: `pure` alone, a constructor, another qualifier
    // and the keywords in another order are each reported at the name.
    // Verilator 5.054 refuses each of them but a `local` or `protected`
    // method.
    let legal = concat!(
        "interface class A;\n",
        "  typedef int U;\n",
        "  localparam int L = 2;\n",
        "  parameter P = 3;\n",
        "  pure virtual function int get();\n",
        "  pure virtual task set(U v);\n",
        "  ;\n",
        "endclass\n",
        "module top; A a; initial begin A::U u; int y; y = A::L + A::P; u = y; end endmodule\n",
    );
    let design = resolve(legal);
    clean(&design);
    let members = design.symbols_of(body(&design, "A"));
    for (written, name) in [("A::L", "L"), ("A::P", "P"), ("A::U", "U")] {
        assert_eq!(target(&design, written), Target::Symbol(members[name]));
    }
    let only = "an interface class shall only contain pure virtual methods, type declarations and parameter declarations (§8.26)";
    let method =
        "a method of an interface class is `pure virtual method_prototype ;` (§8.26, Syntax 8-3)";
    let no_item =
        format!("an item of interface class `A` that an interface class may not contain; {only}");
    for (item, at, expected) in [
        (
            "int prop;",
            "int prop;",
            format!("a property of interface class `A`; {only}"),
        ),
        (
            "event ev;",
            "event ev;",
            format!("a property of interface class `A`; {only}"),
        ),
        ("wire w;", "wire w;", no_item.clone()),
        ("initial ;", "initial ;", no_item.clone()),
        ("export p::*;", "export", no_item.clone()),
        (
            "pure function int f();",
            "f()",
            format!("`f` is a method of interface class `A` that is not pure virtual; {only}"),
        ),
        (
            "pure task t();",
            "t()",
            format!("`t` is a method of interface class `A` that is not pure virtual; {only}"),
        ),
        (
            "extern function int x();",
            "x()",
            format!("`x` is a method of interface class `A` that is not pure virtual; {only}"),
        ),
        (
            "pure virtual function new();",
            "new()",
            format!("`new` is a constructor of interface class `A`; a constructor is not the prototype of a function or a task, and {method}"),
        ),
        (
            "pure virtual static function int s();",
            "s()",
            format!("`s` is a method of interface class `A` written `pure virtual static`; {method}"),
        ),
        (
            "pure virtual local function int l();",
            "l()",
            format!("`l` is a method of interface class `A` written `pure virtual local`; {method}"),
        ),
        (
            "pure virtual protected task k();",
            "k()",
            format!("`k` is a method of interface class `A` written `pure virtual protected`; {method}"),
        ),
        (
            "virtual pure function int o();",
            "o()",
            format!("`o` is a method of interface class `A` written `virtual pure`; {method}"),
        ),
        (
            "function int f(); return 1; endfunction",
            "f()",
            format!("`f` is a method of interface class `A` that is not pure virtual; {only}"),
        ),
        (
            "virtual function int g(); return 2; endfunction",
            "g()",
            format!("`g` is a method of interface class `A` that is not pure virtual; {only}"),
        ),
        (
            "function new(); endfunction",
            "new()",
            format!("`new` is a method of interface class `A` that is not pure virtual; {only}"),
        ),
        (
            "class Inner; int z; endclass",
            "Inner",
            "`Inner` is a class nested in interface class `A`; a nested class shall not be declared in an interface class (§8.26)".to_owned(),
        ),
        (
            "constraint c { 1; }",
            "c {",
            "`c` is a constraint block of interface class `A`; a constraint block shall not be declared in an interface class (§8.26)".to_owned(),
        ),
        (
            "covergroup cg; endgroup",
            "cg;",
            "`cg` is a covergroup of interface class `A`; a covergroup shall not be declared in an interface class (§8.26)".to_owned(),
        ),
        (
            "import p::*;",
            "import",
            format!("an import declaration in interface class `A`; {only}"),
        ),
    ] {
        let program = format!(
            "package p; int q; endpackage\ninterface class A;\n  typedef int U;\n  {item}\nendclass\nmodule top; A a; endmodule\n"
        );
        error_at(&program, 4, at, &[&expected]);
    }
}

#[test]
fn an_interface_class_is_not_nested_within_another_class() {
    // An interface class shall not be nested within another class (§8.26).
    // Verilator 5.054 accepts the program.
    error_at(
        concat!(
            "class Outer;\n",
            "  interface class Inner; endclass\n",
            "endclass\n",
            "module top; Outer o; endmodule\n",
        ),
        2,
        "Inner",
        &[
            "interface class `Inner` is nested in class `Outer`; an interface class shall not be nested within another class (§8.26)",
        ],
    );
}

#[test]
fn an_implements_name_is_read_through_the_inherited_types_of_the_base() {
    // The `implements` clause is read after `extends` has bound the base, so
    // a typedef the base inherits is found before the enclosing scopes
    // (§8.26.2, §8.13). Verilator 5.054 reads the same declaration.
    let design = resolve(concat!(
        "interface class I; endclass\n",
        "class Base; typedef I Iface; endclass\n",
        "class Derived extends Base implements Iface; endclass\n",
        "module top; Derived d; endmodule\n",
    ));
    assert_eq!(rendered(&design), Vec::<String>::new(), "{design}");
    // The inherited typedef shadows an outer interface class, and names an
    // ordinary class here: that is the class the clause binds.
    error_at(
        concat!(
            "interface class Iface; endclass\n",
            "class Plain; endclass\n",
            "class Base; typedef Plain Iface; endclass\n",
            "class Derived extends Base implements Iface; endclass\n",
            "module top; Derived d; endmodule\n",
        ),
        4,
        "Iface;",
        &[
            "`Iface` is a class, not an interface class; a class or a virtual class implements interface classes only (§8.26.2)",
        ],
    );
}

#[test]
fn an_interface_class_extends_interface_classes_and_a_class_implements_them() {
    // An interface class may extend zero or more interface classes and may
    // not implement one; a class or a virtual class may implement zero or
    // more interface classes, may not extend one, and extends at most one
    // other class (§8.26.2). Verilator 5.054 refuses a class that extends an
    // interface class and one that implements a class, and reads an
    // interface class that extends a class and one that implements another.
    let design = resolve(concat!(
        "class D; int d; endclass\n",
        "interface class A; pure virtual function int a(); endclass\n",
        "interface class E extends D; endclass\n",
        "class F extends A; endclass\n",
        "class G extends D, A; endclass\n",
        "class H implements D; endclass\n",
        "interface class I implements A; endclass\n",
        "class J implements A; virtual function int a(); return 1; endfunction endclass\n",
        "virtual class V implements A; endclass\n",
        "module top; E e; F f; G g; H h; I i; J j; V v; endmodule\n",
    ));
    assert_eq!(
        rendered(&design),
        [
            "t.sv:3:27: error: `D` is a class, not an interface class; an interface class may extend interface classes only (§8.26.2)",
            "t.sv:4:17: error: `A` is an interface class; a class or a virtual class may not extend an interface class, and implements it (§8.26.2)",
            "t.sv:5:20: error: `A` is a second base class of `G`; a class or a virtual class extends at most one other class (§8.26.2)",
            "t.sv:5:20: error: `A` is an interface class; a class or a virtual class may not extend an interface class, and implements it (§8.26.2)",
            "t.sv:6:20: error: `D` is a class, not an interface class; a class or a virtual class implements interface classes only (§8.26.2)",
            "t.sv:7:30: error: interface class `I` implements `A`; an interface class may extend interface classes but may not implement one (§8.26.2)",
        ],
        "{design}"
    );
    // A class shall not implement a type parameter, nor shall an interface
    // class extend one, even if it resolves to an interface class
    // (§8.26.4). Verilator 5.054 reads both.
    let parameter = "`T` is a type parameter; a class shall not implement a type parameter, nor shall an interface class extend one, even if it resolves to an interface class (§8.26.4)";
    error_at(
        "interface class A; endclass\nclass D #(type T = A) implements T; endclass\nmodule top; D d; endmodule\n",
        2,
        "T;",
        &[parameter],
    );
    error_at(
        "interface class A; endclass\ninterface class E #(type T = A) extends T; endclass\nmodule top; E e; endmodule\n",
        2,
        "T;",
        &[parameter],
    );
}

#[test]
fn an_interface_class_inherits_what_every_interface_class_it_extends_declares() {
    // An interface class inherits all the member types, pure virtual methods
    // and parameters of the interface classes it extends (§8.26, §8.26.3):
    // after the first, through a base of a base, and as they are named
    // unqualified in its body. A name none of them declares is reported at
    // the member. Verilator 5.054 reads the types and the parameters of a
    // later base and reports its methods.
    let program = concat!(
        "interface class A #(parameter P = 1); typedef int TA; pure virtual function int a(); endclass\n",
        "interface class B #(type U = logic); parameter Q = 2; typedef logic TB; pure virtual function int b(); endclass\n",
        "interface class M extends A; pure virtual function int m(); endclass\n",
        "interface class C extends A #(3), B #(bit), M; pure virtual function int c(int x = b() + m()); endclass\n",
        "module top; C c; int y; initial begin y = c.a() + c.b() + c.m() + c.c(); end C::TB tb; C::TA ta; int p = C::P; int q = C::Q; endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    // A method read through a handle is a member of its value; the same
    // method read unqualified, or through its class, is its declaration.
    for (written, owner, name, handle) in [
        ("c.a", "A", "a", true),
        ("c.b", "B", "b", true),
        ("c.m", "M", "m", true),
        ("c.c", "C", "c", true),
        ("b", "B", "b", false),
        ("m", "M", "m", false),
    ] {
        let members = design.symbols_of(body(&design, owner));
        let declared = members[name];
        let expected = if handle {
            Target::Member(declared)
        } else {
            Target::Symbol(declared)
        };
        assert_eq!(target(&design, written), expected, "{written}");
    }
    for (written, owner, name) in [
        ("C::TB", "B", "TB"),
        ("C::TA", "A", "TA"),
        ("C::P", "A", "P"),
        ("C::Q", "B", "Q"),
    ] {
        let members = design.symbols_of(body(&design, owner));
        assert_eq!(
            target(&design, written),
            Target::Symbol(members[name]),
            "{written}"
        );
    }
    member_reported(
        &program.replace("c.c()", "c.zz()"),
        5,
        "c.zz",
        "zz",
        "`c` is a variable and has no member `zz` (c.zz)".to_owned(),
    );
}

#[test]
fn an_interface_class_inherits_through_later_bases_at_each_level() {
    // B2 is reachable only through the second base of C and the second
    // base of M (§8.26, §8.26.3).
    let design = resolve(concat!(
        "interface class B1; pure virtual function int b1(); endclass\n",
        "interface class B2; typedef int T; parameter P = 2; pure virtual function int b2(); endclass\n",
        "interface class M extends B1, B2; endclass\n",
        "interface class A0; pure virtual function int a0(); endclass\n",
        "interface class C extends A0, M; pure virtual function T c(int x = b2() + P); endclass\n",
        "module top; C c; C::T value; int y = C::P; initial y = c.b2(); endmodule\n",
    ));
    clean(&design);
    let members = design.symbols_of(body(&design, "B2"));
    for (written, member) in [
        ("T", "T"),
        ("P", "P"),
        ("b2", "b2"),
        ("C::T", "T"),
        ("C::P", "P"),
    ] {
        assert_eq!(
            target(&design, written),
            Target::Symbol(members[member]),
            "{written}"
        );
    }
    assert_eq!(target(&design, "c.b2"), Target::Member(members["b2"]));
}

// ---- abstract classes and interface classes constructed (§8.21, §8.26.5, §8.8)

/// The diagnostic of the `written` that constructs an object of the
/// `virtual` class `class` in `text`: an object of an abstract class shall
/// not be constructed directly (IEEE 1800 §8.21).
fn abstract_construction(written: &str, class: &str, text: &str, clauses: &str) -> String {
    format!(
        "`{written}` constructs an object of the virtual class `{class}`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual ({clauses}) ({text})"
    )
}

/// The diagnostic of the `written` that constructs an object of the
/// `interface class` `class` in `text`: an object of an interface class
/// shall not be constructed (IEEE 1800 §8.26.5).
fn interface_construction(written: &str, class: &str, text: &str, clauses: &str) -> String {
    format!(
        "`{written}` constructs an object of the interface class `{class}`; an object of an interface class shall not be constructed ({clauses}) ({text})"
    )
}

#[test]
fn an_object_of_a_virtual_class_or_of_an_interface_class_is_not_constructed() {
    // An object of an abstract class shall not be constructed directly, and
    // its constructor is called only through the constructor of a class
    // derived from it (§8.21); an object of an interface class shall not be
    // constructed (§8.26.5). A `new` and a `new(...)` without a class name
    // construct an object of the class their context names (§8.7), and a
    // typed constructor call `C::new` an object of the class its scope
    // names (§8.8): each is reported at `new`, wherever the class is named
    // and wherever the `new` is written. A constructor declared `local` is
    // not also reported. Verilator 5.054 refuses the same forms written
    // outside the abstract class and a class derived from it, which it
    // reads, and reports a `local` constructor beside.
    let virtual_class = "virtual class V; endclass\n";
    let interface_class = "interface class I; endclass\n";
    for (program, line, at, expected) in [
        // In a declaration and in an assignment.
        (
            format!("{virtual_class}module top; V v = new; endmodule\n"),
            2,
            "new;",
            abstract_construction("new", "V", "v = new", "§8.21"),
        ),
        (
            format!("{interface_class}module top; I i = new; endmodule\n"),
            2,
            "new;",
            interface_construction("new", "I", "i = new", "§8.26.5"),
        ),
        (
            format!("{virtual_class}module top; V v; initial v = new (); endmodule\n"),
            2,
            "new ();",
            abstract_construction("new", "V", "v = new ()", "§8.21"),
        ),
        (
            format!("{interface_class}module top; I i; initial i = new(); endmodule\n"),
            2,
            "new();",
            interface_construction("new", "I", "i = new()", "§8.26.5"),
        ),
        // Through a typedef, a member of a handle, an element of an array,
        // a package and a parameterized class.
        (
            format!("{virtual_class}typedef V T;\nmodule top; T t = new; endmodule\n"),
            3,
            "new;",
            abstract_construction("new", "V", "t = new", "§8.21"),
        ),
        (
            format!("{virtual_class}class H; V v; endclass\nmodule top; H h; initial h.v = new; endmodule\n"),
            3,
            "new;",
            abstract_construction("new", "V", "h.v = new", "§8.21"),
        ),
        (
            format!("{interface_class}module top; I i[2]; initial i[1] = new; endmodule\n"),
            2,
            "new;",
            interface_construction("new", "I", "i[1] = new", "§8.26.5"),
        ),
        (
            "package pk; virtual class V; endclass endpackage\nmodule top; pk::V v = new; endmodule\n".to_string(),
            2,
            "new;",
            abstract_construction("new", "V", "v = new", "§8.21"),
        ),
        (
            "virtual class V #(int P = 1); endclass\nmodule top; V#(2) v = new; endmodule\n".to_string(),
            2,
            "new;",
            abstract_construction("new", "V", "v = new", "§8.21"),
        ),
        // Where the `new` is written makes no difference: in the abstract
        // class itself and in a class derived from it.
        (
            "virtual class V; function V make(); V v = new; return v; endfunction endclass\nmodule top; endmodule\n".to_string(),
            1,
            "new;",
            abstract_construction("new", "V", "v = new", "§8.21"),
        ),
        (
            format!("{virtual_class}class D extends V; function void f(); V v; v = new; endfunction endclass\nmodule top; endmodule\n"),
            2,
            "new;",
            abstract_construction("new", "V", "v = new", "§8.21"),
        ),
        // A virtual class extending a virtual class is abstract.
        (
            "virtual class A; endclass\nvirtual class B extends A; endclass\nmodule top; B b = new; endmodule\n".to_string(),
            3,
            "new;",
            abstract_construction("new", "B", "b = new", "§8.21"),
        ),
        // A nested virtual class, named through the class that declares it.
        (
            "class Outer; virtual class Inner; endclass endclass\nmodule top; Outer::Inner i = new; endmodule\n".to_string(),
            2,
            "new;",
            abstract_construction("new", "Inner", "i = new", "§8.21"),
        ),
        // A constructor declared `local` is not reported beside.
        (
            "virtual class V; local function new(); endfunction endclass\nmodule top; V v = new; endmodule\n".to_string(),
            2,
            "new;",
            abstract_construction("new", "V", "v = new", "§8.21"),
        ),
        // A typed constructor call names the class it constructs (§8.8).
        (
            format!("{virtual_class}module top; V v; initial v = V::new; endmodule\n"),
            2,
            "new;",
            abstract_construction("V::new", "V", "V::new", "§8.21, §8.8"),
        ),
        (
            format!("{interface_class}module top; I i; initial i = I::new(); endmodule\n"),
            2,
            "new();",
            interface_construction("I::new", "I", "I::new", "§8.26.5, §8.8"),
        ),
        (
            format!("{interface_class}typedef I T;\nmodule top; T t; initial t = T::new(); endmodule\n"),
            3,
            "new();",
            interface_construction("T::new", "I", "T::new", "§8.26.5, §8.8"),
        ),
        (
            "package pk; virtual class V; endclass endpackage\nmodule top; pk::V v; initial v = pk::V::new(); endmodule\n".to_string(),
            2,
            "new();",
            abstract_construction("pk::V::new", "V", "pk::V::new", "§8.21, §8.8"),
        ),
        (
            "virtual class V #(int P = 1); endclass\nmodule top; V#(2) v; initial v = V#(2)::new(); endmodule\n".to_string(),
            2,
            "new();",
            abstract_construction("V#(2)::new", "V", "V#(2)::new", "§8.21, §8.8"),
        ),
        (
            format!("{virtual_class}module top; V v; initial v = $unit::V::new; endmodule\n"),
            2,
            "new;",
            abstract_construction("$unit::V::new", "V", "$unit::V::new", "§8.21, §8.8"),
        ),
        // A typed call in a class derived from the abstract class.
        (
            format!("{virtual_class}class D extends V; function void f(); V v; v = V::new(); endfunction endclass\nmodule top; endmodule\n"),
            2,
            "new();",
            abstract_construction("V::new", "V", "V::new", "§8.21, §8.8"),
        ),
    ] {
        error_at(&program, line, at, &[&expected]);
    }
    // A class derived from an abstract class is constructed, and its
    // constructor calls that of the base (§8.21).
    clean(&resolve(concat!(
        "virtual class V; function new(); endfunction endclass\n",
        "class D extends V; function new(); super.new(); endfunction endclass\n",
        "module top; D d = new; V v; initial begin v = d; d = D::new(); end endmodule\n",
    )));
    // With implicit constructors.
    clean(&resolve(concat!(
        "virtual class V; endclass\n",
        "class D extends V; endclass\n",
        "module top; D d = new; initial $display(d); endmodule\n",
    )));
    // An abstract handle holds a derived object.
    clean(&resolve(concat!(
        "virtual class A; endclass\n",
        "class D extends A; endclass\n",
        "module top; D d = new; A a; initial a = d; endmodule\n",
    )));
    // `new[3]` allocates an array of handles and a shallow copy calls no
    // constructor (§8.12).
    clean(&resolve(concat!(
        "virtual class V; endclass\ninterface class I; endclass\n",
        "module top; V v[]; V a; V b = new a; I i[]; initial begin v = new[3]; a = new b; i = new[2]; end endmodule\n",
    )));
    // A typed constructor call of a class that is not abstract.
    clean(&resolve(concat!(
        "class C; function new(); endfunction endclass\n",
        "module top; C c = C::new; initial c = C::new(); endmodule\n",
    )));
}

/// A `new` written in a generic class constructs the class each
/// specialization of it that the design uses gives the type parameter
/// (IEEE 1800 §8.21, §8.25, §8.26.5): an abstract class is reported where
/// a specialization gives one, and a class no specialization of which is
/// used is not read.
#[test]
fn a_new_in_a_generic_class_constructs_an_abstract_class_in_each_specialization_that_gives_one() {
    let classes = "virtual class V; endclass\ninterface class I; endclass\nclass C; endclass\n";
    let class = |default: &str, top: &str| {
        format!("{classes}class Box #(type T={default});\n  T item = new;\nendclass\nmodule top; {top} endmodule\n")
    };
    // The default is abstract; the specialization used is not.
    clean(&resolve(&class("V", "Box#(C) b = new;")));
    // A specialization that gives a virtual class.
    error_at(
        &class("C", "Box#(V) b = new;"),
        5,
        "new;",
        &[&abstract_construction("new", "V", "item = new", "§8.21")],
    );
    // The default specialization, used by the name of the class, gives an
    // interface class.
    error_at(
        &class("I", "Box b = new;"),
        5,
        "new;",
        &[&interface_construction("new", "I", "item = new", "§8.26.5")],
    );
    // Two specializations give an abstract class each: each is named.
    let two = format!("{classes}class Box #(type T=C);\n  T item = new;\nendclass\nmodule top; Box#(V) a = new; Box#(I) b = new; endmodule\n");
    let design = resolve(&two);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 2, "{}", design.render());
    for expected in [
        format!(
            "t.sv:5:12: error: {}",
            abstract_construction("new", "V", "item = new", "§8.21")
        ),
        format!(
            "t.sv:5:12: error: {}",
            interface_construction("new", "I", "item = new", "§8.26.5")
        ),
    ] {
        assert!(
            reported.iter().any(|line| line.starts_with(&expected)),
            "{reported:?}"
        );
    }
    // A specialization that gives a class that may be constructed does not
    // hide one that gives an abstract class.
    error_at(
        &class("C", "Box#(C) a = new; Box#(V) b = new;"),
        5,
        "new;",
        &[&abstract_construction("new", "V", "item = new", "§8.21")],
    );
    // Assigned in a method of the class.
    error_at(
        &format!("{classes}class Box #(type T=C);\n  T item;\n  function void f(); item = new; endfunction\nendclass\nmodule top; Box#(V) b = new; endmodule\n"),
        6,
        "new;",
        &[&abstract_construction("new", "V", "item = new", "§8.21")],
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&class("V", "initial $display(1);")));
}

/// The diagnostic of the typed constructor call `written`, in `text`, that
/// constructs an object of the abstract `class` (IEEE 1800 §8.21, §8.26.5,
/// §8.8).
fn typed_construction(written: &str, class: &str, text: &str, interface: bool) -> String {
    if interface {
        format!(
            "`{written}` constructs an object of the interface class `{class}`; an object of an interface class shall not be constructed (§8.26.5, §8.8) ({text})"
        )
    } else {
        format!(
            "`{written}` constructs an object of the virtual class `{class}`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({text})"
        )
    }
}

/// A generic class whose method reads `T::...`, and the module that uses
/// one specialization of it: `body` replaces the statement of the method,
/// at line 7.
fn through_type_parameter(default: &str, body: &str, top: &str) -> String {
    format!(
        "virtual class V; endclass\ninterface class I; endclass\nclass C; endclass\nclass Box #(type T={default});\n  T item;\n  function void make();\n    {body}\n  endfunction\nendclass\nmodule top; {top} endmodule\n"
    )
}

#[test]
fn a_typed_constructor_call_through_a_type_parameter_is_read_in_each_specialization() {
    // A typed constructor call `C::new` constructs an object of the class
    // its scope names (§8.8). Where the scope is a type parameter of a
    // generic class, the class is the one each specialization the design
    // uses gives the parameter (§8.25), so an abstract class is reported
    // where a specialization gives one (§8.21, §8.26.5) and nowhere else.
    // Before, the parameter was reported as no scope.
    let make = |default: &str, body: &str, top: &str| through_type_parameter(default, body, top);
    // A class that may be constructed, with and without an argument list.
    clean(&resolve(&make(
        "C",
        "item = T::new();",
        "Box#(C) b = new; initial b.make();",
    )));
    clean(&resolve(&make(
        "C",
        "item = T::new;",
        "Box#(C) b = new; initial b.make();",
    )));
    // The default specialization.
    clean(&resolve(&make(
        "C",
        "item = T::new();",
        "Box b = new; initial b.make();",
    )));
    // A specialization that gives a virtual class.
    error_at(
        &make(
            "C",
            "item = T::new();",
            "Box#(V) b = new; initial b.make();",
        ),
        7,
        "new()",
        &[&typed_construction("T::new", "V", "T::new", false)],
    );
    // The default specialization gives an interface class.
    error_at(
        &make("I", "item = T::new();", "Box b = new; initial b.make();"),
        7,
        "new()",
        &[&typed_construction("T::new", "I", "T::new", true)],
    );
    // Two specializations give an abstract class each: each is named.
    let two = make(
        "C",
        "item = T::new();",
        "Box#(V) a = new; Box#(I) b = new; initial begin a.make(); b.make(); end",
    );
    let design = resolve(&two);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 2, "{}", design.render());
    let column = two.lines().nth(6).unwrap().find("new").unwrap() + 1;
    for expected in [
        format!(
            "t.sv:7:{column}: error: {}",
            typed_construction("T::new", "V", "T::new", false)
        ),
        format!(
            "t.sv:7:{column}: error: {}",
            typed_construction("T::new", "I", "T::new", true)
        ),
    ] {
        assert!(
            reported.iter().any(|line| line.starts_with(&expected)),
            "{reported:?}"
        );
    }
    // A specialization that gives a class that may be constructed does not
    // hide one that gives an abstract class.
    error_at(
        &make(
            "C",
            "item = T::new();",
            "Box#(C) a = new; Box#(V) b = new; initial begin a.make(); b.make(); end",
        ),
        7,
        "new()",
        &[&typed_construction("T::new", "V", "T::new", false)],
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&make(
        "V",
        "item = T::new();",
        "initial $display(1);",
    )));
    // In the initializer of a property of the class.
    error_at(
        "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C);\n  T item = T::new;\n  function void make(); endfunction\nendclass\nmodule top; Box#(V) b = new; endmodule\n",
        4,
        "new;",
        &[&typed_construction("T::new", "V", "T::new", false)],
    );
    // The name of the call is the path, written without white space.
    error_at(
        &make("V", "item = T::new ();", "Box b = new; initial b.make();"),
        7,
        "new ()",
        &[&typed_construction("T::new", "V", "T::new", false)],
    );
    // Through a typedef of the abstract class.
    error_at(
        "virtual class V; endclass\ntypedef V W;\nclass Box #(type T = W);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box b = new; endmodule\n",
        4,
        "new()",
        &[&typed_construction("T::new", "V", "T::new", false)],
    );
    // A constructor declared `local` or `protected` in the class the
    // parameter gives is called under §8.18: written outside that class,
    // it is reported at the `new`.
    for (qualifier, readers) in [
        ("local", "in that class alone"),
        ("protected", "in that class and in a class derived from it"),
    ] {
        error_at(
            &format!(
                "class C; {qualifier} function new(); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n"
            ),
            3,
            "new()",
            &[&format!(
                "`new` is `{qualifier}` in the class `C`, so it is read {readers}, and this name is written in the class `Box` (T::new)"
            )],
        );
    }
    // A type that is no class is reported at the parameter.
    error_at(
        "class Box #(type T = int);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
        2,
        "T::new",
        &["`T` is `int`, which is not a scope; `::` needs a package, a type or a class (T::new)"],
    );
    // A named argument the constructor does not declare.
    error_at(
        "class C; function new(int y); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(.zzz(2)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
        3,
        "zzz",
        &["argument `zzz` is not declared by `new`"],
    );
}

#[test]
fn a_member_is_reached_after_a_type_parameter_in_each_specialization() {
    // After the name of a class, `::` reaches a class parameter, a typedef,
    // a nested class and a static member; a member that is not static is
    // reported outside the class (§8.10), and one that is `local` too
    // (§8.18). Where the name is a type parameter of a generic class, the
    // class is the one each specialization used gives the parameter
    // (§8.25.1), so a member is read in each and one a class lacks is
    // reported naming that class. Before, the parameter was reported as no
    // scope.
    let classes = concat!(
        "class Base; static int s = 1; endclass\n",
        "class C extends Base;\n",
        "  parameter P = 3; static int S = 1; local static int l = 1;\n",
        "  typedef int TD; class N; static int q = 2; endclass\n",
        "  static function int f(int y); return y; endfunction\n",
        "  int x; function int g(); return 5; endfunction\n",
        "endclass\n",
        "class D; endclass\n",
    );
    let make = |prefix: &str, body: &str, top: &str| {
        format!(
            "{classes}{prefix}class Box #(type T = C);\n  function void make();\n    {body}\n  endfunction\nendclass\nmodule top; {top} endmodule\n"
        )
    };
    let plain = |body: &str, top: &str| make("", body, top);
    let used = "Box#(C) b = new; initial b.make();";
    // A class parameter, a static property, a static method, a nested
    // class and its static property, a typedef used as a type, and a static
    // member inherited from a base class.
    clean(&resolve(&plain(
        "T::TD d; int a; a = T::P; a = T::S; a = T::f(1); a = T::N::q; a = T::s; d = 1;",
        used,
    )));
    // The default specialization, a typedef of the class and an enum, whose
    // names are read after `::` as the type's are (§6.19).
    clean(&resolve(&plain(
        "int a; a = T::P;",
        "Box b = new; initial b.make();",
    )));
    clean(&resolve(&make(
        "typedef C CD;\n",
        "int a; a = T::S;",
        "Box#(CD) b = new; initial b.make();",
    )));
    clean(&resolve(&make(
        "typedef enum { RED, BLUE } E;\n",
        "int a; a = T::RED;",
        "Box#(E) b = new; initial b.make();",
    )));
    // A parameterized class given as a specialization and as the default:
    // what the parameter gives is the specialization, so its name needs
    // none (§8.25.1).
    for (given, top) in [
        ("PC", "Box#(PC#(2)) b = new; initial b.make();"),
        ("PC", "Box b = new; initial b.make();"),
    ] {
        clean(&resolve(&format!(
            "class PC #(int P = 1); static int s; endclass\nclass Box #(type T = {given});\n  function void make(); int a; a = T::P; a = T::s; endfunction\nendclass\nmodule top; {top} endmodule\n"
        )));
    }
    // A property and a method that are not static are read through an
    // object, not after `::` outside the class (§8.10).
    error_at(
        &plain("int a; a = T::x;", used),
        11,
        "x;",
        &["`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (T::x)"],
    );
    error_at(
        &plain("int a; a = T::g();", used),
        11,
        "g()",
        &["`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (T::g)"],
    );
    // A member the class does not declare.
    error_at(
        &plain("int a; a = T::zzz;", used),
        11,
        "zzz",
        &["`zzz` is not declared in class `C` (T::zzz)"],
    );
    // A static member declared `local` is not read outside the class (§8.18).
    error_at(
        &plain("int a; a = T::l;", used),
        11,
        "l;",
        &["`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (T::l)"],
    );
    // A named argument the static method does not declare.
    error_at(
        &plain("int a; a = T::f(.zzz(1));", used),
        11,
        "zzz",
        &["argument `zzz` is not declared by `f`"],
    );
    // Two specializations: the member is read in each, and the class that
    // lacks it is named.
    let two = plain(
        "int a; a = T::P;",
        "Box#(C) a = new; Box#(D) b = new; initial begin a.make(); b.make(); end",
    );
    let design = resolve(&two);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 1, "{}", design.render());
    assert!(
        reported[0].contains("`P` is not declared in class `D` (T::P)"),
        "{reported:?}"
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&plain(
        "int a; a = T::zzz;",
        "initial $display(1);",
    )));
}

#[test]
fn a_type_parameter_of_a_module_qualifies_the_names_after_it_in_each_instance() {
    // The body of a module with a type parameter is elaborated in each of
    // its instantiations, with the arguments its own instantiation gives
    // (§6.20.3): what `T::` reaches is read in each instance the name is
    // read in, as a member of the body is.
    clean(&resolve(concat!(
        "class C; parameter P = 3; endclass\n",
        "module m #(type T = C); int a; initial a = T::P; endmodule\n",
        "module top; m#(C) u(); endmodule\n",
    )));
    // The specialization written at the instantiation.
    clean(&resolve(concat!(
        "class C #(int P = 1); endclass\n",
        "module m #(type T = C#(1)); int a; initial a = T::P; endmodule\n",
        "module top; m#(C#(2)) u(); endmodule\n",
    )));
    // A member the class given in one instance lacks is reported there.
    error_at(
        concat!(
            "class C; endclass\n",
            "module m #(type T = C); int a; initial a = T::P; endmodule\n",
            "module top; m#(C) u(); endmodule\n",
        ),
        2,
        "P;",
        &["`P` is not declared in class `C` (T::P)"],
    );
    // A typed constructor call in each instance: the instance that gives
    // an abstract class is reported, and the one that does not is read.
    error_at(
        concat!(
            "virtual class V; endclass\nclass C; endclass\n",
            "module m #(type T = C); T item; initial item = T::new(); endmodule\n",
            "module top; m#(C) a(); m#(V) b(); endmodule\n",
        ),
        3,
        "new()",
        &[&typed_construction("T::new", "V", "T::new", false)],
    );
    // A typedef of a built-in type is no scope, as before.
    error_at(
        "module top; typedef int T; int a; initial a = T::new(); endmodule\n",
        1,
        "T::new",
        &["`T` is a type; `::` needs a package, a type or a class (T::new)"],
    );
}

#[test]
fn a_deferred_scope_updates_the_path_in_its_own_file() {
    let qualified = concat!(
        "class C; static int P; endclass\n",
        "module m #(type T = C); int value; initial value = T::P; endmodule\n",
        "module top; m#(C) u(); endmodule\n",
    );
    let prefix = "module other; int x, value; initial value = ";
    let offset = qualified.find("T::P").unwrap();
    let bare = format!(
        "{prefix}{}x; endmodule\n",
        " ".repeat(offset - prefix.len())
    );
    let design = Design::resolve(vec![
        SourceFile::systemverilog("a.sv", &bare),
        SourceFile::systemverilog("b.sv", qualified),
    ]);
    clean(&design);
    let x = reference(&design, "x");
    let qualified = reference(&design, "T::P");
    assert_eq!(x.node.text_range().start, qualified.node.text_range().start);
    assert_eq!(design.file_name(x.file), "a.sv");
    assert_eq!(design.file_name(qualified.file), "b.sv");
    assert_eq!(
        x.target,
        Some(Target::Symbol(
            design.lookup(body(&design, "other"), "x").unwrap()
        ))
    );
    assert_eq!(
        qualified.target,
        Some(Target::Symbol(
            design.lookup(body(&design, "C"), "P").unwrap()
        ))
    );
}

#[test]
fn a_deferred_scope_carries_class_arguments_through_a_static_property() {
    let program = concat!(
        "class A; int a; endclass\n",
        "class B; int b; endclass\n",
        "class C #(type U = A); static U obj; endclass\n",
        "class Box #(type T = C#(B));\n",
        "  function int read(); return T::obj.b; endfunction\n",
        "endclass\n",
        "module top; Box#(C#(B)) box = new; initial $display(box.read()); endmodule\n",
    );
    let design = resolve(program);
    clean(&design);
    let b = design.lookup(body(&design, "B"), "b").unwrap();
    assert_eq!(target(&design, "T::obj.b"), Target::Member(b));

    let design = resolve(&program.replace("T::obj.b", "T::obj.a"));
    one_error(&design, &["has no member `a`", "(T::obj.a)"]);
    assert_eq!(reference(&design, "T::obj.a").target, None);
}

#[test]
fn a_deferred_scope_rejects_an_array_of_class_handles() {
    let program = concat!(
        "class C; endclass\n",
        "typedef C A[2];\n",
        "class Box #(type T = C);\n",
        "  function void make(); C x; x = T::new(); endfunction\n",
        "endclass\n",
        "module top; Box#(A) box = new; initial box.make(); endmodule\n",
    );
    error_at(
        program,
        4,
        "T::new",
        &["`T` is an array type, which is not a scope"],
    );
    assert_eq!(reference(&resolve(program), "T::new").target, None);
}

#[test]
fn a_deferred_scope_keeps_the_targets_of_module_instances_in_order() {
    let classes = "class C; static int P; endclass\nclass D; static int P; endclass\n";
    let module = "module m #(type T = C); int value; initial value = T::P; endmodule\n";
    for (first, second) in [("D", "C"), ("C", "C")] {
        let design = resolve(&format!(
            "{classes}{module}module top; m#({first}) u(); m#({second}) v(); endmodule"
        ));
        clean(&design);
        let class_target = |class| {
            Some(Target::Symbol(
                design.lookup(body(&design, class), "P").unwrap(),
            ))
        };
        let qualified = reference(&design, "T::P");
        assert_eq!(qualified.target, class_target(first));
        assert_eq!(qualified.instance, None);
        if first == second {
            assert!(qualified.sites.is_empty());
        } else {
            assert_eq!(
                qualified.sites,
                [
                    Site {
                        instance: instance_at(&design, "top.u"),
                        target: class_target(first),
                        descended: None,
                    },
                    Site {
                        instance: instance_at(&design, "top.v"),
                        target: class_target(second),
                        descended: None,
                    },
                ]
            );
        }
    }

    let design = resolve(&format!(
        "{classes}class Missing; endclass\n{module}module top; m#(Missing) u(); m#(D) v(); endmodule"
    ));
    one_error(&design, &["`P` is not declared in class `Missing`"]);
    let qualified = reference(&design, "T::P");
    assert_eq!(qualified.target, None);
    assert_eq!(qualified.sites.len(), 2);
    assert_eq!(qualified.sites[0].instance, instance_at(&design, "top.u"));
    assert_eq!(qualified.sites[0].target, None);
    assert_eq!(qualified.sites[1].instance, instance_at(&design, "top.v"));
    assert_eq!(
        qualified.sites[1].target,
        Some(Target::Symbol(
            design.lookup(body(&design, "D"), "P").unwrap()
        ))
    );
}

#[test]
fn a_deferred_scope_uses_the_first_successful_class_specialization() {
    let design = resolve(concat!(
        "class C; endclass\n",
        "class D; static int P; endclass\n",
        "class Box #(type T = C); function int read(); return T::P; endfunction endclass\n",
        "module top; Box#(C) c = new; Box#(D) d = new; endmodule\n",
    ));
    one_error(&design, &["`P` is not declared in class `C`"]);
    let qualified = reference(&design, "T::P");
    assert_eq!(
        qualified.target,
        Some(Target::Symbol(
            design.lookup(body(&design, "D"), "P").unwrap()
        ))
    );
    assert!(qualified.sites.is_empty());
}

#[test]
fn a_member_selected_through_a_type_parameter_is_checked_against_the_specialization() {
    let program = |given: &str| {
        resolve(&format!(
            "class B #(int N=0);\n\
             protected function new(); endfunction\n\
             int field;\n\
             endclass\n\
             class D #(type T=B#(2)) extends B#(1);\n\
             function B#(2) make(); return T::new(); endfunction\n\
             function int get(); return T::field; endfunction\n\
             endclass\n\
             module top; D#({given}) d; endmodule\n"
        ))
    };
    let messages = rendered(&program("B#(2)"));
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages[0].contains("`new` is `protected` in the class `B`"));
    assert!(messages[1].contains("the implicit object belongs to a different specialization"));
    clean(&program("B#(1)"));
}

#[test]
fn a_package_type_parameter_qualifies_a_path() {
    let program = |member: &str| {
        resolve(&format!(
            "class C; static int P; endclass\n\
             package p; parameter type T=C;\n\
             function int f(); return T::{member}; endfunction\n\
             endpackage\n\
             module top; initial $display(p::f()); endmodule\n"
        ))
    };
    let design = program("P");
    clean(&design);
    assert_eq!(
        target(&design, "T::P"),
        Target::Symbol(design.lookup(body(&design, "C"), "P").unwrap())
    );
    one_error(
        &program("missing"),
        &["`missing` is not declared in class `C`"],
    );
}

#[test]
fn a_type_read_through_a_type_parameter_is_given_to_an_instance_in_each_instantiation() {
    // A type parameter of an element may be given a type named through a
    // type parameter of the element that instantiates it, `child #(.U(T::TD))`
    // in `m #(type T)` (IEEE 1800 §6.20.3): `U` is the type `TD` names in the
    // class each instantiation of `m` gives `T`, so a member of a value of
    // that type is read in each instance of `child` with the arguments its
    // own instantiation gives (§23.3.2.1), as a type written through a
    // typedef is. By name as by position, in the default of `m` and within
    // a generate block of it. Before, the override was reported as
    // unsupported.
    let member = |design: &Design, typedef: &str, name: &str| {
        let item = design.symbols_of(design.unit())[typedef];
        let fields = design.symbol(item).members.unwrap();
        Target::Member(design.symbols_of(fields)[name])
    };
    let program = |body: &str, instantiations: &str, read: &str| {
        format!(
            "typedef struct packed {{int a; int b;}} s_t;\n\
             typedef struct packed {{int c; int d;}} t_t;\n\
             class C; typedef s_t TD; endclass\n\
             class D; typedef t_t TD; endclass\n\
             module child #(type U = int); U v; endmodule\n\
             module m #(type T = C); {body} endmodule\n\
             module top; {instantiations} int y = {read}; endmodule\n"
        )
    };
    let named = "child #(.U(T::TD)) u();";
    for (body, instantiations, read, typedef, name) in [
        (named, "m a();", "a.u.v.a", "s_t", "a"),
        (named, "m a();", "a.u.v.b", "s_t", "b"),
        (named, "m #(D) b();", "b.u.v.c", "t_t", "c"),
        (named, "m #(D) b(); m a();", "a.u.v.a", "s_t", "a"),
        (named, "m #(D) b(); m a();", "b.u.v.d", "t_t", "d"),
        ("child #(T::TD) u();", "m #(D) b();", "b.u.v.c", "t_t", "c"),
        (
            "if (1) begin : g child #(.U(T::TD)) u(); end",
            "m a();",
            "a.g.u.v.b",
            "s_t",
            "b",
        ),
    ] {
        let design = resolve(&program(body, instantiations, read));
        clean(&design);
        assert_eq!(
            target(&design, read),
            member(&design, typedef, name),
            "{instantiations} {read}"
        );
    }
    for (instantiations, read, lacking) in [
        ("m a();", "a.u.v.c", "c"),
        ("m #(D) b(); m a();", "b.u.v.a", "a"),
    ] {
        let program = program(named, instantiations, read);
        member_reported(
            &program,
            7,
            read,
            lacking,
            format!("`v` is a variable and has no member `{lacking}` ({read})"),
        );
    }
}

#[test]
fn a_value_read_through_a_type_parameter_is_not_a_type_actual() {
    // An override gives a type parameter a type (IEEE 1800 §6.20.3): a static
    // variable or a class parameter named through a type parameter of the
    // instantiating element is refused, naming the path and what its last
    // name is, as the name through its class is; a member the class lacks is
    // reported in the instantiations whose class lacks it, and a type that
    // is no scope at the parameter. Each is reported once, however many
    // instantiations read it.
    let program = |class: &str, member: &str, given: &str| {
        format!(
            "class C; {class} endclass\n\
             module child #(type U = int); endmodule\n\
             module m #(type T = C); child #(.U(T::{member})) u(); endmodule\n\
             module top; {given} endmodule\n"
        )
    };
    let members = "static int P; parameter Q = 1;";
    for (member, what) in [("P", "a variable"), ("Q", "a parameter")] {
        one_error_at(
            &program(members, member, "m a(), a2();"),
            3,
            &format!("{member}))"),
            &[format!("`T::{member}` is {what}, not a type")],
        );
    }
    error_at(
        &program(members, "TD", "m #(C) a(), a2();"),
        3,
        "TD",
        &["`TD` is not declared in class `C` (T::TD)"],
    );
    one_error(
        &resolve(concat!(
            "module child #(type U = int); endmodule\n",
            "module m #(type T = int); child #(.U(T::TD)) u(); endmodule\n",
            "module top; m a(); endmodule\n",
        )),
        &["`T` is `int`, which is not a scope; `::` needs a package, a type or a class (T::TD)"],
    );
}

#[test]
fn a_type_read_through_a_type_parameter_is_reported_where_no_instantiation_gives_it() {
    // A class parameter assignment and a type parameter default are not read
    // in an instantiation that gives the parameter its type: a type named
    // through a type parameter there is reported as unsupported.
    one_error(
        &resolve(concat!(
            "class R; endclass\n",
            "class C; typedef R TD; endclass\n",
            "class Box #(type U = R); endclass\n",
            "class D #(type T = C); Box #(T::TD) b; endclass\n",
            "module top; initial $display(1); endmodule\n",
        )),
        &["a type read through a type parameter is not supported yet (T::TD)"],
    );
    one_error(
        &resolve(concat!(
            "class R; endclass\n",
            "class C; typedef R TD; endclass\n",
            "class D #(type T = C, type V = T::TD); V v; endclass\n",
            "module top; D d = new; endmodule\n",
        )),
        &["a type read through a type parameter is not supported yet (T::TD)"],
    );
}

#[test]
fn a_class_named_through_a_type_parameter_is_given_to_an_instance_in_each_instantiation() {
    // The type named through the type parameter may be a class (IEEE 1800
    // §6.20.3): a handle of the type given through it has the members of
    // that class, in each instantiation of the element it is given to, and
    // lacks the others.
    let design = resolve(concat!(
        "class R; static int P; endclass\n",
        "class S; static int Q; endclass\n",
        "class C; typedef R TD; endclass\n",
        "class D; typedef S TD; endclass\n",
        "module child #(type U = R); U h; endmodule\n",
        "module m #(type T = C); child #(.U(T::TD)) u(); endmodule\n",
        "module top; m a(); m #(D) b(); int y; initial y = a.u.h.P + b.u.h.Q; endmodule\n",
    ));
    clean(&design);
    let property =
        |class: &str, name: &str| Target::Member(design.symbols_of(body(&design, class))[name]);
    assert_eq!(target(&design, "a.u.h.P"), property("R", "P"));
    assert_eq!(target(&design, "b.u.h.Q"), property("S", "Q"));
    one_error(
        &resolve(concat!(
            "class R; static int P; endclass\n",
            "class S; static int Q; endclass\n",
            "class C; typedef R TD; endclass\n",
            "class D; typedef S TD; endclass\n",
            "module child #(type U = R); U h; endmodule\n",
            "module m #(type T = C); child #(.U(T::TD)) u(); endmodule\n",
            "module top; m #(D) b(); int y; initial y = b.u.h.P; endmodule\n",
        )),
        &["`h` is a variable and has no member `P` (b.u.h.P)"],
    );
}

#[test]
fn a_nested_type_actual_checks_the_class_given_to_the_child() {
    one_error_at(
        &nested_type_actual::program("Ty", "Value"),
        5,
        "P))",
        &["`U::P` is a variable, not a type".to_owned()],
    );
    clean(&resolve(&nested_type_actual::program("Value", "Ty")));
}

#[test]
fn a_nested_value_reference_reads_the_class_given_to_the_child() {
    let design = resolve(concat!(
        "class Empty; endclass\n",
        "class N; static int P; endclass\n",
        "class C; typedef N TD; endclass\n",
        "module child #(type U = Empty); int x; initial x = U::P; endmodule\n",
        "module m #(type T = C); child #(.U(T::TD)) u(); endmodule\n",
        "module top; m a(); endmodule\n",
    ));
    clean(&design);
    assert_eq!(
        target(&design, "U::P"),
        Target::Symbol(design.symbols_of(body(&design, "N"))["P"])
    );
}

#[test]
fn a_type_named_through_a_type_parameter_given_through_one_is_read_in_each_instantiation() {
    // A type named through a type parameter that is itself given through a
    // type parameter, `U::TD2` in `child` where `U` is given as `T::TD`
    // (IEEE 1800 §6.20.3): each is read in the instantiation of the element
    // that writes it, the inner one in the type the outer one gives there.
    let member = |design: &Design, typedef: &str, name: &str| {
        let item = design.symbols_of(design.unit())[typedef];
        let fields = design.symbol(item).members.unwrap();
        Target::Member(design.symbols_of(fields)[name])
    };
    let design = resolve(concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "typedef struct packed {int c; int d;} t_t;\n",
        "class N; typedef s_t TD2; endclass\n",
        "class M; typedef t_t TD2; endclass\n",
        "class C; typedef N TD; endclass\n",
        "class D; typedef M TD; endclass\n",
        "module grandchild #(type V = s_t); V w; endmodule\n",
        "module child #(type U = N); grandchild #(.V(U::TD2)) g(); endmodule\n",
        "module m #(type T = C); child #(.U(T::TD)) u(); endmodule\n",
        "module top; m a(); m #(D) b(); int y; initial y = a.u.g.w.a + b.u.g.w.c; endmodule\n",
    ));
    clean(&design);
    assert_eq!(target(&design, "a.u.g.w.a"), member(&design, "s_t", "a"));
    assert_eq!(target(&design, "b.u.g.w.c"), member(&design, "t_t", "c"));
}

#[test]
fn a_member_after_a_call_held_at_a_type_parameter_is_read() {
    let program = |member: &str| {
        resolve(&format!(
            "class R; int good; endclass\n\
             class C; static function R make(); return null; endfunction endclass\n\
             module m #(type T=C); function int f(); return T::make().{member}; endfunction endmodule\n\
             module top; m a(); m b(); endmodule\n"
        ))
    };
    let design = program("good");
    clean(&design);
    reference(&design, "good");
    one_error(&program("missing"), &["has no member `missing`"]);
}

#[test]
fn a_named_argument_held_at_a_type_parameter_is_one_reference() {
    let design = resolve(concat!(
        "class C; static function int f(int y); return y; endfunction endclass\n",
        "class D; static function int f(int y); return y; endfunction endclass\n",
        "module m #(type T=C); initial $display(T::f(.y(1))); endmodule\n",
        "module top; m#(C) u(); m#(D) v(); endmodule\n",
    ));
    clean(&design);
    let formals: Vec<_> = design
        .references()
        .iter()
        .filter(|reference| reference.node.text() == "y" && !reference.sites.is_empty())
        .collect();
    assert_eq!(formals.len(), 1, "{formals:?}");
    assert_eq!(formals[0].sites.len(), 2);
    assert_ne!(formals[0].sites[0].target, formals[0].sites[1].target);
}

#[test]
fn a_named_argument_held_at_a_type_parameter_never_binds_to_a_local() {
    let source = concat!(
        "class C; static function int f(int y); return 1; endfunction endclass\n",
        "class D; static function int f(int q); int y; return q; endfunction endclass\n",
        "module m #(type T=C); initial $display(T::f(.y(1))); endmodule\n",
    );
    for (first, second) in [("C", "D"), ("D", "C"), ("D", "D")] {
        let design = resolve(&format!(
            "{source}module top; m#({first}) u(); m#({second}) v(); endmodule"
        ));
        one_error(&design, &["argument `y` is not declared by `f`"]);
        let method = design.symbols_of(body(&design, "C"))["f"];
        let formals = design.symbol(method).members.unwrap();
        let formal = Some(Target::Symbol(design.symbols_of(formals)["y"]));
        let expected = |class| if class == "C" { formal } else { None };
        let arguments: Vec<_> = design
            .references()
            .iter()
            .filter(|reference| reference.node.text() == "y")
            .collect();
        assert_eq!(arguments.len(), 1, "{arguments:?}");
        let argument = arguments[0];
        assert_eq!(argument.target, expected(first));
        if first == second {
            assert!(argument.sites.is_empty());
        } else {
            assert_eq!(
                argument.sites,
                [
                    Site {
                        instance: instance_at(&design, "top.u"),
                        target: expected(first),
                        descended: None,
                    },
                    Site {
                        instance: instance_at(&design, "top.v"),
                        target: expected(second),
                        descended: None,
                    },
                ]
            );
        }
    }
}

#[test]
fn a_type_parameter_is_reached_after_a_specialization_of_its_class() {
    // A type parameter reached after the name of its class, `Box#(C)::T`,
    // is the type the specialization written gives it (IEEE 1800 §8.25,
    // §8.25.1), whichever specialization the design uses: `Box#(C)::T::new`
    // constructs an object of `C` (§8.8), which shall not be abstract
    // (§8.21, §8.26.5) and whose constructor is called under §8.18. Before,
    // the parameter was reported as no scope.
    let make = |body: &str, top: &str| through_type_parameter("C", body, top);
    clean(&resolve(&make(
        "item = Box#(C)::T::new();",
        "Box#(V) b = new; initial b.make();",
    )));
    clean(&resolve(&make(
        "item = Box#(C)::T::new;",
        "Box#(V) b = new; initial b.make();",
    )));
    error_at(
        &make(
            "item = Box#(V)::T::new();",
            "Box#(C) b = new; initial b.make();",
        ),
        7,
        "new()",
        &[&typed_construction(
            "Box#(V)::T::new",
            "V",
            "Box#(V)::T::new",
            false,
        )],
    );
    // `Box#()` is the default specialization.
    error_at(
        &through_type_parameter(
            "V",
            "item = Box#()::T::new();",
            "Box#(C) b = new; initial b.make();",
        ),
        7,
        "new()",
        &[&typed_construction(
            "Box#()::T::new",
            "V",
            "Box#()::T::new",
            false,
        )],
    );
    // Outside the class.
    let outside = |given: &str| {
        format!(
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\nmodule top; Box#(V) b = new; V v; initial v = Box#({given})::T::new(); endmodule\n"
        )
    };
    clean(&resolve(&outside("C")));
    error_at(
        &outside("V"),
        4,
        "new()",
        &[&typed_construction(
            "Box#(V)::T::new",
            "V",
            "Box#(V)::T::new",
            false,
        )],
    );
    // A type written through the specialization is the class it gives, and a
    // member of a value so declared is read in it.
    let declared = |member: &str| {
        format!(
            "class C; int x; endclass\nclass D; int y; endclass\nclass Box #(type T = C);\n  function void f(); Box#(D)::T v; v.{member} = 1; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.f(); endmodule\n"
        )
    };
    clean(&resolve(&declared("y")));
    one_error(&resolve(&declared("x")), &["has no member `x`", "(v.x)"]);
    // A constructor declared `local` or `protected` in the class the
    // specialization gives is called under §8.18: written outside that
    // class, it is reported at the `new`.
    for (qualifier, readers) in [
        ("local", "in that class alone"),
        ("protected", "in that class and in a class derived from it"),
    ] {
        error_at(
            &format!(
                "class C; {qualifier} function new(); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = Box#(C)::T::new(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n"
            ),
            3,
            "new()",
            &[&format!(
                "`new` is `{qualifier}` in the class `C`, so it is read {readers}, and this name is written in the class `Box` (Box#(C)::T::new)"
            )],
        );
    }
    // A named argument the constructor does not declare.
    error_at(
        "class C; function new(int y); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = Box#(C)::T::new(.zzz(2)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
        3,
        "zzz",
        &["argument `zzz` is not declared by `new`"],
    );
    // A class parameter, a static property and a static method are reached
    // in the class the specialization gives, not in another the design uses.
    let members = |body: &str| {
        format!(
            "class C; parameter P = 3; static int S = 1; local static int l = 2;\n  static function int f(int y); return y; endfunction\n  function int g(); return 5; endfunction\nendclass\nclass D; endclass\nclass Box #(type T = C);\n  function void make();\n    {body}\n  endfunction\nendclass\nmodule top; Box#(D) b = new; initial b.make(); endmodule\n"
        )
    };
    let design = resolve(&members(
        "int a; a = Box#(C)::T::P; a = Box#(C)::T::S; a = Box#(C)::T::f(1);",
    ));
    clean(&design);
    let c = design.symbols_of(body(&design, "C"));
    assert_eq!(target(&design, "Box#(C)::T::P"), Target::Symbol(c["P"]));
    assert_eq!(target(&design, "Box#(C)::T::S"), Target::Symbol(c["S"]));
    // A member the class the specialization gives lacks, and one no class
    // declares.
    error_at(
        &members("int a; a = Box#(D)::T::P;"),
        8,
        "P;",
        &["`P` is not declared in class `D` (Box#(D)::T::P)"],
    );
    error_at(
        &members("int a; a = Box#(C)::T::zzz;"),
        8,
        "zzz;",
        &["`zzz` is not declared in class `C` (Box#(C)::T::zzz)"],
    );
    // A method that is not static, a member declared `local` and a named
    // argument the static method does not declare (§8.10, §8.18).
    error_at(
        &members("int a; a = Box#(C)::T::g();"),
        8,
        "g()",
        &["`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (Box#(C)::T::g)"],
    );
    error_at(
        &members("int a; a = Box#(C)::T::l;"),
        8,
        "l;",
        &["`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (Box#(C)::T::l)"],
    );
    error_at(
        &members("int a; a = Box#(C)::T::f(.zzz(1));"),
        8,
        "zzz",
        &["argument `zzz` is not declared by `f`"],
    );
}

#[test]
fn a_type_parameter_reached_after_the_receiver_class_is_read_in_each_specialization() {
    // Inside the class, a bare qualifier naming the receiver class denotes
    // the current specialization (IEEE 1800 §8.25.1): which class `Box::T`
    // is depends on the specialization, so the names after it are read in
    // each specialization the design uses, as they are after `T` alone
    // (§8.25).
    let make = |body: &str, top: &str| through_type_parameter("C", body, top);
    clean(&resolve(&make(
        "item = Box::T::new();",
        "Box#(C) b = new; initial b.make();",
    )));
    clean(&resolve(&make(
        "item = Box::T::new;",
        "Box b = new; initial b.make();",
    )));
    error_at(
        &make(
            "item = Box::T::new();",
            "Box#(V) b = new; initial b.make();",
        ),
        7,
        "new()",
        &[&typed_construction(
            "Box::T::new",
            "V",
            "Box::T::new",
            false,
        )],
    );
    // The default specialization gives an abstract class.
    error_at(
        &through_type_parameter(
            "V",
            "item = Box::T::new();",
            "Box b = new; initial b.make();",
        ),
        7,
        "new()",
        &[&typed_construction(
            "Box::T::new",
            "V",
            "Box::T::new",
            false,
        )],
    );
    // Two specializations give an abstract class each: each is named.
    let two = make(
        "item = Box::T::new();",
        "Box#(V) a = new; Box#(I) b = new; initial begin a.make(); b.make(); end",
    );
    let design = resolve(&two);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 2, "{}", design.render());
    let column = two.lines().nth(6).unwrap().find("new").unwrap() + 1;
    for expected in [
        format!(
            "t.sv:7:{column}: error: {}",
            typed_construction("Box::T::new", "V", "Box::T::new", false)
        ),
        format!(
            "t.sv:7:{column}: error: {}",
            typed_construction("Box::T::new", "I", "Box::T::new", true)
        ),
    ] {
        assert!(
            reported.iter().any(|line| line.starts_with(&expected)),
            "{reported:?}"
        );
    }
    // A specialization that gives a class that may be constructed does not
    // hide one that gives an abstract class.
    error_at(
        &make(
            "item = Box::T::new();",
            "Box#(C) a = new; Box#(V) b = new; initial begin a.make(); b.make(); end",
        ),
        7,
        "new()",
        &[&typed_construction(
            "Box::T::new",
            "V",
            "Box::T::new",
            false,
        )],
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&make(
        "item = Box::T::zzz();",
        "initial $display(1);",
    )));
    // In the initializer of a property of the class.
    error_at(
        "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C);\n  T item = Box::T::new;\n  function void make(); endfunction\nendclass\nmodule top; Box#(V) b = new; endmodule\n",
        4,
        "new;",
        &[&typed_construction("Box::T::new", "V", "Box::T::new", false)],
    );
    // The name of the call is the path, written without white space.
    error_at(
        &make(
            "item = Box::T::new ();",
            "Box#(V) b = new; initial b.make();",
        ),
        7,
        "new ()",
        &[&typed_construction(
            "Box::T::new",
            "V",
            "Box::T::new",
            false,
        )],
    );
    // A member the class of one specialization lacks is reported naming
    // that class, and the reference keeps the first successful target.
    let program = |uses: &str| {
        format!(
            "class C; endclass\nclass D; static int P; endclass\nclass Box #(type T = C);\n  function int read(); return Box::T::P; endfunction endclass\nmodule top; {uses} endmodule\n"
        )
    };
    let design = resolve(&program("Box#(C) c = new; Box#(D) d = new;"));
    one_error(&design, &["`P` is not declared in class `C` (Box::T::P)"]);
    assert_eq!(
        reference(&design, "Box::T::P").target,
        Some(Target::Symbol(design.symbols_of(body(&design, "D"))["P"]))
    );
    clean(&resolve(&program("Box#(D) d = new;")));
    error_at(
        &program("Box#(C) c = new;"),
        4,
        "P;",
        &["`P` is not declared in class `C` (Box::T::P)"],
    );
    // A named argument of a static method, and a member after a call.
    error_at(
        "class C; static function int f(int y); return y; endfunction endclass\nclass Box #(type T = C);\n  function void make(); int a; a = Box::T::f(.zzz(1)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
        3,
        "zzz",
        &["argument `zzz` is not declared by `f`"],
    );
    let call = |member: &str| {
        resolve(&format!(
            "class C; int x; static function C make(); return null; endfunction endclass\nclass Box #(type T = C);\n  function void make(); $display(Box::T::make().{member}); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n"
        ))
    };
    clean(&call("x"));
    one_error(
        &call("zzz"),
        &["has no member `zzz`", "(Box::T::make().zzz)"],
    );
    // A type written through the parameter is the class each specialization
    // gives, so a member of a value so declared is read in it.
    let declared = |given: &str| {
        format!(
            "class C; int x; endclass\nclass D; int y; endclass\nclass Box #(type T = C);\n  function void f(); Box::T v; v.x = 1; endfunction\nendclass\nmodule top; Box#({given}) b = new; initial b.f(); endmodule\n"
        )
    };
    let design = resolve(&declared("C"));
    clean(&design);
    assert_eq!(
        target(&design, "v.x"),
        Target::Member(design.symbols_of(body(&design, "C"))["x"])
    );
    one_error(
        &resolve(&declared("D")),
        &["has no member `x` where `T` is `D`", "(v.x)"],
    );
    // A class nested in the receiver class reads the parameter in each
    // specialization of the class that declares it.
    let nested = |given: &str| {
        format!(
            "class C; static int S; endclass\nclass D; endclass\nclass Box #(type T = C);\n  class N; function void f(); int a; a = Box::T::S; endfunction endclass\nendclass\nmodule top; Box#({given})::N n = new; initial n.f(); endmodule\n"
        )
    };
    clean(&resolve(&nested("C")));
    error_at(
        &nested("D"),
        4,
        "S;",
        &["`S` is not declared in class `D` (Box::T::S)"],
    );
}

#[test]
fn a_type_parameter_is_reached_after_a_scope_naming_a_package_a_typedef_or_a_derived_class() {
    // The name before the parameter is read as any scope qualifier is:
    // through a package, whose type parameter cannot be overridden (§6.20.1);
    // through a typedef, which names a specialization (§8.25.1); through a
    // class derived from the class that declares the parameter, which
    // inherits it; and through the class that declares a nested class.
    let package = |default: &str, body: &str| {
        format!(
            "virtual class V; endclass\nclass C; static int P; endclass\npackage p; parameter type T = {default}; endpackage\nmodule top; {body} endmodule\n"
        )
    };
    error_at(
        &package("V", "V v; initial v = p::T::new();"),
        4,
        "new()",
        &[&typed_construction("p::T::new", "V", "p::T::new", false)],
    );
    let design = resolve(&package("C", "int a; initial a = p::T::P;"));
    clean(&design);
    assert_eq!(
        target(&design, "p::T::P"),
        Target::Symbol(design.symbols_of(body(&design, "C"))["P"])
    );
    error_at(
        "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\ntypedef Box#(V) B;\nmodule top; V v; initial v = B::T::new(); endmodule\n",
        5,
        "new()",
        &[&typed_construction("B::T::new", "V", "B::T::new", false)],
    );
    error_at(
        "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\nclass D extends Box#(V); endclass\nmodule top; V v; initial v = D::T::new(); endmodule\n",
        5,
        "new()",
        &[&typed_construction("D::T::new", "V", "D::T::new", false)],
    );
    error_at(
        "virtual class V; endclass\nclass C; endclass\nclass Outer; class Inner #(type T = C); endclass endclass\nmodule top; V v; initial v = Outer::Inner#(V)::T::new(); endmodule\n",
        4,
        "new()",
        &[&typed_construction(
            "Outer::Inner#(V)::T::new",
            "V",
            "Outer::Inner#(V)::T::new",
            false
        )],
    );
    error_at(
        "virtual class V; endclass\nclass C; endclass\npackage pk; class Box #(type T = C); endclass endpackage\nmodule top; V v; initial v = pk::Box#(V)::T::new(); endmodule\n",
        4,
        "new()",
        &[&typed_construction(
            "pk::Box#(V)::T::new",
            "V",
            "pk::Box#(V)::T::new",
            false
        )],
    );
    // The class given through a typedef, and as a specialization of a
    // parameterized class (§8.25.1).
    clean(&resolve(
        "class PC #(int P = 1); static int s; endclass\nclass Box #(type T = PC#(1));\n  function void make(); int a; a = Box#(PC#(2))::T::P; a = Box#(PC#(2))::T::s; endfunction\nendclass\nmodule top; Box#(PC#(2)) b = new; initial b.make(); endmodule\n",
    ));
}

#[test]
fn a_type_reached_after_a_class_name_may_be_no_scope() {
    // A type that is no class is reported at the parameter, naming the
    // type, as it is after a type parameter alone.
    error_at(
        "class Box #(type T = int);\n  function void make(); T item; item = Box#(int)::T::new(); endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
        2,
        "T::new",
        &["`T` is `int`, which is not a scope; `::` needs a package, a type or a class (Box#(int)::T::new)"],
    );
    // Read in each specialization of the receiver class.
    error_at(
        "class Box #(type T = int);\n  function void make(); T item; item = Box::T::new(); endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
        2,
        "T::new",
        &["`T` is `int`, which is not a scope; `::` needs a package, a type or a class (Box::T::new)"],
    );
    // An array of class handles.
    let array = "class C; endclass\ntypedef C A[2];\nclass Box #(type T = C);\n  function void make(); C x; x = Box#(A)::T::new(); endfunction\nendclass\nmodule top; Box#(A) b = new; initial b.make(); endmodule\n";
    error_at(
        array,
        4,
        "T::new",
        &["`T` is an array type, which is not a scope; `::` needs a package, a type or a class (Box#(A)::T::new)"],
    );
    assert_eq!(reference(&resolve(array), "Box#(A)::T::new").target, None);
}

#[test]
fn a_type_parameter_is_not_reached_after_the_unadorned_name_outside_the_class() {
    // Outside the class, the unadorned name of a parameterized class is not
    // a prefix of `::` (IEEE 1800 §8.25.1): reported once, at the class
    // name, with the specialization to write.
    error_at(
        "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\nmodule top; Box#(C) b = new; V v; initial v = Box::T::new(); endmodule\n",
        4,
        "Box::T",
        &["`Box` is a parameterized class; outside the class, `::` needs a specialization, `Box#()` or `Box#(...)` (Box::T::new)"],
    );
}

#[test]
fn forwarded_scope_arguments_are_read_in_the_enclosing_specialization() {
    let classes = "class C; static int c; endclass\nclass D; static int d; endclass\n";
    let box_decl = "class Box #(type T=C); endclass\n";
    let instantiate = "module top; Reader#(D) r=new; initial r.f(); endmodule";
    let reader = |declarations: &str, statement: &str| {
        format!("{box_decl}class Reader #(type U=C); {declarations} function int f(); {statement} endfunction endclass\n{instantiate}")
    };
    for (context, prefix) in [
        ("class Box #(type T=C); function int f(); return EXPR; endfunction endclass\nmodule top; Box#(D) b=new; initial b.f(); endmodule".to_owned(), "Box#(T)::T"),
        (reader("", "return EXPR;"), "Box#(U)::T"),
        (format!("{box_decl}module reader #(type U=C); int a=EXPR; endmodule\nmodule top; reader#(D) r(); endmodule"), "Box#(U)::T"),
        (reader("typedef Box#(U) B;", "return EXPR;"), "B::T"),
        (reader("typedef Box#(U) B;", "return EXPR;"), "Box#(B)::T::T"),
        (reader("class Outer #(type W=C); typedef Box#(W) B; endclass", "return EXPR;"), "Outer#(U)::B::T"),
        (reader("typedef Box#(U)::T A;", "return EXPR;"), "Box#(A)::T"),
    ] {
        let program = |member: &str| format!("{classes}{}", context.replace("EXPR", &format!("{prefix}::{member}")));
        let design = resolve(&program("d"));
        clean(&design);
        assert_eq!(
            target(&design, &format!("{prefix}::d")),
            Target::Symbol(design.symbols_of(body(&design, "D"))["d"])
        );
        one_error(&resolve(&program("c")), &["`c` is not declared in class `D`"]);
    }

    // Discovering the class through a qualified typedef must not introduce
    // its default specialization either: the body of Box is read for D alone.
    clean(&resolve(concat!(
        "class C; endclass\nclass D; static int d; endclass\n",
        "class Box #(type T=C); function int f(); return T::d; endfunction endclass\n",
        "class Outer #(type W=C); typedef Box#(W) Alias; endclass\n",
        "class Reader #(type U=C); function int f(); return Outer#(U)::Alias::T::d; endfunction endclass\n",
        "module top; Reader#(D) r=new; initial r.f(); endmodule",
    )));

    // A package can declare the qualifier even when no specialization of
    // the class containing the reference is used.
    clean(&resolve(concat!(
        "class C; endclass\n",
        "package p; class Box #(type T=C); endclass endpackage\n",
        "class Reader #(type U=C); function int f(); return p::Box#(U)::T::missing; endfunction endclass\n",
        "module top; endmodule",
    )));

    // The same substitution determines the type of a declared variable.
    let declared = |member: &str| {
        format!(
            "{classes}{}",
            reader("", &format!("Box#(U)::T v; return v.{member};"))
        )
    };
    clean(&resolve(&declared("d")));
    one_error(
        &resolve(&declared("c")),
        &["has no member `c` where `U` is `D`"],
    );

    // The first parameter was already resolved when the second qualifier
    // forwards U. Both qualifiers must use the same enclosing specialization.
    clean(&resolve(concat!(
        "class C; endclass\n",
        "class D; static int d; class N #(type T=C); endclass endclass\n",
        "class Reader #(type U=C); function int f(); return U::N#(U)::T::d; endfunction endclass\n",
        "module top; Reader#(D) r=new; initial r.f(); endmodule",
    )));
    error_at(
        &through_type_parameter(
            "C",
            "item = Box#(T)::T::new();",
            "Box#(V) b = new; initial b.make();",
        ),
        7,
        "new()",
        &[&typed_construction(
            "Box#(T)::T::new",
            "V",
            "Box#(T)::T::new",
            false,
        )],
    );
}

#[test]
fn a_qualified_type_parameter_default_follows_forwarded_arguments() {
    let program = |declaration: &str, member: &str| {
        format!(
            "class C; int c; endclass\n\
             class D; int d; endclass\n\
             class Box #(type T=C, type V=T, type W=V); endclass\n\
             class Reader #(type U=C);\n\
               {declaration}\n\
               function int f(); return v.{member}; endfunction\n\
             endclass\n\
             module top; Reader#(D) r = new; initial $display(r.f()); endmodule"
        )
    };
    for declaration in [
        "Box#(U)::V v = new;",
        "Box#(U)::W v = new;",
        "typedef Box#(U)::V Item; Item v = new;",
    ] {
        let design = resolve(&program(declaration, "d"));
        clean(&design);
        assert_eq!(
            target(&design, "v.d"),
            Target::Member(design.symbols_of(body(&design, "D"))["d"])
        );
        one_error(
            &resolve(&program(declaration, "c")),
            &["has no member `c` where `U` is `D`"],
        );
    }

    // An explicit actual for V takes precedence over its default.
    let design = resolve(&program("Box#(U,C)::V v = new;", "c"));
    clean(&design);
    assert_eq!(
        target(&design, "v.c"),
        Target::Member(design.symbols_of(body(&design, "C"))["c"])
    );
}

#[test]
fn invalid_bare_class_prefix_stops_before_looking_up_its_type_parameter() {
    for tail in ["new()", "missing"] {
        let program = format!(
            "virtual class V; endclass\nclass Box #(type T=V); endclass\nmodule top; V v; initial v=Box::T::{tail}; endmodule"
        );
        error_at(
            &program,
            3,
            "Box::T",
            &["`Box` is a parameterized class; outside the class, `::` needs a specialization"],
        );
        let path = format!("Box::T::{}", tail.trim_end_matches("()"));
        assert_eq!(reference(&resolve(&program), &path).target, None);
    }
}

#[test]
fn defaulted_non_scope_type_is_reported_at_its_parameter() {
    for (decl, prefix) in [
        ("class Box #(type T=int); endclass", "Box#()"),
        ("package p; parameter type T=int; endpackage", "p"),
    ] {
        let program = format!("{decl}\nmodule top; int a={prefix}::T::P; endmodule");
        error_at(&program, 2, "T::P", &["`T` is `int`, which is not a scope"]);
    }
}

#[test]
fn a_qualified_type_parameter_uses_the_written_specialization_inside_its_class() {
    for (qualifier, receiver, present, absent) in [
        ("Box#(T)::V", "Box#(D,C)", "d", "c"),
        ("Box#(D)::V", "Box#(C)", "d", "c"),
        ("Box#()::T", "Box#(D)", "c", "d"),
        ("Box#()::V", "Box#(D)", "c", "d"),
        ("Box#(T)::Alias", "Box#(D,C)", "d", "c"),
        ("Box#()::Alias", "Box#(D)", "c", "d"),
        ("Box#()::Nested#()::Item", "Box#(D)", "c", "d"),
        ("Box::V", "Box#(D,C)", "c", "d"),
    ] {
        let program = |member: &str| {
            format!(
                "class C; int c; endclass\n\
                 class D; int d; endclass\n\
                 class Box #(type T=C, type V=T);\n\
                   typedef V Alias;\n\
                   class Nested #(type Item=T); endclass\n\
                   function int f(); {qualifier} v = new; return v.{member}; endfunction\n\
                 endclass\n\
                 module top; {receiver} b = new; initial $display(b.f()); endmodule"
            )
        };
        let design = resolve(&program(present));
        clean(&design);
        let class = if present == "d" { "D" } else { "C" };
        assert_eq!(
            target(&design, &format!("v.{present}")),
            Target::Member(design.symbols_of(body(&design, class))[present])
        );
        one_error(
            &resolve(&program(absent)),
            &[&format!("has no member `{absent}`")],
        );
    }
}

#[test]
fn a_qualified_inherited_type_parameter_follows_forwarded_arguments() {
    for qualifier in [
        "Derived#(U)::T",
        "Derived#(U)::V",
        "Derived#(U)::W",
        "Further#(U)::T",
        "Further#(U)::V",
        "Alias::V",
    ] {
        let program = |member: &str| {
            format!(
                "class C; int c; endclass\n\
                 class D; int d; endclass\n\
                 class Box #(type T=C, type V=T); endclass\n\
                 class Derived #(type W=C) extends Box#(W); endclass\n\
                 class Further #(type X=C) extends Derived#(X); endclass\n\
                 class Reader #(type U=C);\n\
                   typedef Derived#(U) Alias;\n\
                   function int f(); {qualifier} v = new; return v.{member}; endfunction\n\
                 endclass\n\
                 module top; Reader#(D) r = new; initial $display(r.f()); endmodule"
            )
        };
        let design = resolve(&program("d"));
        clean(&design);
        assert_eq!(
            target(&design, "v.d"),
            Target::Member(design.symbols_of(body(&design, "D"))["d"])
        );
        one_error(
            &resolve(&program("c")),
            &["has no member `c` where `U` is `D`"],
        );
    }
}

#[test]
fn a_type_parameter_of_the_compilation_unit_qualifies_a_path() {
    // A type parameter may be declared at the compilation unit (A.1.1,
    // A.1.2), and the unit is instantiated nowhere, so nothing gives the
    // parameter another type: a path whose first name is `T`, `T::P` and
    // `T::new`, is read from the class its default names, as a path whose
    // first name is a type parameter of a package is (§6.20.1), and as the
    // path is read after the name of a class: a typed constructor call
    // constructs an object of that class (§8.8), which shall not be
    // abstract (§8.21, §8.26.5) and whose constructor is called under
    // §8.18; a class parameter, a static property, a nested class, a
    // typedef and a member inherited from a base are reached (§8.25.1), a
    // member that is not static is reported (§8.10), and one the class
    // lacks, and one declared `local` (§8.18). Before, the parameter was
    // reported as no scope for `::`.
    let classes = concat!(
        "class Base; static int s = 1; endclass\n",
        "class C extends Base;\n",
        "  parameter P = 3; static int S = 1; local static int l = 1;\n",
        "  typedef int TD; class N; static int q = 2; endclass\n",
        "  static function int f(int y); return y; endfunction\n",
        "  int x; function int g(); return 5; endfunction\n",
        "endclass\n",
    );
    let top = |items: &str| {
        format!("{classes}parameter type T = C;\nmodule top;\n  {items}\nendmodule\n")
    };
    // A class parameter, a static property, a static method, a nested
    // class and its static property, a typedef used as a type and a static
    // member inherited from a base class.
    clean(&resolve(&top(
        "T::TD d; int a; initial begin a = T::P; a = T::S; a = T::f(1); a = T::N::q; a = T::s; d = 1; end",
    )));
    let design = resolve(&top("int a; initial a = T::P;"));
    clean(&design);
    assert_eq!(
        target(&design, "T::P"),
        Target::Symbol(design.lookup(body(&design, "C"), "P").unwrap())
    );
    // The same path through the unit named before the parameter.
    clean(&resolve(&top("int a; initial a = $unit::T::P;")));
    // A typed constructor call, with and without an argument list, and
    // the member of the object it constructs.
    clean(&resolve(&top(
        "T item; initial begin item = T::new(); item = T::new; $display(item.x); end",
    )));
    // A local parameter of the unit is read the same way.
    clean(&resolve(&format!(
        "{classes}localparam type T = C;\nmodule top; int a; initial a = T::P; endmodule\n"
    )));
    // The class the default names, through a typedef of it.
    clean(&resolve(&format!(
        "{classes}typedef C D;\nparameter type T = D;\nmodule top; int a; initial a = T::S; endmodule\n"
    )));
    // An enum, whose names are read after `::` as the type's are (§6.19).
    clean(&resolve(
        "typedef enum { RED, BLUE } E;\nparameter type T = E;\nmodule top; int a; initial a = T::RED; endmodule\n",
    ));
    // A member the class does not declare.
    error_at(
        &top("int a; initial a = T::zzz;"),
        10,
        "zzz",
        &["`zzz` is not declared in class `C` (T::zzz)"],
    );
    // A property and a method that are not static are read through an
    // object, not after `::` outside the class (§8.10).
    error_at(
        &top("int a; initial a = T::x;"),
        10,
        "x;",
        &["`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (T::x)"],
    );
    error_at(
        &top("int a; initial a = T::g();"),
        10,
        "g()",
        &["`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (T::g)"],
    );
    // A static member declared `local` is not read outside the class (§8.18).
    error_at(
        &top("int a; initial a = T::l;"),
        10,
        "l;",
        &["`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (T::l)"],
    );
    // A named argument the static method does not declare.
    error_at(
        &top("int a; initial a = T::f(.zzz(1));"),
        10,
        "zzz",
        &["argument `zzz` is not declared by `f`"],
    );
    // A member of the result of a static method, read in the type its
    // header declares (§13.4.1), and one that type lacks.
    let make = |member: &str| {
        resolve(&format!(
            "class R; int good; endclass\n\
             class C; static function R make(); return null; endfunction endclass\n\
             parameter type T = C;\n\
             module top; int a; initial a = T::make().{member}; endmodule\n"
        ))
    };
    clean(&make("good"));
    one_error(&make("missing"), &["has no member `missing`"]);
    // An abstract class: the construction is reported at the `new`, for a
    // virtual class and for an interface class.
    for (class, name, interface) in [
        ("virtual class V; endclass", "V", false),
        ("interface class I; endclass", "I", true),
    ] {
        error_at(
            &format!(
                "{class}\nparameter type T = {name};\nmodule top; T item; initial item = T::new(); endmodule\n"
            ),
            3,
            "new()",
            &[&typed_construction("T::new", name, "T::new", interface)],
        );
    }
    // A constructor declared `local` in the class the default names is
    // called under §8.18.
    error_at(
        "class C; local function new(); endfunction endclass\nparameter type T = C;\nmodule top; T item; initial item = T::new(); endmodule\n",
        3,
        "new()",
        &["`new` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (T::new)"],
    );
    // A type that is no scope is reported at the parameter, naming the type.
    error_at(
        "parameter type T = int;\nmodule top; T item; initial item = T::new(); endmodule\n",
        2,
        "T::new",
        &["`T` is `int`, which is not a scope; `::` needs a package, a type or a class (T::new)"],
    );
    // A value parameter is no scope either.
    error_at(
        "parameter P = 3;\nmodule top; int a; initial a = P::x; endmodule\n",
        2,
        "P::x",
        &["`P` is a parameter; `::` needs a package, a type or a class (P::x)"],
    );
    // The names of the unit are used after their declaration only (§3.12.1).
    one_error(
        &resolve("class C; static int P = 3; endclass\nmodule top; int a; initial a = T::P; endmodule\nparameter type T = C;\n"),
        &["`T` is used before its declaration: the type parameter is declared at 3:16"],
    );
}

#[test]
fn a_type_parameter_of_the_compilation_unit_qualifies_a_path_in_each_scope_it_is_written_in() {
    // The path is read where it is written: in a function of the unit, in
    // an interface, in a program, in a class, in each instantiation of a
    // module with a type parameter and in each specialization of a generic
    // class the design uses, and once where the scope has no instantiation
    // of its own, as the class the default names is the same everywhere.
    let unit = "class C; parameter P = 3; endclass\nparameter type T = C;\n";
    let read = |member: &str| {
        format!("{unit}function int f(); return T::{member}; endfunction\nmodule top; initial $display(f()); endmodule\n")
    };
    clean(&resolve(&read("P")));
    one_error(
        &resolve(&read("zzz")),
        &["`zzz` is not declared in class `C` (T::zzz)"],
    );
    for (element, instantiation) in [
        ("module m; int a; initial a = T::P; endmodule", "m u();"),
        (
            "interface i; int a; initial a = T::P; endinterface",
            "i u();",
        ),
        ("program pg; int a; initial a = T::P; endprogram", "pg p();"),
        (
            "module m #(type U = int); int a; initial a = T::P; endmodule",
            "m#(int) u(); m#(C) v();",
        ),
    ] {
        clean(&resolve(&format!(
            "{unit}{element}\nmodule top; {instantiation} endmodule\n"
        )));
        let missing = element.replace("T::P", "T::zzz");
        one_error(
            &resolve(&format!(
                "{unit}{missing}\nmodule top; {instantiation} endmodule\n"
            )),
            &["`zzz` is not declared in class `C` (T::zzz)"],
        );
    }
    // In a class, and in each specialization of a generic class the design
    // uses.
    clean(&resolve(&format!(
        "{unit}class D; function int f(); return T::P; endfunction endclass\nmodule top; initial $display(1); endmodule\n"
    )));
    clean(&resolve(&format!(
        "{unit}class G #(type U = int); function int f(); return T::P; endfunction endclass\nmodule top; G#(int) a = new; G#(C) b = new; initial $display(1); endmodule\n"
    )));
    one_error(
        &resolve(&format!(
            "{unit}class G #(type U = int); function int f(); return T::zzz; endfunction endclass\nmodule top; G#(int) a = new; G#(C) b = new; initial $display(1); endmodule\n"
        )),
        &["`zzz` is not declared in class `C` (T::zzz)"],
    );
}

#[test]
fn a_type_parameter_that_names_no_type_qualifies_no_path() {
    // A type parameter read from its default names no type when its
    // declaration gives none, in the compilation unit, in a package or in
    // the body of a module: `::` after it reaches nothing, which is
    // reported at the parameter. Icarus Verilog 13.0 and Verilator 5.054
    // refuse the declaration itself, which the resolver does not read.
    let reported = "`T` is a type parameter that names no type, which is not a scope; `::` needs a package, a type or a class (T::P)";
    error_at(
        "class C; static int P = 3; endclass\nparameter type T;\nmodule top; int a; initial a = T::P; endmodule\n",
        3,
        "T::P",
        &[reported],
    );
    error_at(
        "package p; parameter type T; function int f(); return T::P; endfunction endpackage\nmodule top; initial $display(p::f()); endmodule\n",
        1,
        "T::P",
        &[reported],
    );
    error_at(
        "module top; parameter type T; int a; initial a = T::P; endmodule\n",
        1,
        "T::P",
        &[reported],
    );
}

#[test]
fn a_typed_constructor_call_through_a_typedef_of_a_type_parameter_is_read_in_each_specialization() {
    // A typedef is another name of its type (§6.18), and a type parameter
    // of a generic class is the class each specialization used gives it
    // (§8.25): a path whose first name is a typedef of the parameter,
    // `TD::new` for `typedef T TD;`, is read as one whose first name is the
    // parameter, so the construction is read in each specialization and an
    // abstract class is reported where a specialization gives one (§8.21,
    // §8.26.5). Before, the typedef was reported as no scope for `::`.
    let make = |default: &str, body: &str, top: &str| {
        format!(
            "virtual class V; endclass\ninterface class I; endclass\nclass C; endclass\nclass Box #(type T={default});\n  typedef T TD;\n  T item;\n  function void make();\n    {body}\n  endfunction\nendclass\nmodule top; {top} endmodule\n"
        )
    };
    // A class that may be constructed, with and without an argument list.
    clean(&resolve(&make(
        "C",
        "item = TD::new();",
        "Box#(C) b = new; initial b.make();",
    )));
    clean(&resolve(&make(
        "C",
        "item = TD::new;",
        "Box#(C) b = new; initial b.make();",
    )));
    // The default specialization.
    clean(&resolve(&make(
        "C",
        "item = TD::new();",
        "Box b = new; initial b.make();",
    )));
    // A specialization that gives a virtual class.
    error_at(
        &make(
            "C",
            "item = TD::new();",
            "Box#(V) b = new; initial b.make();",
        ),
        8,
        "new()",
        &[&typed_construction("TD::new", "V", "TD::new", false)],
    );
    // The default specialization gives an interface class.
    error_at(
        &make("I", "item = TD::new();", "Box b = new; initial b.make();"),
        8,
        "new()",
        &[&typed_construction("TD::new", "I", "TD::new", true)],
    );
    // Two specializations give an abstract class each: each is named.
    let two = make(
        "C",
        "item = TD::new();",
        "Box#(V) a = new; Box#(I) b = new; initial begin a.make(); b.make(); end",
    );
    let design = resolve(&two);
    let reported = rendered(&design);
    assert_eq!(reported.len(), 2, "{}", design.render());
    let column = two.lines().nth(7).unwrap().find("new").unwrap() + 1;
    for expected in [
        format!(
            "t.sv:8:{column}: error: {}",
            typed_construction("TD::new", "V", "TD::new", false)
        ),
        format!(
            "t.sv:8:{column}: error: {}",
            typed_construction("TD::new", "I", "TD::new", true)
        ),
    ] {
        assert!(
            reported.iter().any(|line| line.starts_with(&expected)),
            "{reported:?}"
        );
    }
    // A class no specialization of which is used is not read.
    clean(&resolve(&make(
        "V",
        "item = TD::new();",
        "initial $display(1);",
    )));
    // Through a typedef of the typedef.
    error_at(
        &make("V", "item = TD::new();", "Box b = new; initial b.make();")
            .replace("typedef T TD;", "typedef T TD; typedef TD TD2;")
            .replace("TD::new", "TD2::new"),
        8,
        "new()",
        &[&typed_construction("TD2::new", "V", "TD2::new", false)],
    );
    // A constructor declared `local` or `protected` in the class the
    // parameter gives is called under §8.18: written outside that class,
    // it is reported at the `new`.
    for (qualifier, readers) in [
        ("local", "in that class alone"),
        ("protected", "in that class and in a class derived from it"),
    ] {
        error_at(
            &format!(
                "class C; {qualifier} function new(); endfunction endclass\nclass Box #(type T = C);\n  typedef T TD;\n  function void make(); T item; item = TD::new(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n"
            ),
            4,
            "new()",
            &[&format!(
                "`new` is `{qualifier}` in the class `C`, so it is read {readers}, and this name is written in the class `Box` (TD::new)"
            )],
        );
    }
    // A named argument the constructor does not declare.
    error_at(
        "class C; function new(int y); endfunction endclass\nclass Box #(type T = C);\n  typedef T TD;\n  function void make(); T item; item = TD::new(.zzz(2)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
        4,
        "zzz",
        &["argument `zzz` is not declared by `new`"],
    );
    // A type that is no scope is reported at the typedef, naming the
    // parameter it is a typedef of and the type given there.
    error_at(
        "class Box #(type T = int);\n  typedef T TD;\n  function void make(); T item; item = TD::new(); endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
        3,
        "TD::new",
        &["`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (TD::new)"],
    );
    // The names of the unit are used after their declaration only (§3.12.1):
    // a typedef of the unit follows the parameter it names.
    one_error(
        &resolve("class C; static int P = 3; endclass\nmodule top; int a; initial a = TD::P; endmodule\nparameter type T = C;\ntypedef T TD;\n"),
        &["`TD` is used before its declaration: the type is declared at 4:1"],
    );
}

#[test]
fn a_member_is_reached_after_a_typedef_of_a_type_parameter_in_each_specialization() {
    // After a typedef of a type parameter, `::` reaches what it reaches
    // after the parameter itself (§6.18, §8.25.1): a class parameter, a
    // static member, a nested class and a member inherited from a base; a
    // member that is not static is reported outside the class (§8.10), and
    // one that is `local` too (§8.18); a member a specialization's class
    // lacks is reported naming that class, and the names after a call are
    // read in the type it returns (§13.4.1). Before, the typedef was
    // reported as no scope for `::`.
    let classes = concat!(
        "class Base; static int s = 1; endclass\n",
        "class R; int good; endclass\n",
        "class C extends Base;\n",
        "  parameter P = 3; static int S = 1; local static int l = 1;\n",
        "  class N; static int q = 2; endclass\n",
        "  static function int f(int y); return y; endfunction\n",
        "  static function R make(); return null; endfunction\n",
        "  int x; function int g(); return 5; endfunction\n",
        "endclass\n",
        "class D; endclass\n",
    );
    let make = |typedefs: &str, body: &str, top: &str| {
        format!(
            "{classes}class Box #(type T = C);\n  typedef T TD;\n  {typedefs}\n  function void run();\n    {body}\n  endfunction\nendclass\nmodule top; {top} endmodule\n"
        )
    };
    let plain = |body: &str, top: &str| make("", body, top);
    let used = "Box#(C) b = new; initial b.run();";
    // The line the body of `run` is written on.
    let body_line = 15;
    // A class parameter, a static property, a static method, a nested
    // class and its static property, and a static member inherited from a
    // base class.
    clean(&resolve(&plain(
        "int a; a = TD::P; a = TD::S; a = TD::f(1); a = TD::N::q; a = TD::s;",
        used,
    )));
    let design = resolve(&plain("int a; a = TD::P;", used));
    clean(&design);
    assert_eq!(
        target(&design, "TD::P"),
        Target::Symbol(design.lookup(body(&design, "C"), "P").unwrap())
    );
    // The default specialization, and a typedef of the class given.
    clean(&resolve(&plain(
        "int a; a = TD::S;",
        "Box b = new; initial b.run();",
    )));
    clean(&resolve(&format!(
        "{classes}typedef C CD;\nclass Box #(type T = C);\n  typedef T TD;\n  function void run(); int a; a = TD::S; endfunction\nendclass\nmodule top; Box#(CD) b = new; initial b.run(); endmodule\n"
    )));
    // Through a typedef of the typedef.
    clean(&resolve(&make(
        "typedef TD TD2;",
        "int a; a = TD2::P; a = TD2::N::q;",
        used,
    )));
    // A member the class does not declare.
    error_at(
        &plain("int a; a = TD::zzz;", used),
        body_line,
        "zzz",
        &["`zzz` is not declared in class `C` (TD::zzz)"],
    );
    // A member a second specialization's class lacks is reported there.
    error_at(
        &plain(
            "int a; a = TD::P;",
            "Box#(C) a = new; Box#(D) b = new; initial begin a.run(); b.run(); end",
        ),
        body_line,
        "P;",
        &["`P` is not declared in class `D` (TD::P)"],
    );
    // A class no specialization of which is used is not read.
    clean(&resolve(&plain(
        "int a; a = TD::zzz;",
        "initial $display(1);",
    )));
    // A property and a method that are not static are read through an
    // object, not after `::` outside the class (§8.10).
    error_at(
        &plain("int a; a = TD::x;", used),
        body_line,
        "x;",
        &["`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (TD::x)"],
    );
    error_at(
        &plain("int a; a = TD::g();", used),
        body_line,
        "g()",
        &["`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (TD::g)"],
    );
    // A static member declared `local` is not read outside the class (§8.18).
    error_at(
        &plain("int a; a = TD::l;", used),
        body_line,
        "l;",
        &["`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (TD::l)"],
    );
    // A named argument the static method does not declare.
    error_at(
        &plain("int a; a = TD::f(.zzz(1));", used),
        body_line,
        "zzz",
        &["argument `zzz` is not declared by `f`"],
    );
    // The member of the result of the static method, read in the type its
    // header declares (§13.4.1), and one that type lacks.
    clean(&resolve(&plain("int a; a = TD::make().good;", used)));
    one_error(
        &resolve(&plain("int a; a = TD::make().missing;", used)),
        &["has no member `missing` (TD::make().missing)"],
    );
    // A type that is no scope is reported at the typedef, naming the
    // parameter it is a typedef of and the type given there.
    error_at(
        "class Box #(type T = int);\n  typedef T TD;\n  function void run(); int a; a = TD::P; endfunction\nendclass\nmodule top; Box b = new; initial b.run(); endmodule\n",
        3,
        "TD::P",
        &["`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (TD::P)"],
    );
    // A typedef with a dimension of its own names an array, whose element
    // cannot qualify a path: it is no scope, as a typedef of a struct is.
    error_at(
        &plain("int a; a = TA::P;", used)
            .replace("typedef T TD;", "typedef T TD; typedef T TA[2];"),
        body_line,
        "TA::P",
        &["`TA` is a type; `::` needs a package, a type or a class (TA::P)"],
    );
    // A type read through the typedef and given to another type parameter
    // is not supported, as one read through the parameter (#728).
    error_at(
        "class C; class N; endclass endclass\nclass Use #(type U = int); endclass\nclass Box #(type T = C);\n  typedef T TD;\n  function void run(); Use #(TD::N) u = new; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.run(); endmodule\n",
        5,
        "TD::N",
        &["a type read through a type parameter is not supported yet (TD::N)"],
    );
}

#[test]
fn a_typedef_of_a_type_parameter_is_reached_after_a_class_name() {
    // A typedef of a type parameter reached after `::` is read as the
    // parameter reached there is (§6.18, §8.25.1): after a specialization,
    // `Box#(C)::TD::P`, in the class the specialization written gives,
    // whichever the design uses; after the receiver class named in the
    // class, `Box::TD::P` in `Box`, in each specialization used; in a class
    // derived from the one that declares the parameter, in the
    // specialization its `extends` clause supplies, and in a class nested
    // in the generic one. Before, the typedef was reported as no scope.
    let classes = concat!(
        "class C; static int P = 3; endclass\n",
        "class D; static int Q = 4; endclass\n",
        "class Box #(type T = C);\n",
        "  typedef T TD;\n",
        "endclass\n",
    );
    // After a specialization written.
    let written = format!(
        "{classes}module top;\n  int a = Box#(D)::TD::Q;\n  Box#(D) b;\n  int c = Box#(C)::TD::P;\nendmodule\n"
    );
    let design = resolve(&written);
    clean(&design);
    assert_eq!(
        target(&design, "Box#(D)::TD::Q"),
        Target::Symbol(symbol_of(&design, "D", "Q"))
    );
    assert_eq!(
        target(&design, "Box#(C)::TD::P"),
        Target::Symbol(symbol_of(&design, "C", "P"))
    );
    error_at(
        &format!("{classes}module top;\n  Box#(C) b;\n  int a = Box#(D)::TD::P;\nendmodule\n"),
        8,
        "P;",
        &["`P` is not declared in class `D` (Box#(D)::TD::P)"],
    );
    error_at(
        "class Box #(type T = int);\n  typedef T TD;\nendclass\nmodule top; int a = Box#(int)::TD::P; endmodule\n",
        4,
        "TD::P",
        &["`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (Box#(int)::TD::P)"],
    );
    // After the receiver class named in the class: in each specialization
    // used.
    let in_box = |body: &str, top: &str| {
        format!(
            "{classes}class Box2 #(type T = C);\n  typedef T TD;\n  function void run();\n    {body}\n  endfunction\nendclass\nmodule top; {top} endmodule\n"
        )
    };
    clean(&resolve(&in_box(
        "int a; a = Box2::TD::P;",
        "Box2#(C) b = new; initial b.run();",
    )));
    error_at(
        &in_box(
            "int a; a = Box2::TD::P;",
            "Box2#(C) a = new; Box2#(D) b = new; initial begin a.run(); b.run(); end",
        ),
        9,
        "P;",
        &["`P` is not declared in class `D` (Box2::TD::P)"],
    );
    // Outside the class, the unadorned name of a parameterized class is
    // not a prefix of `::` (§8.25.1), whatever follows it.
    error_at(
        &format!(
            "{classes}class E extends Box #(C);\n  function void run(); int a; a = Box::TD::P; endfunction\nendclass\nmodule top; E e = new; initial e.run(); endmodule\n"
        ),
        7,
        "Box::TD::P",
        &["`Box` is a parameterized class; outside the class, `::` needs a specialization, `Box#()` or `Box#(...)` (Box::TD::P)"],
    );
    // In a class derived from the one that declares the parameter, by the
    // typedef it inherits and after its own name, in the specialization
    // its `extends` clause supplies, and in each specialization of a
    // derived class that is generic itself.
    clean(&resolve(&format!(
        "{classes}class E extends Box #(D);\n  function void run(); int a; a = TD::Q; a = E::TD::Q; endfunction\nendclass\nmodule top; E e = new; initial e.run(); endmodule\n"
    )));
    clean(&resolve(&format!(
        "{classes}class E #(type U = C) extends Box #(U);\n  function void run(); int a; a = TD::P; endfunction\nendclass\nmodule top; E#(C) e = new; initial e.run(); endmodule\n"
    )));
    error_at(
        &format!(
            "{classes}class E #(type U = C) extends Box #(U);\n  function void run(); int a; a = TD::P; endfunction\nendclass\nmodule top; E#(D) e = new; initial e.run(); endmodule\n"
        ),
        7,
        "P;",
        &["`P` is not declared in class `D` (TD::P)"],
    );
    // In a class nested in the generic one.
    clean(&resolve(&format!(
        "{classes}class Outer #(type T = C);\n  typedef T TD;\n  class Inner; int a = TD::P; endclass\n  Inner i = new;\nendclass\nmodule top; Outer#(C) o = new; initial $display(o.i.a); endmodule\n"
    )));
    error_at(
        &format!(
            "{classes}class Outer #(type T = C);\n  typedef T TD;\n  class Inner; int a = TD::P; endclass\n  Inner i = new;\nendclass\nmodule top; Outer#(D) o = new; initial $display(o.i.a); endmodule\n"
        ),
        8,
        "P;",
        &["`P` is not declared in class `D` (TD::P)"],
    );
}

#[test]
fn a_typedef_of_a_type_parameter_of_an_element_a_package_or_the_unit_qualifies_a_path() {
    // A typedef of a type parameter declared in an element with a type
    // parameter is read in each instantiation of it (§6.20.3), and one of a
    // type parameter of a package or of the compilation unit is read from
    // the type its default names, as the parameter is (§6.20.1): before,
    // the typedef was reported as no scope for `::`.
    // In an element with a type parameter.
    let module = |read: &str| {
        format!(
            "class C; static int P = 3; endclass\nmodule m #(type T = C);\n  typedef T TD;\n  int a;\n  initial a = {read};\nendmodule\nmodule top;\n  m#(C) u1();\n  m#(C) u2();\nendmodule\n"
        )
    };
    clean(&resolve(&module("TD::P")));
    error_at(
        &module("TD::zzz"),
        5,
        "zzz",
        &["`zzz` is not declared in class `C` (TD::zzz)"],
    );
    error_at(
        "class C; static int P = 3; endclass\nmodule m #(type T = C);\n  typedef T TD;\n  int a;\n  initial a = TD::P;\nendmodule\nmodule top;\n  m#(C) u1();\n  m#(int) u2();\nendmodule\n",
        5,
        "TD::P",
        &["`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (TD::P)"],
    );
    // In a package: inside it and after its name.
    let package = concat!(
        "class C; static int P = 3; endclass\n",
        "package pk;\n",
        "  parameter type T = C;\n",
        "  typedef T TD;\n",
        "  static int Q = TD::P;\n",
        "  function int f(); return TD::S; endfunction\n",
        "endpackage\n",
        "module top; int a = pk::TD::P; int b = pk::Q; endmodule\n",
    );
    clean(&resolve(&package.replace("TD::S", "TD::P")));
    error_at(
        package,
        6,
        "S;",
        &["`S` is not declared in class `C` (TD::S)"],
    );
    // At the compilation unit: in a module and in a function of the unit,
    // and after the unit named before the typedef.
    let unit = concat!(
        "class Base; static int s = 1; endclass\n",
        "class C extends Base; static int S = 1; endclass\n",
        "parameter type T = C;\n",
        "typedef T TD;\n",
        "function int f(); return TD::s; endfunction\n",
        "module top;\n",
        "  int a = TD::S;\n",
        "  int b = $unit::TD::S;\n",
        "  initial $display(f());\n",
        "endmodule\n",
    );
    clean(&resolve(unit));
    error_at(
        &unit.replace("TD::s", "TD::zzz"),
        5,
        "zzz",
        &["`zzz` is not declared in class `C` (TD::zzz)"],
    );
    // A typed constructor call through the typedef of the unit.
    error_at(
        "virtual class V; endclass\nparameter type T = V;\ntypedef T TD;\nmodule top; T item; initial item = TD::new(); endmodule\n",
        4,
        "new()",
        &[&typed_construction("TD::new", "V", "TD::new", false)],
    );
    // A parameter that names no type: neither does its typedef.
    error_at(
        "class C; static int P = 3; endclass\nparameter type T;\ntypedef T TD;\nmodule top; int a; initial a = TD::P; endmodule\n",
        4,
        "TD::P",
        &["`TD` is a typedef of the type parameter `T`, which names no type, which is not a scope; `::` needs a package, a type or a class (TD::P)"],
    );
}
