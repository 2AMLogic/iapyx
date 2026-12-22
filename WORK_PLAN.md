# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-22T00:43:55Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#655**: Bump Repo Skills 0.29.23 -> 0.29.29 *(held: champion merge-risk hold)*
- **#689**: fix(preproc): let an include find a path that is not a regular file *(held: champion critical-file hold)*

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

- **#715**: Read the grammar coverage table through the shared test helpers in iapyx/tests/common
- **#721**: Share the array-method and associative-iterator fixtures between typing_sv.rs and typing_differential.rs through typing_common

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

_None._

## In Progress

Issues currently being built (`loom:building`).

- **#11**: [Epic #7] Pass-rate report published on every merge
- **#18**: [Epic #17] Architecture note: the kernel
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#249**: Reuse the conformance runner’s resolved test inputs in the elaboration harness
- **#687**: preproc: `include "/dev/null"` is refused as not found, where both references read an empty file
- **#699**: Route the remaining hand-written simulator calls in elaboration_differential.rs through its helpers
- **#714**: A super.new() call in a method that is not a constructor is accepted
- **#719**: fix(typing): refuse a trailing comma that gives a constant function call too many arguments

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#692**: feat(typing): report a name declared twice in a scope
- **#718**: feat(names): read names written after a type parameter
- **#720**: fix(names): report a super.new() in a non-constructor method

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#655**: Bump Repo Skills 0.29.23 -> 0.29.29 *(held: champion merge-risk hold)*
- **#689**: fix(preproc): let an include find a path that is not a regular file — closes #687 *(held: champion critical-file hold)*
- **#711**: refactor(elab): route simulator calls through the test's helpers — closes #699

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#714**: A super.new() call in a method that is not a constructor is accepted *(curated)*
- **#719**: fix(typing): refuse a trailing comma that gives a constant function call too many arguments *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*
- **#678**: Read a parameter's assignment pattern through the typing Evaluator and retire the elaborator's own pattern reader *(hermit)* *(held)*

## Epics

- **#7**: Epic: Conformance and differential infrastructure — suites, corpus, comparator, dashboard *(held)*
- **#12**: Epic: Front end — preprocessor, parser and elaboration for IEEE 1364 and 1800
- **#17**: Epic: Simulation kernel — four-state values, the stratified event queue, compiled execution
- **#21**: Epic: cocotb compatibility — the VPI surface, unchanged benches, and the cost of crossing *(held)*
- **#25**: Epic: Gate-level timing and batched regressions — where the largest speedups are

## Backlog Balance

| Bucket | Count |
|------|-------|
| Operator merge-risk holds | 2 |
| Very important | 0 |
| Important | 3 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 2 |
| In Progress (`loom:building`) | 10 |
| Held, no other bucket | 3 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 5 |
| Curated | 5 |
| Architect / Hermit proposals | 2 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
