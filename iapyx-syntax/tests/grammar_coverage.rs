//! `docs/grammar-coverage.md` lists every section of Annex A the parser
//! reads as done, partial or not started. The table is written by hand,
//! so this test keeps it honest: every status is one of the three, a row
//! that reads something names a function of the crate and a test that
//! shows it, a row that reads nothing names neither, the totals under
//! the table agree with its rows, and every alternative a row with probes
//! names agrees with what the parser does to its probe.

use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{parse_systemverilog, SyntaxKind::TYPEDEF_DECL};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const DOC: &str = "docs/grammar-coverage.md";
const STATUSES: [&str; 3] = ["done", "partial", "not started"];
const COLUMNS: [&str; 6] = [
    "Section",
    "Productions",
    "Status",
    "What is not read",
    "Read by",
    "Tests",
];
const SOURCE_FILES: [&str; 9] = [
    "src/lib.rs",
    "src/lexer.rs",
    "src/syntax_kind.rs",
    "src/parser/mod.rs",
    "src/parser/sv.rs",
    "src/parser/verification.rs",
    "src/ast.rs",
    "src/syntax.rs",
    "src/green.rs",
];

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The text of the coverage document.
fn document() -> String {
    fs::read_to_string(crate_dir().parent().unwrap().join(DOC)).expect(DOC)
}

/// Every line of the document outside fenced code.
fn prose(document: &str) -> Vec<&str> {
    let mut fenced = false;
    document
        .lines()
        .filter(|line| {
            if line.trim_start().starts_with("```") {
                fenced = !fenced;
                false
            } else {
                !fenced
            }
        })
        .collect()
}

/// The lines of the table under its heading: the columns, the rule
/// between them and the rows.
fn table_lines<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let start = lines
        .iter()
        .position(|line| line.trim() == "## The table")
        .expect("the table has its heading");
    lines[start + 1..]
        .iter()
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| !line.trim().is_empty())
        .copied()
        .collect()
}

/// The cells of a table row, trimmed, their backticks kept.
fn raw_cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

/// The cells of a table row, trimmed and without their backticks.
fn cells(line: &str) -> Vec<String> {
    raw_cells(line)
        .iter()
        .map(|cell| cell.replace('`', ""))
        .collect()
}

/// What a cell writes in backticks: its productions, or the alternatives
/// of a row with probes.
fn code_spans(cell: &str) -> impl Iterator<Item = &str> {
    cell.split('`').skip(1).step_by(2)
}

/// The names a cell lists, split at its commas.
fn names(cell: &str) -> Vec<&str> {
    cell.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

/// Whether a function of this name is defined in a file of the crate.
fn function_defined(relative: &str, function: &str) -> bool {
    fs::read_to_string(crate_dir().join(relative))
        .map(|text| {
            text.lines()
                .any(|line| line.contains(&format!("fn {function}(")))
        })
        .unwrap_or(false)
}

/// Whether a function or a module of this name exists in the crate's
/// sources.
fn source_item_exists(name: &str) -> bool {
    SOURCE_FILES.iter().any(|file| {
        fs::read_to_string(crate_dir().join(file))
            .map(|text| {
                text.lines().any(|line| {
                    let line = line.trim_start();
                    line.contains(&format!("fn {name}(")) || line == format!("pub mod {name};")
                })
            })
            .unwrap_or(false)
    })
}

/// Whether a cell names sections of Annex A: `A.2`, `A.2.2.1`, or several
/// of them.
fn is_section(cell: &str) -> bool {
    !cell.is_empty()
        && names(cell).iter().all(|section| {
            let parts: Vec<&str> = section.split('.').collect();
            parts.len() >= 2
                && parts[0] == "A"
                && parts[1..]
                    .iter()
                    .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()))
        })
}

/// The number that stands directly before `word` in `text`.
fn number_before(text: &str, word: &str) -> Option<usize> {
    let at = text.find(word)?;
    let before: String = text[..at].trim_end().chars().rev().collect();
    let digits: String = before
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    digits.parse().ok()
}

/// A row whose production has alternatives, each with a probe: the
/// section and the production that find the row, what the probe of an
/// alternative the row reads must parse into, and each alternative as
/// the table writes it and as the text its probe parses.
struct ProbedRow {
    section: &'static str,
    production: &'static str,
    reads: fn(&str) -> Result<(), String>,
    alternatives: &'static [(&'static str, &'static str)],
}

/// Whether `declaration`, an item of a module's body, parses without a
/// diagnostic into one forward `typedef` of the type `t` that covers it
/// whole (§6.18); otherwise, what the parser reports or reads instead.
fn reads_forward_typedef(declaration: &str) -> Result<(), String> {
    let parsed = parse_systemverilog(&format!("module m; {declaration} endmodule"));
    if !parsed.diagnostics().is_empty() {
        return Err(format!("reports:\n{}", parsed.render("probe.sv")));
    }
    let typedefs: Vec<ast::TypedefDecl> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == TYPEDEF_DECL)
        .filter_map(ast::TypedefDecl::cast)
        .collect();
    let [typedef] = typedefs.as_slice() else {
        return Err(format!(
            "reads {} typedef declarations, not one",
            typedefs.len()
        ));
    };
    if typedef.is_forward() && typedef.name() == Some("t") && typedef.text() == declaration {
        return Ok(());
    }
    Err(format!(
        "reads `{}`, not a forward declaration of `t`",
        typedef.text()
    ))
}

