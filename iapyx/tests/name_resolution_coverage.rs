//! `docs/name-resolution-coverage.md` lists every rule of name resolution
//! by the section of IEEE 1800 that states it, as done, partial or not
//! started. The table is written by hand, so this test keeps it honest:
//! every status is one of the three, a named test exists, a `Read by`
//! cell names a function of the module, a row that is done names a test
//! and says nothing is left, a row that is not done says what is, and the
//! totals under the table agree with its rows.

mod common;

use common::{
    coverage_table, crate_dir, defines_function, read, rust_files_under, tables, ScanDepth,
};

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

/// What is wrong with an entry of a `Tests` cell, when something is. An
/// entry is written `file::function`, the file is the test file of name
/// resolution, and the function is looked for in that file alone: a test of
/// the same name in a sibling file is not a test of name resolution, and a
/// test that moved out of the file leaves its entry stale.
fn citation_problem(test: &str) -> Option<String> {
    let Some((file, function)) = test.split_once("::") else {
        return Some(format!("a test is written `{test}`, not `file::function`"));
    };
    if file != TEST_FILE {
        return Some(format!("test `{test}` is not in `{TEST_FILE}`"));
    }
    if !defines_function(&crate_dir().join(TEST_FILE), function) {
        return Some(format!("test `{test}` does not exist"));
    }
    None
}

/// Whether a function of this name is defined in the files of a directory.
fn function_defined(directory: &str, function: &str) -> bool {
    rust_files_under(&crate_dir().join(directory), ScanDepth::Direct)
        .iter()
        .any(|path| defines_function(path, function))
}

/// The names a cell lists, split at its commas.
fn names(cell: &str) -> Vec<&str> {
    cell.split(',')
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .collect()
}

#[test]
fn a_nested_helper_cannot_satisfy_a_name_resolution_row() {
    assert!(function_defined("tests/typing_common", "scope_of_sv"));
    assert!(!function_defined("tests", "scope_of_sv"));
    let cited = format!("{TEST_FILE}::scope_of_sv");
    assert_eq!(
        citation_problem(&cited),
        Some(format!("test `{cited}` does not exist"))
    );
}

#[test]
fn a_test_of_a_sibling_file_cannot_satisfy_a_name_resolution_row() {
    const SIBLING: &str = "tests/elaboration_coverage.rs";
    let function = "the_totals_agree_with_the_table";
    assert!(
        defines_function(&crate_dir().join(SIBLING), function),
        "`{function}` is no longer a test of `{SIBLING}`: name another test of a sibling file here"
    );

    let cited = format!("{TEST_FILE}::{function}");
    assert_eq!(
        citation_problem(&cited),
        Some(format!("test `{cited}` does not exist"))
    );
    let cited = format!("{SIBLING}::{function}");
    assert_eq!(
        citation_problem(&cited),
        Some(format!("test `{cited}` is not in `{TEST_FILE}`"))
    );
}

#[test]
#[should_panic(expected = "no matching coverage table under `## The table`")]
fn a_table_moved_to_the_archive_is_rejected() {
    let document = "## The table\n\n## Archive\n\n| Section |\n| --- |\n| Names |\n";
    coverage_table(document, &["Section"], tables);
}

#[test]
fn every_row_names_a_status_a_test_and_its_reader() {
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, tables);

    let mut problems = Vec::new();
    let mut counts = [0usize; 3];
    for row in &table.rows {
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
        for test in &names(tests) {
            if let Some(problem) = citation_problem(test) {
                problems.push(format!("section {section}: {problem}"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(counts, [15, 14, 1], "update the totals under the table");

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
