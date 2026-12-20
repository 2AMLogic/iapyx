# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-20T02:43:54Z (snapshot; compare against live labels)_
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
- **#513**: Retire the elaborator evaluator: number and string literals (#481)
- **#518**: Retire the elaborator evaluator: the conditional expression (#481)
- **#520**: Retire the elaborator evaluator: casts, $signed and $unsigned (#481)
- **#567**: parse: a Verilog-2005 non-ANSI `output integer` or `output time` port declaration is refused
- **#568**: elab: an ANSI header port written `input .EXT(sig)` is accepted silently
- **#573**: elab: a port expression after an ANSI declaration is dropped without a report

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#541**: fix(elab): read literals in constant expressions via the typing layer
- **#569**: fix(parser): read integer and time output ports in Verilog-2005
- **#570**: feat(names): resolve external methods named through a package or class
- **#574**: fix(elab): report an ANSI-style port named apart from its object
- **#575**: fix(elab): report a port expression in a header of port declarations

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#513**: Retire the elaborator evaluator: number and string literals (#481) *(curated)*
- **#518**: Retire the elaborator evaluator: the conditional expression (#481) *(curated)*
- **#520**: Retire the elaborator evaluator: casts, $signed and $unsigned (#481) *(curated)*
- **#539**: The lowering pass keeps a sign bit on an unsized decimal where the constant evaluators read 32 bits *(curated)* *(held)*
- **#567**: parse: a Verilog-2005 non-ANSI `output integer` or `output time` port declaration is refused *(curated)*
- **#568**: elab: an ANSI header port written `input .EXT(sig)` is accepted silently *(curated)*
- **#571**: syntax: read $unit:: before a type and in the class scope of an external method *(curated)* *(held)*
- **#573**: elab: a port expression after an ANSI declaration is dropped without a report *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*

## Epics

- **#2**: Epic: Project foundation — CI gates, licence gate and pinned reference simulators *(held)*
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
| In Progress (`loom:building`) | 12 |
| Held, no other bucket | 5 |
| PRs awaiting review | 5 |
| Approved PRs awaiting merge | 2 |
| Curated | 11 |
| Architect / Hermit proposals | 1 |
| Active epics | 6 |
<!-- guide:plan-body:end -->
