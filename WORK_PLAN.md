# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-18T19:46:42Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

- **#74**: chore: add release workflow, changelog and version agreement check *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main *(held: champion critical-file hold)*
- **#232**: fix: read a string literal's escapes with one decoder in every stage *(held: champion critical-file hold)*
- **#253**: refactor(elab): take the conformance test's inputs from the runner *(held: champion critical-file hold)*
- **#412**: test: share one PATH lookup for the reference simulators *(held: champion critical-file hold)*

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
- **#226**: Elaboration has two string-literal escape decoders that disagree, and an octal escape above \377 yields two bytes
- **#249**: Reuse the conformance runner’s resolved test inputs in the elaboration harness
- **#277**: Interface connections are not distributed over an array of module instances (§25.3)
- **#393**: Share one PATH lookup for reference simulators in test helpers
- **#443**: typing: a byte read from a string is signed through getc and unsigned through an index (§6.16)
- **#446**: typing: an index of a named string is reported as `string has no bits to select` where Table 6-9 reads a byte (§6.16)

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#287**: fix(names): distribute interface arrays over arrays of instances *(held)*
- **#447**: fix(typing): read a string index as the signed byte getc returns

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#74**: chore: add release workflow, changelog and version agreement check — closes #71 *(held: champion critical-file hold)*
- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11 *(held: champion critical-file hold)*
- **#232**: fix: read a string literal's escapes with one decoder in every stage — closes #226 *(held: champion critical-file hold)*
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249 *(held: champion critical-file hold)*
- **#412**: test: share one PATH lookup for the reference simulators — closes #393 *(held: champion critical-file hold)*

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#226**: Elaboration has two string-literal escape decoders that disagree, and an octal escape above \377 yields two bytes *(curated)*
- **#277**: Interface connections are not distributed over an array of module instances (§25.3) *(curated)*
- **#443**: typing: a byte read from a string is signed through getc and unsigned through an index (§6.16) *(curated)*
- **#445**: A cell-clause override value is not read in a parent when the cell has several (§33.4.3) *(curated)*
- **#446**: typing: an index of a named string is reported as `string has no bits to select` where Table 6-9 reads a byte (§6.16) *(curated)*

## Proposed (Architect / Hermit)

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
| Operator merge-risk holds | 5 |
| Very important | 0 |
| Important | 2 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 12 |
| Held, no other bucket | 0 |
| PRs awaiting review | 2 |
| Approved PRs awaiting merge | 5 |
| Curated | 8 |
| Architect / Hermit proposals | 1 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
