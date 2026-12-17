//! `docs/typing-coverage.md` lists every section of the standards whose
//! rules of typing and constant evaluation are read, as done, partial or
//! not started. The table is written by hand, so this test keeps it
//! honest: every status is one of the three, a row that is done names
//! nothing not done and no other status an empty cell, a row that reads
//! something names a function of the crate and a test that shows it, the
//! totals under the table agree with its rows, and every construct a row
//! lists as not done is reported as unsupported where it is written.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use iapyx::typing::{Diagnostics, MapScope};
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{Language, SyntaxKind};

const DOC: &str = "docs/typing-coverage.md";
const STATUSES: [&str; 3] = ["done", "partial", "not started"];
const COLUMNS: [&str; 7] = [
    "Standard",
    "Section",
    "Rules",
    "Status",
    "What is not done",
    "Implemented by",
    "Tests",
];
const STANDARDS: [&str; 2] = ["1364-2005", "1800-2017"];

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn document() -> String {
    fs::read_to_string(crate_dir().parent().unwrap().join(DOC)).expect(DOC)
}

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

fn raw_cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

fn cells(line: &str) -> Vec<String> {
    raw_cells(line)
        .iter()
        .map(|cell| cell.replace('`', ""))
        .collect()
}

fn code_spans(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

fn names(cell: &str) -> Vec<&str> {
    cell.split(',')
        .map(|name| name.trim().trim_start_matches("tests/"))
        .filter(|name| !name.is_empty())
        .collect()
}

/// The sources of the typing module.
fn sources() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![crate_dir().join("src/typing")];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("the typing directory") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    found
}

/// Whether a function of this name is defined in the typing module, with
/// generic parameters or without.
fn function_defined(name: &str) -> bool {
    let needles = [format!("fn {name}("), format!("fn {name}<")];
    sources().iter().any(|path| {
        fs::read_to_string(path)
            .map(|text| {
                text.lines()
                    .any(|line| needles.iter().any(|needle| line.contains(needle)))
            })
            .unwrap_or(false)
    })
}

/// Whether a test of this name is defined in a file of the crate's tests.
fn test_defined(file: &str, function: &str) -> bool {
    fs::read_to_string(crate_dir().join("tests").join(file))
        .map(|text| {
            text.lines()
                .any(|line| line.contains(&format!("fn {function}(")))
        })
        .unwrap_or(false)
}

/// A construct a row lists as not done, with the body of a module it is
/// written in: the section, the construct as the table spells it, and the
/// source.
struct Probe {
    section: &'static str,
    construct: &'static str,
    source: &'static str,
}

