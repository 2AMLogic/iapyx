use std::fs;
use std::path::{Path, PathBuf};

const VENDORED_TREES: [&str; 4] = [".loom", ".claude", ".codex", ".agents"];
const LINTERS: [&str; 3] = [
    "cargo fmt --all --check",
    "cargo clippy --workspace --all-targets -- -D warnings",
    "cargo test --workspace",
];

const SKIP_ENV: &str = "IAPYX_SKIP_CI_WORKFLOW_TESTS";

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the manifest directory has a parent")
        .to_path_buf()
}

fn skipped() -> bool {
    if std::env::var_os(SKIP_ENV).is_none() {
        return false;
    }
    eprintln!(
        "skipped: `{SKIP_ENV}` is set, so nothing under {} was checked",
        repository_root().display()
    );
    true
}

fn read(relative: &str) -> String {
    let path = repository_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "{}: {error}; a packaged crate has none of the files these tests pin, \
             and `{SKIP_ENV}` skips them there, never under CI",
            path.display()
        )
    })
}

fn fields(text: &str, separator: char) -> Vec<(String, String)> {
    let mut last_key = String::new();
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (is_item, body) = match line.strip_prefix("- ") {
            Some(item) => (true, item),
            None => (false, line),
        };
        match body.split_once(separator) {
            Some((key, value)) => {
                last_key = key.trim().to_owned();
                found.push((last_key.clone(), value.trim().to_owned()));
            }
            None if is_item => found.push((last_key.clone(), body.trim().to_owned())),
            None => {}
        }
    }
    found
}

fn values<'a>(fields: &'a [(String, String)], key: &str) -> Vec<&'a str> {
    fields
        .iter()
        .filter(|(field, _)| field == key)
        .map(|(_, value)| value.as_str())
        .collect()
}

fn one<'a>(fields: &'a [(String, String)], key: &str) -> &'a str {
    let found = values(fields, key);
    assert_eq!(
        found.len(),
        1,
        "expected exactly one `{key}` field, found {found:?}"
    );
    found[0]
}

fn unquote(value: &str) -> String {
    value.trim_matches(['"', '\'']).to_owned()
}

fn list(fields: &[(String, String)], key: &str) -> Vec<String> {
    values(fields, key)
        .into_iter()
        .flat_map(|value| {
            if value.starts_with('[') {
                value
                    .trim_matches(['[', ']'])
                    .split(',')
                    .map(|item| unquote(item.trim()))
                    .collect::<Vec<_>>()
            } else {
                vec![unquote(value)]
            }
        })
        .filter(|item| !item.is_empty())
        .collect()
}

fn workflow() -> Vec<(String, String)> {
    fields(&read(".github/workflows/ci.yml"), ':')
}

#[test]
fn ci_runs_on_pull_requests_and_on_pushes_to_main() {
    if skipped() {
        return;
    }
    let ci = workflow();
    assert_eq!(values(&ci, "pull_request"), [""]);
    assert_eq!(values(&ci, "push"), [""]);
    assert_eq!(list(&ci, "branches"), ["main"]);
}

/// A merge queue runs a workflow's checks on its candidate commit through the
/// `merge_group` event. A workflow that gates pull requests without declaring
/// it never reports there, and a required check that never reports stalls the
/// queue.
#[test]
fn workflows_that_gate_pull_requests_also_gate_merge_groups() {
    if skipped() {
        return;
    }
    let directory = repository_root().join(".github/workflows");
    let mut checked = 0;
    for entry in fs::read_dir(&directory).expect("the workflow directory is readable") {
        let name = entry
            .expect("a workflow directory entry")
            .file_name()
            .to_string_lossy()
            .into_owned();
        if !(name.ends_with(".yml") || name.ends_with(".yaml")) {
            continue;
        }
        let workflow = fields(&read(&format!(".github/workflows/{name}")), ':');
        if values(&workflow, "pull_request").is_empty() {
            continue;
        }
        checked += 1;
        assert_eq!(
            values(&workflow, "merge_group"),
            [""],
            "{name} runs on pull requests but declares no merge_group trigger"
        );
    }
    assert!(checked > 0, "no workflow gates pull requests");
}

