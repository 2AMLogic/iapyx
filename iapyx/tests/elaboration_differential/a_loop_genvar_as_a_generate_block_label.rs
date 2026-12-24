//! The genvar of a generate loop as the label of a generate block of the
//! loop's block, and a label of a generate block that spells another
//! declaration of the scope its construct stands in (#1070).

use super::*;

/// `line:column` of the byte `at` of `source`.
fn line_column(source: &str, at: usize) -> String {
    let line = source[..at].matches('\n').count() + 1;
    let column = at - source[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
    format!("{line}:{column}")
}

/// The byte the first `needle` of `source` stands at.
fn offset(source: &str, needle: &str) -> usize {
    source
        .find(needle)
        .expect("`needle` is written in the source")
}

/// Where the first `needle` of `source` stands, as `line:column`.
fn place(source: &str, needle: &str) -> String {
    line_column(source, offset(source, needle))
}

/// Where the label `name` of the first block written `begin : name` of
/// `source` stands, as `line:column`.
fn label(source: &str, name: &str) -> String {
    line_column(
        source,
        offset(source, &format!("begin : {name}")) + "begin : ".len(),
    )
}

/// An error elaboration reports: its `line:column`, its message and the
/// `line:column` of each of its notes.
type Error = (String, String, Vec<String>);

/// The errors elaboration reports for `source` read as `language`.
fn errors(source: &str, language: Language) -> Result<Vec<Error>, String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let place = |loc: Option<iapyx::design::Loc>| {
        loc.and_then(|loc| found.design.position(loc))
            .map(|position| position.to_string())
    };
    Ok(found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let strip = |place: String| place.strip_prefix("top.sv:").unwrap_or(&place).to_owned();
            (
                strip(place(diagnostic.loc).expect("an error stands somewhere")),
                diagnostic.message.clone(),
                diagnostic
                    .notes
                    .iter()
                    .filter_map(|note| place(Some(note.loc)))
                    .map(strip)
                    .collect(),
            )
        })
        .collect())
}

