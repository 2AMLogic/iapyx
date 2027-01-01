//! An element of an unpacked array as the actual of a `ref` or a `const
//! ref` argument (IEEE 1800 §13.5.2): `a[1]`, `a[i]`, the sub-array `m[1]`
//! of a two-dimensional array and an element named through a hierarchy name
//! a variable, of the type of the element. Verilator reads and runs each
//! form; Icarus Verilog 13.0 reads no `ref` argument at all, so the
//! comparison of a run is with Verilator alone, and
//! `docs/elaboration-coverage/disagreements/` records it. A select of bits
//! of a packed value, a slice, an element of a net or of a parameter array
//! and an element of another type than the argument's are refused by
//! Verilator where the callee writes the argument, as they are here.

use super::*;

const RUN: &str = concat!(
    "module sub;\n",
    "  int a [0:2];\n",
    "endmodule\n",
    "module top;\n",
    "  int a [0:2];\n",
    "  logic [7:0] m [0:1][0:1];\n",
    "  int i;\n",
    "  sub u();\n",
    "  task automatic inc(ref int x);\n",
    "    x = x + 10;\n",
    "  endtask\n",
    "  task automatic fill(ref logic [7:0] x [0:1]);\n",
    "    x[0] = 8'h30; x[1] = 8'h40;\n",
    "  endtask\n",
    "  task automatic show(const ref int x);\n",
    "    $display(\"x=%0d\", x);\n",
    "  endtask\n",
    "  task automatic whole(ref int x [0:2]);\n",
    "    x[0] = 70; x[1] = 80; x[2] = 90;\n",
    "  endtask\n",
    "  task automatic d(ref int x = a[1]);\n",
    "    x = x + 5;\n",
    "  endtask\n",
    "  initial begin\n",
    "    a[0] = 1; a[1] = 2; a[2] = 3;\n",
    "    inc(a[1]);\n",
    "    $display(\"a=%0d %0d %0d\", a[0], a[1], a[2]);\n",
    "    i = 2;\n",
    "    inc(a[i]);\n",
    "    $display(\"a=%0d %0d %0d\", a[0], a[1], a[2]);\n",
    "    inc(a[i - 1]);\n",
    "    $display(\"a=%0d %0d %0d\", a[0], a[1], a[2]);\n",
    "    fill(m[1]);\n",
    "    $display(\"m=%0d %0d %0d %0d\", m[0][0], m[0][1], m[1][0], m[1][1]);\n",
    "    inc(u.a[0]);\n",
    "    $display(\"u.a=%0d %0d %0d\", u.a[0], u.a[1], u.a[2]);\n",
    "    show(a[2]);\n",
    "    whole(u.a);\n",
    "    $display(\"u.a=%0d %0d %0d\", u.a[0], u.a[1], u.a[2]);\n",
    "    d();\n",
    "    $display(\"a=%0d %0d %0d\", a[0], a[1], a[2]);\n",
    "  end\n",
    "endmodule\n",
);

/// What Verilator's model prints for [`RUN`]. The last line leaves `a[1]`
/// at 22: a call that leaves out a `ref` default naming an element of an
/// array does not write the element back in Verilator's model, where one
/// naming a variable or a whole array does; the record has the row.
const PRINTED: &str = concat!(
    "a=1 12 3\n",
    "a=1 12 13\n",
    "a=1 22 13\n",
    "m=0 0 48 64\n",
    "u.a=10 0 0\n",
    "x=13\n",
    "u.a=70 80 90\n",
    "a=1 22 13\n",
);

