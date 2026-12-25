//! A `foreach` over an array named through a hierarchy, `foreach (u.a[j])`
//! (IEEE 1800 §12.7.3; A.6.8): Verilator 5.054 runs it and Icarus Verilog
//! 13.0 refuses it, and the header follows the rules of any `foreach`.

use super::*;

/// Verilator 5.054 runs a `foreach` over an array named through a
/// hierarchy as the standard says: the loop variables take the dimensions
/// of the array as the instance the path leads to declares it, so a
/// parameter of that instance gives them; the path starts at the top, at
/// the instance, or at an element of an array of instances; and an empty
/// slot skips its dimension. Icarus Verilog 13.0 refuses every one with a
/// syntax error, under `-g2012`. Elaboration holds each loop with the
/// dimension of each loop variable, read in the instance the path leads
/// to, and the lines Verilator prints are the ones those dimensions give.
#[test]
fn a_foreach_through_a_hierarchy_is_run_by_verilator_and_refused_by_icarus() {
    const PROGRAM: &str = concat!(
        "module child #(parameter N = 3, parameter M = 2) ();\n",
        "  int a [N];\n",
        "  int m [N][M];\n",
        "  initial\n",
        "    for (int i = 0; i < N; i++) begin\n",
        "      a[i] = 10 + i;\n",
        "      for (int j = 0; j < M; j++) m[i][j] = 10 * i + j;\n",
        "    end\n",
        "endmodule\n",
        "module top;\n",
        "  child u ();\n",
        "  child #(.N(4)) w ();\n",
        "  child v [2] ();\n",
        "  initial begin\n",
        "    #1;\n",
        "    foreach (u.a[j]) $display(\"u.a %0d %0d\", j, u.a[j]);\n",
        "    foreach (w.a[j]) $display(\"w.a %0d\", j);\n",
        "    foreach (u.m[j, k]) $display(\"u.m %0d %0d %0d\", j, k, u.m[j][k]);\n",
        "    foreach (u.m[, k]) $display(\"skip %0d\", k);\n",
        "    foreach (top.u.a[j]) $display(\"top %0d\", j);\n",
        "    foreach (v[1].a[j]) $display(\"v1 %0d %0d\", j, v[1].a[j]);\n",
        "  end\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(PROGRAM);
    assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete(), "{}", found.render());
    let top = foreach_loops(&found, instance_of(&found, "top"));
    let headers: Vec<&str> = top.iter().map(|(header, _)| header.as_str()).collect();
    assert_eq!(
        headers,
        [
            "foreach (u.a[j])",
            "foreach (w.a[j])",
            "foreach (u.m[j, k])",
            "foreach (u.m[, k])",
            "foreach (top.u.a[j])",
            "foreach (v[1].a[j])",
        ]
    );
    let bounds = |position: usize, slot: usize| match top[position].1[slot] {
        Some(LoopDimension::Bounds(dim)) => dim,
        other => panic!(
            "{header}: slot {slot} is {other:?}",
            header = headers[position]
        ),
    };
    assert_eq!(
        [
            bounds(0, 0),
            bounds(1, 0),
            bounds(2, 0),
            bounds(2, 1),
            bounds(3, 1),
            bounds(4, 0),
            bounds(5, 0),
        ],
        [
            Dim::new(0, 2),
            Dim::new(0, 3),
            Dim::new(0, 2),
            Dim::new(0, 1),
            Dim::new(0, 1),
            Dim::new(0, 2),
            Dim::new(0, 2),
        ]
    );
    assert_eq!(top[3].1[0], None);
    // What the dimensions the design holds make Verilator print. The
    // elements of `a` and `m` are what the instance writes into them.
    let indices = |position: usize| foreach_indices(&top[position].1);
    let mut expected = Vec::new();
    expected.extend(
        indices(0)
            .iter()
            .map(|index| format!("u.a {} {}", index[0], 10 + index[0])),
    );
    expected.extend(indices(1).iter().map(|index| format!("w.a {}", index[0])));
    expected.extend(
        indices(2)
            .iter()
            .map(|index| format!("u.m {} {} {}", index[0], index[1], 10 * index[0] + index[1])),
    );
    // The empty slot skips the first dimension: it is not iterated.
    expected.extend(indices(3).iter().map(|index| format!("skip {}", index[0])));
    expected.extend(indices(4).iter().map(|index| format!("top {}", index[0])));
    expected.extend(
        indices(5)
            .iter()
            .map(|index| format!("v1 {} {}", index[0], 10 + index[0])),
    );

    expected.sort();
    let references = references();
    let work = Scratch::new("iapyx-elab", "foreach-hierarchy");
    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let ran = if *simulator == "iverilog" {
            let Err(refused) = run_iverilog_as("-g2012", &source, work.path(), index) else {
                panic!("Icarus Verilog {version} reads a `foreach` through a hierarchy");
            };
            assert!(
                refused.contains("syntax error"),
                "{simulator} {version}: {refused}"
            );
            continue;
        } else {
            run_verilator_as(Some("1800-2017"), &source, work.path(), index)
        };
        let ran = ran.unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(lines(&ran), expected, "{simulator} {version}: {ran}");
    }
}

