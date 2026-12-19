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

fn is_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') {
        return false;
    }
    let found = cells(trimmed);
    !found.is_empty()
        && found.iter().all(|cell| {
            !cell.is_empty()
                && cell
                    .chars()
                    .all(|character| character == '-' || character == ':')
        })
}

pub fn tables(md: &str) -> Vec<Table> {
    tables_in(&prose(md))
}

pub fn code_tables(md: &str) -> Vec<Table> {
    tables_in(&unfenced(md).join("\n"))
}

/// Find the coverage table under the document's `## The table` heading.
pub fn coverage_table(md: &str, columns: &[&str], parse: fn(&str) -> Vec<Table>) -> Table {
    let mut lines = unfenced(md).into_iter();
    lines
        .find(|line| line.trim() == "## The table")
        .expect("missing `## The table` heading");
    let section: Vec<_> = lines
        .take_while(|line| !matches!(line.split_whitespace().next(), Some("#" | "##")))
        .collect();
    parse(&section.join("\n"))
        .into_iter()
        .find(|table| table.has_header(columns))
        .expect("no matching coverage table under `## The table`")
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
