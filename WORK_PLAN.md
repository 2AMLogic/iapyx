# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-22T22:50:19Z (snapshot; compare against live labels)_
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

- **#798**: names: a base that is a header type parameter given a typedef of an array of a class is not reported (`class D #(type T = Via) extends T;`)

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
- **#791**: A default argument that names an earlier argument reads a module name of the same spelling instead
- **#804**: Changelog: write each unreleased entry as its own file, so pull requests stop conflicting at the top of `### Added` and `### Fixed`
- **#809**: names: a member declared twice in an inline type argument is not reported when a class extends the typedef of the specialization
- **#817**: A constant call evaluates a default that names an earlier argument, where both references refuse it
- **#818**: An instantiation that writes `.*` twice is accepted, where Verilator refuses it
- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression
- **#833**: A `.*` connection is refused when a defaulted input has no object of its name, where IEEE 1800 uses the default
- **#841**: The differential test's module comment numbers two cases twice
- **#843**: Run the run-time twin of a typing differential module through one helper: twenty tests patch the generated text and repeat the comparison tail

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#806**: chore: write each unreleased change as its own changelog.d file
- **#816**: fix: report a member declared twice through a base typedef
- **#819**: fix(typing): read an earlier argument in a default before a name of the declaring scope
- **#823**: feat(elab): read module path declarations into the design
- **#825**: fix: refuse a constant call whose default reads an earlier argument
- **#834**: fix: refuse a repeated .* in the port connections of an instance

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
- **#791**: A default argument that names an earlier argument reads a module name of the same spelling instead *(curated)*
- **#798**: names: a base that is a header type parameter given a typedef of an array of a class is not reported (`class D #(type T = Via) extends T;`) *(curated)*
- **#809**: names: a member declared twice in an inline type argument is not reported when a class extends the typedef of the specialization *(curated)*
- **#817**: A constant call evaluates a default that names an earlier argument, where both references refuse it *(curated)*
- **#818**: An instantiation that writes `.*` twice is accepted, where Verilator refuses it *(curated)*
- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression *(curated)*
- **#833**: A `.*` connection is refused when a defaulted input has no object of its name, where IEEE 1800 uses the default *(curated)*
- **#841**: The differential test's module comment numbers two cases twice *(curated)*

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
| In Progress (`loom:building`) | 17 |
| Held, no other bucket | 5 |
| PRs awaiting review | 6 |
| Approved PRs awaiting merge | 3 |
| Curated | 11 |
| Architect / Hermit proposals | 4 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