/// The calls as the design holds them: each actual the element it names,
/// and the default where the call leaves the argument out (IEEE 1800
/// §13.5.3).
const HELD: &str = concat!(
    "begin a[0] = 1; a[1] = 2; a[2] = 3; inc(a[1]); ",
    "$display(\"a=%0d %0d %0d\", a[0], a[1], a[2]); i = 2; inc(a[i]); ",
    "$display(\"a=%0d %0d %0d\", a[0], a[1], a[2]); inc(a[i - 1]); ",
    "$display(\"a=%0d %0d %0d\", a[0], a[1], a[2]); fill(m[1]); ",
    "$display(\"m=%0d %0d %0d %0d\", m[0][0], m[0][1], m[1][0], m[1][1]); ",
    "inc(u.a[0]); $display(\"u.a=%0d %0d %0d\", u.a[0], u.a[1], u.a[2]); show(a[2]); ",
    "whole(u.a); $display(\"u.a=%0d %0d %0d\", u.a[0], u.a[1], u.a[2]); d(a[1]); ",
    "$display(\"a=%0d %0d %0d\", a[0], a[1], a[2]); end",
);

/// Verilator runs each form and writes the element the reference names;
/// elaboration holds each actual as the element it names, and Icarus
/// Verilog 13.0 refuses the declaration of a `ref` argument.
#[test]
fn elements_of_an_unpacked_array_passed_by_reference_run_as_verilator_runs_them() {
    let parsed = Language::SystemVerilog.parse(RUN);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let [root] = found.design.roots() else {
        panic!("one top-level instance, found {:?}", found.design.roots());
    };
    let bodies: Vec<String> = found
        .design
        .processes_of(*root)
        .filter_map(|process| match &found.design.process(process).kind {
            ProcessKind::Procedural { body, .. } => Some(found.design.stmt_text(*body)),
            _ => None,
        })
        .collect();
    assert_eq!(bodies, [HELD], "{}", found.render());

    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-array-elements");
    let source = work.path().join("run.sv");
    const_ref::check_references(&source, RUN, &references, true);
    if let Some((_, _, version)) = references
        .iter()
        .find(|(simulator, _, _)| *simulator == "verilator")
    {
        let printed = run_verilator(&source, work.path(), 0)
            .unwrap_or_else(|error| panic!("verilator {version}: {error}"));
        let printed: String = printed
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with("- "))
            .map(|line| format!("{line}\n"))
            .collect();
        assert_eq!(printed, PRINTED, "verilator {version}");
    }
}

