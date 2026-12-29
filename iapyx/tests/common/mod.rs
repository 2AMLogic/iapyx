#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn repo_root() -> PathBuf {
    crate_dir()
        .parent()
        .expect("the crate directory sits inside the repository")
        .to_path_buf()
}

pub fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// Whether a file defines a function of a name, with generic parameters or
/// without.
pub fn defines_function(path: &Path, name: &str) -> bool {
    let needles = [format!("fn {name}("), format!("fn {name}<")];
    fs::read_to_string(path)
        .map(|text| {
            text.lines()
                .any(|line| needles.iter().any(|needle| line.contains(needle)))
        })
        .unwrap_or(false)
}

pub enum ScanDepth {
    Direct,
    Recursive,
}

/// The `.rs` files directly in a directory or in its whole tree.
pub fn rust_files_under(dir: &Path, depth: ScanDepth) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if matches!(depth, ScanDepth::Recursive) {
                    pending.push(path);
                }
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    found
}

pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Table {
    pub fn has_header(&self, expected: &[&str]) -> bool {
        self.header.len() == expected.len()
            && self
                .header
                .iter()
                .zip(expected)
                .all(|(found, wanted)| found.as_str() == *wanted)
    }
}

fn fence_marker(line: &str) -> Option<String> {
    let marker: String = line
        .trim_start()
        .chars()
        .take_while(|character| *character == '`' || *character == '~')
        .collect();
    let first = marker.chars().next()?;
    (marker.len() >= 3 && marker.chars().all(|character| character == first)).then_some(marker)
}

/// The lines outside every fenced block.
pub fn unfenced(md: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut fence: Option<String> = None;
    for line in md.lines() {
        if let Some(marker) = fence_marker(line) {
            if fence.as_deref() == Some(marker.as_str()) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(marker);
            }
            continue;
        }
        if fence.is_none() {
            lines.push(line);
        }
    }
    lines
}

/// The unfenced lines without the backticks of inline code, so that a name
/// in code reads like the name.
pub fn prose(md: &str) -> String {
    unfenced(md)
        .iter()
        .map(|line| line.replace('`', ""))
        .collect::<Vec<String>>()
        .join("\n")
}

fn cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

/// The cells of a row of a table, where a `\|` is a pipe inside a cell and
/// separates nothing: the way a pipe is written in a cell of a table of
/// markdown.
pub fn escaped_cells(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for character in line
        .trim()
        .trim_start_matches('|')
        .trim_end_matches('|')
        .chars()
    {
        if escaped {
            cell.push('\\');
            cell.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '|' {
            cells.push(cell.trim().to_owned());
            cell.clear();
        } else {
            cell.push(character);
        }
    }
    cells.push(cell.trim().to_owned());
    cells
}

/// Whether the cells of a row are those of the separator of a table: at
/// least one cell, none empty, and each of `-` and `:` alone. How the
/// cells are read from the line is left to the caller.
pub fn is_separator_row(cells: &[String]) -> bool {
    !cells.is_empty()
        && cells.iter().all(|cell| {
            !cell.is_empty()
                && cell
                    .chars()
                    .all(|character| character == '-' || character == ':')
        })
}

fn is_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') {
        return false;
    }
    is_separator_row(&cells(trimmed))
}

pub fn tables(md: &str) -> Vec<Table> {
    tables_in(&prose(md))
}

pub fn code_tables(md: &str) -> Vec<Table> {
    tables_in(&unfenced(md).join("\n"))
}

