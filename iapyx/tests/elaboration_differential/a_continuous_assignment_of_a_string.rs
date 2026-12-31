use super::*;

/// A module around `statement`, with a string of its own and one of a child.
fn module(packed_kind: &str, statement: &str) -> String {
    format!(
        "module child;
  string s;
  int v;
  {packed_kind} [7:0] p;
endmodule
module top;
  child u();
  string s, dst;
  int i, v;
  {packed_kind} [23:0] good, w;
  {packed_kind} [7:0] a, p, q;
  {packed_kind} [1:0] y;
  {statement}
endmodule
"
    )
}

/// Checks that iapyx reports `statement` once, at the last `value` in it.
fn assert_refused(packed_kind: &str, statement: &str, value: &str) -> String {
    let source = module(packed_kind, statement);
    let parsed = Language::SystemVerilog.parse(&source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let [diagnostic] = &found.diagnostics[..] else {
        panic!("{statement}: {}", found.render());
    };
    assert_eq!(diagnostic.code, Code::Assignment, "{statement}");
    let loc = diagnostic.loc.expect("a location");
    let start = source.rfind(value).expect("the value");
    assert_eq!(
        (loc.start as usize, loc.end as usize),
        (start, start + value.len()),
        "{statement}: {}",
        found.render()
    );
    source
}

/// A value of type `string` takes an explicit conversion to reach a packed
/// net (IEEE 1800-2017 §6.16, §6.22, §10.3). Icarus Verilog 13.0 refuses
/// each. Verilator 5.054 only warns that the widths differ.
#[test]
fn a_string_assigned_to_a_packed_net_is_refused() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "continuous-string-assignment");
    let format = "$sformatf(\"%0d\", v)";
    let mut cases = Vec::new();
    // A name of a child inside the value resolves after the assignment is
    // lowered.
    let child_format = "$sformatf(\"%0d\", u.v)";
    for value in ["s", format, "u.s", child_format, "{u.s}", "{2{u.s}}"] {
        cases.push((format!("assign w = {value};"), value));
        cases.push((format!("wire [23:0] n = {value};"), value));
    }
    cases.extend(
        [
            "assign good = \"abc\", w = s;",
            "assign w[7:0] = s;",
            "assign {p} = s;",
            "assign {p, q} = s;",
            "assign {u.p, q[7:0]} = s;",
        ]
        .map(|statement| (statement.to_owned(), "s")),
    );
    for (index, (statement, value)) in cases.iter().enumerate() {
        let source = assert_refused("wire", statement, value);
        let path = work.path().join(format!("refused{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            if *simulator == "iverilog" {
                assert!(
                    !accepted && stderr.contains("cannot be implicitly cast"),
                    "{version}: {statement}: {stderr}"
                );
            } else {
                assert!(
                    accepted && stderr.contains("WIDTHTRUNC"),
                    "{version}: {statement}: {stderr}"
                );
            }
        }
    }
}

/// Packed selects and concatenations also require a cast in a procedure.
/// Icarus Verilog 13.0 aborts on the procedural concatenation, so these
/// checks assert the iapyx diagnostic and its span.
#[test]
fn a_string_assigned_to_a_packed_select_or_concatenation_in_a_procedure_is_refused() {
    for statement in [
        "initial {p, q} = s;",
        "initial w[7:0] = s;",
        "initial {dst[0], q} = s;",
        "initial {q, s[0]} = s;",
    ] {
        assert_refused("logic", statement, "s");
    }
}

/// Braces around a packed part beside a `string` part take no `string`: the
/// packed part asks a cast of it (IEEE 1800-2017 §6.16). Verilator 5.054
/// reads each. Icarus Verilog 13.0 refuses the continuous form where both
/// parts have a simple name and aborts on the procedural forms, so it gives no
/// verdict on those.
#[test]
fn a_string_assigned_to_braces_around_a_packed_and_a_string_part_is_refused() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "mixed-concatenation-target");
    let statements = [
        "assign {q, dst} = s;",
        "initial {q, dst} = s;",
        "initial {q, dst} <= s;",
        "initial {{q, dst}} = s;",
        "initial {{dst}, q} = s;",
        "initial {{q, dst}, dst} = s;",
        "initial {dst[0], dst} = s;",
        "initial {u.p, dst} = s;",
        "initial {q, u.s} = s;",
        "assign {q, u.s} = s;",
        "initial {{q}, {u.s}} <= s;",
    ];
    for (index, statement) in statements.into_iter().enumerate() {
        let source = assert_refused("logic", statement, "s");
        let path = work.path().join(format!("refused{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            if *simulator == "verilator" {
                assert!(accepted, "{version}: {statement}: {stderr}");
            } else if statement == "assign {q, dst} = s;" {
                assert!(
                    !accepted && stderr.contains("cannot be implicitly cast"),
                    "{version}: {statement}: {stderr}"
                );
            }
        }
    }
}

