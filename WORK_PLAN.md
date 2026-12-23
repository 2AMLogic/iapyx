# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-23T05:06:11Z (snapshot; compare against live labels)_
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
- **#791**: A default argument that names an earlier argument reads a module name of the same spelling instead
- **#826**: A constant call accepts a default argument value it does not use, where the default is no constant expression
- **#869**: syntax: a module item that lacks its closer runs through the packages, primitives and configurations after it
- **#875**: A port type cannot read an argument completed by a declaration that reads a name of the body
- **#876**: Take string and enum method names from the typing layer in name resolution, and stop accepting them on a class or struct that lacks them
- **#877**: A port after another declaration in a task or function body is refused, and so is a body `parameter` in Verilog-2005
- **#880**: syntax: `extern module` and `extern interface` headers are refused, and so is `extern program` inside a module or an interface
- **#883**: Diagnostics of a return cite IEEE 1800 §9.2.3 and §13.5.1 where §9.3.2 and §12.8 hold the rule
- **#884**: Elaboration accepts a fork-join and a fork-join_any block in a function
- **#889**: syntax: a modport declaration missing its port list reports the token twice
- **#893**: elab: a long binary chain overflows the stack in expression lowering

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#819**: fix(typing): read an earlier argument in a default before a name of the declaring scope
- **#842**: fix: check a default a constant call does not use
- **#860**: feat(elab): read system timing checks into the design
- **#886**: fix(elab): cite the governing clauses in return diagnostics
- **#890**: fix(syntax): report a modport's missing port list once
- **#897**: fix(elab): lower a long binary chain without overflowing the stack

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
- **#869**: syntax: a module item that lacks its closer runs through the packages, primitives and configurations after it *(curated)*
- **#875**: A port type cannot read an argument completed by a declaration that reads a name of the body *(curated)*
- **#877**: A port after another declaration in a task or function body is refused, and so is a body `parameter` in Verilog-2005 *(curated)*
- **#880**: syntax: `extern module` and `extern interface` headers are refused, and so is `extern program` inside a module or an interface *(curated)*
- **#883**: Diagnostics of a return cite IEEE 1800 §9.2.3 and §13.5.1 where §9.3.2 and §12.8 hold the rule *(curated)*
- **#884**: Elaboration accepts a fork-join and a fork-join_any block in a function *(curated)*
- **#889**: syntax: a modport declaration missing its port list reports the token twice *(curated)*
- **#893**: elab: a long binary chain overflows the stack in expression lowering *(curated)*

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
| In Progress (`loom:building`) | 18 |
| Held, no other bucket | 8 |
| PRs awaiting review | 6 |
| Approved PRs awaiting merge | 3 |
| Curated | 13 |
| Architect / Hermit proposals | 5 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
