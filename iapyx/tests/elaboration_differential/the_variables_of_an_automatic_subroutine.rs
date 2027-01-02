//! An argument, a body variable and the return variable of an `automatic`
//! task or function are automatic variables (IEEE 1800-2017 §6.21), so no
//! nonblocking and no procedural continuous assignment writes one. Icarus
//! Verilog 13.0 refuses each program elaboration refuses here. Verilator
//! refuses a body variable a nonblocking assignment writes and reads the
//! argument, the return variable and a select:
//! `docs/elaboration-coverage/disagreements/1560-the-variables-of-an-automatic-subroutine.md`
//! records where the two part.

use super::*;

/// Each program, and whether elaboration, Icarus Verilog and Verilator
/// read it.
#[test]
fn the_references_check_the_lifetime_of_the_variables_of_a_subroutine() {
    let task = |module: &str, lifetime: &str, statement: &str| {
        format!(
            "module {module} top; int s, v; reg [3:0] r;\n  \
             task {lifetime} t(input int i, output int o, inout int io);\n    \
             int k;\n    {statement}\n  endtask\n  \
             initial t(1, s, v);\nendmodule\n"
        )
    };
    let function = concat!(
        "module top; int s;\n",
        "  function automatic int g(input int x);\n    g <= x;\n  endfunction\n",
        "  initial s = g(1);\nendmodule\n",
    );
    let work = Scratch::new("iapyx-elab", "automatic-subroutine-variables");
    let references = references();
    let mut failures = Vec::new();
    for (index, (source, ours, icarus, verilator)) in [
        (task("", "automatic", "k <= i;"), false, false, false),
        (task("automatic", "", "k <= i;"), false, false, false),
        (task("", "automatic", "{s, k} <= 0;"), false, false, false),
        (task("", "automatic", "assign k = s;"), false, false, false),
        (task("", "automatic", "k[i] <= 1'b1;"), false, false, true),
        (task("", "automatic", "i <= 2;"), false, false, true),
        (task("", "automatic", "o <= 2;"), false, false, true),
        (task("", "automatic", "io <= 2;"), false, false, true),
        (task("", "automatic", "assign s = i;"), false, false, true),
        (task("", "automatic", "force s = k;"), false, false, true),
        (task("", "automatic", "force k = s;"), false, false, true),
        (function.to_owned(), false, false, true),
        (task("", "automatic", "s <= k;"), true, true, true),
        (task("", "automatic", "r[i] <= 1'b1;"), true, true, true),
        (task("", "", "k <= i; i <= 2;"), true, true, true),
        (
            task("automatic", "static", "k <= i; i <= 2;"),
            true,
            true,
            true,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let parsed = Language::SystemVerilog.parse(&source);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let rendered = found.render();
        let errors = rendered.matches("is an automatic variable").count();
        if rendered.is_empty() != ours || errors != usize::from(!ours) {
            failures.push(format!("{source}: iapyx: {rendered}"));
        }
        let path = work.path().join(format!("case{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
            let expected = if *simulator == "iverilog" {
                icarus
            } else {
                verilator
            };
            if accepted != expected {
                failures.push(format!("{source}: {simulator} {version}: {stderr}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
