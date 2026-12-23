//! A block label in the body of a task or a function hides a name of the
//! scope around the subroutine (#1058).

use super::*;

/// `line:column` of the byte `at` of `source`.
fn line_column(source: &str, at: usize) -> String {
    let line = source[..at].matches('\n').count() + 1;
    let column = at - source[..at].rfind('\n').map_or(0, |newline| newline + 1) + 1;
    format!("{line}:{column}")
}

/// Where the first `needle` of `source` stands, as `line:column`.
fn place(source: &str, needle: &str) -> String {
    line_column(
        source,
        source
            .find(needle)
            .expect("`needle` is written in the source"),
    )
}

/// Where the label `name` of the first block written `begin : name ;` of
/// `source` stands, as `line:column`.
fn label(source: &str, name: &str) -> String {
    let written = format!("begin : {name} ;");
    line_column(
        source,
        source
            .find(&written)
            .expect("the label is written in the source")
            + "begin : ".len(),
    )
}

/// The errors elaboration reports, each as `line:column: message`.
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

/// The label of a named block is a name of the scope the block is declared
/// in (IEEE 1800-2017 §3.13 f), §23.9)). For a block of the body of a task
/// or a function that is the scope of the subroutine, which the module or
/// the generate block around it encloses: a genvar, an instance, a generate
/// block or a function of that enclosing scope whose name the label spells
/// is hidden there. Verilator 5.054 and Icarus Verilog 13.0 read each such
/// program, read as Verilog-2005 where it is one, and elaboration reads it.
/// One whose label spells a typedef Verilator 5.054 reads and Icarus
/// Verilog 13.0 refuses with a syntax error; elaboration reports the typedef
/// alone, as a construct not elaborated yet, and the label not at all. A
/// label that spells a genvar of the scope the block itself is declared in,
/// beside a process of the module or of a generate block, both references
/// refuse, and elaboration reports it as declared twice; a formal argument,
/// a variable of the function and a sibling block
/// `tests/elaboration_differential.rs::a_block_name_of_a_function_is_declared_in_one_scope_whichever_the_caller`
/// holds beside the references.
#[test]
fn a_block_label_of_a_subroutine_body_is_read_as_the_references_read_it() {
    use Language::{SystemVerilog, Verilog2005};
    const BOTH: &[Language] = &[Verilog2005, SystemVerilog];
    const SV: &[Language] = &[SystemVerilog];
    const SUB: &str = "module sub; endmodule\n";
    const TYPEDEF: &str = "a typedef (IEEE 1800 clause 6) is not elaborated yet";
    const TWICE: &str = "`g` is declared twice in one scope";
    const ICARUS: &str = "'g' has already been declared in this scope";
    const VERILATOR: &str = "Block has the same name as variable: 'g'";
    // The subroutine whose body declares the block `T`, and what calls it.
    const SUBROUTINES: [(&str, &str, &str); 2] = [
        (
            "a function",
            "function automatic integer f;\n    input integer k;\n    \
             begin : T integer r; r = k; f = r; end\n  endfunction\n",
            "integer p;\n  initial p = f(1);\n",
        ),
        (
            "a task",
            "task automatic t;\n    input integer k;\n    \
             begin : T integer r; r = k; end\n  endtask\n",
            "initial t(1);\n",
        ),
    ];
    // What the module around the subroutine declares as `T`.
    const IN_MODULE: [(&str, &str, &[Language]); 5] = [
        ("a genvar", "genvar T;\n  ", BOTH),
        ("an instance", "sub T();\n  ", BOTH),
        (
            "a generate block",
            "generate if (1) begin : T end endgenerate\n  ",
            BOTH,
        ),
        (
            "a function",
            "function integer T;\n    input integer a;\n    T = a;\n  endfunction\n  ",
            BOTH,
        ),
        ("a typedef", "typedef logic [3:0] T;\n  ", SV),
    ];
    // What the generate block around the subroutine declares as `T`. A
    // generate region does not nest, so its block is written without the
    // keyword, which is of IEEE 1800.
    const IN_GENERATE: [(&str, &str, &[Language]); 5] = [
        ("a genvar", "genvar T;\n  ", BOTH),
        ("an instance", "sub T();\n  ", BOTH),
        ("a generate block", "if (1) begin : T end\n  ", SV),
        (
            "a function",
            "function integer T;\n    input integer a;\n    T = a;\n  endfunction\n  ",
            BOTH,
        ),
        ("a typedef", "typedef logic [3:0] T;\n  ", SV),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "block-label-subroutine-body");
    let mut failures = Vec::new();
    let mut index = 0;
    for (within, open, close, declared) in [
        ("the module", "module top;\n  ", "endmodule\n", &IN_MODULE),
        (
            "a generate block",
            "module top;\n  generate if (1) begin : b\n    ",
            "  end endgenerate\nendmodule\n",
            &IN_GENERATE,
        ),
    ] {
        for (kind, subroutine, call) in SUBROUTINES {
            for (what, declaration, written) in declared {
                for language in *written {
                    let source = format!("{SUB}{open}{declaration}{subroutine}{call}{close}");
                    let at = format!("{what} of {within}, block of {kind}, read as {language:?}");
                    let typedef = *what == "a typedef";
                    let expected: Vec<(String, String)> = typedef
                        .then(|| (place(&source, "typedef"), TYPEDEF.to_owned()))
                        .into_iter()
                        .collect();
                    match errors(&source, *language) {
                        Ok(reported) if reported == expected => {}
                        other => {
                            failures.push(format!("{at}: wanted {expected:?}, iapyx: {other:?}"))
                        }
                    }
                    let path = work.path().join(format!("hidden{index}.sv"));
                    index += 1;
                    fs::write(&path, &source).expect("the source");
                    for (simulator, _, version) in &references {
                        let flags = reference_flags(simulator, *language);
                        let (accepted, printed) = reference_stderr(
                            simulator,
                            &flags,
                            &path,
                            &work.path().join(format!("hidden{index}.vvp")),
                        );
                        // Icarus Verilog 13.0 has no syntax for the name of
                        // a typedef where a label stands.
                        let unread = *simulator == "iverilog" && typedef;
                        match (accepted, unread) {
                            (true, false) => {}
                            (false, true) if printed.contains("syntax error") => {}
                            _ => failures.push(format!(
                                "{at}: {simulator} {version} accepted {accepted}, printed \
                                 {printed:?}"
                            )),
                        }
                    }
                }
            }
        }
    }
    // A label that spells a genvar of the scope the block itself is
    // declared in, beside a process of it: both references refuse it.
    for (within, source) in [
        (
            "the module",
            "module top;\n  genvar g;\n  initial begin : g ; end\nendmodule\n",
        ),
        (
            "a generate block",
            concat!(
                "module top;\n  generate if (1) begin : b\n    genvar g;\n",
                "    initial begin : g ; end\n  end endgenerate\nendmodule\n",
            ),
        ),
    ] {
        for language in BOTH {
            let at = format!("a genvar of {within} beside a process, read as {language:?}");
            let expected = [(label(source, "g"), TWICE.to_owned())];
            match errors(source, *language) {
                Ok(reported) if reported == expected => {}
                other => failures.push(format!("{at}: wanted {expected:?}, iapyx: {other:?}")),
            }
            let path = work.path().join(format!("twice{index}.sv"));
            index += 1;
            fs::write(&path, source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, *language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("twice{index}.vvp")),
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
