# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-22T20:36:06Z (snapshot; compare against live labels)_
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

- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression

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
- **#751**: names: read a typedef of a parameterized class in a dependent type override
- **#758**: Coverage tables: move the long cells out of the rows, one statement and one test name per line
- **#779**: names: a class extends a typedef of an array of a class (`class D extends Via;` for `typedef K Via[2];`)
- **#783**: names: a variable passed as a type override lets a member bind to the default type
- **#791**: A default argument that names an earlier argument reads a module name of the same spelling instead
- **#801**: A type query of a function a generate block declares, `$bits(f())` in a declaration range, is refused as a constant call
- **#804**: Changelog: write each unreleased entry as its own file, so pull requests stop conflicting at the top of `### Added` and `### Fixed`
- **#807**: Preserve the shortreal element type of a parameter through elaboration
- **#809**: names: a member declared twice in an inline type argument is not reported when a class extends the typedef of the specialization
- **#817**: A constant call evaluates a default that names an earlier argument, where both references refuse it
- **#820**: Build a typing test's scope and its diagnostics through one typing_common helper: typing_sv.rs hand-writes the same five lines 113 times
- **#821**: Read Cargo.toml and benchmarks.toml through toml_edit in the docs test: drop its two hand-written TOML scanners
- **#822**: A shortreal variable reads an integral value with x or z bits as NaN, where a real variable reads its known bits

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#765**: docs: move the long cells of the coverage tables into a block per row
- **#767**: fix(names): preserve class specializations in dependent type overrides
- **#792**: fix(names): refuse a typedef of an array of a class as a base
- **#799**: fix: keep invalid type overrides from selecting the default
- **#806**: chore: write each unreleased change as its own changelog.d file
- **#810**: refactor(elab): evaluate parameter assignment patterns in the declared type
- **#813**: fix: read a type query of a generate-block function for its type
- **#814**: fix: preserve a shortreal parameter's element through elaboration
- **#816**: fix: report a member declared twice through a base typedef
- **#819**: fix(typing): read an earlier argument in a default before a name of the declaring scope
- **#823**: feat(elab): read module path declarations into the design
- **#824**: test: parse workspace members and benchmark names with toml_edit
- **#825**: fix: refuse a constant call whose default reads an earlier argument
- **#827**: test(typing): build a typing test's scope and diagnostics in one helper

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#689**: fix(preproc): let an include find a path that is not a regular file — closes #687 *(held: champion critical-file hold)*

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#751**: names: read a typedef of a parameterized class in a dependent type override *(curated)*
- **#779**: names: a class extends a typedef of an array of a class (`class D extends Via;` for `typedef K Via[2];`) *(curated)*
- **#783**: names: a variable passed as a type override lets a member bind to the default type *(curated)*
- **#791**: A default argument that names an earlier argument reads a module name of the same spelling instead *(curated)*
- **#801**: A type query of a function a generate block declares, `$bits(f())` in a declaration range, is refused as a constant call *(curated)*
- **#807**: Preserve the shortreal element type of a parameter through elaboration *(curated)*
- **#809**: names: a member declared twice in an inline type argument is not reported when a class extends the typedef of the specialization *(curated)*
- **#817**: A constant call evaluates a default that names an earlier argument, where both references refuse it *(curated)*
- **#822**: A shortreal variable reads an integral value with x or z bits as NaN, where a real variable reads its known bits *(curated)*
- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*
- **#753**: Keep one time-scale model in the iapyx crate: one timeunit declaration reader, and no parallel TimeUnit, Measure and TimeScale in typing *(hermit)* *(held)*
- **#760**: Compare identifiers by one key in the iapyx crate: retire name resolution's own escaped-identifier rule in favour of identifier_key *(hermit)* *(held)*
- **#805**: Read a parameter's declared type through the typing layer's type reader and retire the elaborator's own in elab/plan/param.rs *(hermit)* *(held)*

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
| In Progress (`loom:building`) | 21 |
| Held, no other bucket | 7 |
| PRs awaiting review | 14 |
| Approved PRs awaiting merge | 3 |
| Curated | 13 |
| Architect / Hermit proposals | 4 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
