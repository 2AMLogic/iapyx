# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-23T02:50:53Z (snapshot; compare against live labels)_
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
- **#678**: Read a parameter's assignment pattern through the typing Evaluator and retire the elaborator's own pattern reader
- **#687**: preproc: `include "/dev/null"` is refused as not found, where both references read an empty file
- **#791**: A default argument that names an earlier argument reads a module name of the same spelling instead
- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression
- **#847**: A port type that reads an earlier argument is refused, where both references read it
- **#852**: Check the statement rules of a function body with one function shared by elaboration and the constant-function reader
- **#861**: Use the trailing comma token directly when elaborating task and function calls
- **#862**: A constant call refuses an argument whose body declaration reads a localparam of the function
- **#863**: Let the typing layer's wrapper scopes inherit name-independent Resolver answers: 21 hand-written forwards, and an enum initializer that loses the delay corner
- **#864**: syntax: a class, package, interface or program item that lacks its closer runs to the end of the file
- **#866**: Let one function own the reference flags in elaboration_differential.rs, where 45 Verilator flag lists are written out and 29 are the same

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#819**: fix(typing): read an earlier argument in a default before a name of the declaring scope
- **#842**: fix: check a default a constant call does not use
- **#855**: fix: read the type of an earlier argument in the type of a port
- **#865**: refactor(elab): take the omitted argument's comma from the AST
- **#867**: fix(typing): read an enum initializer at the corner of the path delay
- **#870**: fix(syntax): end an unclosed item body at the next description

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
- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression *(curated)*
- **#847**: A port type that reads an earlier argument is refused, where both references read it *(curated)*
- **#862**: A constant call refuses an argument whose body declaration reads a localparam of the function *(curated)*
- **#864**: syntax: a class, package, interface or program item that lacks its closer runs to the end of the file *(curated)*

## Proposed (Architect / Hermit)

- **#481**: Retire the elaborator's second constant-expression evaluator in favour of the typing Evaluator *(hermit)*
- **#753**: Keep one time-scale model in the iapyx crate: one timeunit declaration reader, and no parallel TimeUnit, Measure and TimeScale in typing *(hermit)* *(held)*
- **#760**: Compare identifiers by one key in the iapyx crate: retire name resolution's own escaped-identifier rule in favour of identifier_key *(hermit)* *(held)*
- **#805**: Read a parameter's declared type through the typing layer's type reader and retire the elaborator's own in elab/plan/param.rs *(hermit)* *(held)*
- **#868**: Read a macro name after `elsif` and remove the preprocessor's expression evaluator, which silently drops legal code on the directive's line *(hermit)* *(held)*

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
| In Progress (`loom:building`) | 17 |
| Held, no other bucket | 4 |
| PRs awaiting review | 6 |
| Approved PRs awaiting merge | 3 |
| Curated | 8 |
| Architect / Hermit proposals | 5 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