/// Braces around `string` parts alone take a `string`.
#[test]
fn braces_around_string_parts_take_a_string() {
    for statement in [
        "initial {dst, s} = s;",
        "initial {dst, s} <= s;",
        "assign {dst, s} = s;",
        "initial {{dst}, u.s} = s;",
    ] {
        let source = module("logic", statement);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(
            found.diagnostics.is_empty(),
            "{statement}: {}",
            found.render()
        );
    }
}

/// A string literal, a byte of a string and a packed value are integral
/// (IEEE 1800-2017 §6.16, §11.5.1), and a packed net takes each.
#[test]
fn an_integral_value_beside_a_string_is_assigned_to_a_packed_net() {
    assert_accepted(
        "continuous-integral-assignment",
        "wire",
        &[
            "assign w = \"abc\";",
            "assign w = s[0];",
            "assign w = a;",
            "assign y = a[i+:2];",
        ],
    );
}

#[test]
fn a_braced_string_target_takes_a_string_in_either_assignment() {
    assert_accepted(
        "braced-string-target",
        "logic",
        &[
            "initial {dst} = s;",
            "assign {dst} = s;",
            "initial {{u.s}} = s;",
            "string names[2]; initial {names[0]} = s;",
            "assign {dst} = u.s;",
            "wire [7:0] m [2], word; assign {m[0]} = word;",
        ],
    );
}

#[test]
fn packed_procedural_targets_take_an_integral_value() {
    assert_accepted(
        "packed-variable-targets",
        "logic",
        &["initial {p, q} = 16'd42;", "initial w[7:0] = 8'd42;"],
    );
}

/// Braces around a destination that is no packed value still have their
/// value checked, both as a whole and inside (IEEE 1800-2017 §7.6, §11.5.1).
#[test]
fn braces_around_an_unpacked_destination_keep_the_errors_of_the_value() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "braced-unpacked-target");
    let arrays = "wire [7:0] m [2], src [4]; wire [7:0] word;";
    for (index, (assignment, value)) in [
        ("assign {m} = src;", "src"),
        ("assign {m} = word[0 +: 0];", "[0 +: 0]"),
    ]
    .into_iter()
    .enumerate()
    {
        let statement = format!("{arrays} {assignment}");
        let source = assert_refused("wire", &statement, value);
        let path = work.path().join(format!("refused{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            assert!(!accepted, "{simulator} {version}: {assignment}: {stderr}");
        }
    }
}

/// A name that leads nowhere is the one error: nothing is known of the type
/// it would have given the braces around it, or the value.
#[test]
fn a_missing_hierarchical_name_is_reported_alone() {
    for statement in [
        "assign {u.missing} = s;",
        "initial {u.missing} = s;",
        "assign {dst, u.missing} = s;",
        "assign w = {u.missing};",
        "wire [23:0] n = $sformatf(\"%0d\", u.missing);",
    ] {
        let source = module("wire", statement);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{statement}: {}", found.render());
        };
        assert_ne!(diagnostic.code, Code::Assignment, "{statement}");
    }
}

/// A call of a `void` function gives no value (IEEE 1800-2017 §13.4.1). The
/// call is reported, and the assignment it stands in is not reported again.
#[test]
fn a_void_call_as_the_value_of_an_assignment_is_reported_once() {
    for statement in [
        "function void f(); endfunction wire n = f();",
        "function void f(); endfunction assign a = f();",
        "function void f(); endfunction logic n; initial n = f();",
    ] {
        let source = module("wire", statement);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{statement}: {}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Call, "{statement}");
    }
}

fn assert_accepted(tag: &str, packed_kind: &str, statements: &[&str]) {
    let references = references();
    let work = Scratch::new("iapyx-elab", tag);
    for (index, statement) in statements.iter().enumerate() {
        let source = module(packed_kind, statement);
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
            assert!(
                accepted,
                "{simulator} {version} refused {statement}: {stderr}"
            );
        }
    }
}
