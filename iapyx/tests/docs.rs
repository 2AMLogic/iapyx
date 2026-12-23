//! Checks that keep the documentation skeleton true to the repository it
//! describes. `README.md` links the three documents under `docs/`, each
//! document is the single home of the facts it states, and those facts match
//! the repository: the crate table against `Cargo.toml`, the licence list
//! against `deny.toml`, the register against the specifications, the results
//! table against its own field list. Each check reads the committed files, so
//! a change that breaks a rule fails `cargo test` instead of waiting for a
//! reader to notice.

mod common;

use common::{prose, read, repo_root, tables, unfenced};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

const README: &str = "README.md";
const CONTRIBUTING: &str = "CONTRIBUTING.md";
const CHANGELOG: &str = "CHANGELOG.md";
const CHANGE_FILES: &str = "changelog.d";
const CHANGE_KINDS: [&str; 6] = [
    "added",
    "changed",
    "deprecated",
    "removed",
    "fixed",
    "security",
];
const CLAUDE: &str = "CLAUDE.md";
const CARGO_MANIFEST: &str = "Cargo.toml";
const ARCHITECTURE: &str = "docs/architecture.md";
const BENCHMARKS: &str = "docs/benchmarks.md";
const SOURCES: &str = "docs/sources.md";
const BENCHMARKS_TABLE: &str = "tools/bench/benchmarks.toml";
const DENY: &str = "deny.toml";
const LICENCE_LIST_END: &str = "; the list deny.toml enforces)";
const SKELETON: [&str; 3] = [ARCHITECTURE, BENCHMARKS, SOURCES];
const LINKED_DOCS: [&str; 8] = [
    README,
    "ROADMAP.md",
    CONTRIBUTING,
    CHANGELOG,
    ARCHITECTURE,
    BENCHMARKS,
    SOURCES,
    "docs/specs/README.md",
];

const CRATE_HEADER: [&str; 4] = ["Crate", "Stage", "Status", "What it does"];
const STAGE_HEADER: [&str; 5] = ["Stage", "Input", "Output", "Crate", "Status"];
const FIELD_HEADER: [&str; 2] = ["Field", "What it records"];
const REGISTER_HEADER: [&str; 7] = [
    "Source",
    "What it is",
    "Licence",
    "Access",
    "Read on",
    "Revision",
    "Spec",
];
const SPEC_HEADER: [&str; 5] = ["Source", "Revision", "Licence", "Read on", "Scope"];
const STATUSES: [&str; 2] = ["built", "planned"];
const ACCESS: [&str; 2] = ["open to all", "spec route only"];
const NONE: &str = "—";
const MIN_DESIGNS_PER_BENCHMARK: usize = 2;

fn without_code(line: &str) -> String {
    let mut text = String::new();
    let mut code = false;
    for character in line.chars() {
        if character == '`' {
            code = !code;
        } else if !code {
            text.push(character);
        }
    }
    text
}

/// The destination of every markdown link outside code.
fn link_targets(md: &str) -> Vec<String> {
    let text: Vec<String> = unfenced(md).iter().map(|line| without_code(line)).collect();
    let text = text.join("\n");
    let mut targets = Vec::new();
    let mut rest = text.as_str();
    while let Some(open) = rest.find("](") {
        let after = &rest[open + 2..];
        let Some(close) = after.find(')') else {
            break;
        };
        targets.push(after[..close].trim().to_string());
        rest = &after[close + 1..];
    }
    targets
}

fn slug(heading: &str) -> String {
    heading
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric() || matches!(character, ' ' | '-' | '_'))
        .collect::<String>()
        .replace(' ', "-")
}

fn headings(md: &str) -> Vec<String> {
    let text = prose(md);
    text.lines()
        .filter_map(|line| {
            let level = line
                .chars()
                .take_while(|character| *character == '#')
                .count();
            (1..=6)
                .contains(&level)
                .then(|| slug(line[level..].trim_start()))
        })
        .collect()
}

fn broken_links(md: &str, from: &str) -> Vec<String> {
    let document = repo_root().join(from);
    let base = document.parent().expect("a document path");
    link_targets(md)
        .into_iter()
        .filter(|target| {
            !target.is_empty() && !target.contains("://") && !target.starts_with("mailto:")
        })
        .filter_map(|target| {
            let (file, anchor) = target.split_once('#').unwrap_or((&target, ""));
            let path = base.join(file);
            if !path.exists() {
                return Some(format!("{from}: `{target}` does not resolve"));
            }
            let text = fs::read_to_string(&path).ok()?;
            if !anchor.is_empty() && !headings(&text).contains(&anchor.to_string()) {
                return Some(format!("{from}: `{target}` names no heading"));
            }
            None
        })
        .collect()
}

/// A path with `.` dropped and `..` resolved, without touching the file
/// system.
fn normalize(path: &Path) -> PathBuf {
    let mut resolved = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            component => resolved.push(component),
        }
    }
    resolved
}

fn leap(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if leap(year) => 29,
        _ => 28,
    }
}

fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let (Ok(year), Ok(month), Ok(day)) = (
        text[..4].parse::<u32>(),
        text[5..7].parse::<u32>(),
        text[8..].parse::<u32>(),
    ) else {
        return false;
    };
    (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)
}

/// The entries of `workspace.members` of the root manifest, in file order.
fn workspace_members(manifest: &str) -> Vec<String> {
    let manifest = toml_edit::Document::parse(manifest)
        .unwrap_or_else(|err| panic!("{CARGO_MANIFEST}: {err}"));
    manifest
        .get("workspace")
        .and_then(toml_edit::Item::as_table_like)
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml_edit::Item::as_array)
        .expect("Cargo.toml declares its workspace members")
        .iter()
        .map(|member| member.as_str().expect("a workspace member is a string"))
        .map(String::from)
        .collect()
}

