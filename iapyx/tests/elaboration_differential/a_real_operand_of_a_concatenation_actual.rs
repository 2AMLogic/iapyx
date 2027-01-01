use super::*;

/// A module around `item`, with outputs of 16 and 24 bits and of a `real`,
/// as ports and as task arguments, and a child with each task.
fn module(item: &str) -> String {
    format!(
        "module sub(output logic [15:0] o);
  initial o = 0;
endmodule
module sub24(output logic [23:0] o);
  initial o = 0;
endmodule
module subreal(output real o);
  initial o = 0;
endmodule
module child;
  real r;
  task t(output logic [15:0] o); o = 0; endtask
endmodule
module top;
  child u();
  real r, s;
  real a [2];
  logic [7:0] q, p;
  task t(output logic [15:0] o); o = 0; endtask
  task t24(output logic [23:0] o); o = 0; endtask
  task treal(output real o); o = 0; endtask
  {item}
endmodule
"
    )
}

/// The operands of a concatenation that a port or an output argument drives
/// are integral (IEEE 1800-2017 §11.4.12, §13.5.1, §23.3.3). Each `real` one
/// is reported once, where it stands, and both references refuse it.
#[test]
fn a_real_operand_of_a_concatenation_actual_is_refused_at_the_operand() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "real-concatenation-actual");
    let actuals: [(&str, u32, &[&str]); 5] = [
        ("{r, q}", 16, &["r"]),
        ("{{r, p}, q}", 24, &["r"]),
        ("{u.r, q}", 16, &["u.r"]),
        ("{r, {q, s}}", 16, &["r", "s"]),
        ("{a[0], q}", 16, &["a[0]"]),
    ];
    let mut cases = Vec::new();
    for (actual, width, operands) in actuals {
        let suffix = if width == 24 { "24" } else { "" };
        cases.push((format!("sub{suffix} m({actual});"), operands));
        cases.push((format!("initial t{suffix}({actual});"), operands));
    }
    cases.push(("initial u.t({u.r, q});".to_owned(), &["u.r"][..]));
    for (tag, (item, operands)) in cases.iter().enumerate() {
        let source = module(item);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let base = source.find(item.as_str()).expect("the item");
        let expected: Vec<_> = operands
            .iter()
            .map(|operand| {
                // Past the name of the task, which may hold the same text.
                let actual = item.find('{').expect("the actual");
                let start = base + actual + item[actual..].find(operand).expect("the operand");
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
        assert_eq!(reported, expected, "{item}: {}", found.render());

        let path = work.path().join(format!("refused{tag}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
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
                "{version}: {item}: {stderr}"
            );
        }
    }
}

/// A packed actual takes the output, through a hierarchy too, and a `real`
/// alone takes a `real` output.
#[test]
fn a_packed_concatenation_actual_and_a_real_alone_are_accepted() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "packed-concatenation-actual");
    for (tag, item) in [
        "sub m({p, q});",
        "initial t({p, q});",
        "subreal m(r);",
        "initial treal(r);",
        "initial u.t({p, q});",
    ]
    .into_iter()
    .enumerate()
    {
        let source = module(item);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{item}: {}", found.render());
        let path = work.path().join(format!("accepted{tag}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            assert!(accepted, "{version} refused {item}: {stderr}");
        }
    }
}
