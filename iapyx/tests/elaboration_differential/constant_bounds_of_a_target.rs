//! Both bounds of a part-select and the width of an indexed one are
//! constant expressions in an assignment target as in a value (IEEE
//! 1800-2017 §11.5.1, #1569). The index of a bit-select and the base of an
//! indexed part-select may vary.

use super::*;

fn module(item: &str) -> String {
    format!(
        "module child;\n  int x;\nendmodule\n\
         module top;\n  parameter P = 3;\n  int q[3][4];\n  int d;\n  logic [7:0] v;\n  \
         child u();\n  {item}\nendmodule\n"
    )
}

/// The location and the message of each error of `source`.
fn errors(source: &str) -> Vec<(usize, usize, String)> {
    let parsed = Language::SystemVerilog.parse(source);
    elaborate(vec![SourceFile::new("top.sv", parsed)], None)
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let loc = diagnostic.loc.expect("a location");
            (
                loc.start as usize,
                loc.end as usize,
                diagnostic.message.clone(),
            )
        })
        .collect()
}

/// Holds iapyx to one error of `marked`, at the variable after its `@`,
/// and gives the source.
fn refused_at_the_variable(marked: &str) -> String {
    let at = module(marked).find('@').expect("a mark");
    let source = module(&marked.replace('@', ""));
    let found = errors(&source);
    let [(start, end, message)] = found.as_slice() else {
        panic!("{marked}: {found:?}");
    };
    assert_eq!((*start, *end), (at, at + 1), "{marked}: {message}");
    assert!(
        message.starts_with("`d` is a variable: a constant expression"),
        "{marked}: {message}"
    );
    source
}

fn assert_references(work: &Scratch, source: &str, accepts: bool) {
    let path = work.path().join("top.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in references() {
        let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
        assert_eq!(accepted, accepts, "{version}: {source}{stderr}");
    }
}

/// `@` marks the variable each program reads where a constant is required.
#[test]
fn a_variable_bound_or_width_of_a_target_is_refused_at_the_variable() {
    let work = Scratch::new("iapyx-elab", "variable-bounds-of-a-target");
    for marked in [
        "initial v[@d:0] = 1;",
        "initial v[7:@d] = 1;",
        "initial v[$clog2(@d):0] = 1;",
        "initial v[$size(q, @d):0] = 1;",
        "initial v[d +: @d] = 1;",
        "initial v[d -: @d] = 1;",
        "initial v[d +: $size(q, @d)] = 1;",
        "initial v[d -: $size(q, @d)] = 1;",
        "initial v[@d:0] <= 1;",
        "initial v[d -: @d] <= 1;",
        "initial {v[@d:0], v[1]} = 1;",
        "initial {v[1], {v[7:@d], v[0]}} <= 1;",
        "initial v[@d:0] += 1;",
        "initial force v[@d:0] = 1;",
        // The bound is read again once `u.x` resolves.
        "initial v[$bits(u.x) - 30 + @d:0] = 1;",
        "task t(output int o); o = 1; endtask initial t(v[@d:0]);",
        // A function that reads a variable is no constant function (§13.4.3),
        // though a call at run time may read it.
        "function automatic int f(input int x); f = x + @d; endfunction initial v[f(0):0] = 1;",
        "function automatic int f(input int x); f = x + @d; endfunction initial v[2 +: f(0)] = 1;",
        "function automatic int f(input int x); f = x + @d; endfunction initial v[3 -: f(0)] = 1;",
        "function automatic int f(input int x); f = x + @d; endfunction \
         function automatic int h(input int x); h = f(x); endfunction \
         initial begin v[h(0):0] = 1; v[f(1):0] <= 1; end",
        "function automatic int f(input int x); f = x + @d; endfunction \
         initial v[$bits(u.x) - 30 + f(0):0] = 1;",
    ] {
        assert_references(&work, &refused_at_the_variable(marked), false);
    }
}