fn register_problems(md: &str) -> Vec<String> {
    let Some(register) = tables(md)
        .into_iter()
        .find(|candidate| candidate.has_header(&REGISTER_HEADER))
    else {
        return vec![format!("no table with the header {REGISTER_HEADER:?}")];
    };
    let mut problems = Vec::new();
    let mut sources = BTreeSet::new();
    for (index, row) in register.rows.iter().enumerate() {
        let name = format!("register row {} ({})", index + 1, row[0]);
        if row.len() != REGISTER_HEADER.len() {
            problems.push(format!(
                "{name}: {} cells, expected {}",
                row.len(),
                REGISTER_HEADER.len()
            ));
            continue;
        }
        for (column, cell) in REGISTER_HEADER.iter().zip(row) {
            if cell.is_empty() {
                problems.push(format!("{name}: {column} is empty"));
            }
        }
        if !ACCESS.contains(&row[3].as_str()) {
            problems.push(format!(
                "{name}: Access `{}` is neither `{}` nor `{}`",
                row[3], ACCESS[0], ACCESS[1]
            ));
        }
        if !is_date(&row[4]) {
            problems.push(format!(
                "{name}: Read on `{}` is not a calendar date",
                row[4]
            ));
        }
        let (revision, spec) = (row[5] != NONE, row[6] != NONE);
        if revision != spec {
            problems.push(format!("{name}: Revision and Spec are filled together"));
        }
        if revision && spec && link_targets(&row[6]).is_empty() {
            problems.push(format!("{name}: Spec does not link to the specification"));
        }
        if !sources.insert((&row[0], &row[5])) {
            problems.push(format!(
                "{name}: repeats a Source and Revision already listed"
            ));
        }
    }
    problems
}

fn spec_header_problems(text: &str, spec: &str) -> Vec<String> {
    SPEC_HEADER
        .iter()
        .filter(|field| {
            let label = format!("{field}:");
            !text
                .lines()
                .take(12)
                .any(|line| line.trim_start().starts_with(&label))
        })
        .map(|field| format!("{spec}: the header has no {field} line"))
        .collect()
}

fn specifications() -> Vec<String> {
    let Ok(entries) = fs::read_dir(repo_root().join("docs/specs")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|extension| extension == "md")
                && name != "README.md"
        })
        .map(|name| format!("docs/specs/{name}"))
        .collect();
    names.sort();
    names
}

/// `specs` pairs each specification's repository path with its text.
fn provenance_problems(register: &str, specs: &[(String, String)]) -> Vec<String> {
    let Some(found) = tables(register)
        .into_iter()
        .find(|candidate| candidate.has_header(&REGISTER_HEADER))
    else {
        return vec![format!("no table with the header {REGISTER_HEADER:?}")];
    };
    let docs = Path::new(SOURCES)
        .parent()
        .expect("the register lives under docs");
    let mut problems = Vec::new();
    for (spec, text) in specs {
        problems.extend(spec_header_problems(text, spec));
        let recorded = found.rows.iter().any(|row| {
            row.get(6).is_some_and(|cell| {
                link_targets(cell)
                    .iter()
                    .any(|target| normalize(&docs.join(target)) == Path::new(spec))
            })
        });
        if !recorded {
            problems.push(format!("{spec} has no row of {SOURCES} linking to it"));
        }
    }
    problems
}

fn crate_problems(architecture: &str, members: &[String]) -> Vec<String> {
    let Some(found) = tables(architecture)
        .into_iter()
        .find(|candidate| candidate.has_header(&CRATE_HEADER))
    else {
        return vec![format!("no table with the header {CRATE_HEADER:?}")];
    };
    let mut problems = Vec::new();
    let mut statuses = BTreeMap::new();
    for row in &found.rows {
        if row.len() != CRATE_HEADER.len() {
            problems.push(format!(
                "crate row {row:?}: {} cells, expected {}",
                row.len(),
                CRATE_HEADER.len()
            ));
            continue;
        }
        let (name, status) = (row[0].trim().to_string(), row[2].trim().to_string());
        if !STATUSES.contains(&status.as_str()) {
            problems.push(format!(
                "crate `{name}`: status `{status}` is neither `{}` nor `{}`",
                STATUSES[0], STATUSES[1]
            ));
            continue;
        }
        if statuses.insert(name.clone(), status).is_some() {
            problems.push(format!("crate `{name}` is listed twice"));
        }
    }
    let built: BTreeSet<String> = statuses
        .iter()
        .filter(|(_, status)| *status == "built")
        .map(|(name, _)| name.clone())
        .collect();
    let members: BTreeSet<String> = members.iter().cloned().collect();
    for name in members.difference(&built) {
        problems.push(format!(
            "`{name}` is a workspace member but no crate row marks it built"
        ));
    }
    for name in built.difference(&members) {
        problems.push(format!(
            "`{name}` is marked built but is not a workspace member"
        ));
    }
    problems
}

fn stage_problems(architecture: &str) -> Vec<String> {
    let found = tables(architecture);
    let Some(stages) = found
        .iter()
        .find(|candidate| candidate.has_header(&STAGE_HEADER))
    else {
        return vec![format!("no table with the header {STAGE_HEADER:?}")];
    };
    let Some(crates) = found
        .iter()
        .find(|candidate| candidate.has_header(&CRATE_HEADER))
    else {
        return vec![format!("no table with the header {CRATE_HEADER:?}")];
    };
    let status_of = |name: &str| {
        crates
            .rows
            .iter()
            .filter(|row| row.len() >= CRATE_HEADER.len())
            .find(|row| row[0].trim() == name)
            .map(|row| row[2].trim())
    };
    let mut problems = Vec::new();
    for row in &stages.rows {
        if row.len() != STAGE_HEADER.len() {
            problems.push(format!(
                "stage row {row:?}: {} cells, expected {}",
                row.len(),
                STAGE_HEADER.len()
            ));
            continue;
        }
        let (stage, status) = (row[0].trim(), row[4].trim());
        if !STATUSES.contains(&status) {
            problems.push(format!(
                "stage `{stage}`: status `{status}` is neither `{}` nor `{}`",
                STATUSES[0], STATUSES[1]
            ));
            continue;
        }
        let names: Vec<String> = row[3]
            .trim()
            .split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty() && *name != NONE)
            .map(String::from)
            .collect();
        for name in &names {
            match status_of(name) {
                None => problems.push(format!(
                    "stage `{stage}` names crate `{name}`, which the crate table does not list"
                )),
                Some(crate_status) if status == "built" && crate_status != "built" => problems
                    .push(format!(
                        "stage `{stage}` is built but crate `{name}` is {crate_status}"
                    )),
                _ => {}
            }
        }
        if status == "built" && names.is_empty() {
            problems.push(format!("stage `{stage}` is built but names no crate"));
        }
    }
    problems
}

