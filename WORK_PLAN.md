# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-23T14:04:18Z (snapshot; compare against live labels)_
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
- **#877**: A port after another declaration in a task or function body is refused, and so is a body `parameter` in Verilog-2005
- **#942**: Parser: read a $root path as the target of an assignment
- **#959**: Name resolution: declare the loop variables of a foreach in a constraint, and read q.randomize(d) and std::randomize
- **#978**: The underscore in a time literal, `1_000ns`, is a reference disagreement that `elaboration-coverage.md` does not record
- **#985**: syntax: a user-defined primitive with a bare delay, `ud #1 u1 (o, x, y);`, is refused and both references read it
- **#986**: fix(elab): report an illegal generate case as an error, not an unsupported construct
- **#989**: names: an instance declared beside a class is not read by its name from the class body
- **#993**: names: a member read on an untyped formal of a let, property, sequence or checker is refused
- **#996**: A declaration erroneous for another reason makes a constant call report a circle that is not there
- **#997**: A constant function reads a block's name standing before the block as the enclosing scope's name
- **#1000**: names: an upward search goes on past a class object when the path fails in a scope behind it (`s.h.a.mp.P`)
- **#1003**: names: a name read through an instance in a generate block that is not elaborated is refused
- **#1006**: Elaboration: report an event trigger whose operand is not a named event
- **#1008**: Parser: an event trigger on an element of an event array, -> e[1];, is a syntax error
- **#1009**: Name resolution: super in an inline constraint of a class with no base is reported twice
- **#1011**: names, elab: nested loop generate constructs over one genvar are accepted (§27.4)

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#689**: fix(preproc): let an include find a path that is not a regular file
- **#887**: fix: resolve interleaved task and function declarations in source order
- **#982**: fix(names): read constraint foreach variables and randomize arguments
- **#1005**: fix: read the drive strength and the delay of a primitive instance
- **#1012**: fix: report super in an inline constraint of a class with no base once
- **#1015**: fix: add no false circle after an erroneous constant declaration
- **#1018**: test: pin an underscore in a time literal the references read apart
- **#1020**: fix: read a member of an untyped formal of a let or an assertion

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#877**: A port after another declaration in a task or function body is refused, and so is a body `parameter` in Verilog-2005 *(curated)*
- **#942**: Parser: read a $root path as the target of an assignment *(curated)*
- **#959**: Name resolution: declare the loop variables of a foreach in a constraint, and read q.randomize(d) and std::randomize *(curated)*
- **#978**: The underscore in a time literal, `1_000ns`, is a reference disagreement that `elaboration-coverage.md` does not record *(curated)*
- **#985**: syntax: a user-defined primitive with a bare delay, `ud #1 u1 (o, x, y);`, is refused and both references read it *(curated)*
- **#986**: fix(elab): report an illegal generate case as an error, not an unsupported construct *(curated)*
- **#989**: names: an instance declared beside a class is not read by its name from the class body *(curated)*
- **#993**: names: a member read on an untyped formal of a let, property, sequence or checker is refused *(curated)*
- **#996**: A declaration erroneous for another reason makes a constant call report a circle that is not there *(curated)*
- **#997**: A constant function reads a block's name standing before the block as the enclosing scope's name *(curated)*
- **#1000**: names: an upward search goes on past a class object when the path fails in a scope behind it (`s.h.a.mp.P`) *(curated)*
- **#1003**: names: a name read through an instance in a generate block that is not elaborated is refused *(curated)*
- **#1006**: Elaboration: report an event trigger whose operand is not a named event *(curated)*
- **#1008**: Parser: an event trigger on an element of an event array, -> e[1];, is a syntax error *(curated)*
- **#1009**: Name resolution: super in an inline constraint of a class with no base is reported twice *(curated)*
- **#1011**: names, elab: nested loop generate constructs over one genvar are accepted (§27.4) *(curated)*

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
| Operator merge-risk holds | 0 |
| Very important | 0 |
| Important | 3 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 0 |
| In Progress (`loom:building`) | 23 |
| Held, no other bucket | 10 |
| PRs awaiting review | 8 |
| Approved PRs awaiting merge | 2 |
| Curated | 19 |
| Architect / Hermit proposals | 6 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
