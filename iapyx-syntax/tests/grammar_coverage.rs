//! `docs/grammar-coverage.md` lists every section of Annex A the parser
//! reads as done, partial or not started. The table is written by hand,
//! so this test keeps it honest: every status is one of the three, a row
//! that reads something names a function of the crate and a test that
//! shows it, a row that reads nothing names neither, the totals under
//! the table agree with its rows, and every alternative a row with probes
//! names agrees with what the parser does to its probe.

#[path = "../../iapyx/tests/common/mod.rs"]
mod common;

use common::{code_tables, coverage_table, crate_dir, defines_function, read, unfenced};
use iapyx_syntax::ast::{self, AstNode};
use iapyx_syntax::{
    parse_systemverilog,
    SyntaxKind::{CHECKER_DECL, SEQ_BLOCK, TYPEDEF_DECL},
};
use std::collections::BTreeMap;
use std::fs;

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

/// The cells of a table row without their backticks.
fn plain(cells: &[String]) -> Vec<String> {
    cells.iter().map(|cell| cell.replace('`', "")).collect()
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

/// Whether `item`, one item of a checker's body, parses without a
/// diagnostic into one `CHECKER_ITEM` that covers it whole (§A.1.8);
/// otherwise, what the parser reports or reads instead.
fn reads_checker_item(item: &str) -> Result<(), String> {
    let source = format!(
        "checker c (input logic a);\n  {item}\nendchecker\nmodule top(input logic a);\n  c u1(a);\nendmodule\n"
    );
    let parsed = parse_systemverilog(&source);
    if !parsed.diagnostics().is_empty() {
        return Err(format!("reports:\n{}", parsed.render("probe.sv")));
    }
    // The checker at the compilation-unit scope, not a checker nested in it.
    let Some(outer) = parsed.syntax().child_node(CHECKER_DECL) else {
        return Err("reads no checker at the compilation-unit scope".to_string());
    };
    let items: Vec<String> = ast::CheckerDecl::from_syntax(outer)
        .items()
        .map(|item| item.text().to_string())
        .collect();
    if items.as_slice() != [item] {
        return Err(format!("reads {items:?} as the checker's items"));
    }
    Ok(())
}

/// Whether `statement`, one statement of the `initial` block of a module,
/// parses without a diagnostic into one assignment, increment or task
/// enable that covers it whole (A.6.4 `statement_item`); otherwise, what
/// the parser reports or reads instead.
fn reads_statement_item(statement: &str) -> Result<(), String> {
    let source = format!(
        concat!(
            "typedef struct packed {{int a;}} s_t;\n",
            "class C; int x; function void m(); endfunction endclass\n",
            "module m;\n",
            "  s_t v;\n",
            "  C c;\n",
            "  int a;\n",
            "  function s_t make(); s_t r; return r; endfunction\n",
            "  initial begin\n",
            "    {statement}\n",
            "  end\n",
            "endmodule\n",
        ),
        statement = statement
    );
    let parsed = parse_systemverilog(&source);
    if !parsed.diagnostics().is_empty() {
        return Err(format!("reports:\n{}", parsed.render("probe.sv")));
    }
    let Some(block) = parsed
        .syntax()
        .descendant(SEQ_BLOCK)
        .and_then(ast::SeqBlock::cast)
    else {
        return Err("reads no block in the initial construct".to_string());
    };
    let read: Vec<ast::Stmt> = block.statements().collect();
    let [read] = read.as_slice() else {
        return Err(format!(
            "reads {} statements in the initial block, not one",
            read.len()
        ));
    };
    if read.syntax().text() != statement {
        return Err(format!(
            "reads `{}`, not the probe whole",
            read.syntax().text()
        ));
    }
    match read.kind() {
        ast::StmtKind::Blocking(_)
        | ast::StmtKind::Nonblocking(_)
        | ast::StmtKind::IncDec(_)
        | ast::StmtKind::Task(_) => Ok(()),
        kind => Err(format!("reads `{statement}` as {kind:?}")),
    }
}

/// The rows with probes: the A.2 `typedef_declaration` row, whose
/// alternatives are those of a forward `typedef` (§6.18), by name or by a
/// keyword before the name; the A.1.8 `checker_or_generate_item` row, whose
/// alternatives are what a checker's body admits, each written in a
/// checker's body as the probe of it; and the A.6 `blocking_assignment` row
/// of a statement that opens with a parenthesis, whose alternatives are its
/// forms, each the statement in the `initial` block of a module as the
/// probe of it.
const PROBED_ROWS: [ProbedRow; 3] = [
    ProbedRow {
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
    },
    ProbedRow {
        section: "A.1.8",
        production: "checker_or_generate_item",
        reads: reads_checker_item,
        alternatives: &[
            ("data_declaration", "int x;"),
            ("rand data_declaration", "rand int r;"),
            (
                "function_declaration",
                "function int f(int y);\n    return y + 1;\n  endfunction",
            ),
            (
                "checker_declaration",
                "checker inner (input logic b);\n    int z;\n  endchecker : inner",
            ),
            (
                "assertion_item_declaration",
                "property p1;\n    a |=> a;\n  endproperty",
            ),
            (
                "covergroup_declaration",
                "covergroup cg @(posedge a);\n    cp: coverpoint a;\n  endgroup",
            ),
            ("genvar_declaration", "genvar i;"),
            (
                "clocking_declaration",
                "clocking cb @(posedge a);\n    input a;\n  endclocking",
            ),
            (
                "default clocking clocking_identifier ;",
                "default clocking cb;",
            ),
            (
                "default disable iff expression_or_dist ;",
                "default disable iff a;",
            ),
            (";", ";"),
            ("initial_construct", "initial a = 0;"),
            ("always_construct", "always_ff @(posedge a) a <= 1;"),
            ("final_construct", "final $display(\"done\");"),
            ("continuous_assign", "assign a = 1;"),
            ("assertion_item", "a1: assert property (@(posedge a) a);"),
            ("checker_instantiation", "child u(a);"),
            (
                "loop_generate_construct",
                "for (genvar i = 0; i < 2; i++) begin : g\n    int t;\n  end",
            ),
            (
                "conditional_generate_construct",
                "if (a) begin : h\n    int y;\n  end",
            ),
            ("generate_region", "generate\n    int q;\n  endgenerate"),
            ("elaboration_system_task", "$error(\"in checker\");"),
        ],
    },
    ProbedRow {
        section: "A.6",
        production: "blocking_assignment",
        reads: reads_statement_item,
        alternatives: &[
            ("(a) = 1;", "(a) = 1;"),
            ("(v).a = 1;", "(v).a = 1;"),
            ("(c).m();", "(c).m();"),
            ("(make()).x = 1;", "(make()).x = 1;"),
        ],
    },
];

#[test]
fn every_row_of_the_coverage_table_names_what_reads_it_and_a_test_that_shows_it() {
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, code_tables);
    let rows: Vec<Vec<String>> = table
        .rows
        .iter()
        .filter(|cells| cells[0].starts_with("A."))
        .map(|cells| plain(cells))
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
            if !file.starts_with("tests/") || !defines_function(&crate_dir().join(file), function) {
                problems.push(format!("{section}: `{test}` names no test function"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));

    // The totals under the table agree with its rows.
    let lines = unfenced(&document);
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
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, code_tables);
    let mut problems = Vec::new();
    for probed in &PROBED_ROWS {
        let row_name = format!("the {} row of `{}`", probed.section, probed.production);
        let row = table
            .rows
            .iter()
            .filter(|cells| cells[0].starts_with("A."))
            .find(|cells| {
                cells[0] == probed.section
                    && code_spans(&cells[1]).next() == Some(probed.production)
            });
        let Some(cells) = row else {
            problems.push(format!("{row_name}: not in the table"));
            continue;
        };
        let read: Vec<&str> = code_spans(&cells[1]).skip(1).collect();
        let not_read: Vec<&str> = code_spans(&cells[3]).collect();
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
