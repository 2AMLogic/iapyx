use std::fs;
use std::path::PathBuf;

const MECHANISMS: [(&str, &str); 4] = [
    ("4.1", "Clock generation inside the simulator"),
    ("4.2", "Batched value reads and writes"),
    ("4.3", "Callback coalescing"),
    ("4.4", "A fast path for common trigger patterns"),
];

const CLASSES: [&str; 2] = ["No cocotb change", "Upstream proposal"];

const COUNT_COLUMNS: [&str; 3] = ["VPI calls in", "Callbacks out", "Into Python"];

struct Table {
    header: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn note() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/cocotb-fast.md");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

fn heading_level(line: &str) -> Option<usize> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    (hashes > 0 && line[hashes..].starts_with(' ')).then_some(hashes)
}

fn heading_text(line: &str) -> &str {
    line.trim_start_matches('#').trim()
}

fn find_heading(lines: &[&str], level: usize, matches: impl Fn(&str) -> bool) -> Option<usize> {
    lines
        .iter()
        .position(|l| heading_level(l) == Some(level) && matches(heading_text(l)))
}

fn section_end(lines: &[&str], start: usize, level: usize) -> usize {
    (start + 1..lines.len())
        .find(|&i| heading_level(lines[i]).is_some_and(|h| h <= level))
        .unwrap_or(lines.len())
}

fn section<'a>(lines: &'a [&'a str], level: usize, starts_with: &str) -> &'a [&'a str] {
    let start = find_heading(lines, level, |t| t.starts_with(starts_with))
        .unwrap_or_else(|| panic!("missing level-{level} heading starting with {starts_with:?}"));
    &lines[start..section_end(lines, start, level)]
}

fn is_row(line: &str) -> bool {
    line.trim_start().starts_with('|')
}

fn is_separator(line: &str) -> bool {
    is_row(line) && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn cells(line: &str) -> Vec<String> {
    let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
    inner.split('|').map(|c| c.trim().to_string()).collect()
}

fn tables(lines: &[&str]) -> Vec<Table> {
    let mut found = Vec::new();
    let mut i = 0;
    while i + 1 < lines.len() {
        if is_row(lines[i]) && is_separator(lines[i + 1]) {
            let header = cells(lines[i]);
            let mut rows = Vec::new();
            let mut j = i + 2;
            while j < lines.len() && is_row(lines[j]) {
                rows.push(cells(lines[j]));
                j += 1;
            }
            found.push(Table { header, rows });
            i = j;
        } else {
            i += 1;
        }
    }
    found
}

#[test]
fn each_mechanism_lists_preserved_behaviour_and_test() {
    let note = note();
    let lines: Vec<&str> = note.lines().collect();
    for (number, name) in MECHANISMS {
        let heading = format!("{number} {name}");
        let start = find_heading(&lines, 3, |t| t == heading)
            .unwrap_or_else(|| panic!("missing `### {heading}`"));
        let end = section_end(&lines, start, 3);
        for required in ["Preserved behaviour", "Test"] {
            let sub = find_heading(&lines[start..end], 4, |t| t == required)
                .unwrap_or_else(|| panic!("`### {heading}` has no `#### {required}`"));
            let sub_end = section_end(&lines, start + sub, 4);
            let body = &lines[start + sub + 1..sub_end];
            assert!(
                body.iter().any(|l| !l.trim().is_empty()),
                "`### {heading}` has an empty `#### {required}`"
            );
        }
    }
}

#[test]
fn classification_table_classifies_every_mechanism() {
    let note = note();
    let lines: Vec<&str> = note.lines().collect();
    let table = tables(section(&lines, 2, "5."))
        .into_iter()
        .find(|t| t.header.last().map(String::as_str) == Some("cocotb change"))
        .expect("section 5 has no table whose last column is `cocotb change`");
    assert!(
        !table.rows.is_empty(),
        "the classification table has no rows"
    );
    for row in &table.rows {
        assert_eq!(
            row.len(),
            table.header.len(),
            "row {row:?} does not have {} cells",
            table.header.len()
        );
        assert!(
            CLASSES.contains(&row[row.len() - 1].as_str()),
            "row {row:?} is not one of {CLASSES:?}"
        );
    }
    for (number, name) in MECHANISMS {
        assert!(
            table.rows.iter().any(|r| r[0].starts_with(number)),
            "no row classifies {number} {name}"
        );
    }
}

#[test]
fn crossing_count_tables_add_up() {
    let note = note();
    let lines: Vec<&str> = note.lines().collect();
    let section = section(&lines, 2, "3.");
    let count_tables: Vec<Table> = tables(section)
        .into_iter()
        .filter(|t| {
            COUNT_COLUMNS
                .iter()
                .all(|c| t.header.iter().any(|h| h == c))
        })
        .collect();
    assert!(
        !count_tables.is_empty(),
        "section 3 has no table with the columns {COUNT_COLUMNS:?}"
    );
    for table in &count_tables {
        let column: Vec<usize> = COUNT_COLUMNS
            .iter()
            .map(|c| table.header.iter().position(|h| h == c).unwrap())
            .collect();
        let mut sums = [0u32; 3];
        let mut has_total = false;
        for row in &table.rows {
            assert_eq!(row.len(), table.header.len(), "row {row:?}");
            let counts: Vec<u32> = column
                .iter()
                .map(|&i| {
                    row[i]
                        .parse()
                        .unwrap_or_else(|e| panic!("{} in {row:?}: {e}", row[i]))
                })
                .collect();
            assert!(
                counts[2] <= counts[1],
                "{row:?}: more callbacks reach Python than are delivered"
            );
            if row[0].starts_with("Total") {
                assert_eq!(
                    counts, sums,
                    "{} does not equal the sum of the rows above ({sums:?})",
                    row[0]
                );
                has_total = true;
            } else {
                for (sum, count) in sums.iter_mut().zip(counts) {
                    *sum += count;
                }
            }
        }
        assert!(has_total, "table {:?} has no Total row", table.header);
    }
}
