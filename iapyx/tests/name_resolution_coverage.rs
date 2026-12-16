//! `docs/name-resolution-coverage.md` lists every rule of name resolution
//! by the section of IEEE 1800 that states it, as done, partial or not
//! started. The table is written by hand, so this test keeps it honest:
//! every status is one of the three, a named test exists, a `Read by`
//! cell names a function of the module, a row that is done names a test
//! and says nothing is left, a row that is not done says what is, and the
//! totals under the table agree with its rows.

use std::fs;
use std::path::PathBuf;

const DOC: &str = "docs/name-resolution-coverage.md";
const STATUSES: [&str; 3] = ["done", "partial", "not started"];
const COLUMNS: [&str; 6] = [
    "Section",
    "Rules",
    "Status",
    "What is not resolved",
    "Read by",
    "Tests",
];
const TEST_FILE: &str = "tests/name_resolution.rs";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn document() -> String {
    fs::read_to_string(crate_dir().parent().unwrap().join(DOC)).expect(DOC)
}

/// The rows of the table under its heading: the cells of each row, without
/// their backticks.
fn rows(document: &str) -> Vec<Vec<String>> {
    let lines: Vec<&str> = document.lines().collect();
    let start = lines
        .iter()
        .position(|line| line.trim() == "## The table")
        .expect("the table has its heading");
    lines[start + 1..]
        .iter()
        .skip_while(|line| line.trim().is_empty())
        .take_while(|line| !line.trim().is_empty())
        .skip(2)
        .map(|line| {
            line.trim()
                .trim_start_matches('|')
                .trim_end_matches('|')
                .split('|')
                .map(|cell| cell.trim().replace('`', ""))
                .collect()
        })
        .collect()
}

/// Whether a function of this name is defined in the files of a directory.
fn function_defined(directory: &str, function: &str) -> bool {
    let Ok(entries) = fs::read_dir(crate_dir().join(directory)) else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .path()
                .extension()
                .is_some_and(|extension| extension == "rs")
        })
        .any(|entry| {
            fs::read_to_string(entry.path())
                .map(|text| {
                    text.lines()
                        .any(|line| line.contains(&format!("fn {function}(")))
                })
                .unwrap_or(false)
        })
}

/// The names a cell lists, split at its commas.
fn names(cell: &str) -> Vec<&str> {
    cell.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

#[test]
fn every_row_names_a_status_a_test_and_its_reader() {
    let document = document();
    let header: Vec<String> = document
        .lines()
        .find(|line| line.trim_start().starts_with("| Section |"))
        .expect("the table has its header")
        .trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_owned())
        .collect();
    assert_eq!(header, COLUMNS, "the table's columns");

    let mut problems = Vec::new();
    let mut counts = [0usize; 3];
    for row in rows(&document) {
        if row.len() != COLUMNS.len() {
            problems.push(format!(
                "row {row:?}: {} cells, expected {}",
                row.len(),
                COLUMNS.len()
            ));
            continue;
        }
        let (section, status, missing, read_by, tests) =
            (&row[0], &row[2], &row[3], &row[4], &row[5]);
        let Some(index) = STATUSES.iter().position(|&candidate| candidate == status) else {
            problems.push(format!(
                "section {section}: status {status:?} is not one of {STATUSES:?}"
            ));
            continue;
        };
        counts[index] += 1;
        if status == "done" {
            if !missing.is_empty() {
                problems.push(format!(
                    "section {section} is done and still says: {missing}"
                ));
            }
            if tests.is_empty() {
                problems.push(format!("section {section} is done and names no test"));
            }
        } else if missing.is_empty() {
            problems.push(format!(
                "section {section} is {status} and does not say what is left"
            ));
        }
        if status == "not started" && !read_by.is_empty() {
            problems.push(format!(
                "section {section} is not started and names a reader: {read_by}"
            ));
        }
        for reader in names(read_by) {
            if !function_defined("src/names", reader) {
                problems.push(format!("section {section}: `Read by` names `{reader}`, which is not a function of `src/names`"));
            }
        }
        for test in names(tests) {
            let Some((file, function)) = test.split_once("::") else {
                problems.push(format!(
                    "section {section}: a test is written `{test}`, not `file::function`"
                ));
                continue;
            };
            if file != TEST_FILE {
                problems.push(format!(
                    "section {section}: test `{test}` is not in `{TEST_FILE}`"
                ));
            }
            if !function_defined("tests", function) {
                problems.push(format!("section {section}: test `{test}` does not exist"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(counts, [11, 10, 3], "update the totals under the table");

    let totals = format!(
        "{} rows: {} done, {} partial, {} not started.",
        counts[0] + counts[1] + counts[2],
        counts[0],
        counts[1],
        counts[2]
    );
    assert!(
        document.contains(&totals),
        "the totals under the table do not read `{totals}`"
    );
}
