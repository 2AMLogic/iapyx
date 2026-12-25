# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-25T15:34:28Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#47**: docs: add kernel architecture note with measured execution prototype *(held: champion critical-file hold)*

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#868**: Read a macro name after `elsif` and remove the preprocessor's expression evaluator, which silently drops legal code on the directive's line

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#760**: Compare identifiers by one key in the iapyx crate: retire name resolution's own escaped-identifier rule in favour of identifier_key
- **#868**: Read a macro name after `elsif` and remove the preprocessor's expression evaluator, which silently drops legal code on the directive's line
- **#1102**: Write four-state VCD files and round-trip them through the result comparator's reader
- **#1103**: Read and write $readmemh and $readmemb memory files

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

- **#249**: Reuse the conformance runner’s resolved test inputs in the elaboration harness — open PR #253 (approved)

## In Progress

Issues currently being built (`loom:building`).

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#18**: [Epic #17] Architecture note: the kernel
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#1101**: Format $display-family text from four-state values
- **#1118**: A primitive instance with a delay written `#(5)` is refused as a parameter override

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#794**: feat(typing): read array-writing methods called without parentheses
- **#796**: feat(names): require the methods of an implemented interface class
- **#1124**: Format $display-family text from four-state values

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#47**: docs: add kernel architecture note with measured execution prototype — closes #18 *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#1101**: Format $display-family text from four-state values *(curated)*
- **#1102**: Write four-state VCD files and round-trip them through the result comparator's reader *(curated)*
- **#1103**: Read and write $readmemh and $readmemb memory files *(curated)*
- **#1118**: A primitive instance with a delay written `#(5)` is refused as a parameter override *(curated)*

## Proposed (Architect / Hermit)

- **#1106**: Remove the one-off coverage-table layout converter once PRs #794 and #796 are merged or closed *(hermit)* *(held)*

## Epics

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
| Important | 4 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 5 |
| In Progress (`loom:building`) | 6 |
| Held, no other bucket | 3 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 3 |
| Curated | 7 |
| Architect / Hermit proposals | 1 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
