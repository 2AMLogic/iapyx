//! The genvar of a generate loop as the label of a block of a process of the
//! loop's block (#1064).

use super::*;

/// `line:column` of the byte `at` of `source`.
fn line_column(source: &str, at: usize) -> String {
    let line = source[..at].matches('\n').count() + 1;
    let column = at - source[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
    format!("{line}:{column}")
}

/// The errors elaboration reports for `source` read as `language`, each as
/// `line:column` and message.
fn errors(source: &str, language: Language) -> Result<Vec<(String, String)>, String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    Ok(found
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .map(|diagnostic| {
            let position = diagnostic
                .loc
                .and_then(|loc| found.design.position(loc))
                .expect("an error stands somewhere")
                .to_string();
            let place = position.strip_prefix("top.sv:").unwrap_or(&position);
            (place.to_owned(), diagnostic.message.clone())
        })
        .collect())
}

/// Each generate block of a loop generate construct declares an implicit
/// localparam with the name of the loop index (IEEE 1800-2017 §27.4), a
/// parameter of the block name space of that block, which is a scope of its
/// own (§3.13, §23.9). A named block of a process written directly in the
/// loop's block is a name of that scope too, so a label that spells the
/// genvar declares the name a second time in one name space. Verilator
/// 5.054 refuses each program and Icarus Verilog 13.0 reads it: with the
/// genvar declared apart for the loop, read as Verilog-2005 and as
/// SystemVerilog, and with the genvar declared in the header of the loop,
/// which SystemVerilog alone writes. Elaboration reports the label as
/// declared twice, as the standard gives. With a label that spells no name
/// of the block, the three read each program.
#[test]
fn a_loop_genvar_as_a_block_label_is_refused_as_verilator_refuses_it_where_icarus_reads_it() {
    use Language::{SystemVerilog, Verilog2005};
    const BOTH: &[Language] = &[Verilog2005, SystemVerilog];
    const SV: &[Language] = &[SystemVerilog];
    const TWICE: &str = "`i` is declared twice in one scope";
    // Each loop: how it declares its genvar, with the header that reads it,
    // the languages its program is written in, and what Verilator 5.054
    // refuses the program with.
    const LOOPS: [(&str, &str, &[Language], &str); 2] = [
        (
            "the genvar declared apart for the loop",
            "genvar i;\n  for (i = 0; i < 1; i = i + 1) begin : b\n",
            BOTH,
            "Found definition of 'i' as a BEGIN but expected a variable",
        ),
        (
            "the genvar declared in the header of the loop",
            "for (genvar i = 0; i < 1; i++) begin : b\n",
            SV,
            "Variable has same name as block: 'i'",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "loop-genvar-block-label");
    let mut failures = Vec::new();
    let mut index = 0;
    for (declared, header, written, refused) in LOOPS {
        for label in ["i", "j"] {
            for language in written {
                let source = format!(
                    "module top;\n  {header}    initial begin : {label} ; end\n  end\nendmodule\n"
                );
                let spelled = label == "i";
                let at = format!("{declared}, label `{label}`, read as {language:?}");
                let expected: Vec<(String, String)> = spelled
                    .then(|| {
                        let block = format!("begin : {label} ;");
                        let found = source
                            .find(&block)
                            .expect("the block is written in the source");
                        (
                            line_column(&source, found + "begin : ".len()),
                            TWICE.to_owned(),
                        )
                    })
                    .into_iter()
                    .collect();
                match errors(&source, *language) {
                    Ok(reported) if reported == expected => {}
                    other => failures.push(format!("{at}: wanted {expected:?}, iapyx: {other:?}")),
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
                    let read = *simulator == "iverilog" || !spelled;
                    if read && !accepted {
                        failures.push(format!(
                            "{at}: {simulator} {version} refused it: {printed:?}"
                        ));
                    } else if !read && (accepted || !printed.contains(refused)) {
                        failures.push(format!(
                            "{at}: {simulator} {version} accepted {accepted}, printed \
                             {printed:?}, wanted `{refused}`"
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
