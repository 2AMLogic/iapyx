# Contributing

## The one hard rule: written from scratch, and MIT-clean

`iapyx` is released under MIT. Everything in it is written here, from the
IEEE standards, published methods and our own measurements. No code,
comments, tables, messages or test files are copied or translated from
another simulator, whatever its licence.

Learning from other projects is encouraged. What you may have open depends
on the licence. Every source the project uses, its licence, the date that
licence was last read and the class below that applies are kept in one
place, the sources register: [`docs/sources.md`](docs/sources.md). Add a
row before opening a source that is not there, and read a row again before
relying on it.

- **Open to all.** Standards, published standards-committee material,
  papers, textbooks, tool manuals and permissively licensed projects may
  be read for understanding and for design ideas. Cite the clause, the
  paper or the document in the code that implements it. Nothing is copied
  or transliterated from any of them.
- **Spec route only.** Copyleft simulators, suites and tools are run as
  external programs and nothing more. Their source is opened only on a
  `Spec:` issue, by a session that writes a specification and no engine
  code: the spec route below.

Running any source in the register as an external program is fine: the
reference simulators are oracles, and a test suite executed against iapyx
is not part of iapyx. Do not commit GPL test files to this repository;
fetch them by pinned reference.

## The spec route for copyleft sources

Copyright covers how a program is written, not what it does. So what a
copyleft simulator does can be learned from its source and written down as
a specification, and the engine can be implemented from that
specification, as long as the two steps are kept apart. This is the
two-team clean room, and it is always available here.

1. **A spec issue names the source.** Its title starts with `Spec:` and it
   records the project, the revision read and its licence.
2. **The reading session writes only the spec.** Its pull request touches
   `docs/specs/` and `docs/sources.md` and nothing else: no engine code,
   no tests, no fixtures. A session that has opened copyleft source for a
   spec issue does not write engine code in that same session.
3. **The spec holds behaviour, not expression.** Algorithms in prose and
   mathematics, observable semantics, event ordering, file formats, edge
   cases and defaults. No code excerpts, no copied comments or messages,
   and no mirroring of the original's identifiers, file layout or function
   structure.
4. **A separate session reviews the spec** for copied expression before it
   merges.
5. **Implementing sessions read the spec, never the source.** They cite
   the spec in the code that implements it.
6. **Each spec records its provenance** in `docs/sources.md`: source,
   revision, licence, date and the spec it produced.

Differential testing against the running original stays the check on
behaviour. This process has not been reviewed by counsel; treat it as the
project's working practice, not as legal advice.

## Everything else

- Rust stable, pinned by `rust-toolchain.toml`; the CI commands below are
  green before you open a pull request.
- A new dependency must be permissively licensed (MIT, Apache-2.0,
  Apache-2.0 WITH LLVM-exception, BSD-2-Clause, BSD-3-Clause, ISC, Zlib,
  Unicode-3.0, Unlicense; the list `deny.toml` enforces) and come from
  crates.io.
- A performance claim in the README or docs names the design, the
  hardware, the thread count, the reference version and the command that
  reproduces it. The protocol is in [`docs/benchmarks.md`](docs/benchmarks.md).