const PROBES: [Probe; 26] = [
    Probe {
        section: "§20.9",
        construct: "$countbits",
        source: "localparam int N = $countbits(8'hA5, 1'b1);",
    },
    Probe {
        section: "§3.12",
        construct: "PATHPULSE$",
        source: "specparam PATHPULSE$ = (1, 2);",
    },
    Probe {
        section: "§6.16",
        construct: "len",
        source: "localparam string S = \"ab\"; localparam N = S.len();",
    },
    Probe {
        section: "§6.19",
        construct: "next",
        source: "typedef enum { a, b } e_t; localparam e_t E = a; localparam M = E.next;",
    },
    Probe {
        section: "§6.19",
        construct: "range",
        source: "typedef enum { a[3], b } r_t;",
    },
    Probe {
        section: "§7.3",
        construct: "tagged",
        source: "typedef union tagged { int a; bit b; } u_t;",
    },
    Probe {
        section: "§10.9",
        construct: "type key with a select",
        source: "typedef int T; localparam int A[2] = '{T[1:0]: 1, default: 0};",
    },
    Probe {
        section: "§10.9",
        construct: "recursive type and default matching",
        source: "typedef struct { int x; } A; typedef struct { A a; byte b; } B; localparam B S = '{int: 7, default: 0};",
    },
    Probe {
        section: "§10.9",
        construct: "mixed",
        source: "localparam int A[2] = '{1, default: 0};",
    },
    Probe {
        section: "§10.9",
        construct: "replication",
        source: "localparam int A[4] = '{2{1, 2}};",
    },
    Probe {
        section: "§10.9",
        construct: "nested",
        source: "localparam int A[2][2] = '{'{1, 2}, '{3, 4}};",
    },
    Probe {
        section: "§10.9",
        construct: "dynamic array",
        source: "localparam int A[] = '{1, 2};",
    },
    Probe {
        section: "§10.9",
        construct: "queue",
        source: "localparam int A[$] = '{1, 2};",
    },
    Probe {
        section: "§10.9",
        construct: "associative array",
        source: "localparam int A[*] = '{1, 2};",
    },
    Probe {
        section: "§10.9",
        construct: "value of another type",
        source: "localparam int A = '{1};",
    },
    Probe {
        section: "§10.9",
        construct: "no type from its context",
        source: "localparam P = '{1, 2};",
    },
    Probe {
        section: "§11.4.11",
        construct: "an ambiguous condition with unpacked branches",
        source: "localparam int A[2] = '{1, 2}; localparam int B[2] = 1'bx ? A : A;",
    },
    Probe {
        section: "§7.5, §7.8, §7.10",
        construct: "new",
        source: "int d[] = new[3];",
    },
    Probe {
        section: "§10.3.5",
        construct: "element of an array",
        source: "function integer f; input integer x; integer a [0:2]; \
                 begin a[0] = x; f = a[0]; end endfunction localparam P = f(1);",
    },
    Probe {
        section: "§13.4",
        construct: "foreach",
        source: "function integer f; input integer x; integer a [0:2]; integer s; \
                 begin s = 0; foreach (a[i]) s = s + 1; f = s; end endfunction \
                 localparam P = f(1);",
    },
    Probe {
        section: "§6.23",
        construct: "type ( expression )",
        source: "localparam W = 8; typedef type (W) t_t;",
    },
    Probe {
        section: "§8, §25",
        construct: "class",
        source: "class C; int x; endclass C c;",
    },
    Probe {
        section: "§8, §25",
        construct: "virtual",
        source: "virtual I v;",
    },
    Probe {
        section: "§18",
        construct: "randomize",
        source: "function integer f; integer x; \
                 begin if (x.randomize()) f = 1; else f = 0; end endfunction localparam P = f();",
    },
    Probe {
        section: "§4.3, §26",
        construct: "hierarchical name",
        source: "localparam Q = top.P;",
    },
    Probe {
        section: "§4.3, §26",
        construct: "type in another scope",
        source: "typedef pkg::t_t local_t;",
    },
];

