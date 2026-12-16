//! `docs/elaboration-coverage.md` lists every section of IEEE 1364-2005 and
//! IEEE 1800 that elaboration reads as done, partial or not started. The
//! table is written by hand, so this test keeps it honest: every status is one
//! of the three, the totals under the table agree with its rows, a named test
//! exists, and a row that is done names the differential test.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const DOC: &str = "../docs/elaboration-coverage.md";
const STATUSES: [&str; 3] = ["done", "partial", "not started"];
const COLUMNS: usize = 5;
const DIFFERENTIAL: &str = "tests/elaboration_differential.rs";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn rows(doc: &str) -> Vec<Vec<String>> {
    let table = doc
        .split("## The table")
        .nth(1)
        .and_then(|rest| rest.split("## Totals").next())
        .expect("the table of the coverage document");
    table
        .lines()
        .filter(|line| line.starts_with('|'))
        .skip(2)
        .map(|line| {
            line.trim_matches('|')
                .split('|')
                .map(str::trim)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn named_tests(cell: &str) -> Vec<(String, String)> {
    cell.split('`')
        .filter_map(|entry| entry.split_once("::"))
        .filter(|(file, _)| file.starts_with("tests/"))
        .map(|(file, test)| (file.to_owned(), test.to_owned()))
        .collect()
}

fn test_exists(file: &str, test: &str) -> bool {
    let path = crate_dir().join(file);
    fs::read_to_string(&path)
        .map(|source| source.contains(&format!("fn {test}(")))
        .unwrap_or(false)
}

#[test]
fn every_row_has_a_known_status_and_the_totals_agree() {
    let doc = fs::read_to_string(crate_dir().join(DOC)).expect(DOC);
    let mut counts: BTreeMap<&str, usize> = STATUSES.iter().map(|status| (*status, 0)).collect();
    for row in rows(&doc) {
        assert_eq!(row.len(), COLUMNS, "a row of five cells: {row:?}");
        assert!(
            STATUSES.contains(&row[2].as_str()),
            "section `{}`: status `{}` is not one of {STATUSES:?}",
            row[0],
            row[2]
        );
        *counts.get_mut(row[2].as_str()).unwrap() += 1;
    }
    let total: String = format!(
        "{} rows: {} done, {} partial, {} not started.",
        counts.values().sum::<usize>(),
        counts["done"],
        counts["partial"],
        counts["not started"]
    );
    assert!(
        doc.contains(&total),
        "the totals say something other than `{total}`"
    );
}

#[test]
fn every_named_test_exists_and_a_done_row_names_the_differential_test() {
    let doc = fs::read_to_string(crate_dir().join(DOC)).expect(DOC);
    for row in rows(&doc) {
        let tests = named_tests(&row[4]);
        for (file, test) in &tests {
            assert!(
                test_exists(file, test),
                "no test `{file}::{test}` for section `{}`",
                row[0]
            );
        }
        if row[2] == "done" {
            assert!(
                tests.iter().any(|(file, _)| file == DIFFERENTIAL),
                "the done row `{}` names no test of {DIFFERENTIAL}",
                row[0]
            );
        }
        if row[2] == "not started" {
            assert!(
                tests.is_empty(),
                "the not started row `{}` names tests",
                row[0]
            );
        }
    }
}
