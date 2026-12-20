# The two constant-expression evaluators

iapyx reads a constant expression (IEEE 1364-2005 §5.4, §12.2.2; IEEE
1800-2017 clause 11, §6.20.2) with two evaluators: the typing layer's
`Evaluator` (`iapyx/src/typing/evaluator.rs`, with `expr.rs`,
`operators.rs`, `constructs.rs` and `system.rs`), and the elaborator's own
reader, `iapyx/src/elab/plan/eval.rs`. [#481](https://github.com/2AMLogic/iapyx/issues/481)
retires the second one, one construct family at a time. This page is the
measurement that decides the order, taken for [#511](https://github.com/2AMLogic/iapyx/issues/511):
for every entry point of `eval.rs` and every construct family, whether the
two give the same value, and what stands in the way of each family. The
statuses of elaboration by language section stay in
[elaboration-coverage.md](elaboration-coverage.md); the rules of the typing
evaluator stay in [typing-coverage.md](typing-coverage.md).

## How it was measured

A probe is a module whose declarations are a fixed list of parameters,
functions, a net and a variable, followed by `parameter PROBE = <expr>;`.
The committed declarations (see "Reproducing the measurement") are a subset
of that list: they hold a net (`w`) and no variable.
The plan is built, then the default of `PROBE` is read in the scope `top`
four ways:

- the elaborator's evaluator, `eval::eval`, with a `Constants` over the
  finished plan, as `Plan::constant` reads a range bound;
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
evaluators reject carry the same message.

1381 probes in 19 families were read on 2026-12-19; a family leaves the
table, with its probes, once the typing evaluator reads it for elaboration,
including literals (#513), selects of named constants (#515), conditional
expressions (#518), the unary and binary operators (#517), and the
bit-vector queries and `$countbits` (#522).
Every probe that differs was then run as a parameter through Icarus Verilog 13.0
(`iverilog -g2012 -s top`, then `vvp`) and the pinned Verilator 5.054
(`verilator --binary --timing -Wno-fatal --top-module top`, from
`tools/oracle` first on `PATH`), each printing `%0d` (`%s` for a string result; `%b` is a format error on a string). Icarus
Verilog 13.0 rejects the probe declarations themselves for an unpacked
array parameter, so its answer is quoted only where the probe stands
alone. The table now counts 499 probes in the 7 remaining families.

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

| Entry point | Visibility | Reads | Callers | Consumer risk |
|---|---|---|---|---|
| `eval(cx, node)` | `pub`, re-exported as `iapyx::elab::eval::eval` | a constant expression on its own | range bounds, sizes and pattern keys (`plan/param.rs`); generate-case selectors and items, loop initializations, instance array indices, defparam values (`plan/hierarchy.rs`); `$display` probes and `Plan::constant` (`plan/probe.rs`); declaration bounds of the lowering pass (`elab/decl.rs`) | `Value::Error` and a report through `Constants::report_range` for a hierarchical name or a construct of a later stage |
| `eval_condition(cx, node)` | `pub(super)` | an `if` generate condition | `Builder::generate_truth` | a type parameter or an array as the condition is an error at it; an unknown condition reads false |
| `eval_with_width(cx, node, width)` | `pub(super)` | a typed parameter's value in its declared width; a leaf of an assignment pattern | `plan/param.rs` | the same `Value::Error` rule |
| `eval_with_state(cx, node)` | `pub(super)` | an untyped parameter's value, with the state of its type | `plan/param.rs`, into `ResolvedType::Inferred { two_state }` | the two-state tracking of [risk 2](#risk-2-the-state-type-of-an-untyped-parameter) |
| `real_of(value)` | `pub(super)` | the real a value reads as | a real parameter (`plan/param.rs`), a cast to `real` (`eval.rs`) and a real generate-case comparison (`plan/hierarchy.rs`) | none: an integral value is converted by the typing layer's conversion, as #524 settled it; a string reads as the unsigned constant of its bytes, as the typing layer's explicit real cast does |
| `unwrapped`, `implicit_range`, `Dimensions::of_type`, `Dimensions::of_value` | `pub`, `pub(crate)` or `pub(super)` | node and type helpers | `plan/param.rs`, `plan/hierarchy/const_fn.rs`, `elab/decl.rs` | none of their own |
| `Constant`, `Dimensions`, `Called`, `Conditional`, `ConditionalRead`, `OperatorRead`, `TypedExpression` (also exposed as `Concatenated`) and the `Constants` trait | `pub` | the interface the three scopes implement | `Context` (the hierarchy being built), `ScopeConstants` and `Probe` (a finished plan), `RangeConstants` (lowering, `elab/decl.rs`) | the diagnostic words; a name is read through `Constants::name` and an operator through `Constants::operated` by the typing evaluator |

## The table

Probes are counted per family: **agree**, **both reject**, **differ**
(which includes a probe only one layer reads). The verdict of a family is
**agree** when nothing differs, **differ** when something does; no family
is **untested**. The column "Only" counts the probes of "Differ" that one layer reads and
the other rejects: `t` for the typing evaluator alone and `e` for the
elaborator alone; the rest of "Differ" gives two values. Each family names its follow-on issue under #481; that
issue deletes the row once the family has moved.

| Family | Read by `eval.rs` with | Probes | Agree | Both reject | Differ | Only | Verdict | Follow-on |
|---|---|---|---|---|---|---|---|---|
| Casts: size, signing, integer type, named type, `real`, `string` | `cast`, `cast_size`, `cast_width`, `size_cast` | 155 | 110 | 22 | 23 | t 15, e 2 | differ (#520): most differences of the table | [#520](https://github.com/2AMLogic/iapyx/issues/520) |
| `$signed` and `$unsigned` | `sign_function`, `sign_value`, `string_literal` | 37 | 24 | 11 | 2 | t 2 | differ (#520): a named argument and a scoped system name | [#520](https://github.com/2AMLogic/iapyx/issues/520) |
| Calls of constant functions | `call`, through `const_fn.rs` | 50 | 39 | 11 | 0 |  | agree (#521): both layers run the typing evaluator | [#521](https://github.com/2AMLogic/iapyx/issues/521) |
| `$bits` and `$clog2` | `system_call`, `bits_of_type`, `cast_size` for the `$bits` operand | 102 | 77 | 18 | 7 | t 6 | differ (#523): an array, a string, a net or a variable as the operand; a range after an atom type; a named argument | [#523](https://github.com/2AMLogic/iapyx/issues/523) |
| Array query functions | `array_query`, `queried_dimensions`, `declared_dimensions`, `call_dimensions`, `cast_dimensions`, `string_leaf` | 118 | 96 | 13 | 9 | t 7 | differ (#523): a net or a variable as the argument; a string parameter; a range after an atom type; a named argument | [#523](https://github.com/2AMLogic/iapyx/issues/523) |
| Constructs of a later stage: `inside`, `matches`, patterns, streaming concatenation, `type(...)`, `new`, tagged unions, postfix operators | `unread_leaf`, `unread` | 13 | 1 | 4 | 8 | t 8 | differ (#526): `inside`, streaming and `type(...)` are read by the typing evaluator | [#526](https://github.com/2AMLogic/iapyx/issues/526) |
| Parentheses, min:typ:max and attribute instances | the `PAREN_EXPR` and `MIN_TYP_MAX` arms of `prepare_in` | 24 | 22 | 2 | 0 |  | agree (#526) | [#526](https://github.com/2AMLogic/iapyx/issues/526) |
| **7 families** | | **499** | **369** | **81** | **49** | t 38, e 2 | 2 families agree, 5 differ | |

These families have left the table after moving to the typing evaluator.
Their counts are excluded from the totals.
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
shape. The counts in the array-query row describe the original measurement.
The rest of that family is tracked in #523.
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
unsigned constant of its bytes (IEEE 1364-2005 §2.6.1, §4.8.2), settling
the `real'(S)` probe ahead of #520 and preserving the value inside an
operator. Range bounds read their operators through typing. A directly
written wide plain decimal bound may still use the design's full signed
64-bit index range, via `typing::literal::decimal_index`. All other literal
operators use the regular evaluator.
`tests/elaboration.rs::generate_loop_steps_read_their_compound_assignment_through_the_typing_layer`
holds each step of a loop generate construct, the same operation read over
two values.
[#515](https://github.com/2AMLogic/iapyx/issues/515) moved the selects of a
named constant, 97 probes, 66 agree, 25 both reject, 6 differ (t 5, e 1),
a bit of an array element, a real index and a second select.
[#524](https://github.com/2AMLogic/iapyx/issues/524) moved mathematical
functions and conversions. Of their 126 probes, 89 agreed, both evaluators
rejected 20, and 17 differed (t 5, e 5).
`tests/elaboration.rs::mathematical_functions_and_conversions_give_one_value_in_parameter_and_constant_function_use`
checks the family in a parameter initializer and in a constant function.
[#525](https://github.com/2AMLogic/iapyx/issues/525) moved the string
methods: 19 probes, 7 agree, 2 both reject and 10 differ (t 10).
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

[#522](https://github.com/2AMLogic/iapyx/issues/522) moved bit-vector queries
and `$countbits`: 70 probes, 58 agree, 11 both reject and 1 differs (t 1).

Of the remaining families’ 49 probes that still differ, 38 were read by the
typing evaluator alone, 2 by elaboration alone, and 9 gave two values.
The original measurement also found distinct values for `real'(S)`, now
in agreement as noted above.

The evidence of an agreeing row is the probe test named under "How it was
measured", which holds its probes through the public API, and the tests
each layer already pins against its reference:

| Family | Tests that already pin the value |
|---|---|
| Casts, `$signed` and `$unsigned` | `tests/elaboration.rs::size_casts_give_the_low_bits_of_the_operand_with_its_signedness`, `tests/elaboration.rs::a_size_cast_reads_its_operand_as_an_assignment_to_its_size`, `tests/elaboration.rs::sign_functions_keep_the_bits_and_set_the_signedness`, `tests/typing_sv.rs::casts_convert_to_the_cast_type`, `tests/typing_sv.rs::a_size_cast_keeps_the_signedness_of_its_operand_in_a_constant_function` |
| Constant functions | `tests/elaboration.rs::a_constant_function_runs_with_the_parameters_of_each_instance`, `tests/elaboration.rs::a_constant_function_runs_from_a_defparam_inside_a_block_and_on_an_array` |
| `$bits`, `$clog2` and the array query functions | `tests/elaboration.rs::array_queries_give_the_dimensions_of_a_constant`, `tests/elaboration.rs::array_queries_keep_declared_bounds_through_grouping_and_selects`, `tests/elaboration.rs::fixed_size_queries_use_the_declared_types_of_nets_and_variables`, `tests/typing_sv.rs::array_query_functions_read_the_dimensions`, `tests/typing_sv.rs::bits_of_a_net_or_a_variable_reads_the_declared_type`, `tests/typing_sv.rs::bits_of_a_string_value_count_its_characters` |
| What only the typing evaluator reads | `tests/typing_sv.rs::inside`, `tests/typing_sv.rs::streaming_concatenation` |

## What the probe did not read

These parts of `eval.rs` have no probe here. Each is **untested**.

| What | Why it matters | Nearest evidence |
|---|---|---|
| `eval_condition`, the `if` generate condition | the truth of an unknown or a real condition | `tests/elaboration.rs::a_generate_case_selects_by_a_real_selector`, `tests/elaboration.rs::a_generate_case_stops_evaluating_items_at_the_first_match`; the condition of a conditional expression is probed |
| A loop index as a name | the index is a four-state integer with no declared bounds | `tests/elaboration.rs::a_parameter_of_a_block_is_read_for_each_instance_and_each_iteration` |
| `eval_with_width`: a typed parameter in its declared range | the value is read at the width of its type before it is converted | `tests/elaboration.rs::type_array_and_string_parameters_are_read_into_the_design`, `elab::plan::tests::a_parameter_is_evaluated_with_the_width_and_sign_of_its_declaration`; the `context` rows of `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family` hold an operator in that width |
| A specparam read in a `$display` probe (`Probe`) | the one constant expression that reads a specparam's value | `tests/elaboration.rs::a_display_probe_reads_the_names_of_the_blocks_around_it` |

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
later stage where it stands, gives `Value::Error`, and leaves the design
incomplete (IEEE 1800-2017 §23.9: a constant expression reads names of its
own scope). The typing evaluator reports the same names with other words,
but reads four of the constructs.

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
| `P matches 8`, `'{1, 2}` | `Value::Error`: "not supported yet" | no value: "not supported yet", in other words | rejects | IEEE 1800-2017 §11.4.12, §10.9 | neither |
| `type(P)` as a value | `Value::Error`: "not supported yet" | no value: "a type, not a value" | rejects | IEEE 1800-2017 §6.23 | neither |
| `P inside {1, 2}`, `8 inside {1, [7:9]}`, `1'b1 inside {1'b1}` | `Value::Error`: "an `inside` expression" | 0, 1, 1 | prints 0, 1, 1 | IEEE 1800-2017 §11.4.13 | elaboration |
| `{>>{V}}`, `{<<4{V}}` | `Value::Error`: "a streaming concatenation" | `8'hA5`, `8'h5A` | prints 165, 90 | IEEE 1800-2017 §11.4.14 | elaboration |
| `$bits(type(P))` | `Value::Error`: "a `type(...)` expression" | 32 | prints 32 | IEEE 1800-2017 §6.23, §20.6 | elaboration |

A family that moves changes the design from incomplete to complete for
each construct of the last three rows. The coverage row "Casts, `inside`,
`matches`, patterns, streaming concatenation, `new`, tagged unions,
postfix and `dist`" of [elaboration-coverage.md](elaboration-coverage.md)
moves with it, and the test
`tests/elaboration.rs::every_construct_elaboration_does_not_read_is_reported_under_its_section`
loses those constructs.

A named argument to a system function (`$signed(.x(1))`,
`$clog2(.x(1))`, `$bits(.x(1))`, `$size(.x(A))`) is accepted without a
diagnostic, where elaboration and Verilator reject it (IEEE 1800-2017
Annex A.8.2).
The parser now rejects the measured scoped system name
`$signed.with(1)` (#547). The mathematical
functions and the conversions no longer take a named, an empty or a type
argument, or a longer callee: #524 made the typing evaluator report each
where it stands, as elaboration did.

### Risk 2: the state type of an untyped parameter

`eval_with_state` returns the value and a boolean indicating its two-state
type, and `param.rs` keeps that boolean as the two-state flag of
`ResolvedType::Inferred`, which decides whether a select past the range of
an untyped parameter reads `0` or `x` (IEEE 1800-2017 §11.5.1, §6.11.2).
The typing evaluator carries the same reading as `OperandState` (`Typed`,
`Literal`, `Computed`) and `operand_two_state`.

Measured: on every one of the 1060 agreeing probes that also agree as a
parameter (three agree only on their own: the array `A`, `(A)` and the
empty concatenation `{}`) the parameter's state type agrees too; 320 of them are two-state, among them `B + B`, `B & X`,
`{B, B}`, `{B[9], B[9]}`, `$countones(V)`, `$clog2(P)`, `int'(V)`,
`$signed(B)` and `S[0]`. The 60 probes whose state differs all differ in
value or are rejected by one layer already: the elaborator reads a four-state
type where the typing evaluator casts a string to `bit`, `int` or
`longint` (`bit'("a")`, `int'(S)`). No probe shows the risk on its own.
The `state` rows of the shared test hold the type a parameter takes from
an operator through the typing evaluator beside the typing layer's own.

### Every other difference

| Probe | Elaboration | Typing | Reference | Clause | Layer at fault |
|---|---|---|---|---|---|
| `(4)'(1)`, `(P)'(1)`, `(P+1)'(1)`, `(2+2)'(1)` | the cast: 4, 8, 9, 4 bits | the size alone: 4, 8, 9, 4 in 32 bits | as elaboration | IEEE 1800-2017 §6.24.1, Annex A.8.5: the size is a constant expression | typing |
| `(X)'(1)`, `(1.5)'(1)`, `(R)'(1)` | `Value::Error` at the size | `X`, 1.5, 2.5 | `(1.5)'(1)` and `(R)'(1)`: rejects ("Value too wide"); `(X)'(1)`: inconclusive, an internal error of Verilator 5.054 | IEEE 1800-2017 §6.24.1: a positive constant integer | typing |
| `V'(0)`, `P'(0)` | the cast: 165 and 8 bits | no value: "`V` is not a type" | as elaboration | IEEE 1800-2017 §6.24.1, Annex A.8.5 | typing |
| `bit'("a")`, `int'("a")`, `longint'("a")`, `unsigned'("a")`, `int'(S)`, `realtime'(P)`, `shortreal'(P)`, `const'(P)`, `string'(R)` | `Value::Error`: "this cast", "a string cast given a real" | the cast (`int'(S)` 6382179, `string'(R)` `"2.5"`) | as typing (`string'(R)` compiles) | IEEE 1800-2017 §6.24.1, §6.24.2, §6.16.3 | elaboration |
| `8'(S)`, `16'(S)`, `string'(X)` | `Value::Error` at the operand | the bytes of the string | inconclusive: an internal error of Verilator 5.054 for each | IEEE 1800-2017 §6.24.1: the operand of a size cast is an integral expression | typing |
| `$size(w)`, `$size(v)`, `$left(w)`, `$size(w [1:0])`, `$size(v[0])` | `Value::Error` at the name | 8, 5, 7, 2, 0 | as typing | IEEE 1800-2017 §20.7 | elaboration |
| `$bits(A)`, `$bits(S)` | `Value::Error`: "an expression whose type is not known yet" | 128, 24 | as typing | IEEE 1800-2017 §20.6 | elaboration |
| `$bits(int [3:0])`, `$size(int [1:0])` | `Value::Error`: "`int` takes no range" | 128, 2 | rejects | IEEE 1800-2017 Annex A.2.2.1 | typing |
| `$bits(T [1:0])` | `Value::Error` | 4 | 8 | IEEE 1800-2017 §6.20.3, Annex A.2.2.1 | both |
| `$size(S)`, `$left(S)` | 24, 23 | 1, 0 | 24, 24 | IEEE 1800-2017 §20.7 gives a string no dimension | neither pinned; decide with a differential test |

## Order of retirement

By the table, and by what each family needs first:

The selects of a named constant (#515) moved outside this order: nothing
depends on them, and their three differences were settled where each stood.
Elaboration reads a bit, a part, an indexed part select and an element
select through
[`Constants::selection`](../iapyx/src/elab/plan/eval.rs), which hands the
path to the typing evaluator over the elaboration scope. The tests that
hold it are
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`,
whose `selects` probes each also run inside a constant function, and
`tests/elaboration.rs::every_reader_of_a_constant_expression_reads_a_select_through_the_typing_layer`.

1. **Calls of constant functions** (#521): nothing differs, and nothing
   to move but the pass-through, once no other family calls it.
2. **Parentheses, min:typ:max, attribute instances and the entry points**
   (#526): last, with the constructs the typing evaluator reads and
   elaboration reports today.

The index of a string (#516) had no difference to settle: #472 had
already aligned the two evaluators with one shared function.

The operators ([#517](https://github.com/2AMLogic/iapyx/issues/517)) moved
too, out of this order: #524 had settled the integral-to-real conversion,
#553 the typing evaluator's NaN comparison and truth value, and #518 had
moved the conditional expression. Elaboration reads a unary and a binary
operator whole through the typing evaluator, so a real operand of `!` and
a string literal operand read as the standard gives them. A cast, a
`$bits`, an array query or a construct the typing evaluator reads, written
inside an operator, is read by that evaluator with it; at the top of a
constant expression it is still the elaborator's reading until its own
family moves.

Moved since the measurement: the string methods ([#525](https://github.com/2AMLogic/iapyx/issues/525)).
Elaboration reads `len`, `getc`, `tolower`, `toupper`, `compare`,
`icompare` and `substr` of a string through the typing evaluator, so
their row has left the table;
`tests/elaboration.rs::string_methods_are_read_in_a_parameter_initializer_and_in_a_constant_function`
holds the values that row differed on.

## Reproducing the measurement

- The agreeing probes: the command under "How it was measured", and
  `cargo test -p iapyx --test elaboration mathematical_functions_and_conversions_give_one_value_in_parameter_and_constant_function_use -j 2`
  for the family that has moved, which also holds each call neither layer
  reads to one verdict. The operator rows are `operator_rows` of the first
  test.
- The full corpus: the probe lists of
  `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
  and of each follow-on issue, read as `parameter PROBE = <expr>;` in
  `module top;` with the declarations of `EVALUATOR_PROBE_DECLARATIONS`
  and of `EVALUATOR_PROBE_FUNCTIONS`. Those declarations reproduce the
  agreeing probes, but not every differing row: the rows written over
  a variable `v` (`$size(v)`, `$size(v[0])` and `v` as a value) read a name
  the committed declarations do not declare. `NAN` and `INF` are declared
  in the committed probe declarations. Run as committed, the `v` rows
  are rejected for an undeclared name, which
  looks like "both reject". The declarations the
  measurement used for those names are not committed, so those rows
  are not reproducible from the repository, and the committed
  declarations are not the full list the measurement ran with.
- A reference answer:

  ```sh
  iverilog -g2012 -s top -o sim top.sv && vvp sim
  verilator --binary --timing -Wno-fatal --top-module top -o sim top.sv && ./obj_dir/sim
  ```

Measured on 2026-12-19 at `37056ad`, with Verilator 5.054 and Icarus
Verilog 13.0 on `PATH`.
