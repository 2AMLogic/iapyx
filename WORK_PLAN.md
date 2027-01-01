# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2027-01-01T04:48:55Z (snapshot; compare against live labels)_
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

- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration — open PR #1431 (fix in progress)

## In Progress

Issues currently being built (`loom:building`).

- **#18**: [Epic #17] Architecture note: the kernel
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation
- **#1429**: Remove the redundant fail helper in constant function evaluation
- **#1434**: ROADMAP.md lists the merged #249 / PR #253 under Now
- **#1436**: Implement unpacked-array reduction methods (sum, product, and, or, xor) with optional iterator clauses

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#1430**: feat(typing): stream strings, dynamic arrays, queues and associative arrays in constant expressions
- **#1437**: docs(roadmap): drop the landed conformance-inputs item from Now

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides), and PRs marked `*(draft: not queued)*` are drafts the Champion queue skips.

_None._

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#1434**: ROADMAP.md lists the merged #249 / PR #253 under Now *(curated)*
- **#1436**: Implement unpacked-array reduction methods (sum, product, and, or, xor) with optional iterator clauses *(curated)*

## Proposed (Architect / Hermit)

- **#1325**: Remove the unused typing test value_of helper and use Value::to_string at five bin calls *(hermit)* *(held)*
- **#1345**: Remove the unreachable top-module guess from syntax conformance *(hermit)* *(held)*
- **#1435**: Remove caller-side copies when converting four-state vectors to real *(hermit)*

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
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 1 |
| In Progress (`loom:building`) | 5 |
| Held, no other bucket | 3 |
| PRs awaiting review | 2 |
| Approved PRs awaiting merge | 0 |
| Curated | 5 |
| Architect / Hermit proposals | 3 |
| Active epics | 4 |
<!-- guide:plan-body:end -->
