# Work Log

Chronological record of completed work in this repository, maintained by the Guide role.

Entries are grouped by date, newest first. Each entry references the merged PR or closed issue.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

## Archives

## Entries

### 2026-12-15

- **PR #81**: fix: record oracle runs at the pinned Verilator and guard the pin
- **PR #76**: feat: add Verilog preprocessor with a source map to the original text
- **Issue #77** (closed): Verilator version skew: pins.toml says 5.054, docs/sources.md and iapyx-value/README.md say 5.050
- **PR #80**: docs: clarify conformance untyped-test stages and baseline selection
- **PR #69**: feat: pin a design corpus with fetch, run and CI under both references
- **PR #73**: feat: add conformance runner over the pinned SystemVerilog suite
- **PR #70**: fix: resolve ambiguous strengths by trying both sides of an x driver
- **PR #72**: test: share the docs test helpers and one markdown table reader
- **PR #68**: test: run iapyx-value's differential tests on pinned oracles in CI
- **PR #67**: fix: keep indexed part select len bits wide past u32::MAX
- **PR #66**: test: pin CLAUDE.md's licence-boundary rule to the sources register
- **PR #61**: feat(timing-census): count Liberty attributes per enclosing group
- **PR #43**: feat: add four-state value library with two-plane vectors
- **PR #60**: docs: align the specs README scope rule with the spec route
- **Issue #78** (closed): conformance: DEFAULT_TYPE is (parsing, elaboration) but the README and the committed baselines say simulation
- **Issue #9** (closed): [Epic #7] Design corpus with a pinned manifest
- **Issue #8** (closed): [Epic #7] Conformance runner over the public SystemVerilog test suites
- **Issue #49** (closed): Resolve ambiguous strengths (IEEE 1364-2005 §7.10.4) and stop skipping them in the strength differential
- **Issue #65** (closed): Finish sharing doc-test helpers: repo_root/read and the table reader in vpi_doc.rs
- **Issue #63** (closed): Run iapyx-value's differential tests against the pinned oracles in CI, so AC "matches both reference simulators" stays met
- **Issue #62** (closed): iapyx-value: indexed part select returns fewer than `len` bits when the base is within `len` of 2^32
- **Issue #56** (closed): Two leftovers from the sources-register move: the copyleft gate's stale exempt reason and no pin on CLAUDE.md
- **Issue #42** (closed): timing-census: scope the Liberty related_pin/when/three_state rows to timing() groups
- **Issue #19** (closed): [Epic #17] Four-state value library with portable SIMD
- **Issue #59** (closed): docs: specs README forbids the docs/sources.md change the spec route requires
- **PR #58**: refactor: share one markdown-table reader between the docs tests
- **PR #57**: fix: exempt a spec header's Licence: field from the copyleft scan
- **PR #54**: docs: point the licence boundary at the sources register
- **PR #46**: docs: scope the vendored-tree exclusion to the cargo linters
- **PR #44**: docs: specify event scheduling in the reference simulators
- **PR #37**: docs: add gate-level timing and SDF design note with construct census
- **Issue #52** (closed): Share one markdown-table reader between the docs test files
- **Issue #51** (closed): Licence gate: the copyleft scan rejects the spec header the spec route requires
- **Issue #41** (closed): CLAUDE.md points at the licence table CONTRIBUTING.md no longer has
- **Issue #35** (closed): CONTRIBUTING.md overstates the vendored-tree exclusion: CodeQL's Analyze (python) scans only those trees
- **Issue #27** (closed): [Epic #25] SDF and gate-level semantics from the standards
- **Issue #20** (closed): Spec: event scheduling and same-time ordering in the reference simulators
- **PR #50**: test: skip the CI contract tests only on request, never under CI
- **PR #45**: docs: add the VPI surface cocotb uses as a checked checklist
- **PR #40**: docs: add architecture, benchmark protocol and sources register
- **PR #39**: feat: pin the reference simulators under tools/oracle
- **PR #38**: docs: add design note on batched simulation of many stimuli
- **PR #33**: docs: add note on fewer cocotb crossings with unchanged benches
- **PR #32**: feat: add licence gate: cargo-deny, notice scan, spec-route check
- **PR #31**: chore: add fmt, clippy and test CI on Linux x86-64 and arm64
- **PR #1**: chore(loom): Install Loom 0.20.137
- **Issue #34** (closed): ci_workflow.rs: a skipped run reports ok — make the skip visible
- **Issue #28** (closed): [Epic #25] Design note: batched simulation of many stimuli
- **Issue #24** (closed): [Epic #21] Design note: fewer crossings without changing benches
- **Issue #22** (closed): [Epic #21] The VPI surface cocotb uses
- **Issue #6** (closed): [Epic #2] Docs skeleton: architecture, benchmarks protocol and the sources register
- **Issue #5** (closed): [Epic #2] Pinned reference simulators for CI and local runs
- **Issue #4** (closed): [Epic #2] Licence gate: cargo-deny, a copyleft-notice scan and the spec-route path check
- **Issue #3** (closed): [Epic #2] CI workflow: fmt, clippy, tests on Linux x86-64 and arm64
