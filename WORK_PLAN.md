# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-15T18:06:07Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#74**: chore: add release workflow, changelog and version agreement check *(held: champion critical-file hold)*

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#105**: The syntax conformance test is not run by any CI job

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

- **#98**: iapyx-syntax: Debug of a deep GreenNode overflows the stack

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

_None._

## In Progress

Issues currently being built (`loom:building`).

- **#10**: [Epic #7] Result comparator: waveforms, output text and exit status
- **#15**: [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs
- **#18**: [Epic #17] Architecture note: the kernel
- **#23**: [Epic #21] Profile: where cocotb benches spend their time
- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version
- **#91**: iapyx-preproc: a directive's arguments should end at the first newline inside a block comment, and an unterminated one should be reported
- **#104**: bench: single_run hides a checksum that varies across samples; gate-bank truncates seed out of its generator
- **#105**: The syntax conformance test is not run by any CI job
- **#107**: Share one pinned-download helper across tools/oracle, tools/corpus and tools/conformance
- **#108**: trace.sh writes the patched cocotb shim through uv's cache and breaks later venvs

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#112**: fix(bench): fail a drifting checksum and seed gate-bank fully
- **#113**: fix: install the VPI tracer by rename so uv's cache stays intact
- **#115**: refactor: share one pinned-download helper across the fetching tools

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#74**: chore: add release workflow, changelog and version agreement check — closes #71 *(held: champion critical-file hold)*
- **#110**: test: run the syntax conformance test in CI and assert its buckets — closes #105

## Proposed

Issues carrying `loom:curated`.

- **#10**: [Epic #7] Result comparator: waveforms, output text and exit status *(curated)*
- **#91**: iapyx-preproc: a directive's arguments should end at the first newline inside a block comment, and an unterminated one should be reported *(curated)*
- **#98**: iapyx-syntax: Debug of a deep GreenNode overflows the stack *(curated)*
- **#104**: bench: single_run hides a checksum that varies across samples; gate-bank truncates seed out of its generator *(curated)*
- **#105**: The syntax conformance test is not run by any CI job *(curated)*
- **#108**: trace.sh writes the patched cocotb shim through uv's cache and breaks later venvs *(curated)*

## Proposed (Architect / Hermit)

- **#11**: [Epic #7] Pass-rate report published on every merge *(architect)* *(held)*
- **#15**: [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs *(architect)*
- **#16**: [Epic #12] SystemVerilog grammar: classes, assertions, constraints, coverage and the testbench constructs *(architect)* *(held)*
- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version *(architect)*
- **#111**: Share test fixture builders between tools/bench and tools/corpus tests *(hermit)*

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
| Important | 1 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 1 |
| In Progress (`loom:building`) | 10 |
| Held, no other bucket | 2 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 2 |
| Curated | 6 |
| Architect / Hermit proposals | 5 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
