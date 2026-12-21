# The two constant-expression evaluators

iapyx read a constant expression (IEEE 1364-2005 §5.4, §12.2.2; IEEE
1800-2017 clause 11, §6.20.2) with two evaluators: the typing layer's
`Evaluator` (`iapyx/src/typing/evaluator.rs`, with `expr.rs`,
`operators.rs`, `constructs.rs` and `system.rs`), and the elaborator's own
reader, `iapyx/src/elab/plan/eval.rs`. [#481](https://github.com/2AMLogic/iapyx/issues/481)
retires the second one, one construct family at a time, and
[#526](https://github.com/2AMLogic/iapyx/issues/526) removed it: a constant
expression is read by the typing layer's `Evaluator` over the scope of the
instance (`iapyx/src/elab/plan/hierarchy/const_fn.rs`), and
[#521](https://github.com/2AMLogic/iapyx/issues/521) removed the pass-through
that still took a call of a constant function on its own, so that evaluator
reads a call, bare or inside another construct, wherever a constant stands.
This page is the measurement that decided the order, taken for
[#511](https://github.com/2AMLogic/iapyx/issues/511): for every entry point
of `eval.rs` and every construct family, whether the two gave the same value,
and what stood in the way of each family. The statuses of elaboration by
language section stay in [elaboration-coverage.md](elaboration-coverage.md);
the rules of the typing evaluator stay in
[typing-coverage.md](typing-coverage.md).

## How it was measured

A probe is a module whose declarations are a fixed list of parameters,
functions, a net and a variable, followed by `parameter PROBE = <expr>;`.
The committed declarations (see "Reproducing the measurement") are a subset
of that list: they hold a net (`w`), a variable (`v`) and a real `NAN`, and no `INF`.
The plan is built, then the default of `PROBE` is read in the scope `top`
four ways:

- the elaborator's evaluator, `eval::eval`, with a `Constants` over the
  finished plan, as `Plan::constant` read a range bound (removed in
  [#526](https://github.com/2AMLogic/iapyx/issues/526));
- `Evaluator::evaluate(node, None)` with the `Resolver` over the
  elaboration scope that `iapyx/src/elab/plan/hierarchy/const_fn.rs`
  builds for a finished plan (`Scopes`, `ScopeView`), the resolver a
  constant function already runs with;
- as a parameter: the value and the type the plan holds for `PROBE`
  (`Parameter::value`, `ResolvedType`) against `Evaluator::parameter` of
  the same assignment.

A probe **agrees** when the two values are the same bits at the same
width and signedness, the same real, or the same bytes, and neither layer
reports; it **both rejects** when each gives no value; otherwise it
**differs** (the values differ, or only one layer reads a value). A probe
that both reject still differs in its words unless the table says
otherwise. In the original measurement, 35 of the 206 probes that both
evaluators rejected carried the same message.

1381 probes in 19 families were read on 2026-12-19; a family leaves the
table, with its probes, once the typing evaluator reads it for elaboration,
including literals (#513), selects of named constants (#515), conditional
expressions (#518), the unary and binary operators (#517), casts and signedness
functions (#520), the bit-vector queries and `$countbits` (#522), `$bits`, `$clog2` and the
array query functions (#523), the `inside` expression, the streaming
concatenation and `$bits` of `type(...)` (#526), and the calls of constant
functions (#521). Every probe that
differs was then run as a parameter through Icarus Verilog 13.0
(`iverilog -g2012 -s top`, then `vvp`) and the pinned Verilator 5.054
(`verilator --binary --timing -Wno-fatal --top-module top`, from
`tools/oracle` first on `PATH`), each printing `%0d` (`%s` for a string result; `%b` is a format error on a string). Icarus
Verilog 13.0 rejects the probe declarations themselves for an unpacked
array parameter, so its answer is quoted only where the probe stands
alone. No family remains in the table.

The harness reaches the private resolver of the plan, so it is not
committed. What is committed holds every agreeing probe through the public
API, elaborated `localparam` against the typing layer's parameter of the
same declarations, and each operator row the two evaluators read
differently or settled in a parameter initializer and in a constant
function:

```sh
cargo test -p iapyx --test elaboration elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family -j 2
```

## The entry points of `eval.rs`

The entry points are gone with the file ([#526](https://github.com/2AMLogic/iapyx/issues/526)).
Each place that read a constant expression through one of them now hands the
expression to the typing layer's `Evaluator` over the scope of the instance:
`read` in `iapyx/src/elab/plan/hierarchy/const_fn.rs` for a value on its
own, `in_width` beside it for a typed parameter's value in the width of its
type, and `Context::condition` in `hierarchy.rs` for an `if` generate
condition, a type parameter or an unpacked array reported at the condition.
`param.rs` asks its scope for the two reads, a resolver-only lookup of a
name and two reports through the `Expressions` trait, which the hierarchy
being built (`Context`) and declaration lowering (`RangeConstants`) implement
with a diagnostic sink each; a `$display` probe (`probe.rs`) reads the
finished plan directly. What the table said of each entry point's risk still
holds of its successor, and the `Value::Error` rule with it.

## The table

Probes are counted per family: **agree**, **both reject**, **differ**
(which includes a probe only one layer reads). The verdict of a family is
**agree** when nothing differs, **differ** when something does; no family
is **untested**. The column "Only" counts the probes of "Differ" that one layer reads and
the other rejects: `t` for the typing evaluator alone and `e` for the
elaborator alone; the rest of "Differ" gives two values. Each family names
its follow-on issue under #481; that issue deletes the row once the family
has moved, as [#514](https://github.com/2AMLogic/iapyx/issues/514),
[#515](https://github.com/2AMLogic/iapyx/issues/515),
[#516](https://github.com/2AMLogic/iapyx/issues/516),
[#519](https://github.com/2AMLogic/iapyx/issues/519),
[#520](https://github.com/2AMLogic/iapyx/issues/520),
[#522](https://github.com/2AMLogic/iapyx/issues/522),
[#523](https://github.com/2AMLogic/iapyx/issues/523),
[#524](https://github.com/2AMLogic/iapyx/issues/524),
[#525](https://github.com/2AMLogic/iapyx/issues/525),
[#526](https://github.com/2AMLogic/iapyx/issues/526) and
[#521](https://github.com/2AMLogic/iapyx/issues/521) did: elaboration reads a
moved family through the typing `Evaluator` over the scope of the instance,
so a parameter and a constant function give it one value
(`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`).

| Family | Read by | Probes | Agree | Both reject | Differ | Only | Verdict | Follow-on |
|---|---|---|---|---|---|---|---|---|

Eighteen families have left the table after moving to the typing evaluator;
none remains. Their counts are excluded from the totals.
The calls of constant functions, [#521](https://github.com/2AMLogic/iapyx/issues/521),
were 50 probes: 39 agree and 11 both reject, both layers running the typing
evaluator. A bare call now goes to it whole, and the three rejections the
pass-through reported are its: a function declared inside a generate block
in the same words (IEEE 1800-2017 §13.4.3), and a name that is no function
or that names none in the typing layer's words, as a call inside another
construct already did.
The names, [#514](https://github.com/2AMLogic/iapyx/issues/514), were 23
probes: 14 agree and 9 both reject. A rejected name now takes the typing
layer's words, and a hierarchical name remains an error of the design
(IEEE 1800-2017 §6.20.2, §11.2.1).
[#519](https://github.com/2AMLogic/iapyx/issues/519) moved concatenation and
replication, with the select after them, 112 probes, 87 agree, 24 both
reject, 1 differ (t 1), the string parameter in braces that elaboration
reported as not elaborated yet and the typing evaluator reads as a string
(IEEE 1800-2017 §11.4.12 with §6.16).
[#518](https://github.com/2AMLogic/iapyx/issues/518) moved the conditional
expression, 80 probes, 65 agree, 8 both reject, 7 differ (t 4, e 3),
settling the differences in string and aggregate arms, NaN predicates
and the untaken arm (IEEE 1800-2017 §11.4.11).
It also moved array queries whose operand names a net or variable to the
typing evaluator, so their bare and conditional forms use the same declared
shape.
[#517](https://github.com/2AMLogic/iapyx/issues/517) moved the unary and
the binary operators, read whole with each operand of them: 60 unary
probes, 46 agree, 8 both reject and 6 differ (t 6), and 216 binary probes,
195 agree, 12 both reject and 9 differ (t 1). Of the unary rows, `!R`,
`!NAN` and `!INF` read 0 through the typing evaluator (IEEE 1364-2005
Table 5-22; IEEE 1800-2017 §11.4.9), `-"abc"`, `!"abc"` and `"a" + 1` read
the string literal as the packed constant of its characters (§5.9), and
`!S` reads 0 (§11.4.9, Table 11-21), where elaboration had reported each as
not read. The `operators` rows of
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
hold these and the rows #513, #524, #553 and #518 settled, in a parameter
initializer and in a constant function, with the contextual width and
signedness and the state of an untyped parameter. Short-circuited logical
operators check constant reads without evaluating the skipped operand,
including type queries of variables (§11.2.1, §11.4.7, §20.6.2).
The typing layer also reads an explicit real cast of a string as the
unsigned constant of its bytes (IEEE 1364-2005 §2.6.1, §4.8.2), preserving
the value of the `real'(S)` probe inside an operator. Range bounds read
their operators through typing. A directly written wide plain decimal
bound may still use the design's full signed 64-bit index range, via `typing::literal::decimal_index`. All other literal
operators use the regular evaluator.
`tests/elaboration.rs::generate_loop_steps_read_their_compound_assignment_through_the_typing_layer`
holds each step of a loop generate construct, the same operation read over
two values.

[#520](https://github.com/2AMLogic/iapyx/issues/520) moved casts and the
signedness functions. Of their 192 probes, 133 agreed, both layers rejected
33, and 26 differed (t 17, e 2).
[#515](https://github.com/2AMLogic/iapyx/issues/515) moved the selects of a
named constant, 97 probes, 66 agree, 25 both reject, 6 differ (t 5, e 1),
a bit of an array element, a real index and a second select.

[#524](https://github.com/2AMLogic/iapyx/issues/524) moved mathematical
functions and conversions. Of their 126 probes, 89 agreed, both evaluators
rejected 20, and 17 differed (t 5, e 5).
`tests/elaboration.rs::mathematical_functions_and_conversions_give_one_value_in_parameter_and_constant_function_use`
checks the family in a parameter initializer and in a constant function.
[#513](https://github.com/2AMLogic/iapyx/issues/513) moved the number and
string literals: 42 probes, 36 agree, 1 both rejects and 5 differ (t 2). An
unsized decimal above 32 bits gave different values, and only typing read a
4097-bit based number and a time literal. The shared test is
`tests/elaboration.rs::number_string_and_unbased_literals_give_one_value_in_each_place_a_constant_expression_is_read`.
See [where the references disagree](elaboration-coverage.md#where-the-references-disagree).

[#516](https://github.com/2AMLogic/iapyx/issues/516) moved the index of a
string, `S[i]`: 37 probes, 32 agree and 5 both reject. Elaboration reads the
whole index through the typing evaluator with the resolver a constant
function uses. The shared test checks the byte in a parameter initializer
and in a constant function.

[#525](https://github.com/2AMLogic/iapyx/issues/525) moved string methods.
Of their 19 probes, 7 agreed, both layers rejected 2, and 10 differed
(t 10). In the seven agreeing probes, such as `"abc".len()`, the parser
reports a syntax error and both evaluators read the literal alone.

[#522](https://github.com/2AMLogic/iapyx/issues/522) moved bit-vector queries
and `$countbits`: 70 probes, 58 agree, 11 both reject and 1 differs (t 1).
[#523](https://github.com/2AMLogic/iapyx/issues/523) moved `$bits`,
`$clog2` and the array query functions: 220 probes, 173 agree, 31 both
reject and 16 differ (t 13). A net or a variable is read by its declared
type, an array and a string by the bits of their value, and a type parameter
written with a packed dimension as a packed array of it; a named argument, an
omitted one and a `with` clause are refused. The tests that hold the family
are `tests/elaboration.rs::size_queries_read_the_declared_type_in_each_place_a_constant_expression_stands`
and `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`,
in a parameter initializer and in a constant function.

No difference remains in the table. The later-stage constructs the typing
evaluator reads alone, `inside`, the streaming concatenation and `$bits`
of `type(...)`, moved in [#526](https://github.com/2AMLogic/iapyx/issues/526),
which also settled the words of the three it refuses, and the parentheses,
the `min:typ:max` and the attribute instances moved with the entry points:
the evaluator types all three expressions of a `min:typ:max` (IEEE 1800-2017
§11.11), and an attribute instance the parser attached to an `EXPR` wrapper
is not an operand. With the reader gone, the words of a name a package
qualifies, of a method called on a value of another type and of a system
function written in another case are the typing evaluator's in a parameter
initializer too, as they already were in a constant function.

The evidence of an agreeing row is the probe test named under "How it was
measured", which holds its probes through the public API, and the tests
each layer already pins against its reference:

| Family | Tests that already pin the value |
|---|---|
| Constant functions | `tests/elaboration.rs::a_constant_function_runs_with_the_parameters_of_each_instance`, `tests/elaboration.rs::a_constant_function_runs_from_a_defparam_inside_a_block_and_on_an_array`; the `constant functions` probes of `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family` hold a bare call in a parameter initializer and inside a constant function |
| `inside` and streaming concatenation (#526) | `tests/elaboration.rs::inside_and_streaming_concatenation_are_read_where_a_constant_is_read`, `tests/elaboration.rs::a_string_in_bits_inside_and_case_is_read_in_an_initializer_and_in_a_constant_function`, `tests/typing_sv.rs::inside`, `tests/typing_sv.rs::streaming_concatenation` |

## What the probe did not read

These parts of `eval.rs` have no probe here. Each is **untested**.

| What | Why it matters | Nearest evidence |
|---|---|---|
| `Context::condition`, the `if` generate condition | the truth of an unknown or a real condition | `tests/elaboration.rs::a_generate_case_selects_by_a_real_selector`, `tests/elaboration.rs::a_generate_case_stops_evaluating_items_at_the_first_match`; the condition of a conditional expression is probed |
| A loop index as a name | the index is a four-state integer with no declared bounds | `tests/elaboration.rs::a_parameter_of_a_block_is_read_for_each_instance_and_each_iteration` |
| `in_width`: a typed parameter in its declared range | the value is read at the width of its type before it is converted | `tests/elaboration.rs::type_array_and_string_parameters_are_read_into_the_design`, `elab::plan::tests::a_parameter_is_evaluated_with_the_width_and_sign_of_its_declaration`; the `context` rows of `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family` hold an operator in that width |
| A specparam read in a `$display` probe (`probe.rs`) | the one constant expression that reads a specparam's value | `tests/elaboration.rs::a_display_probe_reads_the_names_of_the_blocks_around_it` |

## Differences

Each row is a probe the two evaluators read differently. "Reference" is
what Verilator 5.054 printed for it, with Icarus Verilog 13.0 where the
probe stands alone. A reference marked "inconclusive" stopped on an internal error of Verilator 5.054, which says nothing of the language; one that rejects is a rejection by both; a
reference that prints a value sides with the layer that prints it. A row
is deleted once its difference is settled; the mathematical functions and
the conversions ([#524](https://github.com/2AMLogic/iapyx/issues/524))
settled an unknown bit in a real argument, a string parameter, a real
argument of `$itor`, a type parameter and a named argument, each in the
layer the measurement named, and the integral-to-real conversion with
them, which the operator and the cast rows shared.

### Risk 1: `Value::Error` for a hierarchical name or a construct of a later stage

The elaborator reports a name in another scope and every construct of a
later stage the typing evaluator does not name where it stands, gives
`Value::Error`, and leaves the design incomplete (IEEE 1800-2017 §23.9: a
constant expression reads names of its own scope). The typing evaluator
reports the same names with other words, and reads `inside` and a streaming
concatenation, which elaboration reads through it since
[#526](https://github.com/2AMLogic/iapyx/issues/526).

A name of one segment that a constant expression rejects — a system task,
a name the scope does not know, a net or a variable, a function — is read
through the typing evaluator since
[#514](https://github.com/2AMLogic/iapyx/issues/514), in a parameter value, a
range bound, a generate condition, an override, a defparam, a probe and a
declaration bound; its words stand for it. A hierarchical name is an
error of the design at the name in both layers (IEEE 1800-2017 §6.20.2,
§11.2.1): the elaborator and the typing evaluator use the same path check
and diagnostic. The typing resolver classifies the first name in its lexical
scope ([`Resolver::is_hierarchical_receiver`](../iapyx/src/typing/scope.rs)).
A dotted callee is checked before function lookup. This also covers bit
queries, concatenations, string methods and constant-function arguments in
either arm of a conditional. The check for an untaken call distinguishes its
arguments from reads inside the function body
([#550](https://github.com/2AMLogic/iapyx/issues/550)). A flat scope,
which reads no hierarchy, still reports a gap. Two readings stay
elaboration's own: a type parameter read as a value, whose data
type the name read hands on, so that the parameter or the operator that
cannot take it reports it; and a name that is no value at all read on its
own, an instance or a block, which the elaborator reports as what it names.

| Probe | Elaboration | Typing | Reference | Clause | Layer at fault |
|---|---|---|---|---|---|
| `top.P`, `top.V[3]` | an error of the design at the name: "`top.P` is a hierarchical name: a constant expression reads none (IEEE 1800-2017 §6.20.2, §11.2.1)" | the same words since [#550](https://github.com/2AMLogic/iapyx/issues/550): the scope of the hierarchy reads the receiver through it; over a flat scope, not supported yet: "a name in another scope" | rejects | IEEE 1800-2017 §6.20.2, §23.9 | settled: both layers give the rule |
| `top.f(1)` | an error of the design at the name, the rule of the row above | the same words since [#550](https://github.com/2AMLogic/iapyx/issues/550) | rejects | IEEE 1800-2017 §6.20.2, §23.9 | settled |
| `u` alone, an instance | an error of the design at the name: "`u` does not name a parameter or a loop index variable in this scope" | "`u` is a variable: a constant expression may only read parameters, ..." | rejects | IEEE 1800-2017 §6.20.2 | the typing evaluator's words, in a concatenation and in an argument; an open difference |
| `$display`, an unknown name, `w`, `v`, `f` | read through the typing evaluator since [#514](https://github.com/2AMLogic/iapyx/issues/514): "`$display` is not a constant system function", "`missing` is not a name this scope knows", "`w` is a variable: a constant expression may only read parameters, ...", "`f` names a function: call it with parentheses" | the same words | rejects | IEEE 1800-2017 §6.20.2, §21, §23.9 | settled on the typing evaluator's words |
| `T` as a value | the name read hands the data type on, and the parameter reports "`T` is a type parameter and is not a value" | no value and no diagnostic at the top of an expression | rejects | IEEE 1800-2017 §6.20.3 | settled on elaboration's rule: a diagnostic is required |
| `P matches 8`, `'{1, 2}` | `Value::Error`: "not supported yet" | no value: "not supported yet", in other words | rejects | IEEE 1800-2017 §11.4.12, §10.9 | settled on the typing evaluator's words (#526) |
| `type(P)` as a value | `Value::Error`: "not supported yet" | no value: "a type, not a value" | rejects | IEEE 1800-2017 §6.23 | settled on the typing evaluator's words (#526) |

The rows of `inside`, of the streaming concatenation and of `$bits` of
`type(...)` left the table in [#526](https://github.com/2AMLogic/iapyx/issues/526):
elaboration reads each through the typing evaluator where a constant
stands, so the design is complete for them in a parameter initializer, a
range bound, a generate condition, a case selector, a loop limit and a
defparam value. The coverage row "Casts, `inside`, `matches`, patterns,
streaming concatenation, `new`, tagged unions, postfix and `dist`" of
[elaboration-coverage.md](elaboration-coverage.md) counts the process
expressions the lowering pass reports, and the test
`tests/elaboration.rs::every_construct_elaboration_does_not_read_is_reported_under_its_section`
keeps its statements.

The typing evaluator rejects named arguments to `$signed` and `$unsigned` (#520) and the bit-vector queries (#522). The parser rejects the measured scoped system name `$signed.with(1)` (#547).
The mathematical
functions and the conversions no longer take a named, an empty or a type
argument, or a longer callee: #524 made the typing evaluator report each
where it stands, as elaboration did, and #523 did the same for `$bits`,
`$clog2` and the array query functions.

### Risk 2: the state type of an untyped parameter

A parameter with no written type is read by `read` in `const_fn.rs`, which
gives the value and a boolean indicating its two-state type, and `param.rs`
keeps that boolean as the two-state flag of `ResolvedType::Inferred`, which
decides whether a select past the range of an untyped parameter reads `0` or
`x` (IEEE 1800-2017 §11.5.1, §6.11.2).
The typing evaluator carries the same reading as `OperandState` (`Typed`,
`Literal`, `Computed`) and `operand_two_state`.

Measured: on every one of the 1060 agreeing probes that also agree as a
parameter (three agree only on their own: the array `A`, `(A)` and the
empty concatenation `{}`) the parameter's state type agrees too; 320 of them are two-state, among them `B + B`, `B & X`,
`{B, B}`, `{B[9], B[9]}`, `$countones(V)`, `$clog2(P)`, `int'(V)`,
`$signed(B)` and `S[0]`. The 60 probes whose state differs all differ in
value or are rejected by one layer already: the elaborator reads a four-state
type where the typing evaluator casts a string to `bit`, `int` or
`longint` (`bit'("a")`, `int'(S)`), until
[#520](https://github.com/2AMLogic/iapyx/issues/520) made elaboration read the casts through the
typing layer's evaluator. No probe shows the risk on its own.
The `state` rows of the shared test hold the type a parameter takes from
an operator through the typing evaluator beside the typing layer's own.

### Every other difference

The rows of the casts and of `$signed` and `$unsigned` that stood here are
settled in [#520](https://github.com/2AMLogic/iapyx/issues/520): the typing layer now reads a size
written as a constant primary, including a concatenation or the name of a value, and refuses
a size that is unknown or real, a value of the string type as the operand
of a size cast, an unknown bit in a cast to `string`, and a named argument
or a scoped name for `$signed`; it reads a cast to a real by the known bits
of an integral value and by the bytes of a string; and elaboration reads the
whole family through the typing layer's evaluator, which reads a cast to an
integer type of a string literal, a `shortreal'`, a `realtime'` and `const'`. It
reports a `string'` of a real at the operand (IEEE 1800-2017 §6.16, §6.22.4, §6.24.1).

## Order of retirement

By the table, and by what each family needs first:

The selects of a named constant (#515) moved outside this order: nothing
depends on them, and their three differences were settled where each stood.
Elaboration reads a bit, a part, an indexed part select and an element
select through the typing evaluator over the elaboration scope, as it reads
every other construct. The tests that
hold it are
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`,
whose `selects` probes each also run inside a constant function, and
`tests/elaboration.rs::every_reader_of_a_constant_expression_reads_a_select_through_the_typing_layer`.

1. **Parentheses, min:typ:max, attribute instances and the entry points**
   (#526): moved. The typing evaluator reads a parenthesis as the expression
   it holds in the context around it and the typical expression of a
   `min:typ:max`, typing the other two (IEEE 1800-2017 §11.11), and skips an
   attribute instance that stands before an operand, a syntax error the
   parser reports.

The calls of constant functions ([#521](https://github.com/2AMLogic/iapyx/issues/521))
moved last: nothing differed, and nothing moved but the pass-through.
`read` in `iapyx/src/elab/plan/hierarchy/const_fn.rs` hands a call of a
constant function to the typing evaluator whole, as it hands a `min:typ:max`,
where it handed a bare call to a reader of its own that looked the function
up and ran it; a function declared inside a generate block, a name that is
no function and a name that names none are still rejected, by the evaluator.
The `constant functions` probes of
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
hold a bare call to one value in a parameter initializer and inside a
constant function.

The index of a string (#516) had no difference to settle: #472 had
already aligned the two evaluators with one shared function.

The operators ([#517](https://github.com/2AMLogic/iapyx/issues/517)) moved
too, out of this order: #524 had settled the integral-to-real conversion,
#553 the typing evaluator's NaN comparison and truth value, and #518 had
moved the conditional expression. Elaboration reads a unary and a binary
operator whole through the typing evaluator, so a real operand of `!` and
a string literal operand read as the standard gives them. Casts (#520) and size
queries (#523) also use the typing evaluator both at the top level and
inside operators. #526 moved `inside` and the streaming concatenation the
same way.

Moved since the measurement: the string methods ([#525](https://github.com/2AMLogic/iapyx/issues/525)).
Elaboration reads `len`, `getc`, `tolower`, `toupper`, `compare`,
`icompare` and `substr` of a string through the typing evaluator, so
their row has left the table;
`tests/elaboration.rs::string_methods_are_read_in_a_parameter_initializer_and_in_a_constant_function`
holds the values that row differed on. `$bits`, `$clog2` and the array
query functions ([#523](https://github.com/2AMLogic/iapyx/issues/523)) are
read the same way in every entry point, declaration lowering and the
`$display` probes included, and their two rows have left the table.

## Reproducing the measurement

- The agreeing probes: the command under "How it was measured", and
  `cargo test -p iapyx --test elaboration mathematical_functions_and_conversions_give_one_value_in_parameter_and_constant_function_use -j 2`
  for the family that has moved, which also holds each call neither layer
  reads to one verdict. The operator rows are `operator_rows` of the first
  test, and
  `cargo test -p iapyx --test elaboration size_queries_read_the_declared_type_in_each_place_a_constant_expression_stands -j 2`
  for `$bits`, `$clog2` and the array query functions.
- The full corpus: the probe lists of
  `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
  and of each follow-on issue, read as `parameter PROBE = <expr>;` in
  `module top;` with the declarations of `EVALUATOR_PROBE_DECLARATIONS`
  and of `EVALUATOR_PROBE_FUNCTIONS`. Those declarations reproduce the
  agreeing probes, but not every differing row: the rows written over
  `INF` (`!INF` and the others beside it) read a name the
  committed declarations do not declare. Run as committed, each is
  rejected for an undeclared name, which looks like "both reject". The
  declarations the measurement used for those names are not committed, so
  those rows are not reproducible from the repository, and the committed
  declarations are not the full list the measurement ran with. Since
  [#523](https://github.com/2AMLogic/iapyx/issues/523) the committed
  declarations hold `NAN` and a variable `v`, so `$size(v)`, `$size(v[0])` and `v`
  as a value read there as the measurement read them.
- A reference answer:

  ```sh
  iverilog -g2012 -s top -o sim top.sv && vvp sim
  verilator --binary --timing -Wno-fatal --top-module top -o sim top.sv && ./obj_dir/sim
  ```

Measured on 2026-12-19 at `37056ad`, with Verilator 5.054 and Icarus
Verilog 13.0 on `PATH`.
