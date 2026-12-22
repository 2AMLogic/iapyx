//! `docs/name-resolution-coverage.md` lists every rule of name resolution
//! by the section of IEEE 1800 that states it, as done, partial or not
//! started. The table is written by hand, so this test keeps it honest:
//! every status is one of the three, a named test exists, a `Read by` line
//! of a row's block names a function of the module, a row that is done
//! names a test and says nothing is left, a row that is not done says what
//! is, and the totals under the table agree with its rows.

mod common;

use common::{
    code_tables, coverage_table, crate_dir, defines_function, read, rust_files_under, tables,
    ScanDepth,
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

/// Whether a function of this name is defined in the files of a directory.
fn function_defined(directory: &str, function: &str) -> bool {
    rust_files_under(&crate_dir().join(directory), ScanDepth::Direct)
        .iter()
        .any(|path| defines_function(path, function))
}

/// The names a block lists under a label, one a line, without the backticks
/// of code.
fn names(cell: &str) -> Vec<String> {
    cell.replace('`', "")
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_nested_helper_cannot_satisfy_a_name_resolution_row() {
    assert!(function_defined("tests/typing_common", "scope_of_sv"));
    assert!(!function_defined("tests", "scope_of_sv"));
}

#[test]
#[should_panic(expected = "no matching coverage table under `## The table`")]
fn a_table_moved_to_the_archive_is_rejected() {
    let document = "## The table\n\n## Archive\n\n| Section |\n| --- |\n| Names |\n";
    coverage_table(document, &["Section"], tables);
}

/// The shared reader, on a table whose long cells are in a block per row.
const IN_BLOCKS: &str = "\
## The table

| Section | Status |
|---|---|
| §1 | done |
| §2 | partial |

### §1

**Tests**

- `tests/name_resolution.rs::one`

### §2

**What is not resolved**

- `x` is not read;
- `y` is neither.

**Read by**

- `lookup`

**Tests**

- `tests/name_resolution.rs::two`
";

#[test]
fn the_long_cells_are_read_from_a_block_per_row() {
    let table = coverage_table(IN_BLOCKS, &COLUMNS, code_tables);
    assert_eq!(table.header, COLUMNS);
    assert_eq!(
        table.rows,
        [
            ["§1", "", "done", "", "", "`tests/name_resolution.rs::one`"],
            [
                "§2",
                "",
                "partial",
                "`x` is not read;\n`y` is neither.",
                "`lookup`",
                "`tests/name_resolution.rs::two`",
            ],
        ]
    );
}

#[test]
#[should_panic(expected = "block 1 under the coverage table is headed `§2`, and its row is `§1`")]
fn a_block_under_another_row_is_rejected() {
    let document = IN_BLOCKS
        .replace("### §1", "### §2")
        .replace("### §2\n\n**What", "### §1\n\n**What");
    coverage_table(&document, &COLUMNS, code_tables);
}

#[test]
#[should_panic(expected = "the coverage table has 2 rows and 1 block under it")]
fn a_block_without_its_row_is_rejected() {
    let document = IN_BLOCKS.split("### §2").next().unwrap();
    coverage_table(document, &COLUMNS, code_tables);
}

#[test]
#[should_panic(expected = "`Written by` under `§2` is not one of the long columns")]
fn a_label_that_names_no_long_column_is_rejected() {
    let document = IN_BLOCKS.replace("**Read by**", "**Written by**");
    coverage_table(&document, &COLUMNS, code_tables);
}

#[test]
#[should_panic(expected = "`Tests` is written twice under `§2`")]
fn a_label_written_twice_in_a_block_is_rejected() {
    let document = IN_BLOCKS.replace("**Read by**", "**Tests**");
    coverage_table(&document, &COLUMNS, code_tables);
}

#[test]
#[should_panic(expected = "under `§2`, an item is written before any label")]
fn an_item_before_any_label_is_rejected() {
    let document = IN_BLOCKS.replace("### §2\n\n", "### §2\n\n- `lookup`\n\n");
    coverage_table(&document, &COLUMNS, code_tables);
}

#[test]
#[should_panic(expected = "under `§2`, a line is neither a label nor an item: `see below`")]
fn a_line_that_is_neither_a_label_nor_an_item_is_rejected() {
    let document = IN_BLOCKS.replace("- `lookup`\n", "- `lookup`\nsee below\n");
    coverage_table(&document, &COLUMNS, code_tables);
}

#[test]
fn every_row_names_a_status_a_test_and_its_reader() {
    let document = read(DOC);
    let table = coverage_table(&document, &COLUMNS, code_tables);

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
            if !function_defined("src/names", &reader) {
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