/// Each generate block of a loop generate construct declares an implicit
/// localparam with the name of the loop index (IEEE 1800-2017 §27.4), a
/// parameter of the block name space of that block (§3.13), which is a scope
/// of its own (§23.9). The label of a generate block directly in the loop's
/// block is a name of that scope too (§27.5), so a label that spells the
/// genvar declares the name a second time. The standard is with Verilator
/// 5.054, which refuses each program at the reads of the index in the loop's
/// header, and against Icarus Verilog 13.0, which reads each. The program is
/// refused whether the block is selected or not, as §27.5 gives, with the
/// block of the loop named or not, with the genvar declared apart for the
/// loop and with the genvar declared in the header of the loop, and when the
/// label is the name of the block of a nested loop over another genvar.
/// Elaboration reports the label as declared twice, with a note at the loop.
/// With a label that spells no name of the block, the three read each
/// program.
#[test]
fn a_loop_genvar_as_a_generate_block_label_is_refused_as_verilator_refuses_it_where_icarus_reads_it(
) {
    use Language::{SystemVerilog, Verilog2005};
    const BOTH: &[Language] = &[Verilog2005, SystemVerilog];
    const SV: &[Language] = &[SystemVerilog];
    const TWICE: &str = "`i` is declared twice in one scope";
    const VERILATOR: &str = "Found definition of 'i' as a GENBLOCK but expected a variable";
    // Each loop: what the module declares before it, the header of the loop
    // with the opening of its block, the languages its program is written
    // in.
    const LOOPS: [(&str, &str, &str, &[Language]); 3] = [
        (
            "the genvar declared apart for the loop",
            "genvar i, k;\n  ",
            "for (i = 0; i < 1; i = i + 1) begin : b",
            BOTH,
        ),
        (
            "the genvar declared in the header of the loop",
            "genvar k;\n  ",
            "for (genvar i = 0; i < 1; i++) begin : b",
            SV,
        ),
        (
            "the block of the loop written without a name",
            "genvar i, k;\n  ",
            "for (i = 0; i < 1; i = i + 1) begin",
            BOTH,
        ),
    ];
    // What names the genvar in the loop's block, written `{label}` for its
    // name: the block of a conditional that is taken and one that is not, an
    // arm of a `case`, and the block of a nested loop over another genvar.
    const BLOCKS: [(&str, &str); 4] = [
        (
            "the block of a conditional that is taken",
            "if (1) begin : {label} end\n",
        ),
        (
            "the block of a conditional that is not taken",
            "if (0) begin : {label} end\n",
        ),
        (
            "an arm of a `case`",
            "case (1) 1: begin : {label} end endcase\n",
        ),
        (
            "the block of a nested loop over another genvar",
            "for (k = 0; k < 1; k = k + 1) begin : {label}\n    end\n",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "loop-genvar-generate-label");
    let mut failures = Vec::new();
    let mut index = 0;
    for (looped, declared, header, written) in LOOPS {
        for (what, block) in BLOCKS {
            for label in ["i", "j"] {
                let item = block.replace("{label}", label);
                let source =
                    format!("module top;\n  {declared}{header}\n    {item}  end\nendmodule\n");
                for language in written {
                    let at = format!(
                        "{what} of a loop with {looped}, label `{label}`, read as {language:?}"
                    );
                    let spelled = label == "i";
                    let expected: Vec<Error> = spelled
                        .then(|| {
                            (
                                self::label(&source, label),
                                TWICE.to_owned(),
                                vec![place(&source, "for (")],
                            )
                        })
                        .into_iter()
                        .collect();
                    match errors(&source, *language) {
                        Ok(reported) if reported == expected => {}
                        other => {
                            failures.push(format!("{at}: wanted {expected:?}, iapyx: {other:?}"))
                        }
                    }
                    let path = work.path().join(format!("loop{index}.sv"));
                    index += 1;
                    fs::write(&path, &source).expect("the source");
                    for (simulator, _, version) in &references {
                        let flags = reference_flags(simulator, *language);
                        let (accepted, printed) = reference_stderr(
                            simulator,
                            &flags,
                            &path,
                            &work.path().join(format!("loop{index}.vvp")),
                        );
                        // Icarus Verilog 13.0 reads each program; Verilator
                        // 5.054 refuses the ones whose label spells the
                        // genvar.
                        let read = *simulator == "iverilog" || !spelled;
                        if read && !accepted {
                            failures.push(format!(
                                "{at}: {simulator} {version} refused it: {printed:?}"
                            ));
                        } else if !read && (accepted || !printed.contains(VERILATOR)) {
                            failures.push(format!(
                                "{at}: {simulator} {version} accepted {accepted}, printed \
                                 {printed:?}, wanted `{VERILATOR}`"
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A loop generate construct that runs no iteration makes no block, so no
/// scope holds the implicit localparam for the label of a block of its body
/// to spell (IEEE 1800-2017 §27.4). Elaboration reads the program, as
/// Icarus Verilog 13.0 does; Verilator 5.054 refuses it as it refuses the
/// block of a loop that runs.
#[test]
fn a_loop_genvar_as_a_generate_block_label_in_a_loop_of_no_iteration_is_read_as_icarus_reads_it() {
    const BOTH: &[Language] = &[Language::Verilog2005, Language::SystemVerilog];
    const VERILATOR: &str = "Found definition of 'i' as a GENBLOCK but expected a variable";
    let source = "module top;\n  genvar i;\n  for (i = 0; i < 0; i = i + 1) begin : b\n    if (1) \
                  begin : i end\n  end\nendmodule\n";
    let references = references();
    let work = Scratch::new("iapyx-elab", "loop-genvar-generate-label-none");
    let mut failures = Vec::new();
    let path = work.path().join("none.sv");
    fs::write(&path, source).expect("the source");
    for language in BOTH {
        match errors(source, *language) {
            Ok(reported) if reported.is_empty() => {}
            other => failures.push(format!(
                "read as {language:?}: wanted no error, iapyx: {other:?}"
            )),
        }
        for (simulator, _, version) in &references {
            let flags = reference_flags(simulator, *language);
            let (accepted, printed) =
                reference_stderr(simulator, &flags, &path, &work.path().join("none.vvp"));
            let read = *simulator == "iverilog";
            if read && !accepted {
                failures.push(format!("{simulator} {version} refused it: {printed:?}"));
            } else if !read && (accepted || !printed.contains(VERILATOR)) {
                failures.push(format!(
                    "{simulator} {version} accepted {accepted}, printed {printed:?}, wanted \
                     `{VERILATOR}`"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The label of a generate block is a name of the scope its construct stands
/// in (IEEE 1800-2017 §27.5, §23.9), the name space of the nets, the
/// variables, the parameters, the ports and the genvars of that scope
/// (§3.13). A label that spells one of them is declared twice, whether or
/// not the block is selected. Both references refuse each program.
/// Elaboration reports the label as declared twice, with a note at the
/// declaration.
#[test]
fn a_generate_block_label_that_spells_a_declaration_of_its_scope_is_refused_as_the_references_refuse_it(
) {
    const BOTH: &[Language] = &[Language::Verilog2005, Language::SystemVerilog];
    const TWICE: &str = "`i` is declared twice in one scope";
    const ICARUS: &str = "'i' has already been declared in this scope";
    const VERILATOR: &str = "Generate block has the same name as";
    // Each program: what the scope declares as `i`, with the text before
    // the name and the text after it, and the construct of the block that
    // spells it.
    const PROGRAMS: [(&str, &str, &str, &str); 7] = [
        (
            "a localparam",
            "localparam ",
            " = 0;\n  ",
            "if (1) begin : i end",
        ),
        (
            "a localparam, the block not selected",
            "localparam ",
            " = 0;\n  ",
            "if (0) begin : i end",
        ),
        ("a net", "wire ", ";\n  ", "if (1) begin : i end"),
        (
            "a net, the block not selected",
            "wire ",
            ";\n  ",
            "if (0) begin : i end",
        ),
        ("a genvar", "genvar ", ";\n  ", "if (1) begin : i end"),
        (
            "a localparam, the block of a loop",
            "localparam ",
            " = 0;\n  genvar k;\n  ",
            "for (k = 0; k < 1; k = k + 1) begin : i end",
        ),
        (
            "a net of the generate block the construct stands in",
            "if (1) begin : b\n    wire ",
            ";\n    ",
            "if (1) begin : i end\n  end",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-label-declared");
    let mut failures = Vec::new();
    let mut index = 0;
    for (what, before, after, construct) in PROGRAMS {
        let source = format!("module top;\n  {before}i{after}{construct}\nendmodule\n");
        let declared = line_column(&source, offset(&source, before) + before.len());
        for language in BOTH {
            let at = format!("{what}, read as {language:?}");
            let expected = [(
                self::label(&source, "i"),
                TWICE.to_owned(),
                vec![declared.clone()],
            )];
            match errors(&source, *language) {
                Ok(reported) if reported == expected => {}
                other => failures.push(format!("{at}: wanted {expected:?}, iapyx: {other:?}")),
            }
            let path = work.path().join(format!("declared{index}.sv"));
            index += 1;
            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, *language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("declared{index}.vvp")),
                );
                let refused = match *simulator {
                    "iverilog" => ICARUS,
                    _ => VERILATOR,
                };
                if accepted || !printed.contains(refused) {
                    failures.push(format!(
                        "{at}: {simulator} {version} accepted {accepted}, printed {printed:?}, \
                         wanted `{refused}`"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A label that spells no name of its scope, one name shared by the
/// alternatives of a single conditional construct, directly nested ones
/// included (IEEE 1800-2017 §27.5), a label that spells a name of an
/// enclosing scope alone, a block named as the block it stands in, and a
/// label that spells the index of an enclosing loop from a block further in,
/// which that block does not declare: the three read each program.
#[test]
fn a_generate_block_label_that_spells_no_name_of_its_scope_is_read_as_the_references_read_it() {
    const BOTH: &[Language] = &[Language::Verilog2005, Language::SystemVerilog];
    const SV: &[Language] = &[Language::SystemVerilog];
    const PROGRAMS: [(&str, &str, &[Language]); 8] = [
        (
            "a label that spells no name of the scope",
            "module top;\n  wire w;\n  if (1) begin : j end\nendmodule\n",
            BOTH,
        ),
        (
            "one name shared by the alternatives of a conditional",
            "module top;\n  localparam c = 1;\n  if (c) begin : g end else begin : g end\n\
             endmodule\n",
            BOTH,
        ),
        (
            "one name shared by the alternatives of a conditional directly nested in another",
            "module top;\n  localparam c = 1;\n  if (c) if (1) begin : h end else begin : h \
             end\nendmodule\n",
            BOTH,
        ),
        (
            "a label that spells a net of the enclosing scope alone",
            "module top;\n  wire w;\n  if (1) begin : b\n    if (1) begin : w end\n  end\n\
             endmodule\n",
            SV,
        ),
        (
            "a label that spells a genvar of the enclosing scope alone",
            "module top;\n  genvar i;\n  if (1) begin : b\n    if (1) begin : i end\n  end\n\
             endmodule\n",
            SV,
        ),
        (
            "a block named as the block it stands in",
            "module top;\n  if (1) begin : b\n    if (1) begin : b end\n  end\nendmodule\n",
            SV,
        ),
        (
            "a label that spells the index of an enclosing loop from a block further in",
            "module top;\n  genvar i;\n  for (i = 0; i < 1; i = i + 1) begin : b\n    if (1) \
             begin : c\n      if (1) begin : i end\n    end\n  end\nendmodule\n",
            BOTH,
        ),
        (
            "the block of a loop under a conditional, in the block of a loop over that genvar",
            "module top;\n  genvar i, k;\n  for (i = 0; i < 1; i = i + 1) begin : b\n    if (1) \
             for (k = 0; k < 1; k = k + 1) begin : i end\n  end\nendmodule\n",
            BOTH,
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "generate-label-accepted");
    let mut failures = Vec::new();
    let mut index = 0;
    for (what, source, written) in PROGRAMS {
        for language in written {
            let at = format!("{what}, read as {language:?}");
            match errors(source, *language) {
                Ok(reported) if reported.is_empty() => {}
                other => {
                    failures.push(format!("{at}: wanted no error, iapyx: {other:?}\n{source}"))
                }
            }
            let path = work.path().join(format!("read{index}.sv"));
            index += 1;
            fs::write(&path, source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, *language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("read{index}.vvp")),
                );
                if !accepted {
                    failures.push(format!(
                        "{at}: {simulator} {version} refused it: {printed:?}\n{source}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
