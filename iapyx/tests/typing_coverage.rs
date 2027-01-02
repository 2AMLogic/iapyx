//! `docs/typing-coverage.md` lists every section of the standards whose
//! rules of typing and constant evaluation are read, as done, partial or
//! not started. The table is written by hand, so this test keeps it
//! honest: every status is one of the three, a row that is done names
//! nothing not done and every other row names something, a row that reads
//! something names a function of the crate and a test that shows it, the
//! totals under the table agree with its rows, and every construct a row
//! lists as not done, in the block under the table, is reported as
//! unsupported where it is written, or, where the parser does not read it
//! yet, as a syntax error there.

mod common;

use common::{
    code_tables, coverage_table, crate_dir, defines_function, read, rust_files_under, says_nothing,
    ScanDepth,
};
use iapyx::typing::{Diagnostics, MapScope};
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{Language, SyntaxKind};
use std::collections::BTreeMap;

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

fn code_spans(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// The standards a row's `Standard` cell names, split at its commas.
fn standards(cell: &str) -> Vec<&str> {
    cell.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

/// The names a block lists under a label, one a line, without the backticks
/// of code.
fn listed(cell: &str) -> Vec<String> {
    cell.replace('`', "")
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether what a row says is not done agrees with its status: a row that
/// is done says nothing, and every other row says something, which an item
/// of formatting alone does not.
fn says_what_its_status_says(status: &str, not_done: &str) -> bool {
    if status == "done" {
        not_done.is_empty()
    } else {
        !says_nothing(not_done)
    }
}

#[test]
fn a_row_that_is_not_done_says_what_is_left_in_words() {
    assert!(says_what_its_status_says("done", ""));
    assert!(!says_what_its_status_says("done", "`tagged`"));
    assert!(says_what_its_status_says("partial", "`tagged`"));
    assert!(says_what_its_status_says(
        "not started",
        "Classes are not read."
    ));
    // A code span around a space is an item of a block and says nothing.
    for nothing in ["", "` `", "``", "` `\n` `"] {
        assert!(
            !says_what_its_status_says("partial", nothing),
            "{nothing:?}"
        );
        assert!(
            !says_what_its_status_says("not started", nothing),
            "{nothing:?}"
        );
    }
}

/// Whether a function of this name is defined in the typing module, with
/// generic parameters or without.
fn function_defined(name: &str) -> bool {
    rust_files_under(&crate_dir().join("src/typing"), ScanDepth::Recursive)
        .iter()
        .any(|path| defines_function(path, name))
}

/// A construct a row lists as not done, with the body of a module it is
/// written in: the section, the construct as the table spells it, and the
/// source.
struct Probe {
    section: &'static str,
    construct: &'static str,
    source: &'static str,
}

const PROBES: &[Probe] = &[
    Probe {
        section: "§3.12",
        construct: "PATHPULSE$",
        source: "specparam PATHPULSE$ = (1, 2);",
    },
    Probe {
        section: "§10.9",
        construct: "concatenation as a target",
        source: "function automatic int f(); shortint a, b; int d; int c[2] = '{1, 2}; \
                 '{{a, b}, d} = c; return d; endfunction localparam P = f();",
    },
    Probe {
        section: "§10.9",
        construct: "operand of a concatenation that is assigned",
        source: "typedef logic [1:0][3:0] t; function automatic int f(); logic [3:0] a, b, c; \
                 {t'{a, b}, c} = 12'habc; return a; endfunction localparam int P = f();",
    },
    Probe {
        section: "§6.24",
        construct: "bit-stream cast from an integral value",
        source: "typedef byte b_t[4]; localparam b_t X = b_t'(32'h12345678);",
    },
    Probe {
        section: "§6.24",
        construct: "bit-stream cast to a dynamic array",
        source: "function automatic int f(); typedef byte b_t[]; b_t b = b_t'(32'h12345678); \
                 return b.size(); endfunction localparam int P = f();",
    },
    Probe {
        section: "§6.24",
        construct: "bit-stream cast to a queue",
        source: "function automatic int f(); typedef byte b_t[$]; b_t b = b_t'(32'h12345678); \
                 return b.size(); endfunction localparam int P = f();",
    },
    Probe {
        section: "§6.24",
        construct: "bit-stream cast to a struct with a dynamically sized member",
        source: "function automatic int f(); \
                 typedef struct { byte head; byte data[]; byte tail; } b_t; \
                 b_t b = b_t'(32'h12345678); return b.data.size(); endfunction \
                 localparam int P = f();",
    },
    Probe {
        section: "§6.24",
        construct: "bit-stream cast from a string",
        source: "typedef byte b_t[4]; localparam string S = \"abcd\"; \
                 localparam b_t X = b_t'(S);",
    },
    Probe {
        section: "§6.24",
        construct: "bit-stream cast",
        source: "typedef logic [15:0] word_t; localparam byte A[2] = '{8'h12, 8'h34}; \
                 localparam word_t W = word_t'(A);",
    },
    Probe {
        section: "§6.24",
        construct: "between kinds of array",
        source: "typedef int queue_t[$]; localparam int B[2] = '{7, 9}; \
                 localparam queue_t Q = queue_t'(B);",
    },
    Probe {
        section: "§7.5, §7.8, §7.10",
        construct: "a slice on the left-hand side",
        source: "function automatic int f(); int q[$] = '{3, 7, 9}; q[1:3] = '{7, 8, 9}; return 1; endfunction \
                 localparam P = f();",
    },
    Probe {
        section: "§7.5, §7.8, §7.10",
        construct: "a select that appends",
        source: "function automatic int f(); int q[$][$]; q[q.size()].push_back(7); return 1; endfunction \
                 localparam P = f();",
    },
    Probe {
        section: "§7.5, §7.8, §7.10",
        construct: "a $ as an operand",
        source: "function automatic int f(); int q[$] = '{3, 7, 9}; q[$-q.pop_back()]++; return 1; \
                 endfunction localparam P = f();",
    },
    Probe {
        section: "§11.4.14",
        construct: "dynamically sized bit-stream operand",
        source: "localparam string S = \"ab\"; localparam P = $bits({<< byte {S}});",
    },
    Probe {
        section: "§11.4.14",
        construct: "stream as the target of an assignment",
        source: "function automatic int f(); byte a, b; {>>{a, b}} = 16'h1234; return a; \
                 endfunction localparam P = f();",
    },
    Probe {
        section: "§11.4.14",
        construct: "a $ in a range that holds a call",
        source: "typedef byte q_t[$]; function automatic q_t all(); return '{1, 2, 3}; endfunction \
                 function automatic int one(); return 1; endfunction \
                 function automatic int f(); logic [15:0] x; x = {>>{all() with [$ - one():$]}}; \
                 return x; endfunction localparam P = f();",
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
        source: "event x; localparam P = x.randomize();",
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

/// A construct a row lists as not done that stands in the header of a
/// module (IEEE 1364-2005 §12.2.1; IEEE 1800-2017 §A.1.3.1): `source` is
/// the `#( ... )` and the `( ... )` of a module whose body is empty. No row
/// lists one at present.
const HEADER_PROBES: &[Probe] = &[];

/// A construct a row lists as not done that the parser does not read yet:
/// the body of a module it is written in is a syntax error inside the
/// probe, so nothing of the construct reaches the typing layer, which has
/// no diagnostic of its own to give. The probe fails when the parser reads
/// the construct: the row then says what the typing layer makes of it. No
/// row lists one at present: the parser reads an assignment pattern as the
/// target of an assignment, the one construct this list held, and §10.9
/// says what the typing layer makes of it.
const UNPARSED_PROBES: &[Probe] = &[];

/// Where a probe stands, and so how it is read.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// In the body of a module, which parses.
    Body,
    /// In the header of a module whose body is empty, which parses.
    Header,
    /// In the body of a module, which does not parse.
    Unparsed,
}

#[test]
fn every_row_of_the_coverage_table_names_what_reads_it_and_a_test_that_shows_it() {
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, code_tables);
    let rows = &table.rows;
    assert!(rows.len() >= 40, "{} rows under the table", rows.len());
    let mut counts: BTreeMap<&str, usize> = STATUSES.iter().map(|status| (*status, 0)).collect();
    let mut problems = Vec::new();
    for row in rows {
        let section = &row[1];
        for standard in standards(&row[0]) {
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
        if !says_what_its_status_says(status, &row[4]) {
            problems.push(format!(
                "{section}: a row that is done has nothing not done, and no other status has an empty cell"
            ));
        }
        let implementers = listed(&row[5]);
        let tests = listed(&row[6]);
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
            if !file.starts_with("tests/")
                || !file.ends_with(".rs")
                || !defines_function(&crate_dir().join(file), function)
            {
                problems.push(format!("{section}: `{test}` names no test function"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // The totals under the table agree with its rows.
    let totals = document
        .lines()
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
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, code_tables);
    let mut problems = Vec::new();
    let mut probed = Vec::new();
    let probes = || {
        PROBES
            .iter()
            .map(|probe| (probe, Place::Body))
            .chain(HEADER_PROBES.iter().map(|probe| (probe, Place::Header)))
            .chain(UNPARSED_PROBES.iter().map(|probe| (probe, Place::Unparsed)))
    };
    for row in &table.rows {
        let (section, status, not_done) = (row[1].as_str(), row[3].as_str(), row[4].as_str());
        let constructs = code_spans(not_done);
        for construct in &constructs {
            let Some((probe, place)) = probes()
                .find(|(probe, _)| probe.section == section && probe.construct == *construct)
            else {
                problems.push(format!("{section}: `{construct}` has no probe"));
                continue;
            };
            probed.push((section, *construct));
            if status == "done" {
                problems.push(format!("{section}: a row that is done lists `{construct}`"));
                continue;
            }
            let in_header = place == Place::Header;
            let reported = match place {
                Place::Header => unsupported_of_header(probe.source),
                Place::Body => unsupported_of(probe.source),
                Place::Unparsed => syntax_error_of(probe.source),
            };
            let Some(reported) = reported else {
                // A header probe is read by `unsupported_of_header` alone:
                // the reader of a body does not parse a `#( ... )` list.
                let messages = match place {
                    Place::Header => "the header reports no unsupported construct".to_owned(),
                    Place::Body => format!("{:?}", diagnostics_of(probe.source).messages()),
                    Place::Unparsed => {
                        problems.push(format!(
                            "{section}: the parser reads `{construct}` now: `{}` parses, and \
                             the row says what the typing layer makes of it",
                            probe.source
                        ));
                        continue;
                    }
                };
                problems.push(format!(
                    "{section}: `{construct}` is not reported as unsupported: `{}` {messages}",
                    probe.source
                ));
                continue;
            };
            let source = if in_header {
                format!("module m{};\nendmodule\n", probe.source)
            } else {
                format!("module m;\n{}\nendmodule\n", probe.source)
            };
            let body = source
                .find(probe.source)
                .expect("the probe is in the module");
            let start = reported.start.as_usize();
            let end = reported.end.as_usize();
            if start < body || end > body + probe.source.len() {
                problems.push(format!(
                    "{section}: `{construct}` is reported at {start}..{end}, outside its probe"
                ));
            }
        }
        // Only the constructs take backticks, and a statement closes its own.
        for statement in not_done.lines() {
            if statement.split('`').count() % 2 == 0 {
                problems.push(format!(
                    "{section}: a backtick is not closed in `{statement}`"
                ));
            }
        }
    }
    for (probe, _) in probes() {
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

/// The range of the first syntax error of a module body the parser does
/// not read, and `None` for one it reads.
fn syntax_error_of(source: &str) -> Option<iapyx_syntax::TextRange> {
    Language::SystemVerilog
        .parse(&format!("module m;\n{source}\nendmodule\n"))
        .diagnostics()
        .iter()
        .find(|diagnostic| diagnostic.severity == iapyx_syntax::Severity::Error)
        .map(|diagnostic| diagnostic.range)
}

/// The range of the first construct a module body reports as unsupported.
fn unsupported_of(source: &str) -> Option<iapyx_syntax::TextRange> {
    diagnostics_of(source)
        .unsupported_constructs()
        .first()
        .map(|diagnostic| diagnostic.range)
}

/// [`unsupported_of`] for the header of a module whose body is empty: the
/// parameter ports and the ports of the header are read as
/// [`MapScope::add_ports`] reads them.
fn unsupported_of_header(source: &str) -> Option<iapyx_syntax::TextRange> {
    let parse = Language::SystemVerilog.parse(&format!("module m{source};\nendmodule\n"));
    assert!(
        parse.is_ok(),
        "`{source}` does not parse:\n{}",
        parse.render("probe.sv")
    );
    let module = ast::ModuleDecl::cast(
        parse
            .syntax()
            .child_node(SyntaxKind::MODULE_DECL)
            .expect("a module"),
    )
    .expect("a module declaration");
    let mut diagnostics = Diagnostics::new();
    MapScope::new().add_ports(&module, &mut diagnostics);
    diagnostics
        .unsupported_constructs()
        .first()
        .map(|diagnostic| diagnostic.range)
}