/// An actual of a `ref` argument that is no element of an unpacked array
/// names no variable (IEEE 1800 §13.5.2): a select of bits of a packed
/// value, `v[3:0]` and `v[0]`, a bit of an element, `v[0][3:0]`, a slice,
/// `a[1:2]`, an index past the dimensions of the array, `a[1][0]`, an
/// element of a net, `w[1]`, and of a parameter array, `P[1]`. The callee
/// writes its argument, and Verilator refuses each at the actual; an
/// element of another type than the argument's, `b[1]` for `ref int`, it
/// refuses as a mismatch of types, as a whole array of another type. Icarus
/// Verilog 13.0 refuses the declaration.
#[test]
fn a_ref_actual_that_is_no_element_of_an_array_is_refused_as_the_references_refuse_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-no-element");
    let not_a_variable = "shall be a variable (IEEE 1800 §13.5.2)";
    let mismatch =
        "requires a type equivalent to `int`, and `b[1]` has type `byte` (IEEE 1800 §13.5.2, \
         §6.22.2)";
    for (index, (declarations, formal, call, writes, init, shown, message)) in [
        (
            "logic [7:0] v;",
            "ref logic [3:0] x",
            "v[3:0]",
            "x = 0;",
            "v = 0;",
            "$display(\"%m %b\", v);",
            not_a_variable,
        ),
        (
            "logic [7:0] v;",
            "ref logic x",
            "v[0]",
            "x = 0;",
            "v = 0;",
            "$display(\"%m %b\", v);",
            not_a_variable,
        ),
        (
            "logic [7:0] v [0:1];",
            "ref logic [3:0] x",
            "v[0][3:0]",
            "x = 0;",
            "v[0] = 0; v[1] = 0;",
            "$display(\"%m %b %b\", v[0], v[1]);",
            not_a_variable,
        ),
        (
            "int a [0:2];",
            "ref int x [1:2]",
            "a[1:2]",
            "x[1] = 0;",
            "a[0] = 0; a[1] = 0; a[2] = 0;",
            "$display(\"%m %0d %0d\", a[1], a[2]);",
            not_a_variable,
        ),
        (
            "int a [0:2];",
            "ref int x",
            "a[1][0]",
            "x = 0;",
            "a[0] = 0; a[1] = 0; a[2] = 0;",
            "$display(\"%m %0d\", a[1]);",
            not_a_variable,
        ),
        (
            "wire [7:0] w [0:1]; assign w[1] = 0;",
            "ref logic [7:0] x",
            "w[1]",
            "x = 0;",
            "",
            "$display(\"%m %b\", w[1]);",
            not_a_variable,
        ),
        (
            "parameter int P [0:1] = '{1, 2};",
            "ref int x",
            "P[1]",
            "x = 0;",
            "",
            "$display(\"%m %0d\", P[1]);",
            not_a_variable,
        ),
        (
            "byte b [0:2];",
            "ref int x",
            "b[1]",
            "x = 0;",
            "b[0] = 0; b[1] = 0; b[2] = 0;",
            "$display(\"%m %0d\", b[1]);",
            mismatch,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let program = format!(
            "module top;\n  {declarations}\n  task automatic t({formal});\n    {writes}\n  \
             endtask\n  initial begin {init} t({call}); {shown} end\nendmodule\n"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog)
            .expect("the parser reads the program");
        assert_eq!(errors.len(), 1, "{program}: {errors:?}");
        assert!(
            errors[0].1.contains(message),
            "{program}: {errors:?}\nexpected: {message}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        const_ref::check_references(&source, &program, &references, false);
    }
}

/// An element of a clockvar is checked as an element of the signal its block
/// samples is, and Verilator agrees on each. The references part from §13.5.2
/// on two elements `docs/elaboration-coverage/disagreements/` records:
/// Verilator writes an element of a net named through a hierarchy, which is
/// no variable, and refuses an element of an array of strings, which is one
/// of the type of the argument, where it reads a whole string.
#[test]
fn elements_of_clockvars_strings_and_nets_passed_by_reference_are_read_as_recorded() {
    const CLOCK: &str = "bit clk; logic [7:0] a; int ia [0:2]; byte ba [0:2]; \
                         clocking cb @(posedge clk); input a, ia, ba; endclocking";
    const NET: &str = "wire [7:0] w [0:1]; assign w[1] = 0;";
    const STRINGS: &str = "string s [0:1]; string one;";
    let references = references();
    let work = Scratch::new("iapyx-elab", "ref-recorded-elements");
    for (index, (declarations, formal, actual, stands, verilator)) in [
        (CLOCK, "const ref logic x", "cb.a[0]", false, false),
        (CLOCK, "const ref logic x", "u.cb.a[0]", false, false),
        (CLOCK, "const ref int x", "cb.ba[1]", false, false),
        (CLOCK, "const ref int x", "cb.ia[1][0]", false, false),
        (CLOCK, "const ref int x", "cb.ia[1]", true, true),
        (NET, "ref logic [7:0] x", "u.w[1]", false, true),
        (STRINGS, "ref string x", "s[0]", true, false),
        (STRINGS, "ref string x", "one", true, true),
    ]
    .into_iter()
    .enumerate()
    {
        let program = format!(
            "module sub;\n  {declarations}\nendmodule\nmodule top;\n  {declarations}\n  \
             sub u();\n  task automatic t({formal});\n  endtask\n  initial t({actual});\n\
             endmodule\n"
        );
        let errors = errors_without_notes(&program, Language::SystemVerilog)
            .expect("the parser reads the program");
        assert_eq!(
            errors.len(),
            usize::from(!stands),
            "{program}: {errors:?}"
        );
        assert!(
            errors
                .iter()
                .all(|(_, message)| message.contains("§13.5.2")),
            "{program}: {errors:?}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        const_ref::check_references(&source, &program, &references, verilator);
    }
}
