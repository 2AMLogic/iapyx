# Contributing

## The one hard rule: written from scratch, and MIT-clean

`iapyx` is released under MIT. Everything in it is written here, from the
IEEE standards, published methods and our own measurements. No code,
comments, tables, messages or test files are copied or translated from
another simulator, whatever its licence.

Learning from other projects is encouraged. What you may have open depends
on the licence (read on 2026-12-14; check again before relying on a row):

| Source | Licence | Rule |
|---|---|---|
| IEEE 1364, IEEE 1800, IEEE 1497 (SDF), papers, textbooks, tool manuals | n/a | Read freely; cite the clause in the code that implements it |
| slang, cocotb, Yosys, sv-tests | MIT, BSD-3-Clause, ISC, ISC | May be read for design ideas. Do not copy or transliterate. Running sv-tests against iapyx is the point of it |
| Icarus Verilog and its `ivtest` suite, GTKWave | GPL-2.0 | Run as external programs. Source only through the spec route below |
| Verilator | LGPL-3.0 or Artistic-2.0 (dual, per its own notice) | Run as an external program. Source only through the spec route below |

Running any of these as an external program is fine: the reference
simulators are oracles, and a test suite executed against iapyx is not
part of iapyx. Do not commit GPL test files to this repository; fetch
them by pinned reference.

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

- Rust stable; `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test`
  green.
- A new dependency must be permissively licensed (MIT, Apache-2.0,
  BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, Unlicense; the list
  `deny.toml` enforces) and come from crates.io.
- A performance claim in the README or docs names the design, the
  hardware, the thread count, the reference version and the command that
  reproduces it.
- A language feature lands with its conformance tests and a differential
  test against the references.

## What the licence gate checks

Three checks run on every pull request
(`.github/workflows/licence-gate.yml`), and each runs locally from the
repository root. Their tests are in `scripts/tests/`, and
`scripts/tests/run.sh` runs them all.

- `cargo deny check licenses sources` reads `deny.toml`: every package in
  `Cargo.lock` carries one of the licences listed there and comes from
  crates.io. CI runs cargo-deny 0.22.2; locally, `cargo install cargo-deny`.
  Admitting a licence is a pull request of its own that names the dependency
  which needs it.
- `scripts/check-copyleft-notice.sh` fails when a tracked file outside the
  vendored trees carries GPL, AGPL or LGPL notice text. The vendored trees
  (`.loom`, `.claude`, `.codex`, `.agents`) and the exempt files are lists in
  the script, each entry with its reason. Add an entry only with a reason a
  reviewer can check. A file is exempt because it names a licence, never
  because it carries one.
- `scripts/check-spec-route.sh` fails a pull request that touches
  `docs/specs/` and anything outside it other than `docs/sources.md`, which
  is step 2 of the spec route above. Such a pull request is split, not
  argued with. Locally it takes `--base <ref>` and `--head <ref>`, and
  defaults to `origin/main` and `HEAD`.
