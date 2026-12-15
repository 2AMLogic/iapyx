//! Checks `docs/vpi.md` against the mechanically derived inventories in
//! `tools/vpi-trace/data`: the checklist names every VPI identifier that
//! cocotb's VPI shim references, and its tier 0 is exactly the surface the
//! first bench exercises.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crate directory has a parent")
        .to_path_buf()
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
}

/// One row of a checklist table: `| [ ] | `sym`, `sym` | what cocotb does | tier |`.
struct Row {
    symbols: BTreeSet<String>,
    tier: String,
}

fn backticked(cell: &str) -> BTreeSet<String> {
    cell.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn is_checklist_row(cells: &[String]) -> bool {
    matches!(cells.first().map(String::as_str), Some("[ ]") | Some("[x]"))
}

fn table_cells(line: &str) -> Option<Vec<String>> {
    line.trim()
        .strip_prefix('|')
        .and_then(|l| l.strip_suffix('|'))
        .map(|l| l.split('|').map(str::trim).map(str::to_owned).collect())
}

/// Rows of every table in the document whose first cell is a checkbox.
fn checklist(doc: &str) -> Vec<Row> {
    doc.lines()
        .filter_map(table_cells)
        .filter(|cells| is_checklist_row(cells))
        .map(|cells| Row {
            symbols: backticked(cells.get(1).expect("row has a symbol cell")),
            tier: cells.last().expect("row has a tier cell").clone(),
        })
        .collect()
}

fn tier(rows: &[Row], tier: &str) -> BTreeSet<String> {
    rows.iter()
        .filter(|r| r.tier == tier)
        .flat_map(|r| r.symbols.iter().cloned())
        .collect()
}

/// `kind<TAB>name<TAB>...` lines of an inventory file, without its `#` header.
fn inventory(relative: &str) -> BTreeSet<String> {
    read(relative)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            l.split('\t')
                .nth(1)
                .expect("inventory line has a name")
                .to_owned()
        })
        .collect()
}

/// Every VPI constant a first-bench call kind names, over every simulator
/// traced: the routine and each `vpi*`/`cb*` argument, including the
/// `objtype <type>` observations.
fn first_bench_tokens(relative: &str) -> BTreeSet<String> {
    read(relative)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .flat_map(|l| {
            l.split_whitespace()
                .skip_while(|t| t.parse::<u64>().is_ok() || *t == "-")
        })
        .map(|t| t.rsplit('=').next().unwrap().to_owned())
        .filter(|t| t.starts_with("vpi") || t.starts_with("cb"))
        .collect()
}

fn missing(expected: &BTreeSet<String>, actual: &BTreeSet<String>) -> Vec<String> {
    expected.difference(actual).cloned().collect()
}

#[test]
fn checklist_names_every_identifier_cocotb_references() {
    let doc = read("docs/vpi.md");
    let rows = checklist(&doc);
    assert!(!rows.is_empty(), "docs/vpi.md has no checklist rows");
    let listed: BTreeSet<String> = rows
        .iter()
        .flat_map(|r| r.symbols.iter().cloned())
        .collect();
    let referenced = inventory("tools/vpi-trace/data/cocotb-2.1.0-vpi-inventory.txt");
    assert!(
        missing(&referenced, &listed).is_empty(),
        "referenced by cocotb's VPI shim but not in the checklist: {:?}",
        missing(&referenced, &listed)
    );
    let extra: Vec<String> = listed.difference(&referenced).cloned().collect();
    assert!(
        extra.is_empty(),
        "in the checklist but not referenced by cocotb's VPI shim: {extra:?}"
    );
}

#[test]
fn checklist_rows_are_well_formed() {
    let doc = read("docs/vpi.md");
    for (n, cells) in doc.lines().filter_map(table_cells).enumerate() {
        if is_checklist_row(&cells) {
            assert!(
                cells.len() >= 4,
                "checklist row {n} must have status, symbols, use and tier cells"
            );
        }
    }
    let rows = checklist(&doc);
    for row in &rows {
        assert!(
            matches!(row.tier.as_str(), "L" | "0" | "1" | "2" | "-"),
            "tier must be L, 0, 1, 2 or -: {:?}",
            row.symbols
        );
        assert!(!row.symbols.is_empty(), "a checklist row names no symbol");
    }
    let mut seen = BTreeSet::new();
    for row in &rows {
        for s in &row.symbols {
            assert!(
                seen.insert(s.clone()),
                "`{s}` is listed in two checklist rows"
            );
        }
    }
    for t in ["0", "1", "2"] {
        assert!(!tier(&rows, t).is_empty(), "no checklist row has tier {t}");
    }
}

#[test]
fn tier_zero_is_exactly_the_first_bench_surface() {
    let rows = checklist(&read("docs/vpi.md"));
    let tier_zero = tier(&rows, "0");
    let measured = first_bench_tokens("tools/vpi-trace/data/first-bench-calls.txt");
    assert!(
        missing(&measured, &tier_zero).is_empty(),
        "exercised by the first bench but not in tier 0: {:?}",
        missing(&measured, &tier_zero)
    );
    assert!(
        missing(&tier_zero, &measured).is_empty(),
        "in tier 0 but never exercised by the first bench: {:?}",
        missing(&tier_zero, &measured)
    );
}

#[test]
fn first_bench_measurements_use_referenced_identifiers() {
    let referenced = inventory("tools/vpi-trace/data/cocotb-2.1.0-vpi-inventory.txt");
    let measured = first_bench_tokens("tools/vpi-trace/data/first-bench-calls.txt");
    assert!(
        missing(&measured, &referenced).is_empty(),
        "first-bench trace names identifiers outside the cocotb inventory: {:?}",
        missing(&measured, &referenced)
    );
}

#[test]
fn loading_mechanism_is_specified() {
    let doc = read("docs/vpi.md");
    let loading = doc
        .split("\n## Loading")
        .nth(1)
        .expect("docs/vpi.md has a `## Loading` section")
        .split("\n## ")
        .next()
        .unwrap();
    for token in [
        "vlog_startup_routines",
        "vlog_startup_routines_bootstrap",
        "cocotbvpi_entry_point",
        "vpi_get_vlog_info",
        "cbStartOfSimulation",
        "vpi_control",
        "GPI_USERS",
        "PYGPI_PYTHON_BIN",
        "COCOTB_TEST_MODULES",
        "COCOTB_TOPLEVEL",
        "iapyx",
    ] {
        assert!(
            loading.contains(token),
            "the Loading section does not mention {token}"
        );
    }
}
