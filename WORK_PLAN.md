# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-21T01:00:31Z (snapshot; compare against live labels)_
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
- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces
- **#249**: Reuse the conformance runner’s resolved test inputs in the elaboration harness
- **#628**: syntax: a member or a method call after parentheses at the head of a statement, (v).a = 1; and (c).m();
- **#635**: A single increment or operator assignment in a `for` initialization is accepted, where both references refuse it
- **#639**: Remove the typing evaluator's dead elaboration adapter hooks (ConstantOperands, StandaloneOperands)
- **#640**: names: read a member of an upward-found value of an enclosing type-parameter module in each instance

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#642**: feat(syntax): read a method call through parentheses as a statement
- **#643**: fix: resolve upward member reads in the declaring instance
- **#644**: refactor(typing): remove the evaluator's dead elaboration hooks

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#628**: syntax: a member or a method call after parentheses at the head of a statement, (v).a = 1; and (c).m(); *(curated)*
- **#635**: A single increment or operator assignment in a `for` initialization is accepted, where both references refuse it *(curated)*
- **#639**: Remove the typing evaluator's dead elaboration adapter hooks (ConstantOperands, StandaloneOperands) *(curated)*
- **#640**: names: read a member of an upward-found value of an enclosing type-parameter module in each instance *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*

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
| Important | 2 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 10 |
| Held, no other bucket | 0 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 2 |
| Curated | 7 |
| Architect / Hermit proposals | 1 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