fn results_problems(benchmarks: &str) -> Vec<String> {
    let found = tables(benchmarks);
    let Some(fields) = found
        .iter()
        .find(|candidate| candidate.has_header(&FIELD_HEADER))
    else {
        return vec![format!("no table with the header {FIELD_HEADER:?}")];
    };
    let mut problems = Vec::new();
    let mut required = Vec::new();
    for row in &fields.rows {
        if row.len() != FIELD_HEADER.len() || row[0].is_empty() || row[1].is_empty() {
            problems.push(format!(
                "field row {row:?}: a Field or its description is empty"
            ));
            continue;
        }
        required.push(row[0].clone());
    }
    if required.is_empty() {
        problems.push("no field is listed".to_string());
    }
    let Some(results) = found.iter().find(|candidate| candidate.header == required) else {
        problems.push(format!("no results table with the columns {required:?}"));
        return problems;
    };
    for (index, row) in results.rows.iter().enumerate() {
        let name = format!("result row {} ({})", index + 1, row[0]);
        if row.len() != required.len() {
            problems.push(format!(
                "{name}: {} cells, expected {}",
                row.len(),
                required.len()
            ));
            continue;
        }
        for (field, cell) in required.iter().zip(row) {
            if cell.is_empty() {
                problems.push(format!("{name}: {field} is empty"));
            }
        }
    }
    problems
}

/// The name of every `[[benchmark]]` entry of the benchmark table, in file
/// order; `None` when the table is not valid TOML. An inline array of
/// tables under the same key is the same list to `tools/bench/bench`, so
/// it is read as one here.
fn benchmark_names(table: &str) -> Option<Vec<String>> {
    let table = toml_edit::Document::parse(table).ok()?;
    let entries = table
        .get("benchmark")
        .cloned()
        .and_then(|entries| entries.into_array_of_tables().ok());
    Some(
        entries
            .iter()
            .flatten()
            .filter_map(|entry| entry.get("name").and_then(toml_edit::Item::as_str))
            .map(String::from)
            .collect(),
    )
}

/// Every benchmark of the table has a section of its own and records for
/// at least two designs, and every record's design names a benchmark the
/// table knows.
fn benchmark_problems(benchmarks: &str, table: &str) -> Vec<String> {
    let Some(names) = benchmark_names(table) else {
        return vec![format!("{BENCHMARKS_TABLE}: not valid TOML")];
    };
    let mut problems = Vec::new();
    if names.is_empty() {
        return vec![format!("no [[benchmark]] entry in {BENCHMARKS_TABLE}")];
    }
    let document_headings = headings(benchmarks);
    let results = tables(benchmarks).into_iter().find(|candidate| {
        candidate
            .header
            .first()
            .is_some_and(|cell| cell == "Design")
    });
    let mut designs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if let Some(results) = results {
        for row in &results.rows {
            let Some(design) = row.first() else {
                continue;
            };
            let Some((benchmark, design)) = design.split_once(": ") else {
                problems.push(format!("result row {row:?}: Design names no benchmark"));
                continue;
            };
            if !names.contains(&benchmark.to_owned()) {
                problems.push(format!(
                    "result row {row:?}: benchmark `{benchmark}` is not in {BENCHMARKS_TABLE}"
                ));
                continue;
            }
            designs
                .entry(benchmark.to_owned())
                .or_default()
                .insert(design.to_owned());
        }
    } else {
        problems.push("no results table".to_owned());
    }
    for name in &names {
        let section = format!("Benchmark: {name}");
        if !document_headings.contains(&slug(&section)) {
            problems.push(format!(
                "{name} has no `## {section}` section in {BENCHMARKS}"
            ));
        }
        let counted = designs.get(name).map_or(0, BTreeSet::len);
        if counted < MIN_DESIGNS_PER_BENCHMARK {
            problems.push(format!(
                "{name} has records for {counted} design(s); a benchmark is published for at least {MIN_DESIGNS_PER_BENCHMARK}"
            ));
        }
    }
    problems
}

fn item_lead(line: &str) -> &str {
    let trimmed = line.trim_start();
    trimmed
        .strip_prefix(['-', '*', '+'])
        .unwrap_or(trimmed)
        .trim_start()
}

fn licence_boundary_problems(md: &str) -> Vec<String> {
    let mut lines = unfenced(md)
        .into_iter()
        .skip_while(|line| !item_lead(line).starts_with("**Licence boundary.**"));
    let Some(first) = lines.next() else {
        return vec!["no list item opens with \"**Licence boundary.**\"".to_string()];
    };
    let mut rule = first.to_string();
    for line in lines.take_while(|line| line.starts_with([' ', '\t'])) {
        rule.push('\n');
        rule.push_str(line);
    }
    if rule.contains(SOURCES) {
        Vec::new()
    } else {
        vec![format!(
            "the licence-boundary rule neither links to nor names {SOURCES}"
        )]
    }
}

/// A version is `X.Y.Z`, optionally followed by a pre-release or build part.
fn is_version(text: &str) -> bool {
    let core = text
        .split(['-', '+'])
        .next()
        .unwrap_or_default()
        .split('.')
        .map(str::parse::<u32>)
        .collect::<Vec<_>>();
    core.len() == 3 && core.iter().all(|part| part.is_ok())
}

/// Entries the changelog format does not allow (CONTRIBUTING.md, "Releases"):
/// `## [Unreleased]` must come first and every other entry must be
/// `## [X.Y.Z] - YYYY-MM-DD`, with or without a link after the bracket.
fn changelog_problems(md: &str) -> Vec<String> {
    let headings: Vec<&str> = unfenced(md)
        .into_iter()
        .filter(|line| line.starts_with("## ["))
        .collect();
    let mut problems = Vec::new();
    match headings.first() {
        Some(heading) if heading.starts_with("## [Unreleased") => {}
        Some(_) => problems.push("the first entry is not `## [Unreleased]`".to_string()),
        None => problems.push("no `## [` entry heading".to_string()),
    }
    for heading in headings
        .iter()
        .filter(|heading| !heading.starts_with("## [Unreleased"))
    {
        let Some((entry, rest)) = heading[4..].split_once(']') else {
            problems.push(format!("{heading}: the bracket never closes"));
            continue;
        };
        if !is_version(entry) {
            problems.push(format!("{heading}: the entry is not X.Y.Z"));
        }
        let rest = match rest.trim_start().strip_prefix('(') {
            Some(link) => link.split_once(')').map_or("", |(_, after)| after),
            None => rest,
        };
        if !rest
            .trim()
            .strip_prefix('-')
            .map(str::trim)
            .is_some_and(is_date)
        {
            problems.push(format!(
                "{heading}: a released entry is `## [X.Y.Z] - YYYY-MM-DD`"
            ));
        }
    }
    problems
}