/// Find the coverage table under the document's `## The table` heading.
///
/// The table holds some of `columns`, in their order. The rest, the long
/// ones, are in a block per row under the table: a `###` heading that names
/// the row, the cells of its row up to the column `Section` joined by a
/// space, and under a bold label per long column the lines of the cell, one
/// statement or one name each. A long cell is its lines joined by a newline.
/// `parse` reads the table; the lines of a block are read as written.
pub fn coverage_table(md: &str, columns: &[&str], parse: fn(&str) -> Vec<Table>) -> Table {
    let mut lines = unfenced(md).into_iter();
    lines
        .find(|line| line.trim() == "## The table")
        .expect("missing `## The table` heading");
    let section: Vec<&str> = lines
        .take_while(|line| !matches!(line.split_whitespace().next(), Some("#" | "##")))
        .collect();
    let table = parse(&section.join("\n"))
        .into_iter()
        .find(|table| is_part_of(&table.header, columns))
        .expect("no matching coverage table under `## The table`");
    // Where each column is written: its cell of the table, or the block.
    let written: Vec<Option<usize>> = columns
        .iter()
        .map(|column| table.header.iter().position(|cell| cell == column))
        .collect();
    if written.iter().all(Option::is_some) {
        return table;
    }
    let long: Vec<&str> = columns
        .iter()
        .zip(&written)
        .filter_map(|(column, at)| at.is_none().then_some(*column))
        .collect();
    for row in &table.rows {
        assert_eq!(
            row.len(),
            table.header.len(),
            "a row of the coverage table has {} cells, and its header {}: {row:?}",
            row.len(),
            table.header.len()
        );
    }
    let header_at = section
        .iter()
        .position(|line| line.trim_start().starts_with('|') && cells(line) == table.header)
        .expect("the coverage table is under `## The table`");
    let blocks = blocks_under(
        &section[header_at + 2 + table.rows.len()..],
        table.rows.len(),
        &long,
    );
    let section_column = columns
        .iter()
        .position(|column| *column == "Section")
        .expect("a column is named `Section`");
    let key: Vec<usize> = written[..=section_column]
        .iter()
        .map(|at| at.expect("`Section` and the columns before it are in the table"))
        .collect();
    Table {
        header: columns.iter().map(|column| column.to_string()).collect(),
        rows: table
            .rows
            .iter()
            .zip(&blocks)
            .map(|(row, block)| {
                let named = key
                    .iter()
                    .map(|at| row[*at].as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                assert_eq!(
                    block.heading.replace('`', ""),
                    named.replace('`', ""),
                    "block {} under the coverage table is headed `{}`, and its row is `{named}`",
                    block.number,
                    block.heading
                );
                columns
                    .iter()
                    .zip(&written)
                    .map(|(column, at)| match at {
                        Some(at) => row[*at].clone(),
                        None => block.cell(column),
                    })
                    .collect()
            })
            .collect(),
    }
}

/// Whether a long cell says nothing: no character of it is left once the
/// backticks of code and the white space are removed. A code span around a
/// space is an item of a block, and it is neither a statement nor a name.
pub fn says_nothing(cell: &str) -> bool {
    cell.chars()
        .all(|character| character == '`' || character.is_whitespace())
}

/// Whether `header` is `columns` with some of its cells left out, in order.
fn is_part_of(header: &[String], columns: &[&str]) -> bool {
    let mut rest = columns;
    header.iter().all(|cell| {
        let Some(at) = rest.iter().position(|column| column == cell) else {
            return false;
        };
        rest = &rest[at + 1..];
        true
    })
}

/// A block under the table: its heading and, per label, the lines under it.
struct Block<'a> {
    number: usize,
    heading: String,
    labelled: Vec<(&'a str, Vec<String>)>,
}

impl Block<'_> {
    /// The lines under a label, joined by a newline; none when the label
    /// is left out, which is a cell that is empty.
    fn cell(&self, label: &str) -> String {
        self.labelled
            .iter()
            .find(|(found, _)| *found == label)
            .map_or_else(String::new, |(_, lines)| lines.join("\n"))
    }
}

/// The blocks that follow the table, one per row, in the order of the rows.
fn blocks_under<'a>(lines: &[&'a str], rows: usize, long: &[&'a str]) -> Vec<Block<'a>> {
    let mut blocks: Vec<Block> = Vec::new();
    let mut open: Option<usize> = None;
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(heading) = line.strip_prefix("### ") {
            assert!(
                blocks.len() < rows,
                "the coverage table has {rows} rows and a block more under it, headed `{heading}`"
            );
            open = None;
            blocks.push(Block {
                number: blocks.len() + 1,
                heading: heading.trim().to_string(),
                labelled: Vec::new(),
            });
            continue;
        }
        let block = blocks.last_mut().unwrap_or_else(|| {
            panic!(
                "under `## The table`, after the table and before any block, a line is written: `{line}`"
            )
        });
        let heading = block.heading.as_str();
        if let Some(label) = line
            .strip_prefix("**")
            .and_then(|rest| rest.strip_suffix("**"))
        {
            let column = long
                .iter()
                .copied()
                .find(|column| *column == label)
                .unwrap_or_else(|| {
                    panic!(
                        "`{label}` under `{heading}` is not one of the long columns of the table: {long:?}"
                    )
                });
            assert!(
                !block.labelled.iter().any(|(found, _)| *found == column),
                "`{label}` is written twice under `{heading}`"
            );
            block.labelled.push((column, Vec::new()));
            open = Some(block.labelled.len() - 1);
        } else if let Some(item) = line.strip_prefix("- ") {
            let at = open.unwrap_or_else(|| {
                panic!("under `{heading}`, an item is written before any label: `{item}`")
            });
            assert!(!item.is_empty(), "under `{heading}`, an item is empty");
            block.labelled[at].1.push(item.to_string());
        } else {
            panic!("under `{heading}`, a line is neither a label nor an item: `{line}`");
        }
    }
    assert_eq!(
        blocks.len(),
        rows,
        "the coverage table has {rows} rows and {} block{} under it",
        blocks.len(),
        if blocks.len() == 1 { "" } else { "s" }
    );
    blocks
}

fn tables_in(text: &str) -> Vec<Table> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    let mut index = 0;
    while index + 1 < lines.len() {
        if lines[index].trim_start().starts_with('|') && is_separator(lines[index + 1]) {
            let mut rows = Vec::new();
            let mut end = index + 2;
            while end < lines.len() && lines[end].trim_start().starts_with('|') {
                rows.push(cells(lines[end]));
                end += 1;
            }
            found.push(Table {
                header: cells(lines[index]),
                rows,
            });
            index = end;
        } else {
            index += 1;
        }
    }
    found
}
