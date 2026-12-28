# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-28T20:49:31Z (snapshot; compare against live labels)_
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
- **#1203**: Evaluate timing checks from event times, with the notifier toggle
- **#1205**: Evaluate the built-in gate and switch primitives on four-state inputs and strengths

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation

## Issues with Open PRs (Not Dispatchable)

`loom:issue` issues an open linked PR already holds — native admission would refuse them (`OPEN_PR`); listed with the PR and its stage, not counted above.

- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces — open PR #1210 (in review)

## In Progress

Issues currently being built (`loom:building`).

- **#18**: [Epic #17] Architecture note: the kernel
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#1190**: Evaluate user-defined primitive tables on four-state inputs
- **#1198**: Re-evaluate expressions that depend on a specparam an SDF LABEL annotates
- **#1203**: Evaluate timing checks from event times, with the notifier toggle
- **#1205**: Evaluate the built-in gate and switch primitives on four-state inputs and strengths
- **#1206**: Implement $random and the $dist_ functions with the algorithm of the standard
- **#1209**: SDF SETUPHOLD and RECREM do not annotate separately declared setup/hold and recovery/removal checks

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#1194**: Evaluate the tables of user-defined primitives on four-state inputs
- **#1200**: feat(elab): hold a cycle delay on the drive of a clocking block signal
- **#1210**: names: the label after endgroup, endsequence, endproperty and endclocking names what it closes
- **#1213**: Evaluate timing checks from event times, with the notifier toggle
- **#1214**: Evaluate the built-in gate and switch primitives on four-state inputs and strengths
- **#1216**: fix(sdf): annotate the separate checks from SETUPHOLD and RECREM

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides), and PRs marked `*(draft: not queued)*` are drafts the Champion queue skips.

- **#1217**: Implement explicitly seeded Verilog random distributions — closes #1206

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#1190**: Evaluate user-defined primitive tables on four-state inputs *(curated)*
- **#1197**: Diagnose illegal tables of user-defined primitives (conflicting rows, all-x row with a known output) *(curated)* *(held)*
- **#1198**: Re-evaluate expressions that depend on a specparam an SDF LABEL annotates *(curated)*
- **#1203**: Evaluate timing checks from event times, with the notifier toggle *(curated)*
- **#1205**: Evaluate the built-in gate and switch primitives on four-state inputs and strengths *(curated)*
- **#1206**: Implement $random and the $dist_ functions with the algorithm of the standard *(curated)*
- **#1209**: SDF SETUPHOLD and RECREM do not annotate separately declared setup/hold and recovery/removal checks *(curated)*
- **#1211**: Evaluate negative timing check limits, timecheck conditions, the skew checks and $nochange *(curated)* *(held)*

## Proposed (Architect / Hermit)

_None._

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
| Important | 5 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 1 |
| In Progress (`loom:building`) | 8 |
| Held, no other bucket | 3 |
| PRs awaiting review | 6 |
| Approved PRs awaiting merge | 1 |
| Curated | 11 |
| Architect / Hermit proposals | 0 |
| Active epics | 4 |
<!-- guide:plan-body:end -->