#[test]
fn every_row_of_the_coverage_table_names_what_reads_it_and_a_test_that_shows_it() {
    let document = document();
    let lines: Vec<&str> = document.lines().collect();
    let table = table_lines(&lines);
    assert_eq!(cells(table[0]), COLUMNS, "the table's columns");
    let rows: Vec<Vec<String>> = table
        .iter()
        .filter(|line| line.starts_with("| 1364-2005") || line.starts_with("| 1800-2017"))
        .map(|line| cells(line))
        .collect();
    assert!(rows.len() >= 40, "{} rows under the table", rows.len());
    let mut counts: BTreeMap<&str, usize> = STATUSES.iter().map(|status| (*status, 0)).collect();
    let mut problems = Vec::new();
    for row in &rows {
        let section = &row[1];
        for standard in names(&row[0]) {
            if !STANDARDS.contains(&standard) {
                problems.push(format!("{section}: `{standard}` is neither standard"));
            }
        }
        let status = row[3].as_str();
        if !STATUSES.contains(&status) {
            problems.push(format!(
                "{section}: status `{status}` is not one of the three"
            ));
            continue;
        }
        *counts.get_mut(status).unwrap() += 1;
        if (status == "done") != row[4].is_empty() {
            problems.push(format!(
                "{section}: a row that is done has nothing not done, and no other status has an empty cell"
            ));
        }
        let implementers = names(&row[5]);
        let tests = names(&row[6]);
        if status == "not started" {
            if !implementers.is_empty() || !tests.is_empty() {
                problems.push(format!(
                    "{section}: a row that reads nothing names no function and no test"
                ));
            }
            continue;
        }
        if implementers.is_empty() || tests.is_empty() {
            problems.push(format!("{section}: the row names no function or no test"));
        }
        for implementer in &implementers {
            let name = implementer.rsplit("::").next().unwrap_or(implementer);
            if !function_defined(name) {
                problems.push(format!(
                    "{section}: `{implementer}` is not a function of the typing module"
                ));
            }
        }
        for test in &tests {
            let Some((file, function)) = test.rsplit_once("::") else {
                problems.push(format!("{section}: `{test}` is not `file::function`"));
                continue;
            };
            if !file.ends_with(".rs") || !test_defined(file, function) {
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
    let number = |word: &str| -> usize {
        let at = totals.find(word).expect(word);
        totals[..at]
            .trim_end()
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .chars()
            .rev()
            .collect::<String>()
            .parse()
            .expect("a number")
    };
    assert_eq!(number("rows:"), rows.len(), "{totals}");
    for status in STATUSES {
        assert_eq!(number(status), counts[status], "{status} in `{totals}`");
    }
}

#[test]
fn every_construct_a_row_lists_as_not_done_is_reported_where_it_is_written() {
    let document = document();
    let lines: Vec<&str> = document.lines().collect();
    let rows: Vec<Vec<&str>> = table_lines(&lines)
        .into_iter()
        .filter(|line| line.starts_with("| 1364-2005") || line.starts_with("| 1800-2017"))
        .map(raw_cells)
        .collect();
    let mut problems = Vec::new();
    let mut probed = Vec::new();
    for row in &rows {
        let (section, status, not_done) = (row[1], row[3], row[4]);
        let constructs = code_spans(not_done);
        for construct in &constructs {
            let Some(probe) = PROBES
                .iter()
                .find(|probe| probe.section == section && probe.construct == *construct)
            else {
                problems.push(format!("{section}: `{construct}` has no probe"));
                continue;
            };
            probed.push((section, *construct));
            if status == "done" {
                problems.push(format!("{section}: a row that is done lists `{construct}`"));
                continue;
            }
            let reported = unsupported_of(probe.source);
            let Some(place) = reported else {
                problems.push(format!(
                    "{section}: `{construct}` is not reported as unsupported: `{}{:?}`",
                    probe.source,
                    diagnostics_of(probe.source).messages()
                ));
                continue;
            };
            let source = format!("module m;\n{}\nendmodule\n", probe.source);
            let body = source
                .find(probe.source)
                .expect("the probe is in the module");
            let start = place.start.as_usize();
            let end = place.end.as_usize();
            if start < body || end > body + probe.source.len() {
                problems.push(format!(
                    "{section}: `{construct}` is reported at {start}..{end}, outside its probe"
                ));
            }
        }
        // Only the constructs take backticks in the cell.
        let words = not_done.split('`').count();
        if words % 2 == 0 {
            problems.push(format!(
                "{section}: a backtick is not closed in `{not_done}`"
            ));
        }
    }
    for probe in &PROBES {
        if !probed.contains(&(probe.section, probe.construct)) {
            problems.push(format!(
                "{}: a probe of `{}` names a construct no row lists",
                probe.section, probe.construct
            ));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn diagnostics_of(source: &str) -> Diagnostics {
    let parse = Language::SystemVerilog.parse(&format!("module m;\n{source}\nendmodule\n"));
    assert!(
        parse.is_ok(),
        "`{source}` does not parse:\n{}",
        parse.render("probe.sv")
    );
    let mut scope = MapScope::new();
    let mut diagnostics = Diagnostics::new();
    for item in ast::ModuleDecl::cast(
        parse
            .syntax()
            .child_node(SyntaxKind::MODULE_DECL)
            .expect("a module"),
    )
    .expect("a module declaration")
    .items()
    {
        scope.add_item(&item, &mut diagnostics);
    }
    diagnostics
}

/// The range of the first construct a module body reports as unsupported.
fn unsupported_of(source: &str) -> Option<iapyx_syntax::TextRange> {
    diagnostics_of(source)
        .unsupported_constructs()
        .first()
        .map(|diagnostic| diagnostic.range)
}