- A language feature lands with its conformance tests and a differential
  test against the references. A differential test of elaboration is a file
  of its own under `iapyx/tests/elaboration_differential/`, and a
  disagreement between the references that it pins a row in a file of its
  own under `docs/elaboration-coverage/disagreements/`
  ([where the references disagree](docs/elaboration-coverage.md#where-the-references-disagree)).
  Two pull requests that each add one then write no line the other writes,
  where two that appended to the one test file and the one table always
  conflicted.

## Continuous integration

[CI](.github/workflows/ci.yml) runs on every pull request and on every push
to `main`, on Linux x86-64 (`ubuntu-24.04`) and arm64 (`ubuntu-24.04-arm`),
with the toolchain `rust-toolchain.toml` pins:

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`

Two more workflows run beside them on every pull request:
[`.github/workflows/oracles.yml`](.github/workflows/oracles.yml) builds the
pinned references and runs the differential tests, the parser's
conformance tests against the pinned suite and one chapter of the
conformance suite, and
[`.github/workflows/fuzz.yml`](.github/workflows/fuzz.yml) fuzzes the
preprocessor for one minute on each platform
([`tools/preproc-fuzz`](tools/preproc-fuzz/README.md)).

One workflow runs only on `main` and by hand:
[`.github/workflows/status.yml`](.github/workflows/status.yml) regenerates
[`docs/status.md`](docs/status.md), the pass-rate report, after every push
and offers a moved report as a pull request
([`tools/status`](tools/status/README.md)); its tests run with the tools'
tests in `oracles.yml`.

A newer push to an open pull request cancels the run it supersedes. The
vendored tool trees `.loom/`, `.claude/`, `.codex/` and `.agents/` are
outside the Cargo workspace (`workspace.exclude` in `Cargo.toml`), so the
three cargo commands above never see them; `iapyx/tests/ci_workflow.rs`
pins that exclusion and runs as part of `cargo test --workspace`. A new
check skips them too. GitHub's CodeQL default setup is the exception: it
is repository configuration rather than part of the workflow, and it
analyses those trees as well as the Python under `tools/`.

## What the licence gate checks

Three checks run on every pull request
(`.github/workflows/licence-gate.yml`), and each runs locally from the
repository root. Their tests are in `scripts/tests/`, and
`scripts/tests/run.sh` runs them all.

- `cargo deny --all-features check licenses sources` reads `deny.toml`:
  every package in `Cargo.lock` carries one of the licences listed there
  and comes from crates.io. `--all-features` is part of the command, as it
  is in CI: without it, a package that sits behind an optional feature is
  not in the graph checked. CI runs cargo-deny 0.22.2, installed from its
  GitHub release by `taiki-e/install-action`, which the workflow pins by
  commit and which verifies the archive's checksum; the checksum is recorded
  beside the step. A bump changes the version here and in the workflow
  together. Locally, `cargo install cargo-deny`. Admitting a licence is a
  pull request of its own that names the dependency which needs it.
- `scripts/check-copyleft-notice.sh` fails when a tracked file outside the
  vendored trees carries GPL, AGPL or LGPL notice text. The vendored trees
  (`.loom`, `.claude`, `.codex`, `.agents`) and the exempt files are lists in
  the script, each entry with its reason. Add an entry only with a reason a
  reviewer can check. A file is exempt because it names a licence, never
  because it carries one. One line is exempt in place rather than by file:
  the `Licence:` field of a specification's header block under `docs/specs/`
  names the licence of the copyleft source it was read from. The rest of the
  specification, header block included, is scanned.
- `scripts/check-spec-route.sh` fails a pull request that touches
  `docs/specs/` and anything outside it other than `docs/sources.md`, which
  is step 2 of the spec route above. Such a pull request is split, not
  argued with. Locally it takes `--base <ref>` and `--head <ref>`, and
  defaults to `origin/main` and `HEAD`.

## Releases

[`CHANGELOG.md`](CHANGELOG.md) follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/): newest entry
first, an `## [Unreleased]` section always at the top, and one
`## [X.Y.Z] - YYYY-MM-DD` section per release. A section groups its changes
under `### Added`, `### Changed`, `### Deprecated`, `### Removed`,
`### Fixed` or `### Security`, one bullet per change, written for a reader
who has not seen the code. Until the first release the crates carry the
placeholder version `0.0.0` and the changelog has no released entry.

The pull request that lands a change writes its bullet, as a file of its own
under `changelog.d/` and not into `CHANGELOG.md`. Two pull requests that each
add a bullet under one heading of one file conflict, and the second to merge
is resolved by hand. Two that each add a file do not.

- The file is named for the kind of change and the issue, in lower case:
  `fixed-804.md`, `added-178.md`. When an issue lands through more than one
  pull request, a word or two after the number keeps the name the pull
  request's own, as in `added-178-foreach.md`. A pull request with no issue
  uses the words alone.
- It holds the bullet as the changelog will carry it: `- ` and the text, with
  continuation lines indented by two spaces. A second change of the same
  kind is a second bullet in the same file. Nothing else goes in it: no
  heading and no blank line.
- `## [Unreleased]` in `CHANGELOG.md` stays empty between releases. Cutting a
  release fills the changelog: `scripts/collect-changelog.sh` writes the
  files under the heading of the release, the kinds in the order above and
  the files of a kind by issue number, and deletes them. With `--preview` it
  prints that section and changes nothing, which is how to read the changes
  not yet released as one list.

`cargo test -p iapyx --test docs` fails a pull request that writes under
`## [Unreleased]` or adds a file the collection would refuse. The tests of
the script are in `scripts/tests/`.

A release is one version in three places, and they agree or there is no
release:

- the tag a maintainer pushes, `v` followed by the version, as in `v0.1.0`;
- `version` under `[workspace.package]` in `Cargo.toml`, which every crate
  takes through `version.workspace = true`;
- the newest `## [X.Y.Z]` heading of `CHANGELOG.md`.

`scripts/check-release-version.sh` fails when they do not. It reads the
crate versions through `cargo metadata`, so a crate that pins a version of
its own is caught as well, and it takes the first `## [` heading after
`## [Unreleased]` as the newest, so an entry filed below an older one fails
too. From the repository root, `scripts/check-release-version.sh --tag
vX.Y.Z` holds the tag to both; without `--tag` it compares the crates with
the changelog, which is the state between releases. Its tests are in
`scripts/tests/`.

[Release](.github/workflows/release.yml) runs when a `v*` tag is pushed, and
never on a pull request. It runs the pull-request gates first: the three
cargo commands above on both runners, then every check of the licence gate,
where the spec-route check compares the tagged commit against `origin/main`,
so a tag is expected on a `main` commit. It then checks that the tag, the
crates and the changelog agree, uses Cargo metadata to package every
workspace crate with unrestricted publishing, and attaches them to a GitHub
release for the tag, with the release's own section of the changelog as its
notes. Nothing is published until all of that has passed.

A dry run is the same workflow started by hand: its Run workflow button on
the Actions tab, or `gh workflow run release.yml --ref <branch>`. It runs
the gates, the check and the packaging, and leaves the packages as a
workflow artifact instead of publishing a release. Its one input, `tag`,
rehearses `--tag` against a release-preparation branch before the tag
exists.

To cut a release:

1. In one pull request, run `scripts/collect-changelog.sh X.Y.Z`, which
   moves the files of `changelog.d/` into a new `## [X.Y.Z] - <date>` section
   under the empty `## [Unreleased]`, and set the workspace `version` to
   `X.Y.Z`. The date is today's in UTC unless `--date` gives another. A dry
   run with `tag` set to `vX.Y.Z` on that branch rehearses the check.
2. After it merges, tag the `main` commit: `git tag vX.Y.Z` and
   `git push origin vX.Y.Z`.
3. Watch the Release run. If it fails after the release exists, re-run its
   failed jobs (`gh run rerun --failed <run-id>`), which keeps the tag push
   as the event: the packages are replaced, not duplicated.
