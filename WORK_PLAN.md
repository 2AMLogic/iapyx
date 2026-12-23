# Work Plan

Backlog snapshot from current GitHub label state, maintained by the Guide role.

The body below is a snapshot of GitHub label state as of the last merged docs-maintenance PR — it may lag live labels until the next one merges. The `_Generated:` stamp at the top of the generated region dates the snapshot; `git log -1 -- WORK_PLAN.md` finds the merge that wrote it.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

<!-- guide:plan-body:start -->
_Generated: 2026-12-23T09:35:23Z (snapshot; compare against live labels)_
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
- **#952**: Decide in one place whether a port inherits the type before it: a Verilog-2005 header `f(input [7:0] a, b)` gives `b` one bit

## Ready

Human-approved issues (`loom:issue`) ready for implementation — excluding held (`loom:blocked`/`loom:operator`/`loom:frozen`), `loom:building`, and issues with an open linked PR (native admission `OPEN_PR`; listed under Issues with Open PRs).

- **#952**: Decide in one place whether a port inherits the type before it: a Verilog-2005 header `f(input [7:0] a, b)` gives `b` one bit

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
- **#910**: A port type cannot read an argument completed through a variable of the body
- **#915**: [loom:hermit] Check where a specparam or a specify block stands once, in one walk of the syntax: lowering repeats a report the definition already made
- **#926**: elaboration: a Verilog-2005 default argument or initializer in a subroutine is accepted in a generate branch the design does not take
- **#927**: parser: a null generate block (`default: ;`, `if (1) ;`) is refused when read as Verilog-2005
- **#929**: The parser reads an expression as a bare delay: it refuses `q <= #D -x;` and accepts `#r + b r = 1;`
- **#930**: An infinite real constant prints as `inf`, which both references read as an identifier
- **#932**: A constant call refuses a body variable that reads an argument completed below it
- **#934**: Compare the selector and items of a `case` in one place: a generate case ignores their common width and sign, and a constant function refuses reals
- **#935**: Elaboration: report a task called as a statement in the body of a function
- **#941**: Name resolution: continue the upward search past a scope that does not hold the rest of the path
- **#945**: elab: each nested constant function call that completes its arguments multiplies elaboration time by five
- **#946**: A unary operator over a unary expression prints as `q = - -1;`, which Icarus Verilog refuses
- **#948**: Built-in object methods after `this` are accepted where the class has no object, and the three readers disagree on a parenless read
- **#949**: elaboration: a default argument naming a genvar or a later formal is refused as an unknown name

## PRs Awaiting Review

PRs waiting on Judge (`loom:review-requested`).

- **#887**: fix: resolve interleaved task and function declarations in source order
- **#925**: refactor(elab): check specparam placement once, in one walk
- **#936**: fix: report Verilog-2005 defaults and initializers where written
- **#937**: fix(syntax): read a null generate block in Verilog-2005
- **#951**: fix(syntax): read a bare delay as a number or a name

## Approved (Awaiting Merge)

PRs that passed review (`loom:pr`); unmarked PRs are queued for Champion auto-merge, PRs marked `*(held …)*` are not (the hold decides).

- **#136**: feat(status): add the pass-rate report and regenerate it on main — closes #11
- **#253**: refactor(elab): take the conformance test's inputs from the runner — closes #249
- **#689**: fix(preproc): let an include find a path that is not a regular file — closes #687 *(held: champion critical-file hold)*
- **#938**: fix(elab): read a body variable or a later port for a port type — closes #910
- **#947**: fix(elab): print an infinite real or time literal as a literal again — closes #930

## Proposed

Issues carrying `loom:curated`.

- **#178**: [Epic #12] Phase 2: Hierarchy, parameters, defparam and generate elaboration *(curated)*
- **#179**: [Epic #12] Phase 2: Type system, expression typing and constant evaluation *(curated)*
- **#180**: [Epic #12] Phase 2: Name resolution: scopes, packages, hierarchical references, interfaces *(curated)*
- **#877**: A port after another declaration in a task or function body is refused, and so is a body `parameter` in Verilog-2005 *(curated)*
- **#910**: A port type cannot read an argument completed through a variable of the body *(curated)*
- **#926**: elaboration: a Verilog-2005 default argument or initializer in a subroutine is accepted in a generate branch the design does not take *(curated)*
- **#927**: parser: a null generate block (`default: ;`, `if (1) ;`) is refused when read as Verilog-2005 *(curated)*
- **#929**: The parser reads an expression as a bare delay: it refuses `q <= #D -x;` and accepts `#r + b r = 1;` *(curated)*
- **#930**: An infinite real constant prints as `inf`, which both references read as an identifier *(curated)*
- **#932**: A constant call refuses a body variable that reads an argument completed below it *(curated)*
- **#935**: Elaboration: report a task called as a statement in the body of a function *(curated)*
- **#941**: Name resolution: continue the upward search past a scope that does not hold the rest of the path *(curated)*
- **#945**: elab: each nested constant function call that completes its arguments multiplies elaboration time by five *(curated)*
- **#946**: A unary operator over a unary expression prints as `q = - -1;`, which Icarus Verilog refuses *(curated)*
- **#948**: Built-in object methods after `this` are accepted where the class has no object, and the three readers disagree on a parenless read *(curated)*
- **#949**: elaboration: a default argument naming a genvar or a later formal is refused as an unknown name *(curated)*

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
| Important | 4 |
| Ready (`loom:issue`, net of holds/building/open-linked-PRs) | 1 |
| In Progress (`loom:building`) | 22 |
| Held, no other bucket | 7 |
| PRs awaiting review | 5 |
| Approved PRs awaiting merge | 5 |
| Curated | 16 |
| Architect / Hermit proposals | 5 |
| Active epics | 5 |
<!-- guide:plan-body:end -->
