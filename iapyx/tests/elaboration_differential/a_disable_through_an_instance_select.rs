use super::*;

/// A `disable` through the select of an element of an array of instances,
/// `disable a[1].b;`, is a `disable_statement` whose block is a
/// `hierarchical_identifier` (IEEE 1800-2017 A.6.5, A.9.3; IEEE 1364-2005
/// A.6.5, A.9.3): Icarus Verilog 13.0 reads it in either generation and
/// ends the block `b` of `a[1]` alone, where Verilator 5.054 refuses it,
/// `Node of type CELLREF referenced by disable`. The parser reads it in
/// either language, and elaboration reports what it reports for any
/// `disable` through a hierarchy. A select after the last name names no
/// block: both references refuse `disable b[0];`, and the parser reports
/// it at the select.
#[test]
fn a_disable_through_an_instance_select_is_read_by_icarus_and_refused_by_verilator() {
    let references = references();
    let work = Scratch::new("iapyx-elab", "disable-instance-select");
    const PROGRAM: &str = concat!(
        "module leaf; integer c = 0;",
        " initial begin : b forever begin c = c + 1; #5; end end endmodule\n",
        "module top; leaf a[1:0]();\n",
        "  initial begin\n",
        "    #12 disable a[1].b;\n",
        "    #10 $display(\"c=%0d %0d\", a[0].c, a[1].c);\n",
        "    $finish(0);\n",
        "  end\n",
        "endmodule\n",
    );
    const SELECTED: &str = concat!(
        "module top; integer c = 0;",
        " initial begin : b disable b[0]; c = 1; end endmodule\n",
    );
    // What elaboration reports, read as IEEE 1800 and as Verilog-2005.
    for language in [Language::SystemVerilog, Language::Verilog2005] {
        let parsed = language.parse(PROGRAM);
        assert!(parsed.is_ok(), "{}", parsed.render("top.sv"));
        let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
        let reported: Vec<String> = found
            .diagnostics
            .iter()
            .map(|diagnostic| {
                let position = diagnostic
                    .loc
                    .and_then(|loc| found.design.position(loc))
                    .expect("a position")
                    .to_string();
                let place = position.strip_prefix("top.sv:").unwrap_or(&position);
                format!("{place}: {}", diagnostic.message)
            })
            .collect();
        assert_eq!(
            reported,
            [format!(
                "4:9: a hierarchical reference in a disable ({}) is not elaborated yet",
                Section::Names.citation()
            )],
            "{language:?}: {}",
            found.render()
        );
    }
    let parsed = Language::SystemVerilog.parse(SELECTED);
    assert_eq!(
        parsed.render("top.sv"),
        "top.sv:1:55: error: the name of a block or a task a `disable` names takes no select \
         after it\n"
    );
    assert_eq!(
        parsed.syntax().text(),
        SELECTED,
        "the tree does not round-trip"
    );

    let source = work.path().join("top.sv");
    fs::write(&source, PROGRAM).expect("the source");
    let selected = work.path().join("selected.sv");
    fs::write(&selected, SELECTED).expect("the source");
    for (index, (simulator, _, version)) in references.iter().enumerate() {
        let flags = reference_flags(simulator, Language::SystemVerilog);
        let (accepted, printed) = reference_stderr(
            simulator,
            &flags,
            &source,
            &work.path().join(format!("case{index}.vvp")),
        );
        if *simulator == "iverilog" {
            assert!(accepted, "{simulator} {version} refuses it: {printed}");
            for generation in ["-g2012", "-g2005"] {
                let ran = run_iverilog_as(generation, &source, work.path(), index)
                    .unwrap_or_else(|error| panic!("{simulator} {version} {generation}: {error}"));
                assert_eq!(
                    lines(&ran),
                    ["c=5 3"],
                    "{simulator} {version} {generation}: {ran}"
                );
            }
        } else {
            assert!(
                !accepted && printed.contains("Node of type CELLREF referenced by disable"),
                "{simulator} {version} reads it otherwise: {printed}"
            );
        }
        // The select after the last name: each reference refuses it.
        let (accepted, printed) = reference_stderr(
            simulator,
            &flags,
            &selected,
            &work.path().join(format!("selected{index}.vvp")),
        );
        let refused = match *simulator {
            "iverilog" => "Cannot find scope b['sd0] in top.b",
            _ => "Node of type CELLARRAYREF 'b' referenced by disable",
        };
        assert!(
            !accepted && printed.contains(refused),
            "{simulator} {version} reads `disable b[0];` otherwise: {printed}"
        );
    }
}