#[test]
fn ci_cancels_superseded_runs_on_pull_requests_and_never_on_main() {
    if skipped() {
        return;
    }
    let ci = workflow();
    assert_eq!(values(&ci, "concurrency"), [""]);
    assert_eq!(values(&ci, "group").len(), 1);
    // Cancel only on pull requests; a started `main` run is never cancelled.
    assert_eq!(
        one(&ci, "cancel-in-progress"),
        "${{ github.event_name == 'pull_request' }}"
    );
}

#[test]
fn ci_runs_every_linter_on_x86_64_and_arm64() {
    if skipped() {
        return;
    }
    let ci = workflow();
    for job in ["fmt", "clippy", "test"] {
        assert!(
            values(&ci, "name")
                .iter()
                .any(|name| name.starts_with(&format!("{job} ("))),
            "no `{job}` job in the workflow"
        );
    }
    assert_eq!(values(&ci, "runs-on"), ["${{ matrix.runner }}"; 3]);
    assert_eq!(
        list(&ci, "runner"),
        [
            "ubuntu-24.04",
            "ubuntu-24.04-arm",
            "ubuntu-24.04",
            "ubuntu-24.04-arm",
            "ubuntu-24.04",
            "ubuntu-24.04-arm",
        ]
    );
    for linter in LINTERS {
        assert!(
            values(&ci, "run").contains(&linter),
            "`{linter}` is not run by the workflow"
        );
    }
}

#[test]
fn toolchain_is_pinned_to_stable_with_rustfmt_and_clippy() {
    if skipped() {
        return;
    }
    let toolchain = fields(&read("rust-toolchain.toml"), '=');
    assert_eq!(unquote(one(&toolchain, "channel")), "stable");
    assert_eq!(list(&toolchain, "components"), ["rustfmt", "clippy"]);
}

/// `docs/status.md` is regenerated after every push to `main`. It reaches
/// `main` only through a pull request, so the job never gates a pull request
/// or a merge group, it writes with the one permission its job declares, and
/// the merge of its own report, which changes nothing but the report, must
/// not run it again.
#[test]
fn the_pass_rate_report_is_regenerated_on_main_and_publishes_through_a_pull_request() {
    if skipped() {
        return;
    }
    let text = read(".github/workflows/status.yml");
    let status = fields(&text, ':');
    assert!(values(&status, "pull_request").is_empty());
    assert!(values(&status, "merge_group").is_empty());
    assert_eq!(values(&status, "workflow_dispatch"), [""]);
    assert_eq!(list(&status, "branches"), ["main"]);
    assert_eq!(list(&status, "paths-ignore"), ["docs/status.md"]);
    assert_eq!(values(&status, "permissions"), ["", ""]);
    assert_eq!(values(&status, "contents"), ["read", "write"]);
    assert_eq!(values(&status, "cancel-in-progress"), ["false"]);
    assert!(
        values(&status, "run").contains(&"cargo build --workspace"),
        "the workflow does not build iapyx"
    );
    for step in [
        "tools/conformance/conformance fetch",
        "tools/status/status --out docs/status.md",
        "loom:review-requested",
        "steps.report.outputs.moved == 'false'",
        "git ls-remote --exit-code --heads origin refs/heads/status/report",
        "git push origin --delete status/report",
    ] {
        assert!(text.contains(step), "the workflow has no `{step}`");
    }
}

#[test]
fn cargo_linters_exclude_the_vendored_trees() {
    if skipped() {
        return;
    }
    let cargo = fields(&read("Cargo.toml"), '=');
    assert_eq!(list(&cargo, "exclude"), VENDORED_TREES);
}

#[test]
fn ci_never_skips_the_tests_that_pin_it() {
    let under_ci = std::env::var_os("CI").is_some();
    let skip_requested = std::env::var_os(SKIP_ENV).is_some();
    assert!(
        !(under_ci && skip_requested),
        "`{SKIP_ENV}` is set under CI, where every other test in this file would report `ok` without checking anything"
    );
}
