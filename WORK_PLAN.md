# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-22T16:19:11Z (snapshot; compare against live labels)_
## Operator Attention: Merge-Risk-Hold Pileup

Judge-approved PRs under a hold (`loom:blocked` or `loom:operator`) — a human merge decision, or the prerequisite shown, is missing.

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
- **#687**: preproc: `include "/dev/null"` is refused as not found, where both references read an empty file
- **#747**: names: resolve an explicitly specialized nested class in a dependent type override
- **#751**: names: read a typedef of a parameterized class in a dependent type override
- **#758**: Coverage tables: move the long cells out of the rows, one statement and one test name per line
- **#759**: names: a member read through an element of a type parameter given packed dimensions is not resolved
- **#763**: names: an inline aggregate in a bind override is read in one definition the directive reaches
- **#768**: Match an instance's port connections with one matcher shared by elaboration and name resolution
- **#771**: names: a name read through a package in a bind directive is reported as a compilation-unit declaration
- **#772**: names: a typedef of an array of a class qualifies `::` in a path that starts at a class (`C::Via::TD`)
- **#777**: One reader for an integer literal: the lowering pass's number calls integral_number and drops its own size, base and digit reading

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#726**: feat(elab): read initializers of variables a task or function declares
- **#765**: docs: move the long cells of the coverage tables into a block per row
- **#773**: feat(names): read a specialized nested class in a held type override
- **#774**: fix(names): resolve inline aggregate fields in each bind target
- **#776**: fix(names): name a package before `::` in a bind directive

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#689**: fix(preproc): let an include find a path that is not a regular file — closes #687 *(held: champion critical-file hold)*
- **#767**: fix(names): preserve class specializations in dependent type overrides — closes #751

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#747**: names: resolve an explicitly specialized nested class in a dependent type override *(curated)*
- **#751**: names: read a typedef of a parameterized class in a dependent type override *(curated)*
- **#759**: names: a member read through an element of a type parameter given packed dimensions is not resolved *(curated)*
- **#763**: names: an inline aggregate in a bind override is read in one definition the directive reaches *(curated)*
- **#771**: names: a name read through a package in a bind directive is reported as a compilation-unit declaration *(curated)*
- **#772**: names: a typedef of an array of a class qualifies `::` in a path that starts at a class (`C::Via::TD`) *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*
- **#678**: Read a parameter's assignment pattern through the typing Evaluator and retire the elaborator's own pattern reader *(hermit)* *(held)*
- **#729**: Remove the finished-migration page docs/constant-evaluators.md, keeping its live statements in the coverage documents *(hermit)* *(held)*
- **#753**: Keep one time-scale model in the iapyx crate: one timeunit declaration reader, and no parallel TimeUnit, Measure and TimeScale in typing *(hermit)* *(held)*
- **#760**: Compare identifiers by one key in the iapyx crate: retire name resolution's own escaped-identifier rule in favour of identifier_key *(hermit)* *(held)*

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
| Important | 3 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 16 |
| Held, no other bucket | 6 |
| PRs awaiting review | 5 |
| Approved PRs awaiting merge | 4 |
| Curated | 9 |
| Architect / Hermit proposals | 5 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
