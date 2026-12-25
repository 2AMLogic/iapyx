# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-25T08:19:31Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

_None._

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#868**: Read a macro name after `elsif` and remove the preprocessor's expression evaluator, which silently drops legal code on the directive's line
- **#966**: Remove the second reading of a parameter override in lowering: it refuses `$bits(int)`, `inside`, `type(...)` and `S.len` written in `#( )`
- **#1007**: Take each non-ANSI argument's type from the typing layer and remove elaboration's look-ahead, which gives wrong widths without a message

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#757**: Verilog-2005 mode reads an empty parameter port list `#()` that IEEE 1364-2005 does not have
- **#760**: Compare identifiers by one key in the iapyx crate: retire name resolution's own escaped-identifier rule in favour of identifier_key
- **#966**: Remove the second reading of a parameter override in lowering: it refuses `$bits(int)`, `inside`, `type(...)` and `S.len` written in `#( )`
- **#1007**: Take each non-ANSI argument's type from the typing layer and remove elaboration's look-ahead, which gives wrong widths without a message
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
- **#753**: Keep one time-scale model in the iapyx crate: one timeunit declaration reader, and no parallel TimeUnit, Measure and TimeScale in typing
- **#805**: Read a parameter's declared type through the typing layer's type reader and retire the elaborator's own in elab/plan/param.rs
- **#868**: Read a macro name after `elsif` and remove the preprocessor's expression evaluator, which silently drops legal code on the directive's line
- **#1100**: Read SDF 3.0 files into typed delay and timing-check tables
- **#1101**: Format $display-family text from four-state values

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#1108**: Read a parameter's declared type through the typing layer (#805)

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#757**: Verilog-2005 mode reads an empty parameter port list `#()` that IEEE 1364-2005 does not have *(curated)*
- **#1100**: Read SDF 3.0 files into typed delay and timing-check tables *(curated)*
- **#1101**: Format $display-family text from four-state values *(curated)*
- **#1102**: Write four-state VCD files and round-trip them through the result comparator's reader *(curated)*
- **#1103**: Read and write $readmemh and $readmemb memory files *(curated)*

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
| Operator merge-risk holds | 0 |
| Very important | 0 |
| Important | 6 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 7 |
| In Progress (`loom:building`) | 9 |
| Held, no other bucket | 4 |
| PRs awaiting review | 1 |
| Approved PRs awaiting merge | 2 |
| Curated | 8 |
| Architect / Hermit proposals | 1 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