/// What a `foreach` over an array named through a hierarchy may not write
/// (IEEE 1800 §12.7.3), and where its path leads: the rules of the header
/// are read with the object the path names, as they are for an array
/// declared around the loop. A loop variable past the dimensions of the
/// array is an error here at the loop variable, with the code `loop`, and
/// an array that has no dimension one at its name, and Verilator 5.054
/// refuses each too. A loop variable with the name of the array, the
/// identifier of its last name, is an error here at the loop variable,
/// with the same code, where Verilator reads it; one with a name before it
/// in the path, `u`, is the same error, and Verilator refuses it. A name the instance does
/// not declare, an array of instances without an index and an index past
/// the elements of one are errors here at the name, as Verilator refuses
/// each. Icarus Verilog 13.0 refuses every program with a syntax error.
#[test]
fn the_header_of_a_foreach_through_a_hierarchy_is_checked_as_the_standard_gives_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "foreach-hierarchy-headers");
    let rule = "a `foreach` names no more loop variables than its array has dimensions \
                (IEEE 1800 §12.7.3)";
    let array = "the array of a `foreach` is an identifier that designates an array \
                 (IEEE 1800 §12.7.3)";
    let named = "top.sv:7:18: `a` is a loop variable with the name of the array of its \
                 `foreach` (IEEE 1800 §12.7.3)";
    let prefix = "top.sv:7:18: `u` is a loop variable with the name of the array of its \
                  `foreach` (IEEE 1800 §12.7.3)";
    let past = format!(
        "top.sv:7:21: `k` is the loop variable of dimension 2 and `u.a` has 1 dimension: {rule}"
    );
    let a_real = format!("top.sv:7:14: `u.r` has no dimension: {array}");
    let undeclared = "top.sv:7:16: the module `child` declares no `nope`";
    let an_array = "top.sv:7:14: `v` is an array: a hierarchical name selects one element \
                    of it with an index (IEEE 1800 §23.6)";
    let no_element = "top.sv:6:14: `v` has no element 3";
    // A program of `top` around one statement, with the instance whose
    // arrays the loops name.
    macro_rules! program {
        ($statement:literal) => {
            concat!(
                "module child; logic a [3]; real r; endmodule\n",
                "module top;\n  child u ();\n  child v [2] ();\n  int n;\n  initial begin\n",
                $statement,
                "  end\nendmodule\n",
            )
        };
    }
    let headers: [ForeachHeader<'_>; 7] = [
        (
            "a loop variable with the name of the array",
            program!("    foreach (u.a[a]) n = n + 1;\n"),
            &[named],
            Err("syntax error"),
            Ok(()),
        ),
        (
            "a loop variable with a name of the path before the array",
            program!("    foreach (u.a[u]) n = n + 1;\n"),
            &[prefix],
            Err("syntax error"),
            Err("Illegal 'foreach' loop on VOIDDTYPE data type"),
        ),
        (
            "a loop variable past the dimensions of the array",
            program!("    foreach (u.a[j, k]) n = n + k;\n"),
            &[past.as_str()],
            Err("syntax error"),
            Err("Illegal 'foreach' loop on BASICDTYPE 'logic' data type"),
        ),
        (
            "an array that has no dimension",
            program!("    foreach (u.r[j]) n = n + j;\n"),
            &[a_real.as_str()],
            Err("syntax error"),
            Err("Illegal 'foreach' loop on BASICDTYPE 'real' data type"),
        ),
        (
            "a name the instance does not declare",
            program!("    foreach (u.nope[j]) n = n + j;\n"),
            &[undeclared],
            Err("syntax error"),
            Err("Can't find definition of 'nope' in dotted variable/method: 'u.nope'"),
        ),
        (
            "an array of instances without an index",
            program!("    foreach (v.a[j]) n = n + j;\n"),
            &[an_array],
            Err("syntax error"),
            Err("Can't find definition of 'v'"),
        ),
        (
            "an index past the elements of an array of instances",
            concat!(
                "module child; logic a [3]; real r; endmodule\n",
                "module top;\n  child v [2] ();\n  int n;\n  initial begin\n",
                "    foreach (v[3].a[j]) n = n + j;\n",
                "  end\nendmodule\n",
            ),
            &[no_element],
            Err("syntax error"),
            Err("Can't find definition of 'v[3]'"),
        ),
    ];
    for (index, (name, program, reported, icarus, verilator)) in headers.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.is_ok(), "{name}: {}", parsed.render("top.sv"));
        let elaborated = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let errors: Vec<String> = elaborated
            .diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| {
                let position = diagnostic
                    .loc
                    .and_then(|loc| elaborated.design.position(loc));
                format!(
                    "{}: {}",
                    position.map_or_else(|| "<design>".to_owned(), |position| position.to_string()),
                    diagnostic.message
                )
            })
            .collect();
        assert_eq!(errors, *reported, "{name}: {}", elaborated.render());
        let source = work.path().join(format!("case{index}.sv"));
        let model = work.path().join(format!("case{index}.vvp"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &references {
            let expected = match *simulator {
                "iverilog" => icarus,
                _ => verilator,
            };
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, printed) = reference_stderr(simulator, &flags, &source, &model);
            let as_recorded = match expected {
                Ok(()) => accepted,
                Err(message) => !accepted && printed.contains(message),
            };
            assert!(
                as_recorded,
                "{simulator} {version} reads {name} otherwise than \
                 docs/elaboration-coverage.md records; make the record again: {printed}"
            );
        }
    }
}
