//! A part select whose bounds run against the direction of the declaration,
//! `a[1:2]` of `input [3:0] a`, in a branch of an `if` that a constant
//! condition never takes (#1071).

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

/// The errors elaboration reports for `source` read as `language`, each as
/// `line:column` and message, and what it elaborated.
fn errors(source: &str, language: Language) -> Result<(Vec<(String, String)>, Elaborated), String> {
    let parsed = language.parse(source);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    let found = elaborate(vec![SourceFile::new("top.sv", parsed)], None);
    let errors = found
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
        .collect();
    Ok((errors, found))
}

/// Every statement of the `design`, as Verilog writes it.
fn statements(design: &Design) -> String {
    (0..design.stmts().len())
        .map(|at| design.stmt_text(iapyx::design::StmtId::from(at as u32)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The module each program of the comparison is: what it declares, and the
/// one construct `body` that holds the select.
fn program(body: &str) -> String {
    format!(
        "module top(input c, input [3:0] a, output reg [3:0] y);\n  parameter P = 2;\n  {body}\n\
         endmodule\n"
    )
}

/// The first bound of a part select shall address the more significant bit
/// (IEEE 1800-2017 §11.5.1), so `a[1:2]` of `[3:0]` is refused where the
/// statement can run. Icarus Verilog 13.0 reads the same select where it
/// stands in a branch of a procedural `if` whose condition is a constant
/// the instance knows: the statement never runs, and nothing it selects is
/// read. It still refuses the `else` of a condition that is not constant,
/// the branch a constant condition takes, a condition with an unknown bit,
/// and the arm of `?:` and of `case`, which are expressions. Verilator
/// reads every form, warning `SELRANGE`. Elaboration reads what Icarus
/// Verilog reads and refuses the rest with its message of today.
#[test]
fn a_reversed_select_in_a_branch_a_constant_condition_leaves_is_read_as_icarus_reads_it() {
    const WRONG_SIDE: &str = "the left bound of a part-select is on the wrong side of its right \
                              bound for the declared direction";
    // Each program elaboration reads: where the reversed select stands, the
    // construct that holds it, the select as it is written, and the select
    // as the design writes the statement it lowered it into.
    const READ: [(&str, &str, &str, &str); 8] = [
        (
            "in the untaken `else` of `if (P == 2)`",
            "always @* begin\n    if (P == 2) y = a;\n    else y = a[P-1:2];\n  end",
            "[P-1:2]",
            "a[P - 1:2]",
        ),
        (
            "in the untaken branch of `if (1'b0)`",
            "always @* begin\n    if (1'b0) y = a[1:2];\n    else y = a;\n  end",
            "[1:2]",
            "a[1:2]",
        ),
        (
            "in `initial if (P != 2)`, which has no `else`",
            "initial if (P != 2) y = a[P-1:2];",
            "[P-1:2]",
            "a[P - 1:2]",
        ),
        (
            "in the untaken `then` of `if (P != 2) ... else`",
            "always @* begin\n    if (P != 2) y = a[P-1:2];\n    else y = a;\n  end",
            "[P-1:2]",
            "a[P - 1:2]",
        ),
        (
            "in a `begin ... end` block of the untaken `else`",
            "always @* begin\n    if (P == 2) begin\n      y = a;\n    end else begin\n      \
             y = a[P-1:2];\n    end\n  end",
            "[P-1:2]",
            "a[P - 1:2]",
        ),
        (
            "in the last `else` of an `else if` chain a parameter leaves",
            "always @* begin\n    if (P == 2) y = a;\n    else if (c) y = a[3:2];\n    else y = \
             a[1:2];\n  end",
            "[1:2]",
            "a[1:2]",
        ),
        (
            "in the body of a task a process calls",
            "task t;\n    input [3:0] x;\n    begin\n      if (P == 2) y = x;\n      else y = \
             x[P-1:2];\n    end\n  endtask\n  always @* t(a);",
            "[P-1:2]",
            "x[P - 1:2]",
        ),
        (
            "in the body of a function a process calls",
            "function [3:0] f;\n    input [3:0] x;\n    begin\n      if (P == 2) f = x;\n      \
             else f = x[P-1:2];\n    end\n  endfunction\n  always @* y = f(a);",
            "[P-1:2]",
            "x[P - 1:2]",
        ),
    ];
    // Each program elaboration refuses: where the reversed select stands,
    // the construct that holds it, and the select as it is written.
    const REFUSED: [(&str, &str, &str); 7] = [
        (
            "in a statement that can run",
            "always @* y = a[1:2];",
            "[1:2]",
        ),
        (
            "in the untaken `else` of a condition that is not constant",
            "always @* begin\n    if (c) y = a;\n    else y = a[1:2];\n  end",
            "[1:2]",
        ),
        (
            "in the branch a constant condition takes",
            "always @* begin\n    if (P == 2) y = a[P-1:2];\n    else y = a;\n  end",
            "[P-1:2]",
        ),
        (
            "in the untaken `else` of a condition with an unknown bit",
            "always @* begin\n    if (1'bx) y = a;\n    else y = a[1:2];\n  end",
            "[1:2]",
        ),
        (
            "in the arm of `?:` a constant condition leaves",
            "always @* y = (P == 2) ? a : a[P-1:2];",
            "[P-1:2]",
        ),
        (
            "in the arm of `case` a constant selector does not match",
            "always @* begin\n    case (P)\n      2: y = a;\n      default: y = a[P-1:2];\n    \
             endcase\n  end",
            "[P-1:2]",
        ),
        (
            "in the body of a function only the untaken branch calls",
            "function [3:0] f;\n    input [3:0] x;\n    begin\n      f = x[1:2];\n    end\n  \
             endfunction\n  always @* begin\n    if (1'b0) y = f(a);\n  end",
            "[1:2]",
        ),
    ];
    let references = references();
    let work = Scratch::new("iapyx-elab", "reversed-select-untaken");
    let read = READ
        .iter()
        .map(|&(where_, body, select, held)| (true, where_, body, select, held));
    let refused = REFUSED
        .iter()
        .map(|&(where_, body, select)| (false, where_, body, select, ""));
    let mut index = 0;
    for (read, where_, body, select, held) in read.chain(refused) {
        for language in [Language::Verilog2005, Language::SystemVerilog] {
            let source = program(body);
            let at = format!("a reversed select {where_}, read as {language:?}");
            let expected: Vec<(String, String)> = (!read)
                .then(|| (place(&source, select), WRONG_SIDE.to_owned()))
                .into_iter()
                .collect();
            let (found, elaborated) =
                errors(&source, language).unwrap_or_else(|error| panic!("{at}: {error}"));
            assert_eq!(found, expected, "{at}: iapyx");
            assert!(
                elaborated.design.is_complete(),
                "{at}: iapyx does not read the whole design"
            );
            if read {
                let statements = statements(&elaborated.design);
                assert!(
                    statements.contains(held),
                    "{at}: iapyx holds the select otherwise than it is written: {statements}"
                );
            }
            let path = work.path().join(format!("case{index}.sv"));
            index += 1;
            fs::write(&path, &source).expect("the source");
            for (simulator, _, version) in &references {
                let flags = reference_flags(simulator, language);
                let (accepted, printed) = reference_stderr(
                    simulator,
                    &flags,
                    &path,
                    &work.path().join(format!("case{index}.vvp")),
                );
                if *simulator == "iverilog" {
                    if read {
                        assert!(
                            accepted,
                            "{at}: {simulator} {version} refuses it: {printed}"
                        );
                    } else {
                        assert!(
                            !accepted && printed.contains("out of order"),
                            "{at}: {simulator} {version} reads it otherwise: {printed}"
                        );
                    }
                } else {
                    assert!(
                        accepted && printed.contains("SELRANGE"),
                        "{at}: {simulator} {version} reads it otherwise: {printed}"
                    );
                }
            }
        }
    }
}

/// The directory of the corpus design `name`, fetched at its pin by the
/// corpus script, which checks the digest of the archive before it extracts
/// the files (`corpus/README.md`). `None` when the script cannot run or
/// cannot fetch, which skips the design.
fn corpus_design(name: &str) -> Option<PathBuf> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/corpus/corpus");
    let fetched = Command::new("python3")
        .arg(script)
        .args(["fetch", name])
        .output()
        .ok()?;
    if !fetched.status.success() {
        eprintln!(
            "skipped {name}: the corpus script did not fetch it: {}",
            String::from_utf8_lossy(&fetched.stderr)
        );
        return None;
    }
    let report = String::from_utf8_lossy(&fetched.stdout);
    let path = report
        .lines()
        .find_map(|line| line.trim().strip_prefix(&format!("{name} ")))
        .map(str::trim)?;
    Path::new(path).is_dir().then(|| PathBuf::from(path))
}

/// What `corpus/manifest.toml` records for the design `name`: its RTL
/// files, its top module and the parameters its bench gives it.
fn manifest_design(name: &str) -> (Vec<String>, String, Vec<(String, i64)>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../corpus/manifest.toml");
    let text = fs::read_to_string(&path).expect("the manifest of the corpus");
    let manifest = toml_edit::Document::parse(&text).expect("the manifest is valid TOML");
    let designs = manifest
        .get("design")
        .and_then(toml_edit::Item::as_array_of_tables)
        .expect("the manifest holds `[[design]]`");
    let design = designs
        .iter()
        .find(|design| design.get("name").and_then(toml_edit::Item::as_str) == Some(name))
        .unwrap_or_else(|| panic!("the manifest has no design {name}"));
    let strings = |key: &str| -> Vec<String> {
        design
            .get(key)
            .and_then(toml_edit::Item::as_array)
            .unwrap_or_else(|| panic!("the design {name} lists `{key}`"))
            .iter()
            .map(|file| {
                file.as_str()
                    .unwrap_or_else(|| panic!("an entry of `{key}` of {name} is a string"))
                    .to_owned()
            })
            .collect()
    };
    let top = design
        .get("top")
        .and_then(toml_edit::Item::as_str)
        .unwrap_or_else(|| panic!("the design {name} names a `top`"))
        .to_owned();
    let parameters = design
        .get("parameters")
        .and_then(toml_edit::Item::as_table_like)
        .unwrap_or_else(|| panic!("the design {name} lists `parameters`"))
        .iter()
        .map(|(name, value)| {
            (
                name.to_owned(),
                value
                    .as_integer()
                    .unwrap_or_else(|| panic!("the parameter {name} of the bench is an integer")),
            )
        })
        .collect();
    (strings("rtl"), top, parameters)
}

/// The corpus designs `axil-adapter` and `axi-adapter` are Verilog-2005
/// with a part select whose bounds meet where their parameters stand, in
/// the `else` of an `if` on two word widths. Icarus Verilog 13.0 compiles
/// them and Verilator 5.054 reads them with `-Wno-SELRANGE`, as the
/// manifest records. Each is elaborated here as its bench runs it: a
/// wrapper instantiates its top with the parameters of the manifest and no
/// port connected, and the parameters are read back from the instance. The
/// corpus script fetches a design at the pin of the manifest on a cold
/// cache; an unavailable design skips it.
#[test]
fn the_corpus_designs_axil_adapter_and_axi_adapter_elaborate_with_the_parameters_of_the_manifest() {
    for design in ["axil-adapter", "axi-adapter"] {
        let Some(directory) = corpus_design(design) else {
            continue;
        };
        let (rtl, top, parameters) = manifest_design(design);
        assert!(
            !parameters.is_empty(),
            "{design}: its bench gives parameters"
        );
        let overrides = parameters
            .iter()
            .map(|(name, value)| format!(".{name}({value})"))
            .collect::<Vec<_>>()
            .join(", ");
        let wrapper = format!("module top;\n  {top} #({overrides}) u ();\nendmodule\n");
        let parsed = Language::Verilog2005.parse(&wrapper);
        assert!(parsed.is_ok(), "{design}: {}", parsed.render("top.v"));
        let mut files = vec![SourceFile::new("top.v", parsed)];
        for file in &rtl {
            let text = fs::read_to_string(directory.join(file)).unwrap_or_else(|error| {
                panic!("{} of {design}: {error}", directory.join(file).display())
            });
            let parsed = Language::Verilog2005.parse(&text);
            assert!(parsed.is_ok(), "{file}: {}", parsed.render(file));
            files.push(SourceFile::new(file, parsed));
        }
        let found = elaborate(files, Some("top"));
        assert!(!found.has_errors(), "{design}: {}", found.render());
        assert!(found.design.is_complete(), "{design}: {}", found.render());
        let [root] = found.design.roots() else {
            panic!("{design}: the design has no single top")
        };
        let [instance] = found.design.children(*root) else {
            panic!("{design}: the top holds one instance")
        };
        for (name, number) in &parameters {
            let object = found
                .design
                .objects_of(*instance)
                .iter()
                .map(|object| found.design.object(*object))
                .find(|object| object.name == *name)
                .unwrap_or_else(|| panic!("{design}: the top declares no parameter {name}"));
            let ObjKind::Param {
                value: Some(Const::Int { value, .. }),
                ..
            } = &object.kind
            else {
                panic!("{design}: the parameter {name} took no integer value")
            };
            assert_eq!(
                value.to_u64(),
                Some(*number as u64),
                "{design}: the parameter {name} took another value than the manifest's"
            );
        }
    }
}
