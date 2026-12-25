use std::path::PathBuf;

const DOC: &str = include_str!("../../../docs/gate-level.md");

fn table() -> &'static str {
    timing_census::extract_table(DOC).expect("docs/gate-level.md carries the census table")
}

fn cells(line: &str) -> Vec<&str> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

fn is_known_label(label: &str) -> bool {
    let dynamic =
        |prefix: &str| label.starts_with(prefix) && label.ends_with('`') && label.contains(" = `");
    let scoped =
        |attr: &str| label.starts_with(&format!("`{attr}` in `")) && label.ends_with("()` groups");
    dynamic("`timing_type`")
        || dynamic("`timing_sense`")
        || ["related_pin", "when", "three_state"]
            .iter()
            .any(|a| scoped(a))
}

#[test]
fn table_rows_are_registered_constructs() {
    let lines: Vec<&str> = table().lines().collect();
    assert!(lines.len() > 2, "table has a header and data rows");
    let width = cells(lines[0]).len();
    assert_eq!(width, 6, "label, reference and one column per library view");
    assert_eq!(cells(lines[0])[0], "Construct");
    for label in [
        "sky130_fd_sc_hd",
        "gf180mcu_fd_sc_mcu7t5v0",
        "gf180mcu_fd_sc_mcu9t5v0",
        "ihp-sg13g2",
    ] {
        assert!(lines[0].contains(label), "table names the {label} library");
    }
    let mut ids = std::collections::BTreeSet::new();
    for line in &lines[1..] {
        if line.starts_with("|---") {
            continue;
        }
        let row = cells(line);
        assert_eq!(row.len(), width, "row `{line}` has {width} cells");
        if row[0].starts_with("**") {
            assert!(
                row[1..].iter().all(|c| c.is_empty()),
                "group header `{line}`"
            );
            continue;
        }
        for c in &row[2..] {
            assert!(
                c.parse::<u64>().is_ok() || c.ends_with("(1 file)") || c.ends_with(" files)"),
                "cell `{c}` in `{line}` is a count with an optional file count"
            );
        }
        if row[1] != "-"
            && !row[1].starts_with("Liberty")
            && !row[1].starts_with("SDF 3.0")
            && !row[1].starts_with("SDF 2.1")
        {
            assert!(
                row[1].starts_with("1364-2001 §"),
                "reference `{}` in `{line}` cites IEEE 1364-2001 by clause",
                row[1]
            );
        }
        let known =
            timing_census::CONSTRUCTS.iter().any(|c| c.label == row[0]) || is_known_label(row[0]);
        assert!(known, "row `{}` is a registered construct", row[0]);
        assert!(ids.insert(row[0]), "row `{}` appears once", row[0]);
    }
}

#[test]
fn note_covers_delay_models_pulses_and_checks_with_clauses() {
    for heading in [
        "## Delay models",
        "## Pulse handling",
        "## Timing checks and notifiers",
    ] {
        assert!(DOC.contains(heading), "note has `{heading}`");
    }
    for reference in [
        "§14.3.3",
        "§14.3.2",
        "§14.4",
        "§14.6",
        "§15.5",
        "§15.6",
        "§15.8",
        "§16.2",
        "§16.6",
        "IEEE 1497",
    ] {
        assert!(DOC.contains(reference), "note cites `{reference}`");
    }
}

#[test]
fn liberty_rows_state_the_group_they_count_in() {
    let lines: Vec<&str> = table().lines().collect();
    for (label, scope) in [
        ("`timing()` groups", "Liberty `timing()` group"),
        (
            "`related_pin` in `timing()` groups",
            "Liberty `timing()` group",
        ),
        ("`when` in `timing()` groups", "Liberty `timing()` group"),
        ("`three_state` in `pin()` groups", "Liberty `pin()` group"),
    ] {
        let row = lines
            .iter()
            .find(|l| l.starts_with(&format!("| {label} |")))
            .unwrap_or_else(|| panic!("no {label} row"));
        assert_eq!(cells(row)[1], scope, "{label}");
    }
    assert!(!table().contains("whole file"));
}

#[test]
fn census_command_records_pinned_revisions() {
    assert!(DOC.contains("-p timing-census -- recorded"));
    for sha in [
        "ac7fb61f06e6470b94e8afdf7c25268f62fbd7b1",
        "0ef8889a8df0acf959683fbe73013f342a2206a2",
        "02b7af3f8d88c0b014d9af3db6a17f02aa983305",
        "e73adb4045731ddec21634146d536380057f6a26",
    ] {
        assert!(DOC.contains(sha), "note pins revision {sha}");
    }
}

#[test]
#[ignore = "needs the four cell libraries checked out under $IAPYX_TIMING_CENSUS_ROOT"]
fn live_census_matches_the_recorded_table() {
    let Ok(root) = std::env::var("IAPYX_TIMING_CENSUS_ROOT") else {
        panic!("IAPYX_TIMING_CENSUS_ROOT is not set");
    };
    let scanned = timing_census::recorded_census(&PathBuf::from(root)).unwrap();
    assert_eq!(timing_census::render_table(&scanned).trim_end(), table());
}
