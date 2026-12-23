# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-23T18:05:26Z (snapshot; compare against live labels)_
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
- **#1013**: syntax: a primitive instance with one terminal is read, and udp_instance needs an output and at least one input
- **#1019**: elab: resolve a `defparam` target that starts at `$root`
- **#1030**: syntax: read a `$unit::` name as the target of `assign`, `force`, `release` and `->`
- **#1038**: A function header read of a name that a block of the body declares is taken from the enclosing scope, with no diagnostic

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#1031**: feat(elab): hold a scope named as an argument of a system task
- **#1042**: fix(syntax): count a primitive's terminals under a drive strength
- **#1045**: fix(syntax): read `$unit::` names as targets and trigger events

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#689**: fix(preproc): let an include find a path that is not a regular file — closes #687 *(held: champion critical-file hold)*
- **#1043**: fix: read a `defparam` target from `$root` in the hierarchy plan — closes #1019

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#1013**: syntax: a primitive instance with one terminal is read, and udp_instance needs an output and at least one input *(curated)*
- **#1019**: elab: resolve a `defparam` target that starts at `$root` *(curated)*
- **#1030**: syntax: read a `$unit::` name as the target of `assign`, `force`, `release` and `->` *(curated)*
- **#1038**: A function header read of a name that a block of the body declares is taken from the enclosing scope, with no diagnostic *(curated)*

## Proposed (Architect / Hermit)

- **#753**: Keep one time-scale model in the iapyx crate: one timeunit declaration reader, and no parallel TimeUnit, Measure and TimeScale in typing *(hermit)* *(held)*
- **#760**: Compare identifiers by one key in the iapyx crate: retire name resolution's own escaped-identifier rule in favour of identifier_key *(hermit)* *(held)*
- **#805**: Read a parameter's declared type through the typing layer's type reader and retire the elaborator's own in elab/plan/param.rs *(hermit)* *(held)*
- **#868**: Read a macro name after `elsif` and remove the preprocessor's expression evaluator, which silently drops legal code on the directive's line *(hermit)* *(held)*
- **#966**: Remove the second reading of a parameter override in lowering: it refuses `$bits(int)`, `inside`, `type(...)` and `S.len` written in `#( )` *(hermit)* *(held)*
- **#1007**: Take each non-ANSI argument's type from the typing layer and remove elaboration's look-ahead, which gives wrong widths without a message *(hermit)* *(held)*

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
| In Progress (`loom:building`) | 11 |
| Held, no other bucket | 6 |
| PRs awaiting review | 3 |
| Approved PRs awaiting merge | 4 |
| Curated | 7 |
| Architect / Hermit proposals | 6 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
