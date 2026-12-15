# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-15T23:51:07Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#74**: chore: add release workflow, changelog and version agreement check *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main *(held: champion critical-file hold)*

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#11**: [Epic #7] Pass-rate report published on every merge

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

_None._

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

_None._

## In Progress

Issues currently being built (`loom:building`).

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#15**: [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs
- **#18**: [Epic #17] Architecture note: the kernel
- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version
- **#134**: The syntax conformance test prints the iverilog banner without checking the pin
- **#142**: test: cover the conformance runner's --build-timeout end to end

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#138**: test: require the pinned iverilog in the syntax conformance test
- **#143**: test: end a hanging conformance build with --build-timeout

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#74**: chore: add release workflow, changelog and version agreement check — closes #71 *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11 *(held: champion critical-file hold)*

## Proposed

Issues carrying `loom:curated`.

- **#134**: The syntax conformance test prints the iverilog banner without checking the pin *(curated)*
- **#142**: test: cover the conformance runner's --build-timeout end to end *(curated)*

## Proposed (Architect / Hermit)

- **#15**: [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs *(architect)*
- **#16**: [Epic #12] SystemVerilog grammar: classes, assertions, constraints, coverage and the testbench constructs *(architect)* *(held)*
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
| Operator merge-risk holds | 2 |
| Very important | 0 |
| Important | 1 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 6 |
| Held, no other bucket | 3 |
| PRs awaiting review | 2 |
| Approved PRs awaiting merge | 2 |
| Curated | 2 |
| Architect / Hermit proposals | 3 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
