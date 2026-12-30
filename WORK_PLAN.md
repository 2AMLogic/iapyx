# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-30T14:40:47Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

_None._

## Very Important

`loom:very-important` (one counts per workspace); every stage takes these first.

_None._

## Important

`loom:important`; taken before unlabelled work.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

_None._

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration — open PR #1330 (in review)
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation — open PR #1332 (in review)

## In Progress

Issues currently being built (`loom:building`).

- **#18**: [Epic #17] Architecture note: the kernel
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#1287**: elab: final-procedure timing rules and clockvar select dimensions are not checked

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#1297**: Check final-procedure restrictions and clockvar select dimensions
- **#1328**: names: read a checker instantiated in procedural code (§17.3)
- **#1330**: elab: hold a cast to void of a call as the call it makes
- **#1332**: feat(typing): reach a pattern default through variable-size dimensions

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides), and PRs marked `*(draft: not queued)*` are drafts the Champion queue skips.

_None._

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#1287**: elab: final-procedure timing rules and clockvar select dimensions are not checked *(curated)*
- **#1300**: Elaboration requires a same-name object for a clocking signal bound to an expression *(curated)* *(held)*

## Proposed (Architect / Hermit)

- **#1325**: Remove the unused typing test value_of helper and use Value::to_string at five bin calls *(hermit)*
- **#1326**: Avoid collecting expression vectors for exact AST counts and sizes *(hermit)*
- **#1331**: Use SyntaxNode directly for parameter overrides in elaboration *(hermit)*

## Epics

- **#12**: Epic: Front end — preprocessor, parser and elaboration for IEEE 1364 and 1800
- **#17**: Epic: Simulation kernel — four-state values, the stratified event queue, compiled execution
- **#21**: Epic: cocotb compatibility — the VPI surface, unchanged benches, and the cost of crossing
- **#25**: Epic: Gate-level timing and batched regressions — where the largest speedups are

## Backlog Balance

| Bucket | Count |
|------|-------|
| Operator merge-risk holds | 0 |
| Very important | 0 |
| Important | 3 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 3 |
| Held, no other bucket | 3 |
| PRs awaiting review | 4 |
| Approved PRs awaiting merge | 0 |
| Curated | 5 |
| Architect / Hermit proposals | 3 |
| Active epics | 4 |
<!-- guide:plan-body:end -->
