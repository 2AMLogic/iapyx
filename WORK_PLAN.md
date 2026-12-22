# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-22T18:06:24Z (snapshot; compare against live labels)_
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

- **#783**: names: a variable passed as a type override lets a member bind to the default type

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
- **#678**: Read a parameter's assignment pattern through the typing Evaluator and retire the elaborator's own pattern reader
- **#687**: preproc: `include "/dev/null"` is refused as not found, where both references read an empty file
- **#747**: names: resolve an explicitly specialized nested class in a dependent type override
- **#751**: names: read a typedef of a parameterized class in a dependent type override
- **#758**: Coverage tables: move the long cells out of the rows, one statement and one test name per line
- **#768**: Match an instance's port connections with one matcher shared by elaboration and name resolution
- **#769**: elab: a parameter value assignment nested in an override is read as an override of the instance
- **#772**: names: a typedef of an array of a class qualifies `::` in a path that starts at a class (`C::Via::TD`)
- **#777**: One reader for an integer literal: the lowering pass's number calls integral_number and drops its own size, base and digit reading
- **#779**: names: a class extends a typedef of an array of a class (`class D extends Via;` for `typedef K Via[2];`)
- **#781**: names: reading a bound instance before its bind directive loses the overridden struct type
- **#790**: Check name-resolution test citations in the file they name and drop the test-directory scan

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#792**: fix(names): refuse a typedef of an array of a class as a base
- **#794**: feat(typing): read array-writing methods called without parentheses
- **#795**: test: check name-resolution citations in the file they name
- **#796**: feat(names): require the methods of an implemented interface class

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#689**: fix(preproc): let an include find a path that is not a regular file — closes #687 *(held: champion critical-file hold)*
- **#767**: fix(names): preserve class specializations in dependent type overrides — closes #751
- **#773**: feat(names): read a specialized nested class in a held type override — closes #747
- **#784**: fix(elab): read an instance's overrides from its own value list — closes #769
- **#785**: fix(elab): read an integer literal through the typing layer's reader — closes #777
- **#786**: fix(names): read a bind's parameter overrides before the name walk — closes #781

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#747**: names: resolve an explicitly specialized nested class in a dependent type override *(curated)*
- **#751**: names: read a typedef of a parameterized class in a dependent type override *(curated)*
- **#769**: elab: a parameter value assignment nested in an override is read as an override of the instance *(curated)*
- **#772**: names: a typedef of an array of a class qualifies `::` in a path that starts at a class (`C::Via::TD`) *(curated)*
- **#779**: names: a class extends a typedef of an array of a class (`class D extends Via;` for `typedef K Via[2];`) *(curated)*
- **#781**: names: reading a bound instance before its bind directive loses the overridden struct type *(curated)*
- **#783**: names: a variable passed as a type override lets a member bind to the default type *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*
- **#729**: Remove the finished-migration page docs/constant-evaluators.md, keeping its live statements in the coverage documents *(hermit)*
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
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 1 |
| In Progress (`loom:building`) | 18 |
| Held, no other bucket | 8 |
| PRs awaiting review | 4 |
| Approved PRs awaiting merge | 8 |
| Curated | 10 |
| Architect / Hermit proposals | 4 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