/// What `## [Unreleased]` holds when it should hold nothing (CONTRIBUTING.md,
/// "Releases"). Between releases a change is a file of its own under
/// `changelog.d/`, so that no two pull requests write to the same lines of
/// the changelog; a release collects the files under its own heading.
fn unreleased_problems(md: &str) -> Vec<String> {
    let held: Vec<&str> = md
        .lines()
        .skip_while(|line| !line.starts_with("## [Unreleased"))
        .skip(1)
        .take_while(|line| !line.starts_with("## ["))
        .filter(|line| !line.trim().is_empty())
        .collect();
    match held.first() {
        Some(first) => vec![format!(
            "`## [Unreleased]` holds {} lines, the first `{first}`: a change not yet released is a file under `{CHANGE_FILES}/`",
            held.len()
        )],
        None => Vec::new(),
    }
}

/// What keeps a file of `changelog.d/` from being collected into a release
/// (CONTRIBUTING.md, "Releases"). Its name is `<kind>-<issue>.md` in lower
/// case, with words after the number or in its place, and it holds bullets
/// as the changelog carries them and nothing else. These are the rules of
/// `scripts/collect-changelog.sh`, which refuses what is reported here.
fn change_file_problems(name: &str, text: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let named = name
        .strip_suffix(".md")
        .and_then(|stem| stem.split_once('-'))
        .is_some_and(|(kind, rest)| {
            CHANGE_KINDS.contains(&kind)
                && rest.split('-').all(|word| {
                    !word.is_empty()
                        && word
                            .bytes()
                            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
                })
        });
    if !named {
        problems.push(format!(
            "{name}: the name is not `<kind>-<issue>.md` in lower case, with a kind of {}",
            CHANGE_KINDS.join(", ")
        ));
    }
    if text.is_empty() {
        problems.push(format!("{name}: holds no change"));
    }
    for (index, line) in text.lines().enumerate() {
        let bullet = line
            .strip_prefix("- ")
            .is_some_and(|text| !text.is_empty() && !text.starts_with(' '));
        let continuation = line.starts_with("  ") && line.chars().any(|found| found != ' ');
        if index == 0 && !bullet {
            problems.push(format!(
                "{name}:1: a change file opens with a bullet, `- ` and its text"
            ));
        } else if !bullet && !continuation {
            problems.push(format!(
                "{name}:{}: neither a bullet nor a continuation line indented by two spaces",
                index + 1
            ));
        }
    }
    problems
}

/// Read the licence identifiers from `licenses.allow` in file order.
fn allowed_licences(deny: &str) -> Result<Vec<String>, String> {
    let config = toml_edit::Document::parse(deny).map_err(|err| format!("{DENY}: {err}"))?;
    let allow = config
        .get("licenses")
        .and_then(toml_edit::Item::as_table_like)
        .and_then(|licenses| licenses.get("allow"))
        .and_then(toml_edit::Item::as_array)
        .ok_or_else(|| format!("{DENY}: the [licenses] table has no allow array"))?;
    allow
        .iter()
        .enumerate()
        .map(|(index, value)| {
            value.as_str().map(String::from).ok_or_else(|| {
                format!(
                    "{DENY}: licenses.allow entry {} must be a string",
                    index + 1
                )
            })
        })
        .collect()
}

/// Whether a dependency entry names a path and no version, once a
/// `workspace = true` entry is resolved against the root's
/// `[workspace.dependencies]`.
fn is_unversioned_path(
    entry: &toml_edit::Item,
    root: &toml_edit::Document<&str>,
    name: &str,
) -> bool {
    let Some(table) = entry.as_table_like() else {
        return false;
    };
    let inherited = table
        .get("workspace")
        .and_then(toml_edit::Item::as_bool)
        .unwrap_or(false);
    if inherited {
        return root
            .get("workspace")
            .and_then(toml_edit::Item::as_table_like)
            .and_then(|workspace| workspace.get("dependencies"))
            .and_then(toml_edit::Item::as_table_like)
            .and_then(|dependencies| dependencies.get(name))
            .is_some_and(|shared| is_unversioned_path(shared, root, name));
    }
    table.contains_key("path") && !table.contains_key("version")
}

/// The path dependencies of publishable workspace members that carry no
/// version requirement. `cargo package` refuses such a dependency, so the
/// release workflow could not package the crate. `members` pairs each member's
/// directory with its manifest text; a member with `publish = false` is never
/// packaged and is skipped.
fn unversioned_path_dependencies(root: &str, members: &[(String, String)]) -> Vec<String> {
    let Ok(root) = toml_edit::Document::parse(root) else {
        return vec![format!("{CARGO_MANIFEST}: not valid TOML")];
    };
    let mut problems = Vec::new();
    for (dir, text) in members {
        let manifest = format!("{dir}/{CARGO_MANIFEST}");
        let Ok(member) = toml_edit::Document::parse(text.as_str()) else {
            problems.push(format!("{manifest}: not valid TOML"));
            continue;
        };
        let unpublished = member
            .get("package")
            .and_then(toml_edit::Item::as_table_like)
            .and_then(|package| package.get("publish"))
            .and_then(toml_edit::Item::as_bool)
            == Some(false);
        if unpublished {
            continue;
        }
        let mut tables = Vec::new();
        for kind in ["dependencies", "build-dependencies"] {
            tables.push((kind.to_string(), member.get(kind)));
        }
        if let Some(targets) = member
            .get("target")
            .and_then(toml_edit::Item::as_table_like)
        {
            for (target, body) in targets.iter() {
                for kind in ["dependencies", "build-dependencies"] {
                    let found = body.as_table_like().and_then(|body| body.get(kind));
                    tables.push((format!("target.{target}.{kind}"), found));
                }
            }
        }
        for (kind, table) in tables {
            let Some(table) = table.and_then(toml_edit::Item::as_table_like) else {
                continue;
            };
            for (name, entry) in table.iter() {
                if is_unversioned_path(entry, &root, name) {
                    problems.push(format!(
                        "{manifest}: [{kind}] `{name}` is a path dependency with no version requirement"
                    ));
                }
            }
        }
    }
    problems
}

