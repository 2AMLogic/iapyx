//! The `design` module is what the kernel reads, and it holds no syntax:
//! a design is trees of indices, values and objects, never a node of the
//! syntax tree. This is what lets the kernel run a design without parsing
//! again, and it is checked here rather than trusted: the module's sources
//! name no type of the tree, of the lexer or of the parser. What it takes
//! from `iapyx-syntax` is the text layer alone, an offset and a line
//! index, and from `iapyx-preproc` the map from preprocessed text back to
//! the files. The elaborator owns the parse trees, including any it keeps
//! for SDF annotation.

use std::fs;
use std::path::PathBuf;

/// What the design must not name.
const SYNTAX: [&str; 9] = [
    "SyntaxNode",
    "SyntaxToken",
    "GreenNode",
    "GreenToken",
    "GreenElement",
    "ast::",
    "Language",
    "SyntaxKind",
    "crate::elab::",
];

/// What the design takes from the two crates before it, and nothing else.
const FROM_SYNTAX: [&str; 2] = ["TextSize", "text::LineIndex"];
const FROM_PREPROC: [&str; 2] = ["SourceMap", "Position"];

fn design_sources() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> =
        fs::read_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/design"))
            .expect("src/design exists")
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
            .collect();
    found.sort();
    assert!(found.iter().any(|path| path.ends_with("source.rs")));
    assert!(found.iter().any(|path| path.ends_with("mod.rs")));
    found
}

/// The code of a file, its comments dropped.
fn code_of(path: &PathBuf) -> Vec<(usize, String)> {
    let text = fs::read_to_string(path).expect("readable");
    text.lines()
        .enumerate()
        .map(|(number, line)| (number + 1, line.split("//").next().unwrap_or("").to_owned()))
        .collect()
}

/// The item each `crate::` in a line names, without a call on it:
/// `SourceMap`, `text::LineIndex`, `TextSize` for `TextSize::of(1)`.
fn paths_from(line: &str, crate_name: &str) -> Vec<String> {
    line.split(&format!("{crate_name}::"))
        .skip(1)
        .map(|rest| {
            let path: String = rest
                .chars()
                .take_while(|character| character.is_alphanumeric() || *character == ':')
                .collect();
            let mut segments: Vec<&str> = path.split(':').filter(|part| !part.is_empty()).collect();
            while segments.len() > 1
                && segments
                    .last()
                    .is_some_and(|last| last.starts_with(|c: char| c.is_lowercase()))
            {
                segments.pop();
            }
            segments.join("::")
        })
        .collect()
}

#[test]
fn the_design_module_names_no_syntax() {
    for path in design_sources() {
        for (number, code) in code_of(&path) {
            for pattern in SYNTAX {
                assert!(
                    !code.contains(pattern),
                    "{}:{number} names `{pattern}`: the design holds no syntax",
                    path.display()
                );
            }
            for taken in paths_from(&code, "iapyx_syntax") {
                assert!(
                    FROM_SYNTAX.contains(&taken.as_str()),
                    "{}:{number} takes `{taken}` from iapyx-syntax; the design may take only {}",
                    path.display(),
                    FROM_SYNTAX.join(", ")
                );
            }
            for taken in paths_from(&code, "iapyx_preproc") {
                assert!(
                    FROM_PREPROC.contains(&taken.as_str()),
                    "{}:{number} takes `{taken}` from iapyx-preproc; the design may take only {}",
                    path.display(),
                    FROM_PREPROC.join(", ")
                );
            }
        }
    }
}

#[test]
fn the_elaborator_is_what_reads_the_syntax() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/elab/mod.rs");
    let code = code_of(&path);
    assert!(code.iter().any(|(_, line)| line.contains("SyntaxNode")));
    assert!(code
        .iter()
        .any(|(_, line)| line.contains("use iapyx_syntax")));
}

#[test]
fn a_path_the_design_does_not_take_is_reported() {
    assert_eq!(
        paths_from("use iapyx_syntax::text::LineIndex;", "iapyx_syntax"),
        ["text::LineIndex"]
    );
    assert_eq!(
        paths_from(
            "let a = iapyx_syntax::parse(x); let b = iapyx_syntax::TextSize::of(1);",
            "iapyx_syntax"
        ),
        ["parse", "TextSize"]
    );
    assert_eq!(
        paths_from("let a = iapyx_preproc::SourceMap::new();", "iapyx_preproc"),
        ["SourceMap"]
    );
}

#[test]
fn a_parser_diagnostic_keeps_its_severity_message_and_location_in_the_design() {
    use iapyx::design::{Code, Diagnostic, Loc, Severity};
    use iapyx_syntax::{Diagnostic as SyntaxDiagnostic, TextRange};

    let range = TextRange::at(7, 4);
    for (found, severity) in [
        (
            SyntaxDiagnostic::error(range, "expected a name"),
            Severity::Error,
        ),
        (
            SyntaxDiagnostic::warning(range, "extra semicolon"),
            Severity::Warning,
        ),
    ] {
        assert_eq!(
            Diagnostic::from_syntax(3, &found),
            Diagnostic {
                severity,
                code: Code::Syntax,
                section: None,
                message: found.message,
                loc: Some(Loc::new(3, 7, 11)),
                notes: Vec::new(),
            }
        );
    }
}

#[test]
fn a_specparam_does_not_keep_the_elaboration_inputs_alive() {
    use iapyx::design::SourceUnit;
    use iapyx::elab::{elaborate, elaborate_for_sdf, SourceFile};
    use std::sync::Arc;

    let text: Arc<str> =
        "module m(input a, output y); specify specparam D = 1; (a => y) = D; endspecify endmodule"
            .into();
    let files = || {
        let unit = SourceUnit::file("m.v", text.clone());
        vec![SourceFile::with_source(iapyx_syntax::parse(&text), unit)]
    };
    let plain = elaborate(files(), None);
    assert!(!plain.has_errors(), "{}", plain.render());
    // One handle here and one in the design's diagnostic sources.
    assert_eq!(Arc::strong_count(&text), 2);
    drop(plain);

    let prepared = elaborate_for_sdf(files(), None);
    assert!(!prepared.has_errors(), "{}", prepared.render());
    let plain = prepared.into_elaborated();
    assert_eq!(Arc::strong_count(&text), 2);
    assert_eq!(plain.design.paths().len(), 1);
}
