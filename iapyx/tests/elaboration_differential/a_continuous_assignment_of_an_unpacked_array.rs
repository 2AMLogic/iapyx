use super::*;

/// A continuous assignment and a net declaration assignment take a value
/// assignment-compatible with the net, as a procedural assignment does
/// (IEEE 1800-2017 §6.22.2, §7.6, §10.3).
#[test]
fn an_incompatible_continuous_assignment_of_an_unpacked_array_is_refused() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "continuous-array-assignment");
    let declarations = concat!(
        "  wire [3:0] a [0:1];\n",
        "  wire [3:0] d [0:2];\n",
        "  wire [7:0] e [0:1];\n",
        "  wire [7:0] p, q;\n",
    );
    // Each statement, and the value the one error stands at.
    for (index, (statement, value)) in [
        ("assign a = p;", "p"),
        ("assign p = a;", "a"),
        ("assign a = d;", "d"),
        ("assign a = e;", "e"),
        ("assign q = p, a = p;", "p"),
        ("wire [7:0] r = a;", "a"),
        // Icarus Verilog 13.0 refuses this form whatever the value.
        ("wire [3:0] r [0:1] = p;", "p"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!("module top;\n{declarations}  {statement}\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{statement}: {}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Assignment, "{statement}");
        let loc = diagnostic.loc.expect("a location");
        // The value is the last thing the statement writes.
        let end = source.rfind(';').expect("the statement");
        assert_eq!(
            (loc.start as usize, loc.end as usize),
            (end - value.len(), end),
            "{statement}: {}",
            found.render()
        );

        let path = work.path().join(format!("refused{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) = reference_stderr(
                simulator,
                &flags,
                &path,
                &work.path().join(format!("refused{index}.vvp")),
            );
            assert!(
                !accepted,
                "{simulator} {version} accepted {statement}: {stderr}"
            );
        }
    }
}

/// Equivalent element types and equal lengths are compatible whatever the
/// bounds (IEEE 1800-2017 §6.22.2, §7.6), and a word of an array converts as
/// any packed value does.
#[test]
fn a_compatible_continuous_assignment_of_an_unpacked_array_is_read() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "continuous-array-assignment-read");
    let source = concat!(
        "module top;\n",
        "  wire [3:0] d [3:2];\n",
        "  wire [3:0] a [0:1];\n",
        "  wire [4:1] n [0:1];\n",
        "  wire [3:0] w [0:1];\n",
        "  wire [7:0] p;\n",
        "  wire [7:0] pair = {a[0], a[1]};\n",
        "  wire [1:0] q;\n",
        "  assign d[3] = 4'h5;\n",
        "  assign d[2] = 4'h9;\n",
        "  assign a = d;\n",
        "  assign n = a;\n",
        "  assign w = d;\n",
        "  assign p = a[0];\n",
        "  assign q = a[1];\n",
        "  initial #1 $display(\"a=%h%h n=%h%h w=%h%h p=%h q=%h pair=%h\",\n",
        "                      a[0], a[1], n[0], n[1], w[0], w[1], p, q, pair);\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());

    let path = work.path().join("accepted.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        let printed = match *simulator {
            "iverilog" => run_iverilog(&path, work.path(), 0),
            _ => run_verilator(&path, work.path(), 0),
        }
        .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
        assert_eq!(
            lines(&printed),
            ["a=59 n=59 w=59 p=05 q=1 pair=59"],
            "{simulator} {version}"
        );
    }
}

