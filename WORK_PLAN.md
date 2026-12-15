# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-15T07:20:06Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

_None._

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#8**: [Epic #7] Conformance runner over the public SystemVerilog test suites *(held)*

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

_None._

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

_None._

## In Progress

Issues currently being built (`loom:building`).

- **#3**: [Epic #2] CI workflow: fmt, clippy, tests on Linux x86-64 and arm64
- **#4**: [Epic #2] Licence gate: cargo-deny, a copyleft-notice scan and the spec-route path check
- **#5**: [Epic #2] Pinned reference simulators for CI and local runs
- **#6**: [Epic #2] Docs skeleton: architecture, benchmarks protocol and the sources register
- **#18**: [Epic #17] Architecture note: the kernel
- **#19**: [Epic #17] Four-state value library with portable SIMD
- **#20**: Spec: event scheduling and same-time ordering in the reference simulators
- **#22**: [Epic #21] The VPI surface cocotb uses
- **#24**: [Epic #21] Design note: fewer crossings without changing benches
- **#27**: [Epic #25] SDF and gate-level semantics from the standards
- **#28**: [Epic #25] Design note: batched simulation of many stimuli

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#31**: chore: add fmt, clippy and test CI on Linux x86-64 and arm64
- **#32**: feat: add licence gate: cargo-deny, notice scan, spec-route check
- **#33**: docs: add note on fewer cocotb crossings with unchanged benches

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

_None._

## Proposed

Issues carrying `loom:curated`.

_None._

## Proposed (Architect / Hermit)

- **#8**: [Epic #7] Conformance runner over the public SystemVerilog test suites *(architect)* *(held)*
- **#9**: [Epic #7] Design corpus with a pinned manifest *(architect)* *(held)*
- **#10**: [Epic #7] Result comparator: waveforms, output text and exit status *(architect)* *(held)*
- **#11**: [Epic #7] Pass-rate report published on every merge *(architect)* *(held)*
- **#13**: [Epic #12] Preprocessor: macros, includes, conditionals and source maps *(architect)* *(held)*
- **#14**: [Epic #12] Lexer and parser for IEEE 1364-2005 Verilog with a lossless syntax tree *(architect)* *(held)*
- **#15**: [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs *(architect)* *(held)*
- **#16**: [Epic #12] SystemVerilog grammar: classes, assertions, constraints, coverage and the testbench constructs *(architect)* *(held)*
- **#23**: [Epic #21] Profile: where cocotb benches spend their time *(architect)* *(held)*
- **#26**: [Epic #25] Benchmark protocol and reference baselines *(architect)* *(held)*

## Epics

- **#2**: Epic: Project foundation — CI gates, licence gate and pinned reference simulators
- **#7**: Epic: Conformance and differential infrastructure — suites, corpus, comparator, dashboard
- **#12**: Epic: Front end — preprocessor, parser and elaboration for IEEE 1364 and 1800
- **#17**: Epic: Simulation kernel — four-state values, the stratified event queue, compiled execution
- **#21**: Epic: cocotb compatibility — the VPI surface, unchanged benches, and the cost of crossing
- **#25**: Epic: Gate-level timing and batched regressions — where the largest speedups are

## Backlog Balance

| Bucket | Count |
|------|-------|
| Operator merge-risk holds | 0 |
| Very important | 0 |
| Important | 1 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 11 |
| Held, no other bucket | 0 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 0 |
| Curated | 0 |
| Architect / Hermit proposals | 10 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
