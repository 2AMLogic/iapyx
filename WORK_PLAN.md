# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-19T09:43:49Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#74**: chore: add release workflow, changelog and version agreement check *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main *(held: champion critical-file hold)*
- **#463**: Bump Repo Skills 0.29.15 -> 0.29.23 *(held: champion merge-risk hold)*

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

_None._

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

_None._

## In Progress

Issues currently being built (`loom:building`).

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#18**: [Epic #17] Architecture note: the kernel
- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#249**: Reuse the conformance runner’s resolved test inputs in the elaboration harness
- **#497**: Record the foreach-over-a-growing-queue divergence from Verilator 5.054
- **#499**: Use the shared oracle version flags for differential test banner logging

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#466**: feat(elab): declare block and for-header variables in their own scopes
- **#493**: feat(names): check class member access and static method reads
- **#498**: docs(typing): record the foreach divergence over a resized queue

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#74**: chore: add release workflow, changelog and version agreement check — closes #71 *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11 *(held: champion critical-file hold)*
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#463**: Bump Repo Skills 0.29.15 -> 0.29.23 *(held: champion merge-risk hold)*

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#497**: Record the foreach-over-a-growing-queue divergence from Verilator 5.054 *(curated)*

## Proposed (Architect / Hermit)

- **#71**: [Epic #2] Release workflow and changelog for the first functional crate version *(architect)*
- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)* *(held)*
- **#499**: Use the shared oracle version flags for differential test banner logging *(hermit)*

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
| Operator merge-risk holds | 3 |
| Very important | 0 |
| Important | 2 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 9 |
| Held, no other bucket | 0 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 4 |
| Curated | 4 |
| Architect / Hermit proposals | 3 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
