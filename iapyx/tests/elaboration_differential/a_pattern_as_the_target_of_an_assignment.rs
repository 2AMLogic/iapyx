//! An assignment pattern as the target of an assignment in a process and in
//! a continuous assignment (IEEE 1800-2017 §10.9, Annex A.8.5).

use super::*;

/// The one write to a pattern target of an accepted design: whether it
/// blocks (`None` for a continuous assignment), each target with the index
/// of the element it takes, and the value.
fn held(source: &str) -> (Option<bool>, Vec<(String, i64)>, String) {
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{source}: {}", found.render());
    assert!(found.design.is_complete(), "{source}");
    let design = &found.design;
    let statements = design.stmts().iter().filter_map(|stmt| match stmt.kind {
        StmtKind::Assign {
            blocking, lhs, rhs, ..
        } => Some((Some(blocking), lhs, rhs)),
        _ => None,
    });
    let nets = design
        .processes()
        .iter()
        .flat_map(|process| match &process.kind {
            ProcessKind::Continuous { assigns, .. } => &assigns[..],
            _ => &[],
        })
        .map(|one| (None, one.lhs, one.rhs));
    let writes: Vec<_> = statements
        .chain(nets)
        .filter_map(|(blocking, lhs, rhs)| match &design.expr(lhs).kind {
            ExprKind::PatternTarget { elements, .. } => Some((
                blocking,
                elements
                    .iter()
                    .map(|one| (design.expr_text(one.target), one.index))
                    .collect(),
                design.expr_text(rhs),
            )),
            _ => None,
        })
        .collect();
    let [write] = writes.as_slice() else {
        panic!("{source}: {writes:?}")
    };
    write.clone()
}

/// A process that writes `write` with `c` holding 3 and 4, and prints
/// `10*x+y` of `shown` after the nonblocking updates.
fn process(write: &str, shown: [&str; 2]) -> String {
    format!(
        "module top;\n  typedef int a_t[2];\n  int a, b;\n  int c[2];\n  initial begin\n    \
         c[0] = 3; c[1] = 4;\n    {write}\n    #1 $display(\"%0d\", 10*{} + {});\n  end\n\
         endmodule\n",
        shown[0], shown[1]
    )
}

/// Verilator 5.054 writes a pattern after its type in a process, and the
/// elements go to the targets by position, as the design holds them. Icarus
/// Verilog 13.0 parses no pattern target.
#[test]
fn a_typed_pattern_target_of_a_process_is_written_as_verilator_writes_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "typed-pattern-target");
    for (index, (write, blocking, targets, printed)) in [
        ("a_t'{a, b} = c;", true, [("a", 0), ("b", 1)], "34"),
        ("a_t'{b, a} = c;", true, [("b", 0), ("a", 1)], "43"),
        ("a_t'{a, b} <= c;", false, [("a", 0), ("b", 1)], "34"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = process(write, ["a", "b"]);
        let targets = targets.map(|(name, index)| (name.to_owned(), index));
        assert_eq!(
            held(&source),
            (Some(blocking), targets.to_vec(), "c".to_owned()),
            "{write}"
        );
        let path = work.path().join(format!("typed{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let (accepted, _) = read_by(simulator, Language::SystemVerilog, &path);
                assert!(!accepted, "{simulator} {version} now reads {write}");
            } else {
                let output = run_verilator(&path, work.path(), index)
                    .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(lines(&output), [printed], "{simulator} {version}: {write}");
            }
        }
    }
}

/// Where a target is also an element of the source, the right-hand side is
/// one value read before any target is written (IEEE 1800-2017 §10.4.1,
/// §10.9), so the two are swapped: 43. The design holds the whole source as
/// the value of the one write. Verilator 5.054 writes member by member and
/// prints 33.
#[test]
fn an_overlapping_pattern_target_is_held_as_one_write_where_verilator_splits_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "overlapping-pattern-target");
    let source = process("a_t'{c[1], c[0]} = c;", ["c[0]", "c[1]"]);
    let targets = vec![("c[1]".to_owned(), 0), ("c[0]".to_owned(), 1)];
    assert_eq!(held(&source), (Some(true), targets, "c".to_owned()));
    let path = work.path().join("overlap.sv");
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let (accepted, _) = read_by(simulator, Language::SystemVerilog, &path);
            assert!(!accepted, "{simulator} {version} now reads it");
        } else {
            let output = run_verilator(&path, work.path(), 0)
                .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&output), ["33"], "{simulator} {version}");
        }
    }
}

/// §10.9 and Annex A.8.5 allow a pattern without a type, and either form in
/// a continuous assignment. Neither reference reads them, so the design is
/// held against the standard alone.
#[test]
fn the_pattern_targets_neither_reference_reads_are_held() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "pattern-target-refused");
    let nets = |write: &str| {
        format!(
            "module top;\n  typedef logic [31:0] a_t[2];\n  wire [31:0] a, b;\n  \
             wire [31:0] c[2];\n  {write}\nendmodule\n"
        )
    };
    for (index, (source, blocking)) in [
        (process("'{a, b} = c;", ["a", "b"]), Some(true)),
        (process("'{a, b} <= c;", ["a", "b"]), Some(false)),
        (nets("assign '{a, b} = c;"), None),
        (nets("assign a_t'{a, b} = c;"), None),
    ]
    .into_iter()
    .enumerate()
    {
        let targets = vec![("a".to_owned(), 0), ("b".to_owned(), 1)];
        assert_eq!(
            held(&source),
            (blocking, targets, "c".to_owned()),
            "{source}"
        );
        let path = work.path().join(format!("refused{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let (accepted, _) = read_by(simulator, Language::SystemVerilog, &path);
            assert!(!accepted, "{simulator} {version} now reads {source}");
        }
    }
}

/// A target has as many bits as the element it takes (IEEE 1800-2017
/// §10.9). Verilator 5.054 reads a `byte` that takes an `int`.
#[test]
fn a_narrow_member_of_a_pattern_target_is_refused_where_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "narrow-pattern-target");
    let source = "module top;\n  typedef int a_t[2];\n  int a, c[2];\n  byte y;\n  \
                  initial a_t'{a, y} = c;\nendmodule\n";
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let [diagnostic] = &found.diagnostics[..] else {
        panic!("{}", found.render());
    };
    assert_eq!(diagnostic.code, Code::Assignment);
    let at = found.design.sources().text(diagnostic.loc.unwrap());
    assert_eq!(at, Some("y"), "{}", found.render());
    let path = work.path().join("narrow.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let (accepted, stderr) = read_by(simulator, Language::SystemVerilog, &path);
        assert_eq!(
            accepted,
            *simulator == "verilator",
            "{simulator} {version}: {stderr}"
        );
    }
}