/// The rows with probes: the A.2 `typedef_declaration` row, whose
/// alternatives are those of a forward `typedef` (§6.18), by name or by
/// a keyword before the name.
const PROBED_ROWS: [ProbedRow; 1] = [ProbedRow {
    section: "A.2",
    production: "typedef_declaration",
    reads: reads_forward_typedef,
    alternatives: &[
        ("typedef name ;", "typedef t;"),
        ("typedef enum name ;", "typedef enum t;"),
        ("typedef struct name ;", "typedef struct t;"),
        ("typedef union name ;", "typedef union t;"),
        ("typedef class name ;", "typedef class t;"),
        (
            "typedef interface class name ;",
            "typedef interface class t;",
        ),
    ],
}];

#[test]
fn every_row_of_the_coverage_table_names_what_reads_it_and_a_test_that_shows_it() {
    let document = document();
    let lines = prose(&document);
    let table = table_lines(&lines);
    assert_eq!(cells(table[0]), COLUMNS, "the table's columns");
    let rows: Vec<Vec<String>> = table
        .iter()
        .filter(|line| line.starts_with("| A."))
        .map(|line| cells(line))
        .collect();
    assert!(rows.len() >= 40, "{} rows under the table", rows.len());
    let mut counts: BTreeMap<&str, usize> = STATUSES.iter().map(|status| (*status, 0)).collect();
    let mut problems = Vec::new();
    for row in &rows {
        let section = &row[0];
        if !is_section(section) {
            problems.push(format!("{section}: not a section of Annex A"));
        }
        let status = row[2].as_str();
        if !STATUSES.contains(&status) {
            problems.push(format!(
                "{section}: status `{status}` is not one of the three"
            ));
            continue;
        }
        *counts.get_mut(status).unwrap() += 1;
        if (status == "done") != row[3].is_empty() {
            problems.push(format!(
                "{section}: a row that is done has nothing unread, and no other status has an empty column"
            ));
        }
        let readers = names(&row[4]);
        let tests = names(&row[5]);
        if status == "not started" {
            if !readers.is_empty() || !tests.is_empty() {
                problems.push(format!(
                    "{section}: a row that reads nothing names no reader and no test"
                ));
            }
            continue;
        }
        if readers.is_empty() || tests.is_empty() {
            problems.push(format!("{section}: the row names no reader or no test"));
        }
        for reader in readers.iter().flat_map(|reader| reader.split(" or ")) {
            if !source_item_exists(reader.trim()) {
                problems.push(format!(
                    "{section}: `{reader}` is neither a function nor a module of the crate"
                ));
            }
        }
        for test in &tests {
            let Some((file, function)) = test.rsplit_once("::") else {
                problems.push(format!("{section}: `{test}` is not `file::function`"));
                continue;
            };
            if !file.starts_with("tests/") || !function_defined(file, function) {
                problems.push(format!("{section}: `{test}` names no test function"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // The totals under the table agree with its rows.
    let totals = lines
        .iter()
        .find(|line| line.contains(" rows: "))
        .expect("a totals line under the table")
        .trim();
    assert_eq!(number_before(totals, "rows:"), Some(rows.len()), "{totals}");
    for status in STATUSES {
        assert_eq!(
            number_before(totals, status),
            Some(counts[status]),
            "{status} in `{totals}`"
        );
    }
    assert_eq!(counts.values().sum::<usize>(), rows.len());
}

#[test]
fn every_alternative_a_row_names_agrees_with_its_probe() {
    let document = document();
    let lines = prose(&document);
    let mut problems = Vec::new();
    for probed in &PROBED_ROWS {
        let row_name = format!("the {} row of `{}`", probed.section, probed.production);
        let row = table_lines(&lines)
            .iter()
            .filter(|line| line.starts_with("| A."))
            .map(|line| raw_cells(line))
            .find(|cells| {
                cells[0] == probed.section && code_spans(cells[1]).next() == Some(probed.production)
            });
        let Some(cells) = row else {
            problems.push(format!("{row_name}: not in the table"));
            continue;
        };
        let read: Vec<&str> = code_spans(cells[1]).skip(1).collect();
        let not_read: Vec<&str> = code_spans(cells[3]).collect();
        for form in read.iter().chain(&not_read) {
            if !probed
                .alternatives
                .iter()
                .any(|(alternative, _)| alternative == form)
            {
                problems.push(format!("{row_name}: `{form}` has no probe"));
            }
        }
        for (alternative, probe) in probed.alternatives {
            let is_read = read.contains(alternative);
            if is_read == not_read.contains(alternative) {
                let how = if is_read {
                    "both read and listed as not read"
                } else {
                    "neither read nor listed as not read"
                };
                problems.push(format!("{row_name}: `{alternative}` is {how}"));
                continue;
            }
            match ((probed.reads)(probe), is_read) {
                (Ok(()), false) => problems.push(format!(
                    "{row_name}: `{alternative}` is listed as not read, but `{probe}` parses into the node the row reads"
                )),
                (Err(what), true) => problems.push(format!(
                    "{row_name}: `{alternative}` is claimed as read, but `{probe}` {what}"
                )),
                _ => {}
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}
