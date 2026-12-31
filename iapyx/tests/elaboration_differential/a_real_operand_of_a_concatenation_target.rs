use super::*;

/// A module around `statement`, with a `real` of its own and one of a child.
fn module(statement: &str) -> String {
    format!(
        "module child;
  real r;
  real arr [2];
endmodule
module top;
  child u();
  real r;
  realtime x;
  real a [2];
  logic [7:0] q, p, s;
  {statement}
endmodule
"
    )
}

/// Checks that iapyx reports `statement` once at each of `operands`, each
/// the first place its text stands in the statement, and that both
/// references refuse it.
fn assert_refused(work: &Scratch, tag: usize, statement: &str, operands: &[&str]) {
    let source = module(statement);
    let parsed = Language::SystemVerilog.parse(&source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let base = source.find(statement).expect("the statement");
    let expected: Vec<_> = operands
        .iter()
        .map(|operand| {
            let start = base + statement.find(operand).expect("the operand");
            (Code::Assignment, start, start + operand.len())
        })
        .collect();
    let mut reported: Vec<_> = found
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let loc = diagnostic.loc.expect("a location");
            (diagnostic.code, loc.start as usize, loc.end as usize)
        })
        .collect();
    reported.sort_by_key(|&(_, start, _)| start);
    assert_eq!(reported, expected, "{statement}: {}", found.render());

    let path = work.path().join(format!("refused{tag}.sv"));
    fs::write(&path, &source).expect("the source");
    for (simulator, _, version) in &references() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, stderr) =
            reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
        let message = if *simulator == "iverilog" {
            "be real"
        } else {
            "Expected integral input to CONCAT"
        };
        assert!(
            !accepted && stderr.contains(message),
            "{version}: {statement}: {stderr}"
        );
    }
}

/// The operands of a concatenation are integral (IEEE 1800-2017 §11.4.12),
/// on the left of an assignment as in a value. A hierarchical name is typed
/// once it resolves.
#[test]
fn a_real_operand_of_a_concatenation_target_is_refused_at_the_operand() {
    let work = Scratch::new("iapyx-elab", "real-concatenation-target");
    let targets: [(&str, &[&str]); 8] = [
        ("{r, q}", &["r"]),
        ("{{r, p}, q}", &["r"]),
        ("{u.r, q}", &["u.r"]),
        ("{{u.r, p}, q}", &["u.r"]),
        ("{r, {q, x}}", &["r", "x"]),
        ("{u.r, {q, x}}", &["u.r", "x"]),
        ("{a[0], q}", &["a[0]"]),
        ("{u.arr[1], q}", &["u.arr[1]"]),
    ];
    let mut cases = Vec::new();
    for (target, operands) in targets {
        for statement in [
            format!("initial {target} = 16'd3;"),
            format!("initial {target} <= 16'd3;"),
            format!("assign {target} = 16'd3;"),
        ] {
            cases.push((statement, operands));
        }
    }
    for statement in [
        "initial {q, u.r} += 1;",
        "initial begin force {u.r, q} = 16'd1; end",
        "initial begin assign {u.r, q} = 16'd1; end",
        "initial release {u.r, q};",
    ] {
        cases.push((statement.to_owned(), &["u.r"][..]));
    }
    for (tag, (statement, operands)) in cases.iter().enumerate() {
        assert_refused(&work, tag, statement, operands);
    }
}

/// A packed target takes a value of its width, and a `real` alone is a
/// target like any other.
#[test]
fn a_packed_concatenation_target_and_a_real_alone_are_accepted() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "packed-concatenation-target");
    for (index, statement) in [
        "initial {p, q} = 16'd3;",
        "initial {p, q} <= 16'd3;",
        "assign {p, q} = 16'd3;",
        "initial r = 3.5;",
    ]
    .into_iter()
    .enumerate()
    {
        let source = module(statement);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{statement}: {}",
            found.render()
        );
        let path = work.path().join(format!("accepted{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            assert!(accepted, "{version} refused {statement}: {stderr}");
        }
    }
}
