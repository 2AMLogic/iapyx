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

1381 probes in 19 families were read on 2026-12-19. Every probe that
differs was then run as a parameter through Icarus Verilog 13.0
(`iverilog -g2012 -s top`, then `vvp`) and the pinned Verilator 5.054
(`verilator --binary --timing -Wno-fatal --top-module top`, from
`tools/oracle` first on `PATH`), each printing `%0d` (`%s` for a string result; `%b` is a format error on a string). Icarus
Verilog 13.0 rejects the probe declarations themselves for an unpacked
array parameter, so its answer is quoted only where the probe stands
alone. The table now counts 1227 probes in the 16 remaining families.

The harness reaches the private resolver of the plan, so it is not
committed. What is committed holds every agreeing probe through the public
API, elaborated `localparam` against the typing layer's parameter of the
same declarations:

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
| `compound_assignment(cx, node, op, lhs, rhs)` | `pub(super)` | a loop generate step, `i += 1` | `plan/hierarchy.rs` | none |
| `real_of(value)` | `pub(super)` | the real a value reads as | a real generate-case comparison (`plan/hierarchy.rs`); a real parameter (`plan/param.rs`) | the integral-to-real conversion that [differs](#differences) |
| `unwrapped`, `implicit_range`, `Dimensions::of_type`, `Dimensions::of_value`, `State::of_two_state_type` | `pub`, `pub(crate)` or `pub(super)` | node and type helpers | `plan/param.rs`, `plan/hierarchy/const_fn.rs`, `elab/decl.rs` | none of their own |
| `Constant`, `Dimensions`, `Called`, `Concatenated` and the `Constants` trait | `pub` | the interface the three scopes implement | `Context` (the hierarchy being built), `ScopeConstants` and `Probe` (a finished plan), `RangeConstants` (lowering, `elab/decl.rs`) | the diagnostic words; a name is read through `Constants::name` by the typing evaluator |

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
| Number and string literals | `literal`, `based`, `read_string`, the unbased arm of `prepare_expr` | 42 | 36 | 1 | 5 | t 2 | differ (#513): an unsized decimal past 32 bits; a based number of 4097 bits; a time literal | [#513](https://github.com/2AMLogic/iapyx/issues/513) |
| Selects of a named constant: bit, part and indexed part selects, an element of an array parameter | `part_select`, `fixed_select`, `indexed_select`, `element_select`, `select_bits` | 97 | 66 | 25 | 6 | t 5, e 1 | differ (#515): a bit of an array element, a real index, a second select | [#515](https://github.com/2AMLogic/iapyx/issues/515) |
| The index of a string, `S[i]` | `string_index`, through `crate::typing::getc_index` | 37 | 32 | 5 | 0 |  | agree (#516); prior context #472 | [#516](https://github.com/2AMLogic/iapyx/issues/516) |
| Unary operators | `unary`, `unary_value` | 60 | 46 | 8 | 6 | t 6 | differ (#517): `!` of a real; a string literal as the operand | [#517](https://github.com/2AMLogic/iapyx/issues/517) |
| Binary operators over integral and real operands | `binary_expr`, `binary_operands`, `binary_value`, `integral_binary`, `compound_assignment` | 216 | 195 | 12 | 9 | t 1 | differ (#517): an unknown bit in a real operand, a NaN in a comparison, a string literal operand | [#517](https://github.com/2AMLogic/iapyx/issues/517) |
| The conditional expression | `conditional`, `conditional_branches`, `string_arm` | 80 | 65 | 8 | 7 | t 4, e 3 | differ (#518): string with integral branches, aggregate branches, a NaN condition, the untaken arm | [#518](https://github.com/2AMLogic/iapyx/issues/518) |
| Casts: size, signing, integer type, named type, `real`, `string` | `cast`, `cast_size`, `cast_width`, `size_cast` | 155 | 109 | 22 | 24 | t 15, e 2 | differ (#520): most differences of the table | [#520](https://github.com/2AMLogic/iapyx/issues/520) |
| `$signed` and `$unsigned` | `sign_function`, `sign_value`, `string_literal` | 37 | 24 | 11 | 2 | t 2 | differ (#520): a named argument and a scoped system name | [#520](https://github.com/2AMLogic/iapyx/issues/520) |
| Calls of constant functions | `call`, through `const_fn.rs` | 50 | 39 | 11 | 0 |  | agree (#521): both layers run the typing evaluator | [#521](https://github.com/2AMLogic/iapyx/issues/521) |
| Bit-vector queries and `$countbits` | `bit_query`, `count_bits`, `is_fixed_bit_stream` | 70 | 58 | 11 | 1 | t 1 | differ (#522): a named argument | [#522](https://github.com/2AMLogic/iapyx/issues/522) |
| `$bits` and `$clog2` | `system_call`, `bits_of_type`, `cast_size` for the `$bits` operand | 102 | 77 | 18 | 7 | t 6 | differ (#523): an array, a string, a net or a variable as the operand; a range after an atom type; a named argument | [#523](https://github.com/2AMLogic/iapyx/issues/523) |
| Array query functions | `array_query`, `queried_dimensions`, `declared_dimensions`, `call_dimensions`, `cast_dimensions`, `string_leaf` | 118 | 96 | 13 | 9 | t 7 | differ (#523): a net or a variable as the argument; a string parameter; a range after an atom type; a named argument | [#523](https://github.com/2AMLogic/iapyx/issues/523) |
| Mathematical functions | `math_function`, `arguments_of`, `argument_value` | 53 | 42 | 6 | 5 | t 1, e 1 | differ (#524): an unknown bit in a real argument; a string parameter; a named argument | [#524](https://github.com/2AMLogic/iapyx/issues/524) |
| Conversions: `$itor`, `$rtoi`, `$realtobits`, `$bitstoreal` | `conversion` | 73 | 47 | 14 | 12 | t 4, e 4 | differ (#524): the same three, and a real argument of `$itor` | [#524](https://github.com/2AMLogic/iapyx/issues/524) |
| Constructs of a later stage: `inside`, `matches`, patterns, streaming concatenation, `type(...)`, `new`, tagged unions, postfix operators | `unread_leaf`, `unread` | 13 | 1 | 4 | 8 | t 8 | differ (#526): `inside`, streaming and `type(...)` are read by the typing evaluator | [#526](https://github.com/2AMLogic/iapyx/issues/526) |
| Parentheses, min:typ:max and attribute instances | the `PAREN_EXPR` and `MIN_TYP_MAX` arms of `prepare_expr` | 24 | 22 | 2 | 0 |  | agree (#526) | [#526](https://github.com/2AMLogic/iapyx/issues/526) |
| **16 families** | | **1227** | **955** | **171** | **101** | t 62, e 11 | 3 families agree, 13 differ | |

Three families have left the table after moving to the typing evaluator.
Their counts are excluded from the totals.
The names, [#514](https://github.com/2AMLogic/iapyx/issues/514), were 23
probes: 14 agree and 9 both reject. A rejected name now takes the typing
layer's words, and a hierarchical name remains an error of the design
(IEEE 1800-2017 §6.20.2, §11.2.1).
[#519](https://github.com/2AMLogic/iapyx/issues/519) moved concatenation and
replication, with the select after them: 112 probes, 87 agree, 24 both
reject and 1 differs (t 1).
[#525](https://github.com/2AMLogic/iapyx/issues/525) moved the string
methods: 19 probes, 7 agree, 2 both reject and 10 differ (t 10).

Of the 101 probes that differ, 62 are read by the typing evaluator
alone, 11 by elaboration alone, and 28 give two values.

The evidence of an agreeing row is the probe test named under "How it was
measured", which holds its probes through the public API, and the tests
each layer already pins against its reference:

| Family | Tests that already pin the value |
|---|---|
| Literals | `tests/elaboration.rs::integer_literals_take_the_size_the_base_and_the_digits_give`, `tests/elaboration.rs::elaboration_and_typing_agree_on_integer_literal_bits`, `tests/elaboration.rs::real_string_and_time_literals_take_their_values`, `tests/elaboration.rs::a_string_parameter_keeps_each_byte_of_its_literal` |
| Selects | `tests/elaboration.rs::a_select_of_a_two_state_constant_past_its_range_reads_zero`, `tests/elaboration.rs::an_indexed_part_select_of_a_constant_is_read_from_its_base`, `tests/elaboration.rs::a_select_after_a_concatenation_or_a_replication_is_read` |
| The index of a string | `tests/elaboration.rs::elaboration_and_typing_agree_on_the_index_of_a_string`, `tests/elaboration.rs::elaboration_and_typing_agree_on_the_sign_of_a_byte_read_from_a_string`, `tests/typing_sv.rs::an_index_of_a_string_reads_the_byte_that_getc_returns` |
| Unary and binary operators, the conditional expression | `elab::plan::tests::an_unknown_bit_propagates_through_a_constant_expression`, `tests/typing_sv.rs::computed_and_cast_operands_of_a_concatenation_have_the_state_type_of_their_operands`, `tests/typing_sv.rs::implication_and_equivalence`, `tests/typing_sv.rs::signed_wide_values_convert_to_real_before_mixed_arithmetic`, `tests/typing_sv.rs::ambiguous_real_conditionals_keep_equal_values_and_zero_unequal_values` |
| Casts, `$signed` and `$unsigned` | `tests/elaboration.rs::size_casts_give_the_low_bits_of_the_operand_with_its_signedness`, `tests/elaboration.rs::a_size_cast_reads_its_operand_as_an_assignment_to_its_size`, `tests/elaboration.rs::sign_functions_keep_the_bits_and_set_the_signedness`, `tests/typing_sv.rs::casts_convert_to_the_cast_type`, `tests/typing_sv.rs::a_size_cast_keeps_the_signedness_of_its_operand_in_a_constant_function` |
| Constant functions | `tests/elaboration.rs::a_constant_function_runs_with_the_parameters_of_each_instance`, `tests/elaboration.rs::a_constant_function_runs_from_a_defparam_inside_a_block_and_on_an_array` |
| Bit-vector queries and `$countbits` | `tests/elaboration.rs::bit_vector_queries_preserve_their_result_width_and_inspect_all_bits`, `tests/elaboration.rs::countbits_counts_the_bits_its_control_bits_name`, `tests/typing_sv.rs::bit_query_functions`, `tests/typing_sv.rs::countbits_counts_the_bits_a_control_bit_names` |
| `$bits`, `$clog2` and the array query functions | `tests/elaboration.rs::array_queries_give_the_dimensions_of_a_constant`, `tests/elaboration.rs::array_queries_keep_declared_bounds_through_grouping_and_selects`, `tests/elaboration.rs::fixed_size_queries_use_the_declared_types_of_nets_and_variables`, `tests/typing_sv.rs::array_query_functions_read_the_dimensions`, `tests/typing_sv.rs::bits_of_a_net_or_a_variable_reads_the_declared_type`, `tests/typing_sv.rs::bits_of_a_string_value_count_its_characters` |
| What only the typing evaluator reads | `tests/typing_sv.rs::inside`, `tests/typing_sv.rs::streaming_concatenation` |
| Mathematical functions and conversions | `tests/elaboration.rs::mathematical_functions_give_a_real_of_their_arguments`, `tests/elaboration.rs::conversions_between_an_integer_and_a_real_are_read_in_a_constant_expression`, `tests/typing_sv.rs::clog2_reads_a_real_operand`, `tests/typing_sv.rs::a_real_in_a_width_up_to_128_bits_reads_as_the_references_print_it` |

## What the probe did not read

These parts of `eval.rs` have no probe here. Each is **untested**.

| What | Why it matters | Nearest evidence |
|---|---|---|
| `eval_condition`, the `if` generate condition | the truth of an unknown or a real condition | `tests/elaboration.rs::a_generate_case_selects_by_a_real_selector`, `tests/elaboration.rs::a_generate_case_stops_evaluating_items_at_the_first_match`; the condition of a conditional expression is probed |
| `compound_assignment`, the step of a loop generate | `i += 1` at each iteration | `tests/elaboration.rs::generated_instances_use_their_evaluated_parameters_and_parent_scope` |
| A loop index as a name | the index is a four-state integer with no declared bounds | `tests/elaboration.rs::a_parameter_of_a_block_is_read_for_each_instance_and_each_iteration` |
| `eval_with_width`: a typed parameter in its declared range | the value is read at the width of its type before it is converted | `tests/elaboration.rs::type_array_and_string_parameters_are_read_into_the_design`, `elab::plan::tests::a_parameter_is_evaluated_with_the_width_and_sign_of_its_declaration` |
| A specparam read in a `$display` probe (`Probe`) | the one constant expression that reads a specparam's value | `tests/elaboration.rs::a_display_probe_reads_the_names_of_the_blocks_around_it` |
| The declaration bounds of the lowering pass (`RangeConstants`, `elab/decl.rs`) | a fourth implementation of `Constants` | `tests/elaboration.rs::elaboration_and_typing_agree_on_integer_literal_bits` |

## Differences

Each row is a probe the two evaluators read differently. "Reference" is
what Verilator 5.054 printed for it, with Icarus Verilog 13.0 where the
probe stands alone. A reference marked "inconclusive" stopped on an internal error of Verilator 5.054, which says nothing of the language; one that rejects is a rejection by both; a
reference that prints a value sides with the layer that prints it.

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
§11.2.1): over a scope of the hierarchy the typing evaluator asks the
resolver whether a receiver is read through the hierarchy
([`Resolver::is_hierarchical_receiver`](../iapyx/src/typing/scope.rs)) and
reports the name where it stands, with the words the elaborator's own
reader gives, in an operand, in a concatenation, in a method of a string
and in an argument of a constant function, in a taken arm and in an untaken
one ([#550](https://github.com/2AMLogic/iapyx/issues/550)). A flat scope,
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

Three typings-side readings are silent, with no diagnostic: `NAN ? 1 : 2`
returns no value and reports nothing (elaboration and Verilator give 1);
a named argument to a system function (`$signed(.x(1))`, `$countones(.x(V))`,
`$clog2(.x(1))`, `$bits(.x(1))`, `$ln(.x(1.0))`, `$size(.x(A))`, `$itor(.x(1))`)
and a scoped system name (`$signed.with(1)`) are accepted, where
elaboration and Verilator reject them (IEEE 1800-2017 Annex A.8.2); and a
type parameter as the argument of `$itor`, `$rtoi` or `$realtobits`
returns a value of all `x` next to its report.

### Risk 2: the state type of an untyped parameter

`eval_with_state` returns a `State { of_type, operand, known }`, and
`param.rs` keeps `of_type` as the two-state flag of
`ResolvedType::Inferred`, which decides whether a select past the range of
an untyped parameter reads `0` or `x` (IEEE 1800-2017 §11.5.1, §6.11.2).
The typing evaluator carries the same reading as `OperandState` (`Typed`,
`Literal`, `Computed`) and `operand_two_state`.

Measured: on every one of the 1060 agreeing probes that also agree as a
parameter (three agree only on their own: the array `A`, `(A)` and the
empty concatenation `{}`) the parameter's state type agrees too; 320 of them are two-state, among them `B + B`, `B & X`,
`{B, B}`, `{B[9], B[9]}`, `$countones(V)`, `$clog2(P)`, `int'(V)`,
`$signed(B)` and `S[0]`. The 60 probes whose state differs all differ in
value or are rejected by one layer already: the elaborator reads a
two-state type for the rejected forms of a select, a string index or an
array as a condition (`B[9:12]`, `S[1:2]`, `!A`), and reads a four-state
type where the typing evaluator casts a string to `bit`, `int` or
`longint` (`bit'("a")`, `int'(S)`). No probe shows the risk on its own.

### Every other difference

| Probe | Elaboration | Typing | Reference | Clause | Layer at fault |
|---|---|---|---|---|---|
| `2147483648`, `4294967296`, `4294967296 + 1`, `9999999999999999999999999`, `$clog2(4294967296)`, `$ln(4294967296)` | 33, 34, 34 and 85 bits that keep the value; `$clog2` 32 | 32 bits that truncate it; `$clog2` 0 | Verilator: 32 bits, -2147483648; Icarus Verilog 13.0: 33 bits, 2147483648 | IEEE 1364-2005 §5.4.1, Table 5-22: an unsized constant is 32 bits | the references disagree; elaboration follows Icarus Verilog, typing follows the table. The two layers must name one reading ([typing-coverage.md](typing-coverage.md#a-literal-wider-than-32-bits), [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)) |
| `4097'd1` | `Value::Error`: "a based number wider than 4096 bits" | 4097 bits | 4097 bits | IEEE 1800-2017 §5.7.1 sets no limit | elaboration |
| `1ns` | `Value::Error`: "a time literal" | `real(1)` | 1000 in the precision of the module | IEEE 1800-2017 §5.8 | elaboration (typing keeps the value unscaled) |
| `A[1][5]`, `A[1][31]` | `Value::Error`: "a select of a value that is not an array" | the bit of the element | 0 | IEEE 1800-2017 §11.5.1, §7.4 | elaboration |
| `A[R]` | the element's default value | no value: "`real` is not an integer" | unreliable | IEEE 1800-2017 §11.5.1: an index is an integral expression | elaboration |
| `V[1][0]`, `V[P][0]` | `Value::Error`: "a multi-dimensional select of a constant" | a bit of the bit select | rejects | IEEE 1364-2005 §5.2.1, Annex A.8.4 | typing |
| `8'hx1 + 0.5`, `X + 0.0`, `$ln(8'hx1)`, `$ln(X)`, `$itor(8'hx1)`, `$itor(X)`, `$realtobits(X)`, `real'(8'hx1)`, `real'(X)` | the unknown bit reads 0: 1.5, 2.0, 0.0, 0.693, 1.0, 2.0 | NaN or all `x` | as elaboration | IEEE 1364-2005 §4.8.2 rounds the integral value to a real; an unknown bit has no real, and both references read 0 | typing |
| `!R`, `!NAN`, `!INF` | `Value::Error`: "this operator on a real operand" | 0, `x`, 0 | 0, 0 (Verilator holds no `x`) | IEEE 1364-2005 Table 5-22 lists a real operand of `!` | elaboration |
| `NAN == NAN`, `NAN != NAN`, `NAN < 1.0`, `NAN > 1.0` | 0, 1, 0, 0 | `x` | 0, 1, 0, 0 | IEEE 1800-2017 §11.4.4, §11.4.5 with the IEEE 754 order of reals | typing |
| `NAN ? 1 : 2` | 1 | no value, no report | 1 | IEEE 1800-2017 §11.4.11 | typing |
| `-"abc"`, `!"abc"`, `"a" + 1`, `"a" ? 1 : 2`, `"" ? 1 : 2` | `Value::Error`: "an incomplete binary expression", "an incomplete conditional expression" or "this operator on a string" | `0x9E9D9D` in 24 bits, 0, 98, 1, 2 | as typing | IEEE 1800-2017 §5.9: a string literal is the packed constant of its characters | elaboration |
| `!S` | `Value::Error`: "this operator on a string" | 0 | compiles, with a width warning | IEEE 1800-2017 §11.4.9, Table 11-21 | elaboration |
| `P ? S : 66`, `P ? 66 : S` | the string of both arms | no value: "the branches of `?:` are `string` and ..." | compiles; printed with `%s` (the `%b` of the first probe run is a format error on a string, not a verdict), `abc` and `B`: the taken arm, the integral arm read as a byte | IEEE 1800-2017 §11.4.11 does not say what the result type of a `string` arm beside an integral one is, and §6.16.3 names the assignment conversion only | neither is settled by the clause: elaboration and Verilator agree, typing alone rejects; decide with a differential test before moving the family |
| `P ? A : A` | `Value::Error`: "an array or a type parameter as a branch" | the array | rejects | IEEE 1800-2017 §11.4.11 leaves aggregates open | neither pinned; record the reference first |
| `P ? 1 : w` | `Value::Error` at `w` in the untaken arm | 1 | 1 | IEEE 1800-2017 §11.4.11 evaluates the selected branch | elaboration |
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
| `$ln(S)`, `$itor(S)`, `$rtoi(S)`, `$realtobits(S)`, `$bitstoreal(S)` | the bytes of the string as a number | no value | inconclusive: an internal error of Verilator 5.054 for each | IEEE 1800-2017 §20.4, §20.8 | elaboration |
| `real'(S)` | 6382179.0 | NaN, and no report | compiles, printing 6382179 | IEEE 1364-2005 §2.6.1, §4.8.2: a string reads as the unsigned constant it stands for | typing |
| `$itor(R)` | 3, the integer Icarus Verilog rounds to | 2.5 | inconclusive: an internal error of Verilator 5.054 | IEEE 1364-2005 §17.4 takes an integer | both: each should report it |

## Order of retirement

By the table, and by what each family needs first:

1. **The index of a string** (#516): nothing differs. #472 synced it with
   one shared function; the family has no difference to settle.
2. **Calls of constant functions** (#521): nothing differs, and nothing
   to move but the pass-through, once no other family calls it.
3. **Names** (#514): the values agree; only the words of a rejected name
   differ, and they have to keep the design incomplete.
4. **Operators** (#517): the typing evaluator's integral-to-real
   conversion, its NaN comparison and its condition fix four other
   families (mathematical functions and conversions, casts, the
   conditional expression).
5. **The literal decision** (#513): the unsized decimal past 32 bits
   moves `$clog2` and `$ln` with it.
6. **Parentheses, min:typ:max, attribute instances and the entry points**
   (#526): last, with the constructs the typing evaluator reads and
   elaboration reports today.

Moved since the measurement: the string methods ([#525](https://github.com/2AMLogic/iapyx/issues/525)).
Elaboration reads `len`, `getc`, `tolower`, `toupper`, `compare`,
`icompare` and `substr` of a string through the typing evaluator, so
their row has left the table;
`tests/elaboration.rs::string_methods_are_read_in_a_parameter_initializer_and_in_a_constant_function`
holds the values that row differed on.

## Reproducing the measurement

- The agreeing probes: the command under "How it was measured".
- The full corpus: the probe lists of
  `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
  and of each follow-on issue, read as `parameter PROBE = <expr>;` in
  `module top;` with the declarations of `EVALUATOR_PROBE_DECLARATIONS`
  and of `EVALUATOR_PROBE_FUNCTIONS`. Those declarations reproduce the
  agreeing probes, but not every differing row: the rows written over
  `NAN`, `INF` and a variable `v` (`!NAN`, `!INF`, `NAN == NAN`,
  `NAN != NAN`, `NAN < 1.0`, `NAN > 1.0`, `NAN ? 1 : 2`, `$size(v)`,
  `$size(v[0])` and `v` as a value) read names the committed
  declarations do not declare. Run as committed, each is rejected for an
  undeclared name, which looks like "both reject". The declarations the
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
