# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-15T14:50:19Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#74**: chore: add release workflow, changelog and version agreement check *(held: champion critical-file hold)*

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

_None._

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

_None._

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

_None._

## In Progress

Issues currently being built (`loom:building`).

- **#13**: [Epic #12] Preprocessor: macros, includes, conditionals and source maps
- **#14**: [Epic #12] Lexer and parser for IEEE 1364-2005 Verilog with a lossless syntax tree
- **#18**: [Epic #17] Architecture note: the kernel
- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version
- **#77**: Verilator version skew: pins.toml says 5.054, docs/sources.md and iapyx-value/README.md say 5.050

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#75**: feat: add Verilog-2005 lexer and parser with lossless syntax tree
- **#76**: feat: add Verilog preprocessor with a source map to the original text
- **#81**: fix: record oracle runs at the pinned Verilator and guard the pin

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#74**: chore: add release workflow, changelog and version agreement check — closes #71 *(held: champion critical-file hold)*

## Proposed

Issues carrying `loom:curated`.

- **#77**: Verilator version skew: pins.toml says 5.054, docs/sources.md and iapyx-value/README.md say 5.050 *(curated)*

## Proposed (Architect / Hermit)

- **#10**: [Epic #7] Result comparator: waveforms, output text and exit status *(architect)*
- **#11**: [Epic #7] Pass-rate report published on every merge *(architect)* *(held)*
- **#13**: [Epic #12] Preprocessor: macros, includes, conditionals and source maps *(architect)*
- **#14**: [Epic #12] Lexer and parser for IEEE 1364-2005 Verilog with a lossless syntax tree *(architect)*
- **#15**: [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs *(architect)* *(held)*
- **#16**: [Epic #12] SystemVerilog grammar: classes, assertions, constraints, coverage and the testbench constructs *(architect)* *(held)*
- **#23**: [Epic #21] Profile: where cocotb benches spend their time *(architect)*
- **#26**: [Epic #25] Benchmark protocol and reference baselines *(architect)*
- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version *(architect)*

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
| Operator merge-risk holds | 1 |
| Very important | 0 |
| Important | 0 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 5 |
| Held, no other bucket | 2 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 1 |
| Curated | 1 |
| Architect / Hermit proposals | 9 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