/// A net declaration assignment takes a whole compatible array (IEEE
/// 1800-2017 Annex A.2.4, §7.6). Icarus Verilog 13.0 does not parse the form.
#[test]
fn a_declaration_assignment_of_an_unpacked_net_is_read_as_verilator_reads_it() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "array-net-declaration-assignment");
    let source = concat!(
        "module top;\n",
        "  wire [3:0] d [3:2];\n",
        "  wire [3:0] w [0:1] = d;\n",
        "  assign d[3] = 4'h5;\n",
        "  assign d[2] = 4'h9;\n",
        "  initial #1 $display(\"w=%h%h\", w[0], w[1]);\n",
        "endmodule\n",
    );
    let parsed = Language::SystemVerilog.parse(source);
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    assert!(found.diagnostics.is_empty(), "{}", found.render());
    assert!(found.design.is_complete());

    let path = work.path().join("accepted.sv");
    fs::write(&path, source).expect("the source");
    for (simulator, _, version) in &references {
        if *simulator == "iverilog" {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, _) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            assert!(!accepted, "{simulator} {version} now reads the program");
        } else {
            let printed = run_verilator(&path, work.path(), 0)
                .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
            assert_eq!(lines(&printed), ["w=59"], "{simulator} {version}");
        }
    }
}

/// The same braces that concatenate bits for a packed net give the
/// elements of an unpacked array here (IEEE 1800-2017 §10.10). Verilator
/// reads both forms. Icarus Verilog fails at elaboration for the explicit
/// assignment and at parsing for the declaration.
#[test]
fn an_unpacked_array_concatenation_on_a_net_is_reported_at_the_braces() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "net-array-concatenation");
    for (index, (statement, icarus_error)) in [
        (
            "wire [3:0] a [0:1]; assign a = {x, y};",
            "during elaboration",
        ),
        ("wire [3:0] a [0:1] = {x, y};", "syntax error"),
    ]
    .into_iter()
    .enumerate()
    {
        let source = format!(
            "module top;\n  wire [3:0] x = 4'd1, y = 4'd2;\n  {statement}\n  \
             initial #1 $display(\"a=%h%h\", a[0], a[1]);\nendmodule\n"
        );
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{statement}: {}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Unsupported);
        assert_eq!(diagnostic.section, Some(Section::SvAssignments));
        assert_eq!(
            found.design.sources().text(diagnostic.loc.unwrap()),
            Some("{x, y}")
        );
        assert!(!found.design.is_complete());

        let path = work.path().join(format!("braces{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            if *simulator == "iverilog" {
                let flags = reference_flags(simulator, Language::SystemVerilog);
                let (accepted, stderr) =
                    reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
                assert!(
                    !accepted && stderr.contains(icarus_error),
                    "{version}: {stderr}"
                );
            } else {
                let printed = run_verilator(&path, work.path(), index)
                    .unwrap_or_else(|error| panic!("{simulator} {version}: {error}"));
                assert_eq!(lines(&printed), ["a=12"], "{simulator} {version}");
            }
        }
    }
}

/// A part-select needs constant bounds, and a bit select leaves no
/// dimension to select again (IEEE 1800-2017 §11.5.1, Annex A.8.4).
/// These errors are inside the value even when both sides are packed.
#[test]
fn a_bad_select_in_the_value_of_a_net_assignment_is_reported() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "net-value-selects");
    for (index, (statement, at)) in [
        ("assign q = x[0][0];", "[0]"),
        ("wire r = x[idx[0+:2]:0];", "idx[0+:2]"),
    ]
    .into_iter()
    .enumerate()
    {
        let source =
            format!("module top;\n  wire [3:0] x, idx; wire q;\n  {statement}\nendmodule\n");
        let parsed = Language::SystemVerilog.parse(&source);
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let [diagnostic] = &found.diagnostics[..] else {
            panic!("{statement}: {}", found.render());
        };
        assert_eq!(diagnostic.code, Code::Assignment);
        let loc = diagnostic.loc.expect("the offending select or bound");
        assert_eq!(loc.start as usize, source.rfind(at).unwrap());
        assert_eq!(found.design.sources().text(loc), Some(at));

        let path = work.path().join(format!("select{index}.sv"));
        fs::write(&path, &source).expect("the source");
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, Language::SystemVerilog);
            let (accepted, stderr) =
                reference_stderr(simulator, &flags, &path, &work.path().join("case.vvp"));
            assert!(
                !accepted,
                "{simulator} {version} accepted {statement}: {stderr}"
            );
        }
    }
}