#[test]
fn a_constant_bound_and_a_variable_position_of_a_target_are_read() {
    let work = Scratch::new("iapyx-elab", "constant-bounds-of-a-target");
    for item in [
        "initial v[d] = 1;",
        "initial v[d +: 2] = 1;",
        "initial v[d -: 2] = 1;",
        "initial v[3:0] = 1;",
        "initial v[d +: P] <= 1;",
        "initial v[P:0] = 1;",
        "initial {v[d +: 2], v[1:0]} = 1;",
        // A type query reads no value of its operand (§11.2.1).
        "initial v[$bits(d) - 30:0] = 1;",
        "initial v[$bits(u.x) - 30:0] = 1;",
        "for (genvar g = 0; g < 3; g++) initial v[g:0] = 1;",
        "function automatic int f(input int x); f = x + d; endfunction initial v[f(0) +: 2] = 1;",
        "function automatic int f(input int x); f = x + 2; endfunction initial v[f(0):0] = 1;",
        "function automatic int f(input int x); f = x + 2; endfunction initial v[2 +: f(0)] = 1;",
    ] {
        let source = module(item);
        assert_eq!(errors(&source), [], "{item}");
        assert_references(&work, &source, true);
    }
}

/// The evaluator stops at 200 levels and the operands are then read one by
/// one: each is held to what the whole bound is. One addition fewer is read
/// whole.
#[test]
fn a_bound_of_a_target_past_the_depth_limit_is_read_as_a_constant() {
    let work = Scratch::new("iapyx-elab", "deep-bounds-of-a-target");
    for additions in [199, 200] {
        let chain = "+0".repeat(additions);
        for select in ["BOUND:0", "2 +: BOUND", "3 -: BOUND"] {
            for (bound, refused) in [
                ("@d", true),
                ("$bits(u.x)-30+@d", true),
                ("2", false),
                ("$bits(d)-30", false),
                ("$bits(u.x)-30", false),
            ] {
                let select = select.replace("BOUND", &format!("{bound}{chain}"));
                let item = format!("initial v[{select}] = 1;");
                let source = if refused {
                    refused_at_the_variable(&item)
                } else {
                    assert_eq!(errors(&module(&item)), [], "{item}");
                    module(&item)
                };
                assert_references(&work, &source, !refused);
            }
        }
    }
    for additions in [0, 200] {
        let chain = "+0".repeat(additions);
        // The arm a known condition leaves is typed alone, at any depth.
        for bound in ["(1 ? 2 : d)", "(0 ? d : 2)", "(1 ? (0 ? d : 2) : d)"] {
            let item = format!("initial v[{bound}{chain}:0] = 1;");
            assert_eq!(errors(&module(&item)), [], "{item}");
        }
        for bound in [
            "(1 ? @d : 2)",
            "(0 ? 2 : @d)",
            "(1 || @d)",
            "(P == 3 ? @d : 2)",
        ] {
            refused_at_the_variable(&format!("initial v[{bound}{chain}:0] = 1;"));
        }
        refused_at_the_variable(&format!(
            "function automatic int f(input int x); f = x + @d; endfunction \
             initial v[f(0){chain}:0] = 1;"
        ));
    }
}

/// The references disagree where the statement cannot run
/// (`docs/elaboration-coverage/disagreements/1569-a-variable-bound-in-an-untaken-branch.md`).
/// The standard gives no exception for it, and iapyx refuses the same
/// select in a value.
#[test]
fn a_variable_bound_of_a_target_in_an_untaken_branch_is_refused_where_icarus_reads_it() {
    let work = Scratch::new("iapyx-elab", "untaken-bounds-of-a-target");
    refused_at_the_variable("initial if (0) d = v[@d:0];");
    let source = refused_at_the_variable("initial if (0) v[@d:0] = 1;");
    let path = work.path().join("top.sv");
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in references() {
        let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
        assert_eq!(accepted, simulator == "iverilog", "{version}: {stderr}");
    }
}