/// The parenthesised licence list that the dependency rule of `md` calls the
/// list `deny.toml` enforces; `None` when no list ends that way.
fn documented_licences(md: &str) -> Option<Vec<String>> {
    let text = prose(md).split_whitespace().collect::<Vec<_>>().join(" ");
    let (before, _) = text.split_once(LICENCE_LIST_END)?;
    let list = &before[before.rfind('(')? + 1..];
    Some(
        list.split(',')
            .map(str::trim)
            .filter(|licence| !licence.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// The licences one of the two lists names and the other does not, and, when
/// both name the same licences, the first entry at which they disagree.
fn licence_list_problems(deny: &str, contributing: &str) -> Vec<String> {
    let allowed = match allowed_licences(deny) {
        Ok(allowed) => allowed,
        Err(problem) => return vec![problem],
    };
    let Some(documented) = documented_licences(contributing) else {
        return vec![format!(
            "{CONTRIBUTING}: no parenthesised list ends with \"{LICENCE_LIST_END}\""
        )];
    };
    let mut problems = Vec::new();
    for licence in allowed
        .iter()
        .filter(|licence| !documented.contains(licence))
    {
        problems.push(format!(
            "`{licence}` is allowed by {DENY} but missing from the licence list of {CONTRIBUTING}"
        ));
    }
    for licence in documented
        .iter()
        .filter(|licence| !allowed.contains(licence))
    {
        problems.push(format!(
            "`{licence}` is in the licence list of {CONTRIBUTING} but {DENY} does not allow it"
        ));
    }
    if !problems.is_empty() {
        return problems;
    }
    let Some(index) = (0..allowed.len().max(documented.len()))
        .find(|&index| allowed.get(index) != documented.get(index))
    else {
        return problems;
    };
    let (in_deny, in_contributing) = (
        allowed.get(index).map_or(NONE, String::as_str),
        documented.get(index).map_or(NONE, String::as_str),
    );
    problems.push(format!(
        "{DENY} and {CONTRIBUTING} name the same licences in a different order: entry {} is \
         `{in_deny}` in {DENY} and `{in_contributing}` in {CONTRIBUTING}",
        index + 1
    ));
    problems
}

#[test]
fn the_skeleton_documents_exist_and_the_readme_links_to_them() {
    let linked = link_targets(&read(README));
    for document in SKELETON {
        assert!(
            repo_root().join(document).is_file(),
            "{document} does not exist"
        );
        assert!(
            linked.iter().any(|target| target == document),
            "{README} does not link to {document}"
        );
    }
}

#[test]
fn every_relative_link_resolves() {
    let mut broken = Vec::new();
    for document in LINKED_DOCS {
        broken.extend(broken_links(&read(document), document));
    }
    assert!(broken.is_empty(), "{}", broken.join("\n"));
}

#[test]
fn contributing_keeps_the_rule_and_links_the_register() {
    let contributing = read(CONTRIBUTING);
    assert!(
        link_targets(&contributing)
            .iter()
            .any(|target| target == SOURCES),
        "{CONTRIBUTING} does not link to {SOURCES}"
    );
    let lists_licences = tables(&contributing).iter().any(|found| {
        found
            .header
            .iter()
            .any(|cell| cell.eq_ignore_ascii_case("licence"))
    });
    assert!(
        !lists_licences,
        "{CONTRIBUTING} lists sources itself; {SOURCES} is the single register"
    );
}

/// A differential test of elaboration and the disagreement it pins are
/// files of their own, or two pull requests that each add one meet on a
/// line (#1046): `CONTRIBUTING.md` names both directories and the section
/// that reads the rows.
#[test]
fn contributing_gives_a_differential_test_and_its_row_a_file_each() {
    let contributing = read(CONTRIBUTING);
    for directory in [
        "iapyx/tests/elaboration_differential/",
        "docs/elaboration-coverage/disagreements/",
    ] {
        assert!(
            contributing.contains(directory),
            "{CONTRIBUTING} does not name `{directory}`"
        );
    }
    assert!(
        link_targets(&contributing)
            .iter()
            .any(|target| target == "docs/elaboration-coverage.md#where-the-references-disagree"),
        "{CONTRIBUTING} does not link to where the references disagree"
    );
}

#[test]
fn the_allow_list_of_deny_toml_is_the_licence_list_of_contributing() {
    let problems = licence_list_problems(&read(DENY), &read(CONTRIBUTING));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn claude_keeps_the_rule_and_links_the_register() {
    let problems = licence_boundary_problems(&read(CLAUDE));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_register_is_complete() {
    let problems = register_problems(&read(SOURCES));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_specification_records_its_provenance() {
    let specs: Vec<(String, String)> = specifications()
        .iter()
        .map(|spec| (spec.clone(), read(spec)))
        .collect();
    let problems = provenance_problems(&read(SOURCES), &specs);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_crate_table_matches_the_workspace() {
    let problems = crate_problems(
        &read(ARCHITECTURE),
        &workspace_members(&read(CARGO_MANIFEST)),
    );
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_published_path_dependency_carries_a_version() {
    let root = read(CARGO_MANIFEST);
    let members: Vec<(String, String)> = workspace_members(&root)
        .into_iter()
        .map(|dir| {
            let text = read(&format!("{dir}/{CARGO_MANIFEST}"));
            (dir, text)
        })
        .collect();
    let problems = unversioned_path_dependencies(&root, &members);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_path_dependency_without_a_version_is_reported() {
    let root = "\
[workspace]
members = [\"a\", \"b\", \"c\"]

[workspace.dependencies]
shared = { path = \"shared\", version = \"0.0.0\" }
bare = { path = \"bare\" }
";
    let member = |manifest: &str| manifest.to_string();
    let members = [
        (
            "a".to_string(),
            member(
                "[package]\nname = \"a\"\n\n[dependencies]\n\
                 direct = { path = \"../direct\" }\n\
                 versioned = { path = \"../versioned\", version = \"0.0.0\" }\n\
                 shared.workspace = true\n\
                 bare.workspace = true\n\
                 external = \"1\"\n\n\
                 [target.'cfg(unix)'.build-dependencies]\n\
                 gated = { path = \"../gated\" }\n\n\
                 [dev-dependencies]\n\
                 dev-only = { path = \"../dev-only\" }\n",
            ),
        ),
        (
            "b".to_string(),
            member("[package]\nname = \"b\"\npublish = false\n\n[dependencies]\nlocal = { path = \"../local\" }\n"),
        ),
        ("c".to_string(), member("[package]\nname = \"c\"\n")),
    ];
    assert_eq!(
        unversioned_path_dependencies(root, &members),
        [
            "a/Cargo.toml: [dependencies] `direct` is a path dependency with no version requirement",
            "a/Cargo.toml: [dependencies] `bare` is a path dependency with no version requirement",
            "a/Cargo.toml: [target.cfg(unix).build-dependencies] `gated` is a path dependency with no version requirement",
        ]
    );
}

#[test]
fn every_stage_names_a_listed_crate() {
    let problems = stage_problems(&read(ARCHITECTURE));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_result_carries_every_listed_field() {
    let problems = results_problems(&read(BENCHMARKS));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn the_changelog_opens_with_unreleased_and_dates_every_release() {
    let problems = changelog_problems(&read(CHANGELOG));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_change_not_yet_released_is_a_file_of_its_own() {
    let mut problems = unreleased_problems(&read(CHANGELOG));
    // No directory is no change file: the state right after a release.
    let mut names: Vec<String> = fs::read_dir(repo_root().join(CHANGE_FILES))
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| !name.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    for name in names {
        let relative = format!("{CHANGE_FILES}/{name}");
        if !repo_root().join(&relative).is_file() {
            problems.push(format!("{relative}: not a file"));
            continue;
        }
        problems.extend(
            change_file_problems(&name, &read(&relative))
                .into_iter()
                .map(|problem| format!("{CHANGE_FILES}/{problem}")),
        );
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn every_benchmark_has_its_section_and_baselines_for_two_designs() {
    let problems = benchmark_problems(&read(BENCHMARKS), &read(BENCHMARKS_TABLE));
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn a_benchmark_without_a_section_or_enough_designs_is_reported() {
    let table = "[[benchmark]]\nname = \"solo\"\ndescription = \"d\"\n";
    let md = "## Results\n\n| Design | Stimulus |\n|---|---|\n| solo: a | x |\n| other: b | y |\n";
    assert_eq!(
        benchmark_problems(md, table),
        [
            "result row [\"other: b\", \"y\"]: benchmark `other` is not in tools/bench/benchmarks.toml",
            "solo has no `## Benchmark: solo` section in docs/benchmarks.md",
            "solo has records for 1 design(s); a benchmark is published for at least 2",
        ]
    );
}

#[test]
fn a_licence_list_out_of_step_with_the_allow_list_is_reported() {
    let deny = "[licenses]\nallow = [\n    \"MIT\",\n    \"Apache-2.0\",\n    \"ISC\",\n]\n";
    let documented = |licences: &str| {
        format!(
            "- A new dependency must be permissively licensed ({licences}; the list \
             `deny.toml` enforces) and come from crates.io.\n"
        )
    };
    assert_eq!(
        licence_list_problems(deny, &documented("MIT, Apache-2.0")),
        ["`ISC` is allowed by deny.toml but missing from the licence list of CONTRIBUTING.md"]
    );
    assert_eq!(
        licence_list_problems(deny, &documented("MIT, Apache-2.0, ISC, Zlib")),
        ["`Zlib` is in the licence list of CONTRIBUTING.md but deny.toml does not allow it"]
    );
    assert_eq!(
        licence_list_problems(deny, &documented("Apache-2.0, MIT, ISC")),
        [
            "deny.toml and CONTRIBUTING.md name the same licences in a different order: \
             entry 1 is `MIT` in deny.toml and `Apache-2.0` in CONTRIBUTING.md"
        ]
    );
    assert_eq!(
        licence_list_problems(
            "[bans]\nallow = [\n    \"some-crate\",\n]\n",
            &documented("MIT")
        ),
        ["deny.toml: the [licenses] table has no allow array"]
    );
    assert_eq!(
        licence_list_problems(deny, "- A new dependency comes from crates.io.\n"),
        ["CONTRIBUTING.md: no parenthesised list ends with \
             \"; the list deny.toml enforces)\""]
    );
}

#[test]
fn a_single_quoted_licence_missing_from_contributing_is_reported() {
    let deny = "[licenses]\nallow = [\"MIT\", 'BSL-1.0']\n";
    let md = "- A new dependency must be permissively licensed (MIT; the list \
              `deny.toml` enforces).";
    assert_eq!(
        licence_list_problems(deny, md),
        ["`BSL-1.0` is allowed by deny.toml but missing from the licence list of CONTRIBUTING.md"]
    );
}

#[test]
fn licence_list_extraction_accepts_whitespace_and_table_comments() {
    for deny in [
        "[licenses]\n  allow = [\"MIT\"]\n",
        "[licenses] # dependency licences\nallow = [\"MIT\"]\n",
    ] {
        assert_eq!(allowed_licences(deny), Ok(vec!["MIT".to_owned()]), "{deny}");
    }
}

#[test]
fn comments_and_other_tables_are_not_read_as_allowed_licences() {
    let deny = "\
[sources]
allow-registry = [\"https://github.com/rust-lang/crates.io-index\"]

[licenses]
# `Unicode-3.0` was admitted in #1.
allow = [
    \"MIT\",
    # \"Example-Only\",
    \"Apache-2.0\", # the exception is an entry of its own
]
";
    assert_eq!(allowed_licences(deny).unwrap(), ["MIT", "Apache-2.0"]);
    assert_eq!(
        allowed_licences("[bans]\nallow = [\"some-crate\"]\n").unwrap_err(),
        "deny.toml: the [licenses] table has no allow array"
    );
}

#[test]
fn a_licence_list_wrapped_across_lines_is_read_as_one_list() {
    let md = "\
- A new dependency must be permissively licensed (MIT, Apache-2.0,
  Apache-2.0 WITH LLVM-exception, BSD-2-Clause; the list `deny.toml`
  enforces) and come from crates.io.
";
    assert_eq!(
        documented_licences(md).unwrap(),
        [
            "MIT",
            "Apache-2.0",
            "Apache-2.0 WITH LLVM-exception",
            "BSD-2-Clause",
        ]
    );
}

#[test]
fn a_licence_boundary_rule_without_the_register_is_reported() {
    let md = "\
- **Licence boundary.** Never copy or translate code or test files from
  another simulator. When a source is not in the table there, check its
  licence and add the row in the same PR.
- **Siblings first.** Netlist, waveform and results layers are shared with
  `capsaicin` where they overlap; check docs/sources.md before building
  a second one.
";
    assert_eq!(
        licence_boundary_problems(md),
        ["the licence-boundary rule neither links to nor names docs/sources.md"]
    );
    assert_eq!(
        licence_boundary_problems("- **Public repo.** Nothing private.\n"),
        ["no list item opens with \"**Licence boundary.**\""]
    );
}

#[test]
fn an_incomplete_register_row_is_reported() {
    let md = "\
| Source | What it is | Licence | Access | Read on | Revision | Spec |
|---|---|---|---|---|---|---|
| Fine | A project | MIT | spec route only | 2026-12-15 | v1.0 | [a spec](specs/s.md) |
| Dated | A project | MIT | open to all | 2026-13-40 | — | — |
| Gappy | A project | | for everyone | 2026-12-15 | v1.0 | — |
| Unlinked | A project | MIT | open to all | 2024-02-29 | v1.0 | not a link |
";
    assert_eq!(
        register_problems(md),
        [
            "register row 2 (Dated): Read on `2026-13-40` is not a calendar date",
            "register row 3 (Gappy): Licence is empty",
            "register row 3 (Gappy): Access `for everyone` is neither `open to all` nor `spec route only`",
            "register row 3 (Gappy): Revision and Spec are filled together",
            "register row 4 (Unlinked): Spec does not link to the specification",
        ]
    );
}

#[test]
fn a_crate_out_of_step_with_the_workspace_is_reported() {
    let md = "\
| Crate | Stage | Status | What it does |
|---|---|---|---|
| `iapyx` | driver | built | The published crate. |
| `iapyx-syntax` | parsing | started | A parser. |
| `iapyx-value` | values | planned | Four-state vectors. |
| `iapyx-gone` | results | built | Nothing. |
";
    let members = ["iapyx".to_string(), "iapyx-value".to_string()];
    assert_eq!(
        crate_problems(md, &members),
        [
            "crate `iapyx-syntax`: status `started` is neither `built` nor `planned`",
            "`iapyx-value` is a workspace member but no crate row marks it built",
            "`iapyx-gone` is marked built but is not a workspace member",
        ]
    );
}

#[test]
fn a_stage_that_outruns_its_crate_is_reported() {
    let md = "\
| Crate | Stage | Status | What it does |
|---|---|---|---|
| `iapyx` | driver | built | The published crate. |
| `iapyx-syntax` | parsing | planned | A parser. |

| Stage | Input | Output | Crate | Status |
|---|---|---|---|---|
| Parsing | Text | Syntax tree | `iapyx-syntax` | built |
| Elaboration | Syntax tree | Design | `iapyx-mystery` | planned |
| Results | Value changes | Log | — | built |
| Simulation | Design | Value changes | `iapyx`, `iapyx-syntax` | planned |
";
    assert_eq!(
        stage_problems(md),
        [
            "stage `Parsing` is built but crate `iapyx-syntax` is planned",
            "stage `Elaboration` names crate `iapyx-mystery`, which the crate table does not list",
            "stage `Results` is built but names no crate",
        ]
    );
}

#[test]
fn a_results_table_without_a_listed_field_is_reported() {
    let md = "\
| Field | What it records |
|---|---|
| Design | The design. |
| Hardware | The machine. |

| Design |
|---|
| A core |
";
    assert_eq!(
        results_problems(md),
        ["no results table with the columns [\"Design\", \"Hardware\"]"]
    );
}

#[test]
fn a_result_with_an_empty_field_is_reported() {
    let md = "\
| Field | What it records |
|---|---|
| Design | The design. |
| Hardware | The machine. |

| Design | Hardware |
|---|---|
| A core |  |
| Another | 12 cores |
";
    assert_eq!(
        results_problems(md),
        ["result row 1 (A core): Hardware is empty"]
    );
}

#[test]
fn a_changelog_entry_out_of_form_is_reported() {
    let md = "\
# Changelog

## [0.1.0] - 2026-12-15

## [Unreleased]

## [next] - 2026-12-15

## [0.0.1]

## [0.0.2](https://example.invalid/compare) - 2026-13-40

## [0.0.3 - never closed

## [0.0.4-rc.1](https://example.invalid/compare) - 2026-02-28
";
    assert_eq!(
        changelog_problems(md),
        [
            "the first entry is not `## [Unreleased]`",
            "## [next] - 2026-12-15: the entry is not X.Y.Z",
            "## [0.0.1]: a released entry is `## [X.Y.Z] - YYYY-MM-DD`",
            "## [0.0.2](https://example.invalid/compare) - 2026-13-40: a released entry is `## [X.Y.Z] - YYYY-MM-DD`",
            "## [0.0.3 - never closed: the bracket never closes",
        ]
    );
    assert!(changelog_problems("# Changelog\n\n## [Unreleased]\n").is_empty());
    assert_eq!(
        changelog_problems("# Changelog\n"),
        ["no `## [` entry heading"]
    );
}

#[test]
fn a_line_under_unreleased_is_reported() {
    let md = "\
# Changelog

- A bullet of the header is not a change.

## [Unreleased]

### Added

- A change.
  Its second line.

## [0.1.0] - 2026-12-15

### Added

- Released.
";
    assert_eq!(
        unreleased_problems(md),
        ["`## [Unreleased]` holds 3 lines, the first `### Added`: a change not yet released is a file under `changelog.d/`"]
    );
    let empty = "\
# Changelog

## [Unreleased](https://example.invalid/compare/v0.1.0...HEAD)

## [0.1.0] - 2026-12-15

### Added

- Released.
";
    assert!(unreleased_problems(empty).is_empty());
    assert!(unreleased_problems("# Changelog\n\n## [Unreleased]\n").is_empty());
    assert!(unreleased_problems("# Changelog\n").is_empty());
}

#[test]
fn a_change_file_out_of_form_is_reported() {
    let change = "- A change.\n  Its second line.\n- Another of the same kind.\n";
    for name in [
        "fixed-804.md",
        "added-178-foreach.md",
        "security-words-alone.md",
        "changed-2state.md",
    ] {
        assert!(change_file_problems(name, change).is_empty(), "{name}");
    }
    for name in [
        "Fixed-804.md",
        "fixed-804.txt",
        "fixed-804",
        "fixed.md",
        "fixed-.md",
        "fixed-804-.md",
        "fixed--804.md",
        "fixed_804.md",
        "fixed-Foreach.md",
        "fixed-804 copy.md",
        "804-fixed.md",
        "misc-804.md",
        "README.md",
    ] {
        assert_eq!(
            change_file_problems(name, change),
            [format!(
                "{name}: the name is not `<kind>-<issue>.md` in lower case, with a kind of added, changed, deprecated, removed, fixed, security"
            )]
        );
    }
    let name = "added-1.md";
    assert_eq!(
        change_file_problems(name, ""),
        ["added-1.md: holds no change"]
    );
    for text in [
        "\n- A change.\n",
        "A change.\n",
        "  A continuation line first.\n",
        "-  A change after two spaces.\n",
        "-\n",
        "* A change.\n",
    ] {
        assert_eq!(
            change_file_problems(name, text)[0],
            "added-1.md:1: a change file opens with a bullet, `- ` and its text",
            "{text:?}"
        );
    }
    for second in [
        "",
        "### Fixed",
        " Its second line.",
        "Its second line.",
        "  ",
    ] {
        assert_eq!(
            change_file_problems(name, &format!("- A change.\n{second}\n- Another.\n")),
            ["added-1.md:2: neither a bullet nor a continuation line indented by two spaces"],
            "{second:?}"
        );
    }
}

#[test]
fn tables_and_links_inside_code_are_not_read() {
    let md = "\
| Field | What it records |
|---|---|
| Design | The design. |

```text
| Design |
|---|
| not a result |
[also not a link](nowhere.md)
```

A line with `[a link](nowhere.md)` in code and [a real one](docs/real.md).
";
    assert_eq!(tables(md).len(), 1);
    assert_eq!(link_targets(md), ["docs/real.md"]);
}

#[test]
fn a_specification_without_a_header_field_is_reported() {
    let text = "\
# Scheduling

Source:    Icarus Verilog <https://github.com/steveicarus/iverilog>
Revision:  v12_0
Scope:     Event order.
";
    assert_eq!(
        spec_header_problems(text, "docs/specs/scheduling.md"),
        [
            "docs/specs/scheduling.md: the header has no Licence line",
            "docs/specs/scheduling.md: the header has no Read on line",
        ]
    );
}

#[test]
fn a_specification_without_a_provenance_row_is_reported() {
    let header = "\
# Scheduling

Source:    Icarus Verilog <https://github.com/steveicarus/iverilog>
Revision:  v12_0
Licence:   GPL
Read on:   2026-12-15
Scope:     Event order.
";
    let register = "\
| Source | What it is | Licence | Access | Read on | Revision | Spec |
|---|---|---|---|---|---|---|
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | A simulator | GPL | spec route only | 2026-12-15 | — | — |
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | A simulator | GPL | spec route only | 2026-12-15 | v12_0 | [scheduling.md](specs/scheduling.md) |
| [Verilator](https://github.com/verilator/verilator) | A simulator | GPL | spec route only | 2026-12-15 | v5.0 | [timing.md](../docs/specs/timing.md) |
";
    let specs: Vec<(String, String)> = ["scheduling", "missing", "timing"]
        .iter()
        .map(|name| (format!("docs/specs/{name}.md"), header.to_string()))
        .collect();
    assert_eq!(
        provenance_problems(register, &specs),
        ["docs/specs/missing.md has no row of docs/sources.md linking to it"]
    );
}

#[test]
fn headings_are_slugged_the_way_a_link_finds_them() {
    let md =
        "# The one hard rule: written from scratch, and MIT-clean\n\ntext\n\n## `Spec:` issues\n";
    assert_eq!(
        headings(md),
        [
            "the-one-hard-rule-written-from-scratch-and-mit-clean",
            "spec-issues",
        ]
    );
}

#[test]
fn workspace_members_are_read_from_the_members_array() {
    let one_line = "[workspace]\nmembers = [\"iapyx\"]\nexclude = [\".loom\", \".claude\"]\n";
    let many_lines = "[workspace]\nmembers = [\n    \"iapyx\",\n    \"iapyx-value\",\n]\nexclude = [\n    \".loom\",\n]\n";
    assert_eq!(workspace_members(one_line), ["iapyx"]);
    assert_eq!(workspace_members(many_lines), ["iapyx", "iapyx-value"]);
    for manifest in [
        "[workspace]\nmembers = [\n    \"iapyx\", # the engine (see [README])\n    \"iapyx-value\",\n]\n",
        "[workspace]\nmembers = [\n    \"iapyx\", # the \"engine\"\n    \"iapyx-value\",\n]\n",
        "[workspace]\nmembers = ['iapyx', 'iapyx-value']\n",
    ] {
        assert_eq!(
            workspace_members(manifest),
            ["iapyx", "iapyx-value"],
            "{manifest}"
        );
    }
    let another_key_first =
        "[package.metadata]\nmembers-note = \"x\"\n\n[workspace]\nmembers = [\"iapyx\"]\n";
    assert_eq!(workspace_members(another_key_first), ["iapyx"]);
}

#[test]
#[should_panic(expected = "Cargo.toml declares its workspace members")]
fn a_manifest_without_workspace_members_is_refused() {
    workspace_members("[package]\nname = \"iapyx\"\n\n[package.metadata]\nmembers = [\"docs\"]\n");
}

#[test]
fn benchmark_names_are_read_from_every_benchmark_entry() {
    let table = "\
[[benchmark]]
name = \"rtl-run\" # one process

[[benchmark]]
name=\"gate-level-sdf\"

[[benchmark]]
name = 'regression'

[[benchmark]]
name = \"kept\"
unsupported = { verilator = \"no SDF\" }

[tool]
name = \"not-a-benchmark\"
";
    assert_eq!(
        benchmark_names(table).unwrap(),
        ["rtl-run", "gate-level-sdf", "regression", "kept"]
    );
    let inline = "benchmark = [{ name = \"rtl-run\" }, { name = \"kept\" }]\n";
    assert_eq!(benchmark_names(inline).unwrap(), ["rtl-run", "kept"]);
}

#[test]
fn a_benchmark_named_with_a_trailing_comment_is_held_to_the_rule() {
    let table = "[[benchmark]]\nname = \"solo\" # one process\n\n[[benchmark]]\nname = \"kept\"\n";
    let md = "## Benchmark: kept\n\n## Results\n\n| Design | Stimulus |\n|---|---|\n| kept: a | x |\n| kept: b | y |\n";
    assert_eq!(
        benchmark_problems(md, table),
        [
            "solo has no `## Benchmark: solo` section in docs/benchmarks.md",
            "solo has records for 0 design(s); a benchmark is published for at least 2",
        ]
    );
}

#[test]
fn a_benchmark_table_that_is_not_toml_is_reported() {
    let table = "[[benchmark]]\nname = \"solo\"\ndesigns = [\n";
    let md = "## Benchmark: solo\n\n## Results\n\n| Design | Stimulus |\n|---|---|\n| solo: a | x |\n| solo: b | y |\n";
    assert_eq!(
        benchmark_problems(md, table),
        ["tools/bench/benchmarks.toml: not valid TOML"]
    );
}
