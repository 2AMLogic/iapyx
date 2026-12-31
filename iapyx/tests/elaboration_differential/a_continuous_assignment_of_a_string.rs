use super::*;

/// A module around `statement`, with a string of its own and one of a child.
fn module(statement: &str) -> String {
    format!(
        "module child;\n  string s;\nendmodule\nmodule top;\n  child u();\n  string s;\n  \
         int i, v;\n  wire [23:0] good, w;\n  wire [7:0] a, p, q;\n  wire [1:0] y;\n  \
         {statement}\nendmodule\n"
    )
}

/// Checks that iapyx reports `statement` once, at the last `value` in it.
fn assert_refused(statement: &str, value: &str) -> String {
    let source = module(statement);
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
    for value in ["s", format, "u.s"] {
        cases.push((format!("assign w = {value};"), value));
        cases.push((format!("wire [23:0] n = {value};"), value));
    }
    cases.extend(
        [
            "assign good = \"abc\", w = s;",
            "assign w[7:0] = s;",
            "assign {p, q} = s;",
        ]
        .map(|statement| (statement.to_owned(), "s")),
    );
    for (index, (statement, value)) in cases.iter().enumerate() {
        let source = assert_refused(statement, value);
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

/// A concatenation target takes no string in a procedure either. Icarus
/// Verilog 13.0 stops on an assertion of its own there, so no reference is
/// asked.
#[test]
fn a_string_assigned_to_a_packed_select_or_concatenation_in_a_procedure_is_refused() {
    for statement in ["initial {p, q} = s;", "initial w[7:0] = s;"] {
        assert_refused(statement, "s");
    }
}

/// A string literal, a byte of a string and a packed value are integral
/// (IEEE 1800-2017 §6.16, §11.5.1), and a packed net takes each.
#[test]
fn an_integral_value_beside_a_string_is_assigned_to_a_packed_net() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "continuous-integral-assignment");
    for (index, statement) in [
        "assign w = \"abc\";",
        "assign w = s[0];",
        "assign w = a;",
        "assign y = a[i+:2];",
    ]
    .into_iter()
    .enumerate()
    {
        let source = module(statement);
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        assert!(found.diagnostics.is_empty(), "{}", found.render());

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
