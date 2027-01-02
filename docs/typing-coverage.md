# Typing and constant evaluation coverage

Which rules of expression typing and constant evaluation the elaboration
stage reads, section by section of IEEE 1364-2005 and of IEEE 1800-2017,
and how each status is known. This is the first part of elaboration
([`architecture.md`](architecture.md)); what it means for a design, its
hierarchy, its parameters under override and its names across scopes is
the work that follows. Clause numbers follow the two standards as the
repository's code cites them.

## What a status means

| Status | Meaning |
|---|---|
| done | Every rule of the row is followed, with a test per rule and, where a reference reads the construct, a differential check against the pinned pair. |
| partial | The rules the row names are followed; the `What is not done` of its block names the constructs of the same section that are not read yet. |
| not started | Nothing of the row is read; each construct it names is reported as unsupported, where the construct is written. |

A status is a claim about typing an expression and evaluating a constant
one. It says nothing about a name the scope tree has to find: names come
to this crate through a [`Resolver`](../iapyx/src/typing/scope.rs), which a
flat table answers today and the scope tree of a design will answer when
name resolution is built. A row that names another scope says so.

[`tests/typing_coverage.rs`](../iapyx/tests/typing_coverage.rs) fails when
a status is not one of the three, a row that is done names something not
done or any other status nothing, a row that reads something names no
function of the crate and no test that shows it, the totals below
disagree with the table, or a construct a row lists as not read is not
reported as unsupported where it is written, or, where the parser does
not read it yet, as a syntax error there.

## The table

The table is the index. What a row says beyond it is in its block under the
table, under a heading that names the row: `Rules`, `What is not done`,
`Implemented by` and `Tests`, a statement or a name a line.

| Standard | Section | Status |
|---|---|---|
| 1364-2005 | §2.5 | done |
| 1364-2005 | §2.5.3 | done |
| 1364-2005 | §2.6 | done |
| 1364-2005 | §3.2 to §3.10 | done |
| 1364-2005 | §3.10 | done |
| 1364-2005 | §3.11 | done |
| 1364-2005 | §3.12 | partial |
| 1364-2005 | §5.1.1 | done |
| 1364-2005 | §5.1.3, §5.1.4 | done |
| 1364-2005 | §5.1.5 | done |
| 1364-2005 | §5.1.6, §5.1.7 | done |
| 1364-2005 | §5.1.8 | done |
| 1364-2005 | §5.1.9 | done |
| 1364-2005 | §5.1.10, §5.1.11 | done |
| 1364-2005 | §5.2.1 | done |
| 1364-2005 | §5.4.1 | done |
| 1364-2005 | §5.4.2, §5.5.1 | done |
| 1364-2005 | §5.5.2 | done |
| 1364-2005 | §7.12 | done |
| 1364-2005 | §10.3.5 | done |
| 1364-2005 | §17.11, §4.8.2 | done |
| 1364-2005 | §17.4 | done |
| 1364-2005, 1800-2017 | §4; §6.20.2, §11.2.1 | done |
| 1800-2017 | §5.7.1 | done |
| 1800-2017 | §5.8 | done |
| 1800-2017 | §6.3 | done |
| 1800-2017 | §6.3.3 | done |
| 1800-2017 | §6.16 | done |
| 1800-2017 | §6.18 | done |
| 1800-2017 | §6.19 | done |
| 1364-2005, 1800-2017 | §12.2.1, §3.11; §A.1.3.1, §6.20.2, §6.20.3 | done |
| 1364-2005, 1800-2017 | §12.3.3, §23.2.2.2–4 | done |
| 1800-2017 | §6.20.2 | done |
| 1800-2017 | §6.24 | done |
| 1800-2017 | §7.2 | done |
| 1800-2017 | §7.3 | done |
| 1800-2017 | §7.4 | done |
| 1800-2017 | §6.7 | done |
| 1800-2017 | §7.5, §7.8, §7.10 | done |
| 1800-2017 | §7.5, §7.8, §7.10 | partial |
| 1800-2017 | §7.8, §7.9 | done |
| 1800-2017 | §7.12.3, §7.12.4 | done |
| 1800-2017 | §10.9 | partial |
| 1800-2017 | §10.10, §7.10.4 | done |
| 1800-2017 | §20.7 | done |
| 1800-2017 | §21.3.3 | done |
| 1800-2017 | §11.5.1 | done |
| 1800-2017 | §11.6.1 | done |
| 1800-2017 | §11.4.6 | done |
| 1800-2017 | §11.4.7 | done |
| 1800-2017 | §11.4.11 | done |
| 1800-2017 | §11.4.13 | done |
| 1800-2017 | §11.4.14 | partial |
| 1800-2017 | Annex A.8.1, A.8.4; §11.4.12, §11.5.1 | done |
| 1800-2017 | §5.6.3, §20.6.1, §20.6.2, §20.9 | done |
| 1800-2017 | §13.4 | done |
| 1800-2017 | §6.23 | done |
| 1800-2017 | §8, §25 | not started |
| 1800-2017 | §18 | not started |
| 1364-2005, 1800-2017 | §4.3, §26 | not started |

### 1364-2005 §2.5

**Rules**

- Sized and unsized literals: decimal, the four bases, `x` and `z` digits, padding and truncation

**Implemented by**

- `based`
- `decimal`

**Tests**

- `tests/typing.rs::decimal_literals_are_32_bits_and_signed`
- `tests/typing.rs::unsized_based_literals_are_unsigned_and_at_least_32_bits`
- `tests/typing.rs::sized_based_literals_pad_and_truncate`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1364-2005 §2.5.3

**Rules**

- Real literals

**Implemented by**

- `real`

**Tests**

- `tests/typing.rs::real_literals`

### 1364-2005 §2.6

**Rules**

- A string literal is an unsigned constant of eight bits a character, its escape sequences read by the one reader of them in iapyx-syntax, and a literal of zero characters is the one NUL character

**Implemented by**

- `string_literal`

**Tests**

- `tests/typing.rs::string_literals_are_eight_bits_a_character`
- `tests/typing.rs::an_empty_string_literal_is_one_nul_character`
- `tests/typing_sv.rs::string_escapes_contribute_one_byte_each`
- `tests/elaboration.rs::number_string_and_unbased_literals_give_one_value_in_each_place_a_constant_expression_is_read`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1364-2005 §3.2 to §3.10

**Rules**

- Nets, registers, `integer`, `time`, `real` and `realtime` read from their declarations, with a range and a signing

**Implemented by**

- `type_in`
- `bit_width`

**Tests**

- `tests/typing.rs::the_helpers_report_what_an_expression_is`
- `tests/typing.rs::a_net_keeps_its_range_and_signing`
- `tests/typing_sv.rs::integer_atom_types_have_their_widths_and_signs`
- `tests/typing_sv.rs::a_net_keeps_the_data_type_of_its_declaration`
- `tests/typing_sv.rs::a_packed_range_wider_than_the_widest_value_is_reported_not_allocated`

### 1364-2005 §3.10

**Rules**

- Arrays: the element type and the dimensions of a declared array, of a variable as of a parameter;
- a constant of a fixed-size array, read by index inside the declared range and outside it

**Implemented by**

- `element_count`
- `with_dimensions`
- `selection`

**Tests**

- `tests/typing.rs::a_memory_keeps_its_element_type_and_unpacked_range`
- `tests/typing.rs::a_memory_declaration_rejects_indexed_part_selects`
- `tests/typing_sv.rs::unpacked_arrays_keep_their_element_and_dimensions`
- `tests/typing_sv.rs::positional_assignment_patterns_of_array_constants`
- `tests/typing_sv.rs::an_index_outside_an_array_constant_reads_the_default_value`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1364-2005 §3.11

**Rules**

- Parameters: typed, untyped, with a range, `signed` with no type;
- the type is the value's.
- An untyped parameter takes the type of its value, so a two-state one, a `bit` vector, `int` or another integer atom type, only when the value holds no unknown bit;
- a value with an unknown bit gives it the four-state type of the same bits

**Implemented by**

- `parameter`
- `signing_only`
- `with_sign`

**Tests**

- `tests/typing.rs::signed_parameters_and_specparams`
- `tests/typing.rs::the_helpers_report_what_an_expression_is`
- `tests/typing_sv.rs::an_untyped_parameter_takes_a_two_state_type_only_from_a_known_value`

### 1364-2005 §3.12

**Rules**

- Specparams use their declared range or take the type of their initializer

**What is not done**

- `PATHPULSE$`

**Implemented by**

- `specparam_with_type`

**Tests**

- `tests/typing.rs::signed_parameters_and_specparams`
- `tests/typing_sv.rs::a_packed_range_wider_than_the_widest_value_is_reported_not_allocated`

### 1364-2005 §5.1.1

**Rules**

- `+ - * / %`, unary `-`, the power `**`, division by zero and the sign of the remainder

**Implemented by**

- `arithmetic`
- `sized_by_left`

**Tests**

- `tests/typing.rs::arithmetic_and_bitwise_operators_are_as_wide_as_their_widest_operand`
- `tests/typing.rs::division_by_zero_is_x_and_signed_division_rounds_toward_zero`
- `tests/typing.rs::a_power_is_as_wide_as_its_base`
- `tests/typing_differential.rs::constant_expressions_match_icarus_verilog`

### 1364-2005 §5.1.3, §5.1.4

**Rules**

- Relational and equality operators, `===` and `!==`, with unknown bits

**Implemented by**

- `comparison`

**Tests**

- `tests/typing.rs::comparisons_are_one_bit_outside_the_context`

### 1364-2005 §5.1.5

**Rules**

- Logical operators over the truth of their operands.
- `!` reads the truth of a real, 0 for a NaN and an infinity and 1 for a zero real, and of a string (IEEE 1800-2017 §11.4.7, §11.4.9, Table 11-21);
- a string literal is the packed constant of its characters (§5.9), an integral operand of `-` and `~`

**Implemented by**

- `logical`
- `logical_not`
- `sign_operator`

**Tests**

- `tests/typing.rs::logical_operators_are_one_bit`
- `tests/typing_sv.rs::logical_negation_reads_reals_and_strings_and_a_string_literal_is_a_packed_constant`

### 1364-2005 §5.1.6, §5.1.7

**Rules**

- Bitwise and reduction operators

**Implemented by**

- `arithmetic`
- `reduction`

**Tests**

- `tests/typing.rs::arithmetic_and_bitwise_operators_are_as_wide_as_their_widest_operand`
- `tests/typing.rs::reductions_are_one_bit`
- `tests/typing.rs::unknown_bits_propagate`

### 1364-2005 §5.1.8

**Rules**

- Shift operators, `>>>` by the signedness of the whole expression

**Implemented by**

- `sized_by_left`

**Tests**

- `tests/typing.rs::a_shift_is_as_wide_as_its_left_operand`
- `tests/typing.rs::a_target_signedness_does_not_change_the_expression`

### 1364-2005 §5.1.9

**Rules**

- The conditional operator: the wider branch, an unknown condition.
- The type is the same whether or not a value is read: of a two-state element when the condition and each branch give a two-state type to the operator they stand in (IEEE 1800-2017 §11.4.11, §11.3.4)

**Implemented by**

- `conditional`

**Tests**

- `tests/typing.rs::a_conditional_is_as_wide_as_its_wider_branch`
- `tests/typing.rs::an_unknown_condition_merges_the_branches`
- `tests/typing_sv.rs::a_conditional_gives_one_type_with_and_without_a_value`

### 1364-2005 §5.1.10, §5.1.11

**Rules**

- Concatenation and replication.
- A replication with a count of zero has no bits: within a concatenation that has an operand of a positive size it is ignored, giving the vector neither a width nor a state type, and alone, alone in its braces, beside operands that are all ignored or as the list a replication repeats it is an error (IEEE 1800-2017 §11.4.12.1);
- a select of one is refused

**Implemented by**

- `concat`
- `replication`

**Tests**

- `tests/typing.rs::a_concatenation_sums_its_operands`
- `tests/typing.rs::a_replication_multiplies_its_concatenation`
- `tests/typing_sv.rs::a_replication_with_a_count_of_zero_is_ignored_beside_an_operand_of_a_positive_size`

### 1364-2005 §5.2.1

**Rules**

- Bit selects, part selects and indexed part selects of a constant

**Implemented by**

- `selection`

**Tests**

- `tests/typing.rs::bit_selects_and_part_selects_of_a_constant`
- `tests/typing_sv.rs::two_state_selects_read_zero_outside_the_declared_range`
- `tests/typing_sv.rs::two_state_atom_types_and_packed_arrays_read_zero_outside_the_declared_range`
- `tests/typing_sv.rs::a_bit_select_leaves_one_bit_which_no_select_reads_again`
- `tests/typing_sv.rs::a_select_is_read_up_to_the_widest_value`

### 1364-2005 §5.4.1

**Rules**

- Expression bit lengths (Table 5-22): the context-determined and self-determined operands, the width of each operator

**Implemented by**

- `type_of`
- `eval`

**Tests**

- `tests/typing.rs::arithmetic_takes_the_widest_operand_and_the_assignment_truncates`
- `tests/typing.rs::a_wider_target_widens_the_expression_before_it_is_evaluated`
- `tests/typing.rs::a_shift_amount_is_self_determined_and_its_left_operand_takes_the_context`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1364-2005 §5.4.2, §5.5.1

**Rules**

- Signedness: signed when every context-determined operand is;
- the signedness of the whole expression reaches every operand;
- the assignment conversion

**Implemented by**

- `signs_together`
- `convert_to`

**Tests**

- `tests/typing.rs::an_expression_is_signed_only_when_every_context_determined_operand_is_signed`
- `tests/typing.rs::a_target_signedness_does_not_change_the_expression`
- `tests/typing.rs::a_signed_operand_of_an_unsigned_expression_is_zero_extended`
- `tests/typing_sv.rs::a_real_that_initializes_a_wide_value_is_written_as_a_cast_writes_it`
- `tests/typing_sv.rs::a_real_in_a_width_up_to_128_bits_reads_as_the_references_print_it`

### 1364-2005 §5.5.2

**Rules**

- `$signed` and `$unsigned`, called by a bare system identifier, with one argument given by position and no `with` clause (IEEE 1800-2017 Annex A.8.2);
- Each returns a one-dimensional packed vector with the width, bits and state type of its operand and the requested signedness (IEEE 1800-2017 §11.7). The result is one-dimensional whatever the operand declares, `[0:0]` for one bit, and the references disagree: for `logic [3:6]`, `$dimensions` and `$size` of `$signed(V)` are 1 and 4 here and in Verilator 5.054 and 0 and 4 in Icarus Verilog 13.0; for `bit`, they are 1 and 1 here, 0 and 1 in Icarus Verilog and 0 and 0 in Verilator. This crate follows §11.7.
- a type parameter used as the argument is a type, not a value

**Implemented by**

- `sign_function`
- `BitQuery::validate_bare`

**Tests**

- `tests/typing.rs::signed_and_unsigned_keep_the_bits_and_change_the_sign`
- `tests/typing_sv.rs::the_signedness_functions_take_no_named_argument_no_scoped_name_and_no_with_clause`
- `tests/typing_sv.rs::signing_functions_give_a_flat_vector_of_the_operands_bits`
- `tests/typing_sv.rs::signing_functions_hide_the_operands_packed_struct_fields_in_both_apis`
- `tests/typing_differential.rs::signing_function_result_shapes_are_pinned_against_both_references`

### 1364-2005 §7.12

**Rules**

- `min:typ:max`, the typical value

**Implemented by**

- `min_typ_max`

**Tests**

- `tests/typing.rs::min_typ_max_gives_the_typical_value`

### 1364-2005 §10.3.5

**Rules**

- Constant functions: arguments, local variables, assignments, a whole array, an element of a fixed-size array at the index the declared range names, with a select inside the element, by a compound assignment or `++`, `if`, `case`, the loops, the function's name, calls of other constant functions, an element of an array read, and what such a function may not contain;
- a concatenation on the left-hand side of an assignment (§9.2; Annex A.8.5): its operands, each a variable of the function, the function's name, a bit select or a part select of one, or a concatenation of these, are one unsigned vector as wide as the sum of their widths, the right-hand side is read in that width, extended by its own sign or truncated, as that of any assignment is (§5.4.1, §5.5.1), the first operand takes the most significant bits and the last the least, and a clause of a `for` assigns one as a statement does;
- the operands of such a concatenation are resolved before the right-hand side is read and written in source order after it, so the right-hand side reads what the operands held, and where two operands name the same bits the one written later holds them, which the standard leaves open and the references give two values for;
- an operand that names no variable, a literal, a parenthesized name, an operator, a call or a replication, is an error at the operand wherever the statement stands, as a name the function may not assign is, and an operand of a type that is not integral is an error where the statement runs and where its function is typed without being run;
- an index of a path in a statement the call does not run is checked for the names in it, and needs a constant value where the statement runs;
- the name of a supported constant system function written in another case is reported in an index whether or not the statement runs, and a runtime system function in one is accepted where the statement does not run;
- each branch of an `if` is a statement or a null statement (§9.4, Annex A.6.6; IEEE 1800-2017 §12.4), and a lone `;` holds the position of its branch: in `if (c) ; else s` nothing runs where `c` holds and `s` runs where it does not, `s` is checked and not run in the call that skips it, a null `else` branch is not a branch left out, and an `else` after a null branch belongs to the nearest `if`; Icarus Verilog 13.0 and Verilator 5.054 print the same values;
- an index outside the declared range, or one with an `x` or a `z`, gives no element a value;
- the rules of the body that need neither a type nor a scope, decided once for this reader and for elaboration: a `break` and a `continue` outside a loop and a `return` without a value are errors where they stand, in a statement that does not run and in a call that is not made;
- a label before a statement names a block around it, and a `disable` of the name ends the statement, whatever its kind (IEEE 1800-2017 §9.3.5, §9.6.2);
- the header of a `for` holds several declarations, each with a data type of its own, one named by a typedef as one that is a keyword (IEEE 1800-2017 §12.7.1, Annex A.6.8): every variable takes the type of its own declaration, a name alone after a comma the type before it, and the initializers run once, in the order written, a later one reading an earlier variable;
- the name of a block is declared in the scope the block stands in, for the whole of that scope, before the block as after it (IEEE 1800-2017 §3.13 f), §23.9): a read of the name as a value is an error at the read wherever the statement stands, and so is a call through it; a `begin ... end` without a name opens one only where it declares something (§9.3.4), and a `for` only where its header declares its variable, as elaboration reads them; the names come from the one collection elaboration declares them from, a name the scope declares beside a block is reported once at the label of the block, the name of a type in a data declaration is still the type where a block of the scope is named the same, a `disable` of a block that does not enclose the statement is refused, and the header of the function reads the names as the body does: the default of an argument, the range of an argument the header writes or the body declares and the range of the type the function returns are errors at the name of a block of the body, and still name a type

**Implemented by**

- `call_function`
- `assign_concat`
- `concat_target_operands`

**Tests**

- `tests/typing.rs::a_constant_function_runs_its_body_on_constant_arguments`
- `tests/typing.rs::a_constant_function_local_keeps_its_unpacked_range`
- `tests/typing.rs::a_constant_function_reports_what_it_may_not_contain`
- `tests/typing_sv.rs::a_constant_function_reports_a_jump_outside_a_loop_and_a_return_without_a_value`
- `tests/typing.rs::constant_functions_call_one_another_to_a_bounded_depth`
- `tests/typing.rs::a_constant_function_that_does_not_end_is_reported`
- `tests/typing_sv.rs::a_constant_function_reads_an_element_of_an_array`
- `tests/typing_sv.rs::a_constant_function_assigns_an_element_of_an_array`
- `tests/typing_differential.rs::array_element_assignments_match_both_references`
- `tests/typing.rs::a_constant_function_assigns_a_concatenation`
- `tests/typing.rs::a_concatenation_target_writes_its_operands_in_source_order`
- `tests/typing.rs::a_concatenation_target_reports_what_it_may_not_name`
- `tests/elaboration.rs::a_constant_function_that_assigns_a_concatenation_gives_elaboration_its_value`
- `tests/typing_differential.rs::concatenation_targets_match_both_references`
- `tests/typing_differential.rs::overlapping_concatenation_targets_differ_between_the_references`
- `tests/typing_differential.rs::the_references_part_from_the_grammar_of_a_concatenation_target`
- `tests/typing_sv.rs::an_index_in_an_untaken_branch_is_checked_for_names_alone`
- `tests/typing_sv.rs::an_unknown_name_in_an_index_is_reported_whatever_ends_the_path`
- `tests/typing_sv.rs::an_index_of_a_statement_a_constant_call_runs_needs_a_constant_value`
- `tests/typing_sv.rs::a_misspelt_system_function_in_an_index_is_reported_whether_or_not_the_statement_runs`
- `tests/typing_sv.rs::a_runtime_system_function_in_an_index_of_an_untaken_statement_is_accepted`
- `tests/elaboration.rs::a_null_first_branch_of_an_if_leaves_the_else_branch_of_a_constant_function`
- `tests/elaboration.rs::a_written_null_branch_of_an_if_is_told_from_an_absent_else_in_a_constant_function`
- `tests/elaboration.rs::the_branch_beside_a_null_branch_is_checked_where_a_constant_call_skips_it`
- `tests/typing_sv.rs::a_runtime_system_function_beside_a_null_branch_is_excused_where_the_condition_leaves_it`
- `tests/elaboration_differential/null_branches_of_an_if.rs::a_null_branch_of_an_if_in_a_constant_function_is_read_as_the_references_read_it`
- `tests/typing_sv.rs::a_constant_function_reports_a_name_declared_twice_in_one_scope`
- `tests/typing_sv.rs::a_disable_in_a_constant_function_ends_the_statement_its_label_names`
- `tests/typing_sv.rs::a_label_in_a_constant_function_declares_its_name_in_the_scope_it_stands_in`
- `tests/typing_sv.rs::a_block_name_is_declared_for_the_whole_of_its_scope_in_a_constant_function`
- `tests/typing.rs::a_block_name_is_declared_for_the_whole_of_its_scope_in_a_constant_function`
- `tests/typing_sv.rs::a_header_of_a_constant_function_reads_the_name_of_a_block_of_its_body_as_the_body_does`
- `tests/typing_differential.rs::a_disable_of_a_labelled_statement_matches_verilator_at_runtime`
- `tests/typing_differential.rs::for_headers_that_declare_several_types_match_verilator_at_runtime`

### 1364-2005 §17.11, §4.8.2

**Rules**

- The mathematical functions and `$clog2`, of an integral argument or of a real one rounded to an integer first;
- a mathematical function takes positional arguments, a bare identifier and a number, and a string, a type, a named or an empty argument is an error where it stands

**Implemented by**

- `number_function`
- `number_function_arguments`
- `check_argument_count`
- `math_value`
- `clog2`
- `clog2_of_real`

**Tests**

- `tests/typing.rs::mathematical_functions`
- `tests/typing.rs::clog2`
- `tests/typing_sv.rs::clog2_reads_a_real_operand`
- `tests/typing_sv.rs::mathematical_functions_and_conversions_read_an_unknown_bit_as_zero`
- `tests/typing_sv.rs::a_string_parameter_is_no_argument_of_a_mathematical_function_or_a_conversion`
- `tests/typing_sv.rs::a_type_is_no_argument_of_a_mathematical_function_or_a_conversion`
- `tests/typing_sv.rs::a_mathematical_function_and_a_conversion_refuse_a_malformed_call`
- `tests/typing_differential.rs::clog2_of_a_real_matches_the_references`

### 1364-2005 §17.4

**Rules**

- `$itor`, `$rtoi`, `$bitstoreal`, `$realtobits`: `$itor` takes an integer and `$bitstoreal` an integral value, and an argument of another kind, a type, a name or an empty one is an error where it stands

**Implemented by**

- `number_function`
- `number_function_arguments`
- `check_argument_count`
- `conversion_function`

**Tests**

- `tests/typing.rs::conversion_functions`
- `tests/typing_sv.rs::mathematical_functions_and_conversions_read_an_unknown_bit_as_zero`
- `tests/typing_sv.rs::itor_takes_an_integer_and_reports_a_real_argument`
- `tests/typing_sv.rs::a_string_parameter_is_no_argument_of_a_mathematical_function_or_a_conversion`
- `tests/typing_sv.rs::a_type_is_no_argument_of_a_mathematical_function_or_a_conversion`
- `tests/typing_sv.rs::a_mathematical_function_and_a_conversion_refuse_a_malformed_call`

### 1364-2005, 1800-2017 §4; §6.20.2, §11.2.1

**Rules**

- What a constant expression may hold;
- a variable is not a constant, and a hierarchical name is none: where the scope reads a receiver through the hierarchy, a member of it is an error at the name, in a taken arm and in an untaken one, and a select of a value whose type is none adds no report of its own

**Implemented by**

- `path_before`
- `hierarchical_name_error`
- `member_selection`

**Tests**

- `tests/typing.rs::a_variable_is_not_a_constant`
- `tests/typing.rs::a_non_constant_system_function_is_an_error`
- `tests/typing_sv.rs::a_hierarchical_receiver_is_reported_as_a_hierarchical_name`
- `tests/typing_sv.rs::a_select_of_a_receiver_of_no_type_names_no_placeholder`

### 1800-2017 §5.7.1

**Rules**

- The unbased unsized literals `'0`, `'1`, `'x`, `'z`

**Implemented by**

- `unbased`

**Tests**

- `tests/typing_sv.rs::unbased_unsized_literals_fill_the_context`

### 1800-2017 §5.8

**Rules**

- Time literals, in the unit of the scope's scale of time and rounded to its precision

**Implemented by**

- `time_literal`
- `in_unit`

**Tests**

- `tests/typing_sv.rs::time_literals_are_in_the_unit_of_the_scope`
- `tests/typing_sv.rs::parameter_port_defaults_use_the_module_time_scale`

### 1800-2017 §6.3

**Rules**

- The integer atom types `byte`, `shortint`, `int`, `longint`, with their widths and signedness.
- A two-state type turns `x` and `z` into `0`, including when a select writes part of a two-state local or array element in a constant function.

**Implemented by**

- `type_in`
- `convert_to`
- `Selection::store`

**Tests**

- `tests/typing_sv.rs::integer_atom_types_have_their_widths_and_signs`
- `tests/typing_sv.rs::two_state_types_turn_x_and_z_into_zero`
- `tests/typing_sv.rs::packed_writes_to_two_state_locals_convert_unknowns`

### 1800-2017 §6.3.3

**Rules**

- `shortreal`, and the type of an operation over reals

**Implemented by**

- `real_result`

**Tests**

- `tests/typing_sv.rs::shortreals`
- `tests/typing_sv.rs::shortreal_conversions_keep_binary32_precision_and_type`
- `tests/typing.rs::real_operands_make_a_real_result`

### 1800-2017 §6.16

**Rules**

- A string parameter keeps its string.
- Two strings, or a string and an integral value, compare by their characters with `==` and `!=`.
- The operators `<`, `<=`, `>` and `>=` take two strings or a string and a string literal (Table 6-9) and give a two-state `bit` in lexicographic order, where at the first byte that differs the smaller byte is less and a string that is a prefix of the other is less.
- The case equalities return `bit` and use plain `case` matching. An integral operand with an `x` or `z` never matches a string. The wildcard equalities take no string.
- Assigning a declared `string` to an integral or real target requires an explicit conversion.
- A real cannot initialize a string implicitly.
- A string literal can initialize an integral target.
- An integral value assigned to a string gives a character for each of its bytes that is not 0.
- The methods of a string value in a constant expression, `len`, `getc`, `toupper`, `tolower`, `compare`, `icompare`, `substr`, `atoi`, `atohex`, `atooct`, `atobin` and `atoreal`, each taking the arguments the standard gives it (`compare` and `icompare` one string; a method that needs none may be written without parentheses; none takes a `with` clause, which Annex A.8.2 gives an array method call alone), with the type of the method for its result: a `getc` outside the string reads 0, a `substr` outside it reads the empty string, and a string that writes no number reads 0, the digit scan starting at its first byte.
- The typing layer reads a signed `byte` through `getc`, an index of a named string, and an index after a string concatenation or replication (§6.16.3, Table 6-9 and §6.11.1).
- A byte at or above 0x80 reads negative and a wider type extends it with its sign bit.
- In a parameter initializer, elaboration reads an index of a named string through this layer's evaluator, and evaluates none of it itself.
- Method arguments are positional values, with empty arguments and type names diagnosed.
- The methods of a string that write it, `putc`, `itoa`, `hextoa`, `octtoa`, `bintoa` and `realtoa`, are read as a statement of a constant function, `s.putc(i, c);` or `void'(s.itoa(n));`: `putc` writes a byte where its index names and leaves the string as it is for a character that is 0, a negative index or an index at or past its end, `itoa` writes the decimal of an `integer` with its sign, `hextoa`, `octtoa` and `bintoa` its bits in that base without leading zeros, and for a finite input `realtoa` writes the fewest digits that `atoreal` reads back as the same value;
- the string is a variable of the function, an argument it receives, or an element or a member of one.
- Read where a value is needed, such a method is an error at the method: it gives none, and has the type `void` where none is asked for.
- A concatenation with an operand of the string type is a string: each operand is converted to a string as an assignment converts it, and the characters are joined in order;
- a replication repeats them, and the characters are bounded as the bits of a value are.
- The result initializes a string and compares as a string, and reaches an integral target only by an explicit conversion.
- An index of a string value, `S[i]` of a string parameter or `v[i]` of a string variable, reads a byte, the ASCII code at the index, as `getc` gives it (Table 6-9): the type `byte`, signed, the value of a constant and the type alone of a variable, and 0 outside the string.
- A range or a part select of a string is an error at the select.
- A string literal alone is still the unsigned constant it stands for.
- A value of the string type gives `$bits` 8 for each of its characters (§20.6), and `inside` and a `case` in a constant function compare it by its characters (§11.4.13, §12.5).
- For a string member, the integral selector's arithmetic uses its own width before conversion to a string.
- Verilator 5.054 widens that arithmetic to 64 bits for `inside`, so the result can differ from its own `==` and `case`.
- Indexed assignments in a constant function write the converted byte to the selected character (§6.16.2)
- A method of a string value is called on the value of an expression as it is on what a path names (Annex A.8.1): what stands before the `.` is the value of a method call, `S.substr(0, 1).len()`, of a parenthesized expression, `(S).len()`, of a cast, `string'(S).len()`, or of a member or a select of one of those, read first, on its own; a select of the value reads a byte, `S.substr(0, 1)[0]`, and a name without its parentheses is a method written without them;
- the value is what no variable holds: a method that writes its string is not called on it, giving no value where one is read and reported as not read where none is, as a statement of its own or under `void'`, at the method;
- a name that is no method, a wrong count of arguments and a method that needs its parentheses are errors once, at the name or at the call, in a statement that runs and in one that does not;
- a name that is no method of its receiver is one error in one wording, `` `bogus` is not a method of a value of type `string` ``, wherever the name stands (Annex A.8.2, A.6.10): in a call, `s.bogus();` or `x = s.bogus();`, written where a member would be, `x = s.bogus;`, and in a path that is a statement of its own, `s.bogus;`, on a string, an enum, an array, a struct, whose methods are none, or a constant of the scope, where the statement runs and where it does not;
- an integral value that is no enum, a real, a struct or union and a chandle have no method (§6, §7.2, §7.3), so `v.len()` on a vector, `y.size()` on an `int`, `r.size()` on a real, `t.bogus()` on a struct and `S[0].len()` on a byte of a string are that error, as is the path `v.len;` that is a statement of its own or `void'(v.len);`, where the statement runs and where it does not. The `void'` form was accepted in a statement that does not run and reported as not supported in one that runs. Measured on 2026-12-30: Icarus Verilog 13.0 refuses `void'(x.len);` and `void'(t.a);` where the statement runs, as an unknown task, and reads them under `if (0)`; the local, unpinned 5.050 build of Verilator (not the pinned 5.054) refuses both as `Unsupported: Member call on object`. Annex A.6.10 admits a call of a function or of a method there, and this crate refuses them in both. A name without parentheses in an expression stays a member selection. Before, a statement that does not run was accepted, and one that runs was reported as a call of the variable or as not supported. Measured on 2026-12-29 with Icarus Verilog 13.0, the pinned reference, and the unpinned local 5.050 build of Verilator in place of the pinned 5.054, whose run is the `pinned-oracles` job's: that build's `--lint-only` refuses the calls as `Unsupported: Member call on object`, and Icarus refuses `x.len()` on an `int` as `has no method`;
- a method that gives a value and needs no argument is read as a statement of a constant function without its parentheses, `s.len;`, `s.toupper;` and `s.atoi;`, as a statement of its own and under `void'`, the method read as the expression it stands in is and its value done without (Annex A.8.2, A.6.10; §13.4), on a local, an argument, a member or an element of one, a `const` variable and a constant of the scope, where the statement runs and where it does not. Before, each was refused as a call of the name the path starts with.

**Implemented by**

- `comparison`
- `incompatible_assignment`
- `concat`
- `concatenated`
- `joined`
- `replication`
- `repeated`
- `method_call`
- `method_arguments`
- `member_of_value`
- `select_of_value`
- `check_expression_method`
- `check_method_arguments`
- `value_method_statement`
- `no_such_method`
- `string_result`
- `string_written`
- `putc`
- `integer_text`
- `real_text`
- `string_method`
- `compare`
- `substr`
- `atoi`
- `atoreal`
- `string_byte`
- `selected`
- `selection`

**Tests**

- `tests/typing_sv.rs::string_parameters`
- `tests/typing_sv.rs::strings_compare_in_lexicographic_order`
- `tests/typing_sv.rs::string_ordering_requires_strings_or_string_literals`
- `tests/typing_sv.rs::strings_compare_in_a_constant_function`
- `tests/typing_sv.rs::case_equality_of_strings_compares_their_characters`
- `tests/typing_sv.rs::the_wildcard_equalities_take_no_strings`
- `tests/typing_differential.rs::string_relations_match_both_references`
- `tests/typing_differential.rs::string_orders_match_verilator`
- `tests/typing_differential.rs::string_orders_in_constant_functions_match_verilator`
- `tests/typing_sv.rs::a_string_operand_makes_a_concatenation_a_string`
- `tests/typing_sv.rs::a_string_concatenation_in_a_constant_function`
- `tests/typing_sv.rs::a_string_concatenation_is_bounded_as_a_value_is`
- `tests/typing_differential.rs::string_concatenations_match_both_references`
- `tests/typing_differential.rs::string_concatenations_in_constant_functions_match_verilator`
- `tests/typing_sv.rs::an_empty_string_literal_stays_empty_where_a_string_is_wanted`
- `tests/typing_sv.rs::declarations_check_assignment_compatibility_before_conversion`
- `tests/typing_sv.rs::string_methods_read_a_constant_string`
- `tests/typing_sv.rs::atoreal_scans_a_decimal_prefix`
- `tests/typing_sv.rs::escaped_method_and_enum_names_use_identifier_spelling`
- `tests/typing_sv.rs::methods_are_read_in_constant_functions_and_typed_on_variables`
- `tests/typing_sv.rs::method_errors_point_at_the_method_or_its_argument`
- `tests/typing_sv.rs::method_arguments_must_be_values`
- `tests/typing_sv.rs::a_call_on_a_real_constant_is_an_error_at_the_name`
- `tests/typing_sv.rs::a_method_of_a_type_that_has_none_is_an_error_wherever_it_is_called`
- `tests/typing_differential.rs::string_lengths_match_both_references`
- `tests/typing_differential.rs::string_and_enum_methods_match_verilator`
- `tests/typing_sv.rs::string_methods_that_write_their_string_write_a_variable_of_a_constant_function`
- `tests/typing_sv.rs::string_methods_write_an_element_of_an_array_and_a_member_of_a_struct`
- `tests/typing_sv.rs::realtoa_writes_what_atoreal_reads_back`
- `tests/typing_sv.rs::string_methods_that_write_report_a_value_read_the_receiver_and_the_arguments`
- `tests/typing_sv.rs::a_method_that_writes_its_string_gives_no_value`
- `tests/typing_sv.rs::a_string_concatenation_or_replication_can_be_indexed_by_character`
- `tests/typing_sv.rs::a_byte_read_from_a_string_is_a_signed_byte_through_getc_and_an_index`
- `tests/typing_differential.rs::a_byte_of_a_string_is_signed_here_and_unsigned_in_verilator`
- `tests/typing_differential.rs::string_methods_that_write_their_string_match_verilator`
- `tests/typing_sv.rs::indexed_string_writes_in_constant_functions`
- `tests/typing_differential.rs::indexed_string_writes_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_method_is_called_on_the_value_of_an_expression`
- `tests/typing_sv.rs::the_errors_of_a_method_on_the_value_of_an_expression_are_reported_where_it_is_written`
- `tests/typing_sv.rs::a_method_is_called_on_the_value_of_an_expression_in_a_constant_function`
- `tests/typing_sv.rs::a_method_on_the_value_of_an_expression_is_checked_where_its_statement_does_not_run`
- `tests/typing_sv.rs::a_name_that_is_no_method_of_its_receiver_is_an_error_where_its_statement_does_not_run`
- `tests/typing_differential.rs::verilator_refuses_a_name_that_is_no_method_in_a_statement_that_does_not_run`
- `tests/typing_sv.rs::a_method_that_gives_a_value_is_called_as_a_statement_without_its_parentheses`
- `tests/typing_differential.rs::methods_that_give_a_value_without_parentheses_match_verilator_at_runtime`
- `tests/typing_differential.rs::methods_on_the_value_of_an_expression_match_verilator_at_runtime`
- `tests/typing_differential.rs::verilator_refuses_receivers_of_a_method`
- `tests/typing_sv.rs::an_index_of_a_string_reads_the_byte_that_getc_returns`
- `tests/typing_differential.rs::an_index_of_a_string_matches_verilator`
- `tests/typing_sv.rs::bits_of_a_string_value_count_its_characters`
- `tests/typing_sv.rs::inside_compares_strings_by_their_characters`
- `tests/typing_sv.rs::a_case_selects_by_a_string_in_a_constant_function`
- `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`

### 1800-2017 §6.18

**Rules**

- Typedefs, with the dimensions after the name

**Implemented by**

- `typedef`

**Tests**

- `tests/typing_sv.rs::typedefs_resolve_through_the_scope`

### 1800-2017 §6.19

**Rules**

- Enums: the base type, the names and their values, a name as a constant.
- Assigning a value from outside the enum type requires an explicit cast (§6.19.3).
- The methods of an enum value in a constant expression, `first`, `last`, `next`, `prev`, `num` and `name`, written with or without parentheses;
- they are called on the value of an expression too, on a cast, `e_t'(2).name()`, on the value of a function, `ek(0).next()`, and on a parenthesized expression, as the methods of a string are (Annex A.8.1);
- as a statement of a constant function without its parentheses, `e.next;` and `e.name;`, a method is read as the methods of a string are, its value done without, as a statement of its own and under `void'` (Annex A.8.2, A.6.10; §13.4).
- `first`, `last` and `num` use the receiver’s declared type, including when a constant function queries a variable of its declaring scope.
- `name` returns the identifier spelling without escape delimiters.
- `next` and `prev` count names forward and backward and around at the end, one step unless the call gives a number, and give a value of the enum;
- a value the enum does not name has an empty name, and `next` and `prev` give the default value of the base type, the step count being an `int unsigned`.
- A range after a name declares a sequence of names, each the identifier with its number appended (Annex A.2.2.1): `[n]` gives `0` to `n - 1` and `[n:m]` gives `n` to `m`, in the order written, a descending range as much as an ascending one;
- a written value is that of the first name of the sequence and each next one is one more than the name before it, in a typedef and in a local typedef of a constant function.
- Each bound must be a known, nonnegative integral number.
- Invalid bounds are diagnosed where written.
- A zero count or a range above the tool's limit is diagnosed at the range.
- The names of an enum that a declaration writes as its type are constants of the enum's type in the scope of the declaration, as a typedef's are: a variable, an array of them, a `const` variable, a net, a port of a module's header, a parameter and a parameter port of a header, and a function's return type, bound before the declaration's own initializer is read.
- An inline enum in a type parameter's default likewise introduces its names in that scope;
- in a constant function a local, a `const` local and a local parameter bind them after the declaration and in the block that holds them.
- Each declaration is a type of its own, and the declared name has the type of its names.
- An enum among the members of a struct binds no name, as Verilator 5.054 reads it and Icarus Verilog 13.0 does not

**Implemented by**

- `enumeration`
- `incompatible_assignment`
- `method_call`
- `member_of_value`
- `value_method_statement`
- `enum_result`
- `enum_member_names`
- `enum_name_number`
- `integral_number`
- `declares_enum`
- `bind_enum_names`

**Tests**

- `tests/typing_sv.rs::enums_take_their_base_type_and_number_their_names`
- `tests/typing_sv.rs::declarations_check_assignment_compatibility_before_conversion`
- `tests/typing_sv.rs::enum_methods_read_a_constant_enum_value`
- `tests/typing_sv.rs::enum_queries_use_the_declared_type_of_the_receiver`
- `tests/typing_sv.rs::enum_queries_read_declared_types_in_constant_functions`
- `tests/typing_sv.rs::escaped_method_and_enum_names_use_identifier_spelling`
- `tests/typing_sv.rs::methods_are_read_in_constant_functions_and_typed_on_variables`
- `tests/typing_sv.rs::method_errors_point_at_the_method_or_its_argument`
- `tests/typing_sv.rs::method_arguments_must_be_values`
- `tests/typing_sv.rs::a_method_is_called_on_the_value_of_an_expression`
- `tests/typing_sv.rs::a_method_is_called_on_the_value_of_an_expression_in_a_constant_function`
- `tests/typing_differential.rs::methods_on_the_value_of_an_expression_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_method_that_gives_a_value_is_called_as_a_statement_without_its_parentheses`
- `tests/typing_differential.rs::methods_that_give_a_value_without_parentheses_match_verilator_at_runtime`
- `tests/typing_sv.rs::enum_names_with_a_range_declare_sequences_of_names`
- `tests/typing_sv.rs::enum_name_ranges_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::enum_name_initializers_see_earlier_generated_members_in_both_scopes`
- `tests/typing_sv.rs::enum_name_bounds_have_the_same_diagnostics_in_both_scopes`
- `tests/typing_sv.rs::enum_name_ranges_accept_the_full_name_limit`
- `tests/typing_differential.rs::string_and_enum_methods_match_verilator`
- `tests/typing_differential.rs::enum_name_ranges_match_both_references`
- `tests/typing_sv.rs::enums_written_as_the_type_of_a_declaration_bind_their_names_in_the_scope`
- `tests/typing_sv.rs::enums_written_as_the_type_of_a_port_bind_their_names_in_the_scope`
- `tests/typing_sv.rs::enums_written_as_the_type_of_a_parameter_port_bind_their_names_in_the_scope`
- `tests/typing_sv.rs::enum_defaults_of_type_parameter_ports_bind_their_names`
- `tests/typing_sv.rs::a_local_enum_of_a_constant_function_declares_its_names_after_its_declaration`
- `tests/typing_sv.rs::enum_names_of_declarations_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_differential.rs::enums_written_in_declarations_match_both_references`

### 1364-2005, 1800-2017 §12.2.1, §3.11; §A.1.3.1, §6.20.2, §6.20.3

**Rules**

- The flat scope declares the parameters of a module's `#( ... )` list, in the order of the list and before its ports and the items of its body: each by its name, with the type its declaration writes and its default value, as the body reads a parameter declaration (§3.11): a `parameter`, a `localparam`, a type parameter as a type, a parameter with a written type, a range or a signing, one with unpacked dimensions after its name, and the value converted to that type.
- An element of the list that writes a keyword or a full data type starts a new type declaration, a name alone inherits the preceding type, and the active parameter keyword persists until the next explicit keyword.
- A signing or packed dimension without a base type requires a parameter keyword.
- A value parameter requires a constant expression as its default and a type parameter requires a data type.
- A type parameter takes no unpacked dimensions after its name (§A.2.4).
- Read as Verilog-2005, the first element of the list requires `parameter` (IEEE 1364-2005 §12.2.1).
- A default reads the parameters before it.
- The ranges and defaults of the ports, the items of the body and a constant function read every parameter.
- A default can call a constant function declared in the body, which reads the constants visible at its own declaration and the type of a port declared after the parameter through what the header resolved.
- The names of an enum written as the type of a parameter or the default of a type parameter are the module's (§6.19).
- The module's time unit and precision apply to header defaults (§3.14.2, §5.8).
- A localparam requires a default even across changes of data type without a new keyword (§6.20.1).
- A parameter with no default retains its declared unpacked dimensions and uses an implicit logic element when no element type is written.
- A name that a parameter and another parameter of the list, a port or an item of the body both declare is reported at the second declaration and the first binding stands.
- A default that reads a parameter declared after it, a port or a variable is an error at that name.
- A header with no port list and an empty parameter list declare what they write.
- An attribute instance before an element is no assignment of it.
- A parameter with a default and no written type has the type of its value;
- a parameter port with neither a type nor a default value, `#(parameter U)`, a signing alone included, declares its name in the scope with no value and no type until an instance overrides it (§A.1.3.1, §6.20.1): the declaration reports nothing, and each read of the name, of its value as of its type, in a default of the list, in a function a default calls and in the body, is one error at the name; a name alone after it continues it, and a name twice is reported at the second with the first standing

**Implemented by**

- `add_ports`
- `read_parameters`
- `add_parameters`
- `bind_parameters`
- `parameter`
- `parameter_type`
- `in_header`
- `declare_with`

**Tests**

- `tests/typing_sv.rs::parameter_ports_of_a_module_header_are_declared_in_the_scope`
- `tests/typing_sv.rs::parameter_ports_of_a_verilog_header_are_declared_in_the_scope`
- `tests/typing_sv.rs::a_name_alone_in_a_parameter_port_list_continues_the_declaration_before_it`
- `tests/typing_sv.rs::defaults_of_parameter_ports_call_module_functions`
- `tests/typing_sv.rs::a_name_a_parameter_port_and_a_port_or_the_body_declare_is_reported_at_the_second`
- `tests/typing_sv.rs::enums_written_as_the_type_of_a_parameter_port_bind_their_names_in_the_scope`
- `tests/typing_sv.rs::parameter_ports_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::a_header_without_a_port_list_declares_its_parameters_alone`
- `tests/typing_differential.rs::parameter_ports_of_a_header_match_both_references`
- `tests/typing_differential.rs::aggregate_parameter_ports_of_a_header_match_verilator`
- `tests/typing_sv.rs::a_parameter_port_with_neither_a_type_nor_a_default_value`
- `tests/typing_differential.rs::parameter_ports_without_a_type_or_a_default_match_both_references`
- `tests/typing_sv.rs::enum_defaults_of_type_parameter_ports_bind_their_names`
- `tests/typing_sv.rs::parameter_port_defaults_use_the_module_time_scale`
- `tests/typing_sv.rs::localparam_ports_require_defaults`
- `tests/typing_sv.rs::a_parameter_port_without_a_default_keeps_its_unpacked_dimensions`
- `tests/typing_sv.rs::parameter_defaults_must_match_the_declaration_kind`
- `tests/typing_sv.rs::implicit_types_of_parameter_ports_require_a_keyword`
- `tests/typing_sv.rs::type_parameters_take_no_unpacked_dimensions`
- `tests/typing_sv.rs::a_verilog_header_requires_its_first_parameter_keyword`
- `tests/typing_differential.rs::parameter_ports_enum_defaults_match_both_references`
- `tests/typing_differential.rs::parameter_ports_use_module_timeunit_like_verilator`

### 1364-2005, 1800-2017 §12.3.3, §23.2.2.2–4

**Rules**

- The flat scope declares ANSI ports with their types and packed and unpacked dimensions.
- Explicit `var`, `ref` and outputs with an explicit data type and no net kind declare variables.
- `reg` names a data type, so `input reg a` has the default net kind.
- A bare name inherits the preceding declaration.
- A written net kind or data type starts a new declaration that can inherit the direction.
- A visible typedef names a data type even when the direction is omitted.
- Header ranges and input defaults can call module constant functions using the constants visible at each function declaration, including those that query a later port’s type.
- Input defaults must be constant and assignment-compatible.
- Verilog-2005 output variable initializers require constant expressions (A.2.1.2), including on bare continuations.
- SystemVerilog output variable initializers can read signals.
- Defaults on explicit or inherited `inout`, on a first net port with implicit `inout`, and on `ref` are diagnosed at the value.
- Port types answer `$bits` and array queries in constant expressions, and an inline enum binds its names (§6.19).
- `.name` ports and headers of names declare nothing here.
- Interface ports (§25) report an unsupported construct and bind themselves and their bare continuations to the error type.
- A repeated name is reported at its later declaration and the first binding stands

**Implemented by**

- `add_ports`
- `type_in`
- `with_dimensions`
- `bind_enum_names`

**Tests**

- `tests/typing_sv.rs::ports_of_a_module_header_are_declared_in_the_scope`
- `tests/typing_sv.rs::ports_of_a_verilog_header_are_declared_in_the_scope`
- `tests/typing_sv.rs::a_written_net_kind_starts_a_new_port_declaration`
- `tests/typing_sv.rs::port_direction_and_written_kind_determine_whether_a_typed_port_is_a_net`
- `tests/typing_sv.rs::a_typedef_can_start_a_new_port_declaration_with_an_inherited_direction`
- `tests/typing_sv.rs::enums_written_as_the_type_of_a_port_bind_their_names_in_the_scope`
- `tests/typing_sv.rs::port_ranges_and_input_defaults_can_call_module_functions`
- `tests/typing_sv.rs::port_header_calls_read_constants_at_the_callee_declaration`
- `tests/typing_sv.rs::a_port_header_call_resolves_nested_calls_at_their_own_declarations`
- `tests/typing_sv.rs::port_header_functions_can_query_later_port_types`
- `tests/typing_sv.rs::verilog_output_port_initializers_require_constants`
- `tests/typing_sv.rs::a_port_precedes_a_module_function_of_the_same_name`
- `tests/typing_sv.rs::an_input_default_is_constant_and_an_output_initializer_can_read_a_signal`
- `tests/typing_sv.rs::ports_of_a_module_header_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::bare_ports_inherit_the_error_type_of_an_unsupported_interface`
- `tests/typing_differential.rs::ports_of_a_header_match_both_references`

### 1800-2017 §6.20.2

**Rules**

- Unpacked dimensions give an implicitly typed array parameter its target type for a positional pattern

**Implemented by**

- `parameter`

**Tests**

- `tests/typing_sv.rs::implicit_array_parameters_give_positional_patterns_a_type`

### 1800-2017 §6.24

**Rules**

- Casts: a size, a constant expression that may be in parentheses or the name of a value, read in the declaration-time constant scope (a function input cannot supply the size), which keeps the signedness of its operand, reads a real operand signed and takes an integral operand, a value of the string type or an unpacked array or struct none;
- a signing, a named type, `const'`;
- a cast to a real type, which reads an integral value by its known bits and a string by its bytes;
- a cast to `string`, which takes a string, an integral operand with no unknown bit, or an unpacked array or struct of bit-stream types;
- and `void'`, which reads its operand and gives no value, as a function declared `void` does, so a value of that type gives no other type a value;
- a cast stands before the member, the method call or the select of a `primary`, `e_t'(2).name()` and `string'(S).len()` (Annex A.8.1), which are read as on any other value;
- An explicit cast of an unpacked array or struct to a matching or equivalent type (§6.22.1, §6.22.2) gives the value an assignment to that type would store (§6.24.1). In `type(a)'(b)`, the destination type is that of `a`. `$left` and `$right` give its declared bounds. The parts keep their order as each is converted to its destination type.
- Fixed-size arrays are equivalent when each dimension has the same length and the element types are equivalent, as `int` and `bit signed [31:0]` are. An unpacked struct is equivalent only to its own type. Queue bounds do not affect equivalence. A bounded destination drops elements past its bound (§7.10.5).
- A cast between a fixed-size array, a dynamic array and a queue of equivalent elements gives what an assignment gives (§6.24.1, §7.6). A fixed-size target takes as many elements as it has, and another number is an error at the operand.
- Any other cast of an unpacked array or struct, and one of an integral value or a string to one, is a bit-stream cast (§6.24.3). The operand gives its bits in the order a streaming concatenation takes them, an associative array its elements in the order of its keys, and the target takes them apart from the most significant: the elements of an array from its left bound, the members of a struct as declared, each converted to its own type. An unknown bit is 0 in a two-state part, and a string drops the zero bytes it cannot hold (§6.16).
- A bit-stream cast neither extends nor truncates: with `byte A[2]`, `shortint'(A)` has a value and `int'(A)` is an error at the cast.
- `const'` preserves an unpacked operand's type and value (§6.24.1). In `const'(c ? a : b)` the selected queue keeps all its elements even when the other arm has a smaller bound.
- A fixed-size bit-stream cast (§6.24.3) from an integral value requires an equal number of bits in the target. Every array element and struct member must have a bit-stream type.
- A target with a dynamically sized part (§6.24.3) takes the bits of its fixed-size parts first. Its first dynamic array, queue or string, which the cast reads as a dynamic array of bytes, takes what they leave in whole elements, and the ones after it stay empty. An array whose elements have no bits of a fixed size, as `int a[][]`, has one element that takes them all. A bounded queue discards what is past its bound (§7.10.5). A stream too short for the fixed-size parts, or one that leaves part of an element, is an error at the cast.
- An associative array is illegal as the target of a bit-stream cast, alone or as a part of one (§6.24.3).
- A string contributes eight bits per character. A streaming concatenation contributes the sum of its operand widths, including nested streams. An empty stream contributes zero bits.
- A query that needs only the type checks the bodies of called functions without running them. For a dynamic outer dimension, `$size`, `$high` and `$right` need the value (§20.7). They check the cast against the actual operand width.
- An unread stream operand adds whole elements to the known bits. A `with` range (§11.4.14.4) selects one element for one index or as many as its constant bounds or count specify. The declared bounds of a fixed array limit a variable count. Nested streams keep each element width and its count limit. For example, no combination of 16-bit and 24-bit elements can fill an 8-bit target.
- What a struct holds in a dynamically sized member reaches the stream only beside the fixed members of the same element: a range of elements of `struct { shortint header; string data; }` gives no bits or at least 16.
- A conditional of unpacked values has the type of its first arm and the value of either (§11.4.11), so before it is read a stream counts the larger queue bound of its arms. `const'` keeps that count, and a cast to a written type applies the bound of that type (§7.10.5).
- When a constant value is required, the evaluator checks the operand for errors even if its type already gives the width. An operator that types the cast before it reads the value, as `?:` and `==` do, reports what the value shows.

**Implemented by**

- `cast`
- `bit_stream_cast`
- `stream_cast_error`
- `unpack`
- `stream_target`
- `StreamTarget::takes`
- `StreamTarget::takes_stream`
- `StreamWidth::of_type`
- `unread_range_width`
- `cast_type`
- `cast_size_written`
- `cast_width`
- `member_of_value`
- `select_of_value`
- `Value::cast_to_real`
- `size_cast_operand_error`
- `DataType::cast_operand_error`
- `DataType::accepts_aggregate_assignment`
- `Value::convert_to`

**Tests**

- `tests/typing_sv.rs::casts_convert_to_the_cast_type`
- `tests/typing_sv.rs::bit_stream_casts_from_integral_values_fill_unpacked_types`
- `tests/typing_sv.rs::invalid_casts_to_unpacked_types_are_language_errors`
- `tests/typing_sv.rs::bit_stream_casts_size_the_first_dynamically_sized_part`
- `tests/typing_sv.rs::bit_stream_casts_from_strings_take_their_characters`
- `tests/typing_sv.rs::bit_stream_casts_take_the_size_of_a_stream_from_its_value`
- `tests/typing_sv.rs::bit_stream_casts_that_cannot_fit_are_language_errors`
- `tests/typing_sv.rs::a_bit_stream_cast_checks_known_widths_without_reading_operands`
- `tests/typing_sv.rs::a_bit_stream_cast_under_an_operator_gives_its_value_or_one_error`
- `tests/typing_sv.rs::casting_an_aggregate_takes_its_bits_apart`
- `tests/typing_sv.rs::casts_of_aggregates_that_cannot_fit_are_language_errors`
- `tests/typing_sv.rs::a_cast_between_kinds_of_array_gives_what_an_assignment_gives`
- `tests/typing_sv.rs::a_bit_stream_cast_to_too_many_parts_is_an_error`
- `tests/elaboration.rs::a_bit_stream_cast_is_read_where_a_constant_is_read`
- `tests/elaboration.rs::a_bit_stream_cast_of_an_array_in_a_process_is_reported`
- `tests/typing_differential.rs::bit_stream_casts_to_a_queue_match_the_references`
- `tests/typing_differential.rs::bit_stream_casts_match_verilators_streams`
- `tests/typing_differential.rs::the_references_refuse_most_bit_stream_casts`
- `tests/cli.rs::a_bit_stream_cast_to_an_unpacked_type_is_accepted`
- `tests/cli.rs::a_bit_stream_cast_of_a_dynamic_size_is_accepted`
- `tests/cli.rs::a_bit_stream_cast_that_cannot_fit_is_rejected`
- `tests/cli.rs::a_bit_stream_cast_counts_only_attainable_selection_widths`
- `tests/cli.rs::a_bit_stream_cast_counts_a_payload_only_beside_its_header`
- `tests/cli.rs::a_bit_stream_cast_counts_the_queue_of_either_arm`
- `tests/cli.rs::a_bit_stream_cast_checks_the_selected_elements_of_a_with_range`
- `tests/cli.rs::a_query_reads_a_bit_stream_cast_only_when_it_needs_the_length`
- `tests/cli.rs::a_bit_stream_cast_in_a_type_query_checks_the_call_body`
- `tests/cli.rs::a_bit_stream_cast_checks_its_constant_operand`
- `tests/cli.rs::a_bit_stream_cast_under_an_operator_reports_what_its_value_shows`
- `tests/cli.rs::a_bit_stream_cast_that_is_not_run_reads_no_operand`
- `tests/cli.rs::a_string_cast_to_an_integral_type_is_accepted`
- `tests/typing_sv.rs::the_size_of_a_size_cast_is_a_constant_expression`
- `tests/typing_sv.rs::a_string_cast_to_an_integral_type_keeps_its_low_bytes`
- `tests/typing_sv.rs::a_cast_to_a_real_reads_the_known_bits_and_the_bytes_of_a_string`
- `tests/typing_sv.rs::a_cast_to_a_string_takes_no_unknown_bit`
- `tests/typing_sv.rs::a_real_cannot_be_cast_to_a_string`
- `tests/typing_sv.rs::signing_casts_give_a_vector_of_the_operands_bits`
- `tests/typing_differential.rs::known_expressions_match_both_references`
- `tests/typing_differential.rs::size_casts_in_constant_functions_match_verilator`
- `tests/typing_sv.rs::a_size_cast_of_a_negative_real_is_extended_with_ones_beyond_128_bits`
- `tests/typing_sv.rs::a_size_cast_keeps_every_bit_of_a_real_beyond_128_bits`
- `tests/typing_sv.rs::a_nan_or_an_infinity_is_unknown_in_a_wide_size_cast`
- `tests/typing_differential.rs::reals_converted_to_wide_values_match_the_references`
- `tests/typing_differential.rs::size_casts_of_a_real_operand_match_verilator`
- `tests/typing_sv.rs::a_void_cast_has_the_type_and_no_value`
- `tests/typing_sv.rs::a_function_input_is_no_size_of_a_size_cast`
- `tests/typing_sv.rs::a_cast_to_an_equivalent_unpacked_type_gives_what_an_assignment_gives`
- `tests/typing_sv.rs::a_const_cast_preserves_the_selected_queue`
- `tests/typing_sv.rs::a_cast_around_a_bit_stream_cast_gives_its_value`
- `tests/typing_sv.rs::nested_aggregate_casts_bound_operand_lookups`
- `tests/typing_sv.rs::a_cast_of_an_unpacked_value_gives_a_pattern_in_its_operand_no_type`
- `tests/elaboration.rs::a_cast_to_an_equivalent_unpacked_type_is_read_where_a_constant_is_read`
- `tests/typing_differential.rs::casts_to_an_equivalent_unpacked_type_match_the_plain_assignment`
- `tests/typing_differential.rs::a_const_cast_of_a_queue_conditional_matches_verilator`
- `tests/typing_differential.rs::a_queue_cast_keeps_element_order_when_the_bound_and_ranges_change`
- `tests/typing_differential.rs::the_references_refuse_a_cast_to_an_equivalent_unpacked_type`

### 1800-2017 §7.2

**Rules**

- Packed structs: the width, the members and their offsets, `packed signed`

**Implemented by**

- `record`

**Tests**

- `tests/typing_sv.rs::packed_structs_sum_their_members`
- `tests/typing_sv.rs::a_packed_range_wider_than_the_widest_value_is_reported_not_allocated`

### 1800-2017 §7.3

**Rules**

- Packed unions: members of equal width, all at bit 0
- Packed tagged unions (§7.3.2): members of any widths, `void` among them, all at bit 0, under a tag that numbers them in the order written, in as few bits as hold the last number, at the most significant end; `$bits` is the tag and the widest member. The bits between a narrower member and the tag, which the standard leaves undefined, are `0`.
- An unpacked tagged union (§7.3.2) holds the index of the active member and its value in the declared type. A `void` member has no payload. The default uses the first member. Assigning the whole union can change the active member. A copy keeps its own payload, including nested arrays, structures and tagged unions.
- A function-local declaration keeps its type identity (§6.22.1) when an expression takes a type from context, a pattern binds a payload or a local parameter supplies a value. Separate union declarations remain distinct even when they list the same members.
- The allocation limit counts every retained union and its active payload, including empty arrays. An inactive member adds no storage.
- `tagged Member value` (§11.9) takes its union from an initializer, an assignment, an argument, a `return`, an entry of an assignment pattern or the value of an enclosing `tagged` expression or `tagged` pattern constant.
- A cast that writes the type, `u_t'(tagged Member value)`, the other operand of an equality or case equality, and the other branch of `?:` can also supply the union (§11.9). When both branches are `tagged` expressions, the conditional takes the union from its context. Equality of unpacked tagged values compares the tags first and compares payloads only for the same member, under the same equality operator.
- For a packed tagged union, wildcard equality and relational comparisons can also supply the type. In `inside` (§11.4.13) and a constant function's `case`, `casez`, `casex` or `case ... inside` (§12.5), the selector supplies its packed union to each `tagged` item and each finite range bound. The comparison includes the tag and payload. A case checks all items for type errors and stops evaluating their values at the first match.
- A member of a tagged union is read and written only while the union holds it. Another member or an unknown tag is an error at the select, and a `void` member is never read. A packed variable whose members are all two-state starts with every bit `0`, which is the tag of the first member.
- In a pattern-matching case (§12.6, §12.6.1), `tagged Member` matches by the tag, and `tagged Member pattern` matches the member's value too. A union with an unknown tag matches no `tagged` pattern. Neither reference reads tagged unions (Icarus Verilog 13.0 reports a syntax error; Verilator 5.054 reports them unsupported), so the standard alone decides these rules.
- An assignment-like context reaches a tagged union expression through parentheses, through each branch of a conditional and through each expression of a `min:typ:max` (§10.8), one beside an expression that has a type of its own too: `u_t x = (W : tagged Word 2 : W)` is read. The corner the scope selects gives the value, and the other corners are checked against the union all the same.
- A corner of a `min:typ:max` is an alternative to the others and takes no type from them, so one with a corner that needs a type takes the union of the other operand of a comparison and gives none to it. A branch of a conditional takes the union of the other branch, each read in its own scope: the variables of a pattern are the first branch's alone (§12.6.3).
- The type of a tagged union expression shall be known from its context (§11.9), so one that nothing gives a union is an error of the language at the expression, and no construct left unread. That is an operand of an arithmetic, a logical, a shift or a reduction operator, of a concatenation, a replication or a stream, of a system function, of a select or of `type`, and two operands of a comparison that each need a type.
- The selector of a `case`, which is evaluated once and before its items (§12.5), and the left-hand operand of `inside` give the items and the members their union and take none from them. A condition, of `?:`, of an `if` or of a loop, is given none either.
- A signing cast, a size cast and a `const` cast write no type (§6.24.1) and are no assignment-like context (§10.8: a static cast is none), so the target around one does not reach a tagged union expression that is its operand, which is the same error.
- When the operand that would give the type fails, that operand is the one error, reported once, and the tagged union expression beside it reports nothing of its own.
- The value after the member name is the whole expression that follows (Annex A.8.3): `tagged Word 1 + 1` holds `1 + 1`, and `tagged Word 5 == W` holds `5 == W`.

**Implemented by**

- `record`
- `nominal_type`
- `tagged_value`
- `member_mut`
- `part_equality`
- `check_tags`
- `tagged_against`
- `untyped_tagged`
- `give_context_type`
- `type_tagged_pair`
- `inside_members`
- `check_statement_types`

**Tests**

- `tests/typing_sv.rs::packed_unions_require_equal_member_widths`
- `tests/typing_sv.rs::an_unpacked_tagged_union_holds_one_typed_member`
- `tests/typing_sv.rs::an_unpacked_tagged_default_uses_only_the_first_member`
- `tests/typing_sv.rs::an_unpacked_tagged_value_charges_its_active_payload_to_the_width_limit`
- `tests/typing_sv.rs::a_local_tagged_union_keeps_its_type_throughout_a_call`
- `tests/typing_sv.rs::copies_of_a_tagged_payload_count_empty_values_as_well_as_bits`
- `tests/typing_sv.rs::a_tagged_queue_charges_only_retained_active_values`
- `tests/typing_sv.rs::unpacked_tagged_patterns_bind_only_the_active_payload`
- `tests/typing_sv.rs::a_constant_function_can_update_and_replace_an_unpacked_tagged_member`
- `tests/typing_sv.rs::unpacked_tagged_equality_compares_the_tag_then_the_payload`
- `tests/typing_sv.rs::an_inactive_unpacked_member_cannot_be_read_or_written`
- `tests/typing_differential.rs::unpacked_tagged_choices_match_explicit_branches`
- `tests/elaboration.rs::unpacked_tagged_values_select_a_parameter_and_a_generate_branch`
- `tests/typing_sv.rs::a_packed_tagged_union_holds_its_tag_above_its_member`
- `tests/typing_sv.rs::a_tagged_union_expression_takes_its_type_from_the_expression_around_it`
- `tests/typing_sv.rs::tagged_values_in_comparisons_and_inside`
- `tests/typing_sv.rs::case_selectors_give_tagged_items_their_type`
- `tests/typing_sv.rs::tagged_items_preserve_each_case_keywords_wildcards`
- `tests/typing_sv.rs::invalid_tagged_comparisons_are_reported_at_the_item`
- `tests/typing_differential.rs::tagged_comparisons_match_the_packed_layout`
- `tests/elaboration.rs::tagged_case_items_select_a_parameter_and_a_generate_branch`
- `tests/typing_sv.rs::a_tagged_union_expression_without_a_tagged_union_around_it_is_reported`
- `tests/typing_sv.rs::a_tagged_union_expression_with_no_type_from_its_context_is_an_error`
- `tests/typing_sv.rs::a_statement_of_a_constant_function_gives_a_tagged_selector_no_type`
- `tests/typing_sv.rs::a_failed_operand_is_the_one_error_beside_a_tagged_union_expression`
- `tests/typing_sv.rs::a_min_typ_max_gives_each_tagged_corner_the_type_of_its_context`
- `tests/typing_sv.rs::a_tagged_corner_beside_a_typed_one_takes_the_type_of_the_context`
- `tests/typing_sv.rs::a_pattern_variable_gives_no_type_from_the_second_branch`
- `tests/typing_sv.rs::a_target_of_one_query_gives_no_type_to_the_next`
- `tests/elaboration.rs::tagged_values_beside_typed_ones_select_a_parameter_and_a_generate_branch`
- `tests/elaboration.rs::a_tagged_union_expression_with_no_union_from_its_context_is_an_error_of_the_design`
- `tests/typing_sv.rs::case_matches_selects_a_tagged_member_and_binds_its_value`
- `tests/typing_sv.rs::a_constant_function_builds_and_writes_a_tagged_union`
- `tests/typing_sv.rs::misuses_of_a_tagged_union_are_reported_where_they_are_written`
- `tests/typing_sv.rs::unsupported_types_report_a_diagnostic_with_their_location`

### 1800-2017 §7.4

**Rules**

- Packed arrays of several dimensions;
- a packed array keeps the element it repeats, a packed struct or union, an enum, a vector of another signing or an integer atom type, and the declared bounds of its dimensions, which precede the element's own

**Implemented by**

- `PackedLayout::of`
- `query_dimensions`

**Tests**

- `tests/typing_sv.rs::array_query_functions_read_the_dimensions`
- `tests/typing_sv.rs::a_packed_range_wider_than_the_widest_value_is_reported_not_allocated`
- `tests/typing_sv.rs::packed_struct_arrays_keep_their_element_and_bounds`
- `tests/typing_sv.rs::selects_of_packed_struct_arrays_count_elements`
- `tests/typing_sv.rs::packed_arrays_of_other_elements_keep_their_element_and_bounds`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1800-2017 §6.7

**Rules**

- An unpacked struct is an aggregate: its type, its members' types, a constant of it and a member of the constant

**Implemented by**

- `record`
- `member`

**Tests**

- `tests/typing_sv.rs::unpacked_structs_are_aggregates`
- `tests/typing_sv.rs::positional_assignment_patterns_of_struct_constants`

### 1800-2017 §7.5, §7.8, §7.10

**Rules**

- Dynamic arrays, associative arrays and queues as declared types;
- the index type of an associative array is the keyword or the typedef name in brackets, and shall be an integral type or `string` (§7.8)

**Implemented by**

- `array_dimension`
- `index_type`
- `assoc_index`

**Tests**

- `tests/typing_sv.rs::unpacked_arrays_keep_their_element_and_dimensions`
- `tests/typing_sv.rs::associative_array_index_types_are_integral_or_a_string`

### 1800-2017 §7.5, §7.8, §7.10

**Rules**

- The value of a dynamic array and of a queue: a positional assignment pattern gives one as many elements as the pattern has values, each converted to the element type, a replication and a nested pattern included;
- an array of another kind gives it its elements (§7.6), and one that nothing has given an element holds none;
- an element is read and written by its index from 0 in a constant expression and in a constant function, by a compound assignment and by `++` too, and an index past the elements the array holds, a negative one or one that is not known reads the default value of the element type and gives no element a value, the right-hand side still read;
- `size` gives the number of elements (§7.5.3, §7.10.2), and is no method of a fixed-size array;
- a bounded queue `[$:N]` holds N + 1 elements, the bound being its last index, and keeps the first of any more it is given (§7.10.3; the overflow warning is not issued, as the diagnostics have no warning severity), and a write at the index just past a queue's last element appends it, through a select of its bits too (§7.10.2);
- the methods that write one are read in a constant function, called as statements on a local, an argument, a member of a struct or an element of an array: `push_back`, `push_front` and `insert` give a queue the item in the element's type, an `insert` at the end appending and an index that is negative or past the end leaving it as it is;
- `delete` removes every element or the one at its index, and empties a dynamic array;
- `pop_front` and `pop_back` remove the first or the last element and give it, as a statement and as the whole of the value an assignment, an initializer or a `return` takes, by a compound assignment and as a condition, and as an operand of a larger expression, read where it is written, before the operands after it and before the element an assignment gives a value to is chosen again, the default value of the element type for a queue that holds none (§7.10.2);
- `delete`, `pop_front` and `pop_back` written without their parentheses are the calls with none (Annex A.8.2), read and checked as those calls are, as a statement, under `void'( ... )` and wherever a value is read, where the function runs, in a call that is not taken and in a function the initializer of a runtime variable calls, and a method that takes arguments, `push_back`, `push_front` or `insert`, is an error at its name without them;
- `size` of a queue and of a dynamic array written as a statement without its parentheses, `q.size;` and `void'(d.size);`, is read as the expression it stands in is and its value done without, as the methods of a string and of an enum are (Annex A.8.2; §13.4), on a local, an argument, a member or an element of one and a `const` variable, where the statement runs and where it does not;
- where a pop shortens the destination queue of an assignment, its already evaluated index is checked against the new length;
- a bounded queue keeps its first N + 1 elements when an insertion would give it more (§7.10.3);
- each element a method adds counts against the width limit as an element an assignment appends does;
- `new [ size ]` gives a dynamic array as many elements as its size names, in a constant function, by an assignment and in the initializer of a local: each is the default value of its type, or, with a value in parentheses, the elements in order of the array that value names, the rest the default (§7.6), and any other value there, or none, is an error;
- the size is a constant, known, nonnegative integer read in the context of a `longint`, each element counts against the width limit, a queue and a fixed-size array take no `new`, and outside a constant function `new` is no constant expression;
- `$` selects the last element of a queue and of no other array (§7.10.1): a read takes that element of a local, an argument, a constant of the scope, a member and a queue inside a queue, and a queue that holds none gives the default value of the element type;
- on the left-hand side `$` names the last element when the write happens, so a pop on the right-hand side is read first, and a queue that holds none takes no element from the write, the right-hand side still read;
- `$` is an operand too, in an index and in a slice bound, `q[$-1]`, `q[$+1] = x` and `q[1:$-1]`: it is the `int` index of the last element, -1 for a queue that holds none, a nested select counts from its own queue, and a write at the index that is then the size appends;
- when the right-hand side pops a queue, a computed index or slice bound containing `$` counts from the new last element at the write (§7.10.1, §7.10.2). The other bound of the slice keeps its value. A compound assignment reads its original element before the pop. Each dimension uses the length of the queue selected by the preceding dimensions.
- a plain assignment reads nothing of its destination before the right-hand side, so an inactive tagged union member, or a `$` bound that is not known, is an error only if it is so at the write;
- a slice `q[lo:hi]` of a queue gives a queue of the same type with the elements at the indices from `lo` to `hi`, `$` in a bound the index of the last element, a range that reaches past the first or the last element the elements the queue holds there, and a range that names none a queue that holds none (§7.10.1);
- the bounds are constant integers read in order, the low one first, a bound that is not known is an error at the bound, the slice is a value of its own that shares nothing with its queue, and a select after it reads it;
- on the left-hand side of an assignment a slice gives the elements at the indices from its low to its high bound, `$` in a bound naming the last element when the write happens, those of a right-hand side of as many elements, from a pattern, a queue, a slice, a fixed-size array or a dynamic array, each converted to the element type without truncating the outer source length, and charged together to the width limit by the net change in width, in a constant function on a local, an argument, a member of a struct, an element of an array and a queue inside a queue;
- a slice that reaches past the elements the queue holds, whose bounds are reversed or that takes a right-hand side of another number of elements than it names, a slice by a compound assignment, by `++`, with a select after it, and a slice a method that writes the array is called on, are reported as unsupported at the slice;
- the array query functions read the outermost dimension of either by the elements it holds (§20.7);
- `size`, `num`, `exists` and the key iterators `first`, `last`, `next` and `prev` are called on the value of an expression too, of a parenthesized expression, `(q).size()`, or of a method call, as on what a path names (Annex A.8.1), and an iterator writes the key into the variable that is its argument as it does there;
- a method that writes the array it is called on, a pop included, has no variable to write on such a value, and is reported as not read at its name.

**What is not done**

- a method that writes an array through `a select that appends` an element to a queue
- `a slice on the left-hand side` of an assignment that reaches past the elements the queue holds, whose bounds are reversed or that takes a right-hand side of another number of elements than it names
- `a $ as an operand` when a pop in an index or method argument changes the queue length before the element is used, or when a changed length would require evaluating an index or slice bound containing a call again

**Implemented by**

- `assign_pattern`
- `positional_pattern`
- `pattern_or_new`
- `new_elements`
- `selection`
- `slice_bound`
- `select`
- `select_of_value`
- `method_call`
- `check_expression_method`
- `selection_path`
- `refit`
- `store`
- `write_slice`
- `array_call`
- `array_written`
- `write_array`
- `pop_operand`
- `bare_array_write`
- `value_method_statement`
- `bare_write_target`
- `no_arguments`

**Tests**

- `tests/typing_sv.rs::dynamic_arrays_and_queues_have_values`
- `tests/typing_sv.rs::constant_functions_read_and_write_elements_of_dynamic_arrays_and_queues`
- `tests/typing_differential.rs::dynamic_arrays_and_queues_match_verilator_at_runtime`
- `tests/typing_sv.rs::queue_bounds_apply_on_assignment`
- `tests/typing_sv.rs::queue_bounds_inside_an_array_do_not_change_element_equivalence`
- `tests/typing_differential.rs::queue_bounds_match_verilator_at_runtime`
- `tests/typing_sv.rs::methods_write_a_queue_and_a_dynamic_array_in_a_constant_function`
- `tests/typing_sv.rs::methods_that_write_an_array_report_what_is_not_read`
- `tests/typing_sv.rs::methods_that_write_an_array_do_not_write_a_const_variable`
- `tests/typing_sv.rs::methods_that_write_an_array_count_against_the_width_limit`
- `tests/typing_sv.rs::a_pop_outside_a_constant_function_is_reported_as_unsupported`
- `tests/typing_differential.rs::methods_that_write_an_array_match_verilator_at_runtime`
- `tests/typing_sv.rs::dollar_as_an_operand_counts_from_the_last_element_of_a_queue`
- `tests/typing_sv.rs::a_queue_write_counts_from_the_last_element_after_a_pop`
- `tests/typing_sv.rs::a_queue_write_refits_nested_selects_without_repeating_a_pop`
- `tests/typing_sv.rs::a_queue_slice_write_refits_only_the_bound_computed_from_the_last_element`
- `tests/typing_sv.rs::a_plain_queue_write_checks_the_destination_at_the_write`
- `tests/typing_sv.rs::a_member_named_as_a_pop_is_read_again_and_a_pop_is_not`
- `tests/elaboration.rs::queue_writes_after_a_pop_select_a_parameter_and_a_generate_branch`
- `tests/typing_sv.rs::dollar_as_an_operand_reports_what_it_does_not_read`
- `tests/typing_differential.rs::dollar_as_an_operand_of_a_queue_index_matches_verilator_at_runtime`
- `tests/typing_differential.rs::a_compound_queue_write_with_a_second_read_on_the_right`
- `tests/typing_differential.rs::a_queue_slice_write_whose_other_bound_reads_the_popped_queue`
- `tests/typing_sv.rs::a_pop_as_an_operand_of_a_larger_expression_is_read_where_it_is_written`
- `tests/typing_sv.rs::a_pop_as_an_operand_is_typed_where_no_value_is_read`
- `tests/typing_differential.rs::pops_as_operands_of_a_larger_expression_match_verilator_at_runtime`
- `tests/typing_sv.rs::methods_that_write_an_array_are_read_without_parentheses`
- `tests/typing_sv.rs::a_method_without_parentheses_is_checked_as_the_call_with_them_is`
- `tests/typing_differential.rs::methods_that_write_an_array_without_parentheses_match_verilator_at_runtime`
- `tests/typing_differential.rs::methods_without_parentheses_match_both_references_at_runtime`
- `tests/typing_sv.rs::a_method_that_gives_a_value_is_called_as_a_statement_without_its_parentheses`
- `tests/typing_differential.rs::methods_that_give_a_value_without_parentheses_match_verilator_at_runtime`
- `tests/typing_differential.rs::size_without_parentheses_matches_both_references_at_runtime`
- `tests/typing_sv.rs::new_gives_a_dynamic_array_its_elements_in_a_constant_function`
- `tests/typing_sv.rs::the_value_in_parentheses_of_new_gives_the_elements_their_values`
- `tests/typing_sv.rs::new_reports_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::new_is_typed_where_a_runtime_variable_is_initialized`
- `tests/typing_sv.rs::a_dynamic_array_initializer_is_bounded_in_depth`
- `tests/typing_differential.rs::new_gives_a_dynamic_array_its_elements_as_both_references_do_at_runtime`
- `tests/typing_differential.rs::the_last_element_of_a_queue_and_the_other_forms_of_new_match_verilator_at_runtime`
- `tests/typing_sv.rs::the_last_element_of_a_queue_is_read_through_a_dollar`
- `tests/typing_sv.rs::the_last_element_of_a_queue_is_written_through_a_dollar`
- `tests/typing_sv.rs::a_dollar_names_no_element_of_another_array`
- `tests/typing_sv.rs::a_slice_of_a_queue_gives_the_elements_a_range_names`
- `tests/typing_sv.rs::a_slice_of_a_queue_reports_what_breaks_a_rule_where_it_is_written`
- `tests/typing_differential.rs::queue_slices_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_slice_of_a_queue_is_written_by_an_assignment`
- `tests/typing_sv.rs::a_written_slice_of_a_queue_updates_the_width_budget`
- `tests/typing_differential.rs::queue_slices_written_match_verilator_at_runtime`
- `tests/typing_sv.rs::array_queries_read_the_elements_a_dynamic_array_or_a_queue_holds`
- `tests/typing_differential.rs::array_queries_of_dynamic_arrays_and_queues_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_method_is_called_on_the_value_of_an_expression_in_a_constant_function`
- `tests/typing_sv.rs::a_method_on_the_value_of_an_expression_is_checked_where_its_statement_does_not_run`
- `tests/typing_differential.rs::methods_on_the_value_of_an_expression_match_verilator_at_runtime`

### 1800-2017 §7.8, §7.9

**Rules**

- An associative array holds the entries a write gives it by key, and none until then, in a constant function: a local, an argument, a member of a struct and an element of an array, indexed by a string, by an integral type, by an enum and by the wildcard `*`.
- A key is read in the index type, as an assignment converts it, and integral keys of a wildcard array name the same entry when their unsigned bit patterns agree after zero extension (§7.8.1).
- A read takes the element of its key, or, where no write gave it one, the value the `default` of an assignment pattern gave the array and else the default value of the element type, and adds no entry.
- A write gives the key an entry, or replaces its element, converted to the element type;
- a compound assignment and `++` read the element first, as a read does where the array holds none for the key;
- a select inside the element and a member of a struct element give the entry its element and leave the rest of a new one what a read of the key took;
- and an array an entry holds takes the methods that write it and a `new` (§7.5.1, §7.10.2).
- A whole array assigned to another, or passed as an `input` argument, is a copy that shares nothing.
- An assignment pattern gives the array its entries (§10.9): each `key: value` entry gives its key an entry, the key a constant read as an index is and the value in the element type, in the order the entries are written, by an assignment, in the initializer of a local and in a local parameter, and the empty pattern none.
- A `default: value` entry gives no key an entry: `num`, `exists`, the methods that find a key, `foreach` and `==` see the entries alone, `delete` leaves the value, a copy of the array and an `input` argument take it, and a pattern without one ends it.
- `num` and `size` give the number of entries (§7.9.1), each an `int`, with or without its parentheses, in a constant function and of a local parameter, and as a statement of a constant function without them, `a.num;` and `void'(a.size);`, the value done without (Annex A.8.2; §13.4), `exists` whether a key names one, and `delete`, a statement or `void'( ... )`, removes the entry its key names or every entry, and every entry without its parentheses too (Annex A.8.2), a `const` array refusing either spelling;
- the key of a method is read as an index is, and shall be integral for `*`.
- A key that is not known names no entry: a read takes the default and a write gives none a value;
- converted to a two-state index type it takes its `x` and `z` as 0, as any conversion to a two-state type does (§6.3.2).
- Each entry counts against the width limit by the bits of its key and of its element, and a `delete` gives them back;
- the value of a `default` counts as an element without a key.
- The methods that find a key, `first`, `last`, `next` and `prev`, write the key they find into the variable that is their argument and give 1, or give 0 and leave the variable as it is where there is none;
- where the argument is of an integral type smaller than the index type they give -1 in place of 1 and the argument takes the key truncated to fit it, the two types deciding whether or not the key found fits (§7.9.8): `first` the smallest key of the array and `last` the largest, `next` the smallest key greater than the value the argument reads and `prev` the largest key smaller than it, the value needing to be no key;
- two strings come in the order of their characters and two integral values in the order of their size with the signedness of the index type, an enum by its base type.
- The argument is a variable of the function, or a member or an element of one, of a type the key is assignment-compatible with;
- another value, one of another type and a `const` one are errors at the argument.
- A bit-select or a part-select of a packed variable, a dimension of a packed array and a member of a packed struct select bits, which the `ref` formal of §7.8.2 does not take (§13.5.2): each is an error at the argument in a constant function and in the initializer of a runtime variable, as Verilator at 5.050, the build on the measuring host, refuses each of them.
- The rule also applies after a resolved qualified name such as `p::k`.
- Verilator 5.054 accepts the whole qualified variable and reports a selection of its packed bits for each of the four methods.
- The call is read as a statement, as `void'( ... )`, and as an operand of an assignment, a `return` or a condition.
- A `foreach` over one runs its body once for each key the array holds when the loop starts, in that order (§12.7.3);
- the loop variable has the index type, belongs to the loop alone, and takes each key in turn whatever the body assigns it, a second loop variable iterates the dimensions of the element, and an array that holds no entry runs no pass;
- the loop over the keys of an associative array in a dimension after the first the loop variables name runs at each pass of the loop before, over the keys the element the loop variables before it select holds when that loop starts, in the order of the index type and with the loop variable of that type, whatever the dimension before it is and for as many levels as the array has.
- An array with the wildcard index type `*` shall not be used in a `foreach` or with a method that gives an index (§7.8.1), its keys having no one type for the variable that takes one: `first`, `last`, `next` and `prev` are errors at the method name, before their arguments are read, and a `foreach` at the loop variable of the dimension, in the first dimension the loop variables name or in one nested in another, where the function runs, in a call that is not taken and in a function the initializer of a runtime variable calls, as Verilator 5.054 refuses each;
- its elements, `num`, `size`, `exists` and `delete` are read

**Implemented by**

- `assoc_key`
- `assoc_pattern`
- `key_names`
- `entry`
- `entry_or_default`
- `delete_entries`
- `insert_default_entry`
- `array_result`
- `method_arguments`
- `key_before`
- `sorted_keys`
- `iterated_key`
- `iterator_operand`
- `iterator_target`
- `packed_selection`
- `iterator_statement`
- `foreach_keys`
- `foreach_selected`
- `loop_variable_type`
- `wildcard_index`
- `narrower_than_index`
- `bare_array_write`
- `value_method_statement`

**Tests**

- `tests/typing_sv.rs::associative_arrays_hold_the_entries_written_by_key`
- `tests/typing_sv.rs::num_exists_and_delete_read_and_write_an_associative_array`
- `tests/typing_sv.rs::associative_array_wildcard_keys_have_one_identity_in_either_write_order`
- `tests/typing_sv.rs::associative_array_exists_observes_its_argument_side_effects`
- `tests/typing_sv.rs::associative_arrays_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::associative_array_writes_are_typed_where_no_value_is_read`
- `tests/typing_sv.rs::associative_arrays_count_their_entries_against_the_width_limit`
- `tests/typing_differential.rs::associative_arrays_match_verilator_at_runtime`
- `tests/typing_sv.rs::first_last_next_and_prev_find_the_keys_of_an_associative_array`
- `tests/typing_sv.rs::foreach_over_an_associative_array_takes_its_keys_in_order`
- `tests/typing_sv.rs::finding_a_key_and_foreach_are_checked_where_no_value_is_read`
- `tests/typing_sv.rs::associative_array_iterators_report_a_packed_select_as_their_argument`
- `tests/typing_sv.rs::associative_array_iterators_report_packed_selects_of_qualified_variables`
- `tests/typing_differential.rs::associative_array_iterators_match_verilator_at_runtime`
- `tests/typing_differential.rs::foreach_over_associative_arrays_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_foreach_iterates_an_associative_array_nested_in_another_dimension`
- `tests/typing_differential.rs::foreach_over_nested_associative_arrays_match_verilator_at_runtime`
- `tests/typing_sv.rs::assignment_patterns_give_an_associative_array_its_entries`
- `tests/typing_differential.rs::assignment_patterns_for_associative_arrays_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_default_entry_gives_an_associative_array_what_a_key_without_an_entry_reads`
- `tests/typing_sv.rs::associative_defaults_fill_the_parts_of_aggregate_elements`
- `tests/typing_sv.rs::associative_defaults_charge_the_completed_write_to_a_missing_key`
- `tests/typing_sv.rs::a_default_of_an_associative_array_reads_what_verilator_does_not`
- `tests/typing_differential.rs::defaults_of_associative_array_patterns_match_verilator_at_runtime`
- `tests/typing_sv.rs::size_counts_the_entries_of_an_associative_array`
- `tests/typing_differential.rs::size_of_associative_arrays_matches_verilator_at_runtime`
- `tests/typing_sv.rs::the_wildcard_index_type_takes_no_key_iterator_and_no_foreach`
- `tests/typing_differential.rs::verilator_refuses_a_key_iterator_and_a_foreach_for_the_wildcard_index_type`
- `tests/typing_sv.rs::a_key_iterator_gives_minus_one_for_an_argument_narrower_than_the_index_type`
- `tests/typing_sv.rs::methods_that_write_an_array_are_read_without_parentheses`
- `tests/typing_differential.rs::methods_that_write_an_array_without_parentheses_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_method_that_gives_a_value_is_called_as_a_statement_without_its_parentheses`

### 1800-2017 §7.12.3, §7.12.4

**Rules**

- The reduction methods `sum`, `product`, `and`, `or` and `xor` combine the elements of a fixed-size array, a dynamic array, a queue and an associative array into one value, with the operator each is named after, in a parameter initializer, a declaration range and a constant function;
- each is called by its bare name, with empty parentheses, on a receiver in parentheses and with a `with` clause (Annex A.8.2);
- the result has the type of the element, or, with a clause, the type of its expression, which is self-determined, so a sum of four-bit elements wraps at four bits and `a.sum with (int'(item))` keeps the carries;
- an associative array gives each entry it stores once, in the order of the keys, and never the value of its `default`;
- the iterator, `item` or the one identifier that is the argument, is a name of the `with` clause alone, hides a name of the scope there, and is an element of the first dimension, so a clause inside a clause reduces an array of arrays (§7.12);
- `index` and `index(1)` of the iterator is the declared index of the element of a fixed-size array, the position in a dynamic array or a queue, each an `int`, and the key of an entry in the index type (§7.12.4), and the iterator of an array with the wildcard index type `*` has none, an error at `index` (§7.8.1);
- the iterator steps through the first dimension alone, so `index(N)` for a later dimension of the array is an error at `N`, in a parameter initializer and in a statement that runs or does not, and the iterator of a `with` clause on the element gives that index, as in the `m.sum with (item.sum with (item))` of §7.12.3;
- the iterator holds a copy of its element, which a method called in the clause of a constant function writes: `pop_front` and `pop_back` of a queue the iterator is, or holds in a member or an element, with or without their parentheses, and `first`, `last`, `next` and `prev` of an associative array with the iterator, or a member or an element of it, as the variable that takes the key (§7.9.4 to §7.9.8, §7.10.2). What the clause reads after the write sees it, each element starts with its own value, and the array is as it was. §7.12 says that a side effect of the `with` expression may give unpredictable results and names none, so the copy is a choice the standard leaves open, and it is what Verilator 5.054 gives;
- the `index` of an iterator is a value and no variable, so `a.first(item.index)` is an error at the argument, as it is for `last`, `next` and `prev`;
- the operation shall be defined for what it combines: an integral value for each, a real for `sum` and `product` alone (§11.4.8), and another type is an error at the method name, or at the expression of the clause;
- an array that holds no element gives 0 in the type of the result, which the standard does not say and Verilator 5.054 gives too;
- more arguments than the one iterator, an iterator that is no identifier and an argument without a `with` clause are errors where they are written, in a statement that runs and in one that does not;
- the value may be done without in a constant function, `a.sum();` and `void'(a.sum());` (§13.4.1).

**Implemented by**

- `reduce`
- `reduction_clause`
- `projected`
- `index_of_iterator`
- `iterator_dimension`
- `names_iterator_index`
- `through_iterator`
- `children_in_scope`
- `visit_iterator`
- `value_method_statement`

**Tests**

- `tests/typing_sv.rs::reductions_combine_the_elements_of_every_unpacked_array`
- `tests/typing_sv.rs::a_reduction_has_the_type_of_the_element_or_of_its_with_clause`
- `tests/typing_sv.rs::a_reduction_gives_the_width_of_a_declaration_of_an_elaborated_design`
- `tests/typing_sv.rs::the_iterator_of_a_reduction_is_local_to_its_with_clause`
- `tests/typing_sv.rs::a_mixed_inside_selector_evaluates_a_reduction_once`
- `tests/typing_sv.rs::a_bare_reduction_before_a_select_is_checked_in_an_untaken_statement`
- `tests/typing_sv.rs::a_with_clause_on_a_function_does_not_hide_argument_reads`
- `tests/typing_sv.rs::a_reduction_can_project_a_conditional`
- `tests/typing_sv.rs::a_reduction_in_a_later_enum_initializer_opens_its_own_scope`
- `tests/typing_sv.rs::an_empty_reduction_checks_calls_without_running_the_projection`
- `tests/typing_sv.rs::a_reduction_reads_a_dynamically_sized_stream_where_a_cast_gives_its_width`
- `tests/typing_sv.rs::a_reduction_requires_a_dot_before_the_iterator_index`
- `tests/typing_sv.rs::a_reduction_keeps_its_iterator_in_a_skipped_operand`
- `tests/typing_sv.rs::a_reduction_reads_the_index_type_in_a_type_reference`
- `tests/typing_sv.rs::reductions_of_unknown_bits_of_reals_of_structs_and_of_no_element`
- `tests/typing_sv.rs::a_reduction_reports_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::a_method_writes_the_copy_the_iterator_of_a_reduction_holds`
- `tests/typing_sv.rs::a_write_through_the_iterator_of_a_reduction_is_read_by_elaboration`
- `tests/typing_differential.rs::reductions_of_unpacked_arrays_match_verilator_at_runtime`
- `tests/typing_differential.rs::writes_through_the_iterator_of_a_reduction_match_verilator_at_runtime`
- `tests/typing_differential.rs::verilator_parts_from_this_crate_on_a_write_through_an_iterator`
- `tests/typing_differential.rs::iverilog_reads_no_write_through_an_iterator`
- `tests/typing_differential.rs::verilator_parts_from_the_standard_on_a_reduction`
- `tests/typing_differential.rs::verilator_refuses_a_malformed_reduction_in_a_statement_that_does_not_run`
- `tests/typing_differential.rs::iverilog_has_no_reduction_method`
- `tests/elaboration_differential/array_reductions.rs::reductions_give_the_widths_of_a_design_as_verilator_does`

### 1800-2017 §10.9

**Rules**

- Assignment patterns: a positional pattern in an initializer gives a fixed-size unpacked array or an unpacked struct one value per element or member, and a replication `N { ... }` in one the values of its list `N` times over;
- a keyed pattern gives a fixed-size unpacked array the value of each `index: value` entry to the element its index names in the declared range, of the last matching `type: value` entry to every other element, and the value of a `default` entry to every element no other entry names, or an unpacked struct the value of each `member: value` entry to the member it names, of the last matching `type: value` entry to each member without a name key, and of a `default` entry to every other member, each in the member's declared type;
- a pattern with an explicit type, such as `row_t'{1, 2}`, constructs that type wherever an expression is allowed. Its entries are converted before the enclosing assignment or call uses the result. A typedef, type parameter, integer atom or `type(expression)` can supply the type (§10.9, A.6.7.1);
- a type key is written as a keyword, as the name of a type or as a name followed by dimensions, `T[1:0]`, and names the data type that `type ( T[1:0] )` names (§6.23);
- a pattern written as the value of an entry has the type of the element or member the entry gives a value to, and gives it a value part by part as a positional, a keyed or a `default` entry does;
- a packed struct takes the same patterns for its members, and a packed array, a vector and an integer atom type one value for each element of the first packed dimension or each bit of the atom (§6.3.2, §7.4.1), with the parts assembled into one packed value;
- a positional pattern for a dynamic array or a queue gives it as many elements as the pattern has values, the empty pattern none, as a fixed-size array (§7.5, §7.10);
- in a keyed pattern for a dynamic array or queue, the greatest explicit index determines the length. Indices are distinct nonnegative integer constants. A `default` fills gaps through that index, and a pattern containing only a default constructs an empty array. A bounded queue retains the leading elements that fit (§10.9.1, §7.10.3).
- a type key in a dynamic, queue or associative array pattern is an error at the key.
- a keyed pattern gives an associative array an entry for each `key: value` entry, in the order the entries are written, the key a constant read as an index of the array is (§7.8) and the value in the element type, and the empty pattern no entry;
- a `default: value` entry of such a pattern gives no key an entry, and its value, in the element type, is what a read of a key without an entry takes;
- each assignment-compatible value is converted to its destination type.
- An incompatible value, including a `string` default for an integral element or member, is diagnosed at the value;
- a type key and a `default` reach recursively into unmatched structures, fixed-size arrays, dynamic arrays, queues and associative arrays, and the parts of a packed value are assembled into it; a dynamic array or queue reached this way has no elements and its element type is checked once whatever the sizes inside it;
- a keyed pattern counts the values held by slots containing variable-size arrays against one limit of 1048576, including empty associative arrays and copies of whole values;
- diagnostics locate invalid counts, indices or member names, repeated names, indices or defaults, and missing values, in a nested pattern as at the top of an initializer;
- a pattern written as an actual argument of a call, as the default value of an omitted argument, or as an argument of a method, has the type of the formal argument it is passed to (§13.5), as an initializer has the type of what it initializes
- a pattern in a branch of a conditional or in a corner of a `min:typ:max` takes the type of the target of the assignment-like context around it, as a pattern at the top of the right-hand side does (§10.8): in the value of a typed parameter, of an instance override and of a `defparam`, as the value of a positional or a keyed entry of another pattern and of a tagged union expression, and in a constant function in an assignment, the initializer of a local, a `return`, an argument and the default of one. A branch beside a value that has a type of its own takes the target's, and each pattern is checked in it whichever branch the condition selects;
- a pattern that no assignment-like context gives a type has none (§10.9; §10.8 lists those contexts and admits no other), and is an error at the pattern: the value of a parameter written without a type, an operand of an operator, of `==` beside a value that has a type, of `inside`, of a concatenation, a replication or a stream, of a system function, of a select and of `type`, a condition, the selector and an item of a `case`, the right-hand side of a compound assignment, the operand of a cast, whatever the cast writes, and a branch of a conditional that is the value of a `default` entry, a default correspondence being no assignment-like context (§10.8). A pattern with its type written before it, `T'{...}`, has one wherever it stands;
- a pattern for a union, unpacked, packed or tagged, is an error at the pattern: it gives values to the elements of an array or to the members of a structure (§10.9.1, §10.9.2), and a union is neither. A `default` that reaches a member that is a union gives it its value as an assignment does, which a packed union takes and an unpacked one does not (§10.9.2);
- an assignment pattern is the target of a blocking assignment of a function body, `'{a, b} = c;` or after its type, `T'{a, b} = c;` (§10.9, A.6.7.1, A.8.5). It uses the positional notation and names at least one member. Each member is a variable, an element, a member or a select of one, or a pattern of such, of a bit-stream type (§6.24.3) that is assignment compatible with the element it takes and has as many bits. What a method gives, as `q.size` or `s.len` without parentheses, is no variable, and a member of a struct named `size` is one. A real is no bit-stream type, so it has no number of bits for a member to match, and no member takes one;
- a pattern target after a type takes the elements of that type. The written type applies to the whole right-hand side, including patterns in conditional branches and `min:typ:max` corners (§10.8). An unbased unsized literal such as `'1` fills the packed target (§5.7.1). An integral value with a width of its own must have as many bits as the packed type, and a real, which has no such number, is an error. A pattern target without a type takes the elements of the right-hand side, which has a type of its own.
- a bare pattern takes the selected queue in full, even inside an array whose unselected conditional arm has a tighter queue bound. A written queue bound is checked against the selected value (§7.10.3). A stream whose width depends on a `with` range (§11.4.14.4) is checked against the packed target before narrowing. Both checks use the value from the single evaluation of the right-hand side.
- a constant function writes through a pattern target: the right-hand side is read once, before any member is written, so `T'{b, a} = '{a, b};` swaps the two (§10.4.1), and each member then takes the element at its position, in order. The elements of a dynamic array or of a queue are counted where the write runs. A count mismatch points to the pattern that receives that array or queue, even inside another pattern, or to the member of a fixed size that takes it (§7.6). A member whose own size is in its value has as many bits as its element after the write too: elements past the bound of a queue (§7.10.3) and zero bytes of a string (§6.16) are an error at the member where an ordinary assignment drops them, and so is a value with a type of its own that the type before the pattern would shorten. Where the types alone show that no value has the size, as for a string that takes a `bit`, the error is in a statement that does not run too.
- a queue index such as `q[$-offsets.pop_front()]` in a pattern target evaluates the call once (§7.10.1, §7.10.2). An out-of-range index skips that member. If evaluating the index fails, the write stops and reports the original error.
- each rule a pattern target breaks is an error at the member, the pattern or the value that breaks it, in a statement that does not run too, and an assignment operator or an increment on a pattern target is an error at the pattern. A nonblocking assignment stays refused in a constant function (§13.4.3)

**What is not done**

- a `concatenation as a target` written as a member of a pattern target
- a pattern after its type as an `operand of a concatenation that is assigned` in a constant function, which Annex A.8.5 admits

**Implemented by**

- `assign_pattern`
- `typed_pattern`
- `pattern_value`
- `placed_values`
- `replication_count`
- `indexed_dynamic_pattern`
- `keyed_entries`
- `keyed_pattern`
- `assoc_pattern`
- `entry_or_default`
- `member_pattern`
- `type_keyed_slots`
- `fill_from_keys`
- `filled_from_keys`
- `fill_parts`
- `pattern_key`
- `type_key`
- `named_type_key`
- `packed_dimension`
- `assembled`
- `argument_typed`
- `bind_arguments`
- `give_pattern_type`
- `pattern_type`
- `pattern_in_expression`
- `reaches_assignment_pattern`
- `no_pattern_parts`
- `check_pattern_target`
- `pattern_target_source`
- `checked_assignment_source`
- `unbased_result`
- `pattern_target_elements`
- `pattern_target_member`
- `pattern_elements`
- `assign_to_pattern`
- `store_elements`

**Tests**

- `tests/typing_sv.rs::an_assignment_like_context_reaches_a_pattern_in_a_branch_or_a_corner`
- `tests/typing_sv.rs::a_pattern_in_a_branch_or_a_corner_is_checked_in_the_type_of_the_target`
- `tests/typing_sv.rs::an_assignment_pattern_with_no_type_from_its_context_is_an_error`
- `tests/typing_sv.rs::a_pattern_keeps_the_type_of_its_target_for_one_reading`
- `tests/typing_sv.rs::an_assignment_pattern_for_a_union_is_an_error`
- `tests/elaboration.rs::a_typed_parameter_reaches_a_pattern_in_a_branch_or_a_corner`
- `tests/typing_differential.rs::patterns_in_a_branch_or_a_corner_match_verilator_at_runtime`
- `tests/typing_differential.rs::verilator_gives_a_pattern_beside_an_equality_the_type_of_the_other_operand`
- `tests/typing_differential.rs::verilator_refuses_an_assignment_pattern_for_a_union`
- `tests/typing_differential.rs::verilator_refuses_an_assignment_pattern_that_nothing_gives_a_type`
- `tests/typing_differential.rs::iverilog_reads_a_positional_pattern_for_a_packed_union_as_one_for_a_structure`
- `tests/typing_sv.rs::pattern_targets_deconstruct_their_value_in_a_constant_function`
- `tests/typing_sv.rs::pattern_targets_take_the_members_of_structs_and_of_packed_values`
- `tests/typing_sv.rs::packed_pattern_targets_give_their_values_a_context`
- `tests/typing_sv.rs::nested_pattern_targets_check_names_in_source_order`
- `tests/typing_sv.rs::pattern_target_errors_locate_the_member_the_pattern_or_the_value`
- `tests/typing_sv.rs::a_pattern_target_counts_the_elements_of_a_queue_where_it_runs`
- `tests/typing_sv.rs::a_pattern_target_checks_a_queue_index_computed_from_the_last_element`
- `tests/typing_sv.rs::a_pattern_target_keeps_the_queue_the_conditional_selects`
- `tests/typing_sv.rs::a_pattern_target_preserves_selected_queues_inside_arrays`
- `tests/typing_sv.rs::a_pattern_target_checks_the_evaluated_stream_width`
- `tests/typing_sv.rs::a_pattern_target_member_takes_as_many_elements_as_it_has`
- `tests/typing_sv.rs::a_pattern_target_member_keeps_every_bit_of_its_element`
- `tests/typing_sv.rs::a_pattern_target_member_is_no_method_result`
- `tests/typing_sv.rs::a_pattern_target_takes_no_real`
- `tests/typing_sv.rs::a_nonblocking_assignment_to_a_pattern_stays_refused_in_a_constant_function`
- `tests/typing_differential.rs::typed_pattern_targets_match_verilator_at_runtime`
- `tests/typing_differential.rs::verilator_parts_from_the_standard_on_a_pattern_target`
- `tests/typing_differential.rs::verilator_parses_no_pattern_target_of_a_continuous_assignment`
- `tests/typing_differential.rs::iverilog_reads_no_pattern_target`
- `tests/typing_differential.rs::keyed_dynamic_patterns_against_the_pinned_references`
- `tests/typing_differential.rs::defaults_through_variable_size_dimensions_against_the_pinned_references`
- `tests/typing_differential.rs::packed_struct_array_defaults_are_matched_member_by_member`
- `tests/typing_sv.rs::indexed_dynamic_patterns_are_checked_in_untaken_statements`
- `tests/typing_sv.rs::indexed_dynamic_patterns_resolve_a_scoped_index_and_a_scoped_type_key`
- `tests/typing_sv.rs::a_default_reaches_into_associative_arrays`
- `tests/typing_sv.rs::associative_defaults_match_packed_struct_members`
- `tests/typing_sv.rs::empty_associative_arrays_share_the_pattern_element_limit`
- `tests/typing_sv.rs::indexed_patterns_size_dynamic_arrays_and_queues`
- `tests/typing_sv.rs::indexed_dynamic_patterns_check_keys_values_and_the_final_size`
- `tests/typing_sv.rs::indexed_dynamic_patterns_check_discarded_values_and_evaluate_defaults_once`
- `tests/typing_sv.rs::empty_array_members_do_not_charge_a_cached_pattern_default`
- `tests/typing_sv.rs::defaults_through_an_empty_dimension_check_one_element`
- `tests/typing_sv.rs::empty_arrays_a_default_would_store_are_bounded`
- `tests/typing_sv.rs::explicitly_typed_assignment_patterns_supply_their_own_context`
- `tests/typing_sv.rs::explicitly_typed_assignment_pattern_errors_locate_the_type_or_value`
- `tests/typing_sv.rs::typed_pattern_suffixes_read_the_constructed_value`
- `tests/typing_sv.rs::untaken_statements_check_the_context_of_typed_patterns`
- `tests/typing_sv.rs::untaken_typed_patterns_do_not_execute_their_entries`
- `tests/typing_differential.rs::explicitly_typed_assignment_patterns_against_verilator`
- `tests/typing_sv.rs::positional_assignment_patterns_of_array_constants`
- `tests/typing_sv.rs::replicated_assignment_patterns_of_array_constants`
- `tests/typing_sv.rs::replicated_assignment_patterns_of_struct_constants`
- `tests/typing_sv.rs::a_constant_function_initializes_a_local_array_with_a_replicated_pattern`
- `tests/typing_sv.rs::replicated_assignment_patterns_report_the_count_before_the_values`
- `tests/typing_sv.rs::replicated_assignment_patterns_type_the_initializers_of_variables`
- `tests/typing_sv.rs::replicated_assignment_patterns_charge_each_copy`
- `tests/typing_sv.rs::replicated_assignment_patterns_read_a_value_once`
- `tests/typing_sv.rs::replicated_assignment_patterns_count_a_nested_pattern_as_a_level`
- `tests/typing_sv.rs::assignment_pattern_elements_convert_to_their_declared_types`
- `tests/typing_sv.rs::declarations_check_assignment_compatibility_before_conversion`
- `tests/typing_sv.rs::positional_assignment_patterns_of_struct_constants`
- `tests/typing_sv.rs::assignment_pattern_arity_and_element_types_are_diagnosed_at_the_pattern`
- `tests/typing_sv.rs::keyed_assignment_patterns_of_array_constants`
- `tests/typing_sv.rs::a_constant_function_initializes_a_local_array_with_a_keyed_pattern`
- `tests/typing_sv.rs::type_keyed_assignment_patterns_of_array_constants`
- `tests/typing_sv.rs::a_constant_function_initializes_a_local_array_with_a_type_keyed_pattern`
- `tests/typing_sv.rs::array_pattern_keys_use_the_nearest_visible_name`
- `tests/typing_sv.rs::type_keyed_array_pattern_errors_point_at_the_key_the_value_or_the_pattern`
- `tests/typing_sv.rs::a_type_key_no_element_takes_is_not_read`
- `tests/typing_sv.rs::array_type_keys_match_aggregate_elements_as_a_whole`
- `tests/typing_sv.rs::an_exactly_typed_default_takes_a_whole_slot_that_a_type_key_reaches_into`
- `tests/typing_sv.rs::keyed_assignment_pattern_errors_point_at_the_entry_or_the_pattern`
- `tests/typing_sv.rs::keyed_assignment_patterns_require_constant_indices_inside_functions`
- `tests/typing_sv.rs::keyed_assignment_patterns_of_struct_constants`
- `tests/typing_sv.rs::a_constant_function_initializes_a_local_struct_with_a_keyed_pattern`
- `tests/typing_sv.rs::type_keyed_assignment_patterns_of_struct_constants`
- `tests/typing_sv.rs::struct_patterns_select_the_last_matching_type_key`
- `tests/typing_sv.rs::a_constant_function_initializes_a_local_struct_with_a_type_keyed_pattern`
- `tests/typing_sv.rs::type_keyed_struct_pattern_errors_point_at_the_key_the_value_or_the_pattern`
- `tests/typing_sv.rs::a_type_key_no_member_takes_is_not_read`
- `tests/typing_sv.rs::type_keys_written_with_dimensions_give_slots_of_that_type_their_values`
- `tests/typing_sv.rs::type_keys_written_with_dimensions_are_read_in_variables_and_constant_functions`
- `tests/typing_sv.rs::type_keys_written_with_dimensions_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::keyed_assignment_pattern_reads_a_struct_default_only_if_needed`
- `tests/typing_sv.rs::keyed_assignment_pattern_charges_for_the_strings_of_a_struct`
- `tests/typing_sv.rs::keyed_struct_pattern_errors_point_at_the_entry_or_the_pattern`
- `tests/typing_sv.rs::struct_pattern_keys_preserve_packed_array_types`
- `tests/typing_sv.rs::keyed_assignment_patterns_report_the_first_entry_that_breaks_a_rule`
- `tests/typing_sv.rs::keyed_assignment_patterns_charge_an_entry_before_the_next_is_read`
- `tests/typing_sv.rs::an_unused_default_is_typed_for_an_array_and_not_read_for_a_struct`
- `tests/typing_sv.rs::the_forms_of_an_assignment_pattern_are_reported_before_its_entries`
- `tests/typing_sv.rs::type_keys_and_defaults_reach_into_unnamed_array_elements`
- `tests/typing_sv.rs::type_keys_and_defaults_reach_into_unnamed_struct_members`
- `tests/typing_sv.rs::type_keys_reach_into_packed_elements_of_array_patterns`
- `tests/typing_sv.rs::a_constant_function_reads_keys_that_reach_into_aggregate_locals`
- `tests/typing_sv.rs::keys_that_reach_into_aggregate_slots_report_missing_parts_at_the_pattern`
- `tests/typing_sv.rs::assignment_patterns_type_the_initializers_of_variables`
- `tests/typing_sv.rs::nested_assignment_patterns_of_array_constants`
- `tests/typing_sv.rs::nested_assignment_patterns_of_struct_constants`
- `tests/typing_sv.rs::nested_assignment_pattern_errors_point_at_the_nested_pattern_or_its_value`
- `tests/typing_sv.rs::nested_assignment_patterns_are_bounded_in_depth`
- `tests/typing_sv.rs::a_grouped_assignment_pattern_is_bounded_in_depth`
- `tests/typing_sv.rs::dynamic_arrays_and_queues_have_values`
- `tests/typing_differential.rs::known_expressions_match_both_references`
- `tests/typing_sv.rs::positional_assignment_patterns_of_packed_struct_constants`
- `tests/typing_sv.rs::keyed_assignment_patterns_of_packed_struct_constants`
- `tests/typing_sv.rs::positional_assignment_patterns_of_vector_constants`
- `tests/typing_sv.rs::keyed_assignment_patterns_of_vector_constants`
- `tests/typing_sv.rs::packed_patterns_inside_aggregates_variables_and_constant_functions`
- `tests/typing_differential.rs::packed_positional_patterns_match_both_references`
- `tests/typing_differential.rs::ascending_vector_patterns_match_icarus_verilog`
- `tests/typing_differential.rs::keyed_and_replicated_patterns_of_packed_values_match_verilator`
- `tests/typing_sv.rs::assignment_patterns_give_an_associative_array_its_entries`
- `tests/typing_sv.rs::assignment_patterns_for_an_associative_array_read_what_verilator_does_not`
- `tests/typing_sv.rs::assignment_patterns_for_an_associative_array_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::assignment_patterns_for_an_associative_array_are_typed_where_no_value_is_read`
- `tests/typing_differential.rs::assignment_patterns_for_associative_arrays_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_default_entry_gives_an_associative_array_what_a_key_without_an_entry_reads`
- `tests/typing_sv.rs::associative_defaults_fill_the_parts_of_aggregate_elements`
- `tests/typing_sv.rs::associative_defaults_charge_the_completed_write_to_a_missing_key`
- `tests/typing_sv.rs::a_default_of_an_associative_array_reads_what_verilator_does_not`
- `tests/typing_differential.rs::defaults_of_associative_array_patterns_match_verilator_at_runtime`
- `tests/typing_sv.rs::an_assignment_pattern_is_read_as_an_argument_of_a_call`
- `tests/typing_sv.rs::an_assignment_pattern_as_an_argument_reports_what_breaks_a_rule`
- `tests/typing_sv.rs::an_assignment_pattern_as_an_argument_is_typed_where_no_value_is_read`
- `tests/typing_differential.rs::assignment_patterns_as_call_arguments_match_verilator_at_runtime`

### 1800-2017 §10.10, §7.10.4

**Rules**

- A fixed-size unpacked array, a dynamic array or a queue as the target of an assignment makes `{...}` an unpacked array concatenation. This includes initializers, parameter overrides, returns, arguments and their defaults, tagged union payloads and nondefault pattern entries (§10.8). The initializer in `new[n](...)` takes the dynamic array type (§7.5.1).
- Parentheses, the result arms of `?:` and the alternatives of `min:typ:max` pass the target on. A cast, a pattern's `default` key and the items inside the braces give no array context.
- A constant function checks unpacked concatenations even in a branch it skips. Each argument takes its own port's type. A vector concatenation alone triggers no such check, so a width guard can leave a reversed part select in it ([#1071](elaboration-coverage/disagreements/1071-reversed-select-untaken-branch.md)).
- Each item is read once at its own width. A value assignable to one element gives one element, including an entire row or associative array. An array of compatible elements gives its elements in order. Conversion follows evaluation.
- An associative source contributes its stored entries in index order (§7.8). A wildcard index orders keys as unsigned. Neither the keys nor a `default` value contribute elements.
- An empty list gives zero elements. Queue slices can supply the parts before and after an insertion or deletion. A bounded queue keeps the leading elements that fit (§7.10.3).
- Each concatenation in a conditional arm converts its elements and applies the destination bound before comparison, even in a replicated or type-keyed pattern entry. Under an ambiguous condition, arms of equal length combine element by element and queues of different lengths give an empty queue (§11.4.11).
- An associative target, a replication, an item without a self-determined type, an incompatible item and a wrong count for a fixed-size target are errors. Retained values count against the constant width limit.

**Implemented by**

- `assignment_source`
- `eval_in`
- `result_operand`
- `unpacked_concatenation`

**Tests**

- `tests/typing_sv.rs::unpacked_concatenations_join_elements_and_arrays_in_order`
- `tests/typing_sv.rs::unpacked_concatenations_keep_queue_bounds_in_shared_pattern_entries`
- `tests/typing_sv.rs::unpacked_concatenations_splice_associative_entries_in_key_order`
- `tests/typing_sv.rs::unpacked_concatenations_convert_self_determined_items`
- `tests/typing_sv.rs::unpacked_concatenations_take_their_assignment_context`
- `tests/typing_sv.rs::skipped_vector_concatenations_keep_their_vector_context`
- `tests/typing_sv.rs::unpacked_concatenations_are_checked_without_execution`
- `tests/typing_sv.rs::unpacked_concatenations_diagnose_the_item_or_the_braces`
- `tests/typing_sv.rs::unpacked_concatenations_charge_retained_elements_to_the_width_limit`
- `tests/elaboration.rs::unpacked_concatenations_initialize_parameters_and_overrides`
- `tests/elaboration.rs::guarded_vector_concatenations_in_constant_functions`
- `tests/typing_differential.rs::unpacked_concatenations_match_verilator`

### 1800-2017 §20.7

**Rules**

- `$size`, `$left`, `$right`, `$high`, `$low`, `$increment`, `$dimensions`, `$unpacked_dimensions` read a dimension of a type, dimension 1 the outermost;
- the outermost dimension of a dynamic array and of a queue is `[0:size-1]` where a value is read, by the elements the array holds (§7.5.1, §7.10.1): `$size` gives their number, `$left` and `$low` give 0, `$right` and `$high` the index of the last element and `-1` where it holds none, and `$increment` gives `-1` at every length;
- only length-dependent results of the outermost dimension read the value;
- a runtime `$size` query of a dynamic array or queue expression is typed `int` without a value, and reports an error at the argument if a constant size is required but unavailable;
- all eight queries reject a type identifier or type reference for an array with a variable-sized dimension, including queries of a fixed dimension (§20.7).
- The dimension may be any expression (Syntax 20-8): where elaboration reads the query as the design runs it, one only a run-time value gives is typed without its value, and a constant expression refuses it.
- An expression may select a fixed dimension or its outermost dynamic array or queue dimension (§20.7.1).
- A string value stands as the packed constant of its characters, one byte each and one NUL byte for none (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9), as Icarus Verilog 13.0 reads it, and only bounds that depend on its byte length read the value;
- a type named with packed dimensions after it, `T [1:0]`, is a packed array of it (A.2.2.1, §7.4.1);
- the eight functions, with `$bits` and `$clog2`, take positional arguments alone, none named and none omitted, a bare identifier and no `with` clause (Annex A.8.2), and in Verilog-2005 each of the eight is an error

**Implemented by**

- `array_query`
- `query_dimensions`
- `read_dimension`
- `query_arguments`
- `type_or_expression`

**Tests**

- `tests/typing_sv.rs::array_query_functions_read_the_dimensions`
- `tests/typing_sv.rs::array_queries_read_the_elements_a_dynamic_array_or_a_queue_holds`
- `tests/typing_sv.rs::array_queries_report_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::array_queries_type_check_runtime_size_arguments`
- `tests/typing_sv.rs::array_queries_reject_invalid_dynamic_arguments_for_every_function`
- `tests/typing_sv.rs::array_queries_read_values_only_for_length_dependent_results`
- `tests/typing_sv.rs::bits_and_array_queries_take_a_type_keyword`
- `tests/typing_sv.rs::packed_struct_arrays_keep_their_element_and_bounds`
- `tests/typing_differential.rs::known_expressions_match_both_references`
- `tests/typing_differential.rs::array_queries_of_dynamic_arrays_and_queues_match_verilator_at_runtime`
- `tests/typing_sv.rs::array_queries_of_a_string_value_read_its_bytes`
- `tests/typing_sv.rs::a_type_named_with_packed_dimensions_is_a_packed_array_of_it`
- `tests/typing_sv.rs::size_queries_refuse_a_named_argument_an_omitted_one_and_a_with_clause`
- `tests/typing_sv.rs::array_queries_require_systemverilog`

### 1800-2017 §21.3.3

**Rules**

- `$sformatf` is of the type `string`, and SystemVerilog only
- with constant arguments it has a value, in the scope and the time scale of the caller; `%m` in a constant function ends in the function's name
- its first argument is a format string whether it is a literal or not, and no other argument is one
- where no constant is required its arguments may be anything a process reads
- `%p` and `%0p` format constant values recursively (§21.2.1.7). An unpacked structure retains its member names, an array its element order, and an associative array its keys and explicit default. An unpacked tagged union prints `tagged`, the member name and any payload. An enum value with a name prints that name.

**Implemented by**

- `sformatf`

**Tests**

- `tests/sformat.rs::a_constant_sformatf_has_a_value`
- `tests/sformat.rs::pattern_format_preserves_the_shape_and_types_of_constant_values`
- `tests/typing_sv.rs::pattern_format_preserves_member_names_and_enum_identity`
- `tests/sformat.rs::a_constant_sformatf_that_cannot_be_evaluated_says_why`
- `tests/sformat.rs::sformatf_of_a_variable_elaborates_where_no_constant_is_required`
- `tests/sformat_differential.rs::destinations_and_constants_hold_what_the_references_hold`

### 1800-2017 §11.5.1

**Rules**

- Selects of a packed array and of a packed struct's members

**Implemented by**

- `selection`
- `path`

**Tests**

- `tests/typing_sv.rs::packed_structs_sum_their_members`
- `tests/typing_sv.rs::typedefs_resolve_through_the_scope`
- `tests/typing_sv.rs::selects_of_packed_struct_arrays_count_elements`
- `tests/typing_sv.rs::packed_struct_array_slices_keep_the_selected_dimension`
- `tests/typing_sv.rs::packed_arrays_of_other_elements_keep_their_element_and_bounds`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1800-2017 §11.6.1

**Rules**

- Expression bit lengths (Table 11-21), including `'1`, a cast and a time literal (a realtime)

**Implemented by**

- `type_of`

**Tests**

- `tests/typing_sv.rs::unbased_unsized_literals_fill_the_context`
- `tests/typing_sv.rs::time_literals_are_in_the_unit_of_the_scope`
- `tests/typing_sv.rs::casts_convert_to_the_cast_type`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1800-2017 §11.4.6

**Rules**

- The wildcard equality `==?` and `!=?`.
- `==` and `!=` between two values of an unpacked type, a fixed-size array, an unpacked struct, a dynamic array, a queue or an associative array, whose operands shall be of equivalent types (§6.22.2), fixed dimensions corresponding by length: each pair of elements or members compares under `==` and the results combine, so a pair that differs makes the whole differ and otherwise a pair that is ambiguous makes the whole ambiguous, an `x` or a `z` bit being equal to nothing;
- two variable-size arrays of different lengths differ;
- and two associative arrays agree when each key of one names an entry of the other whose element agrees, whatever the order of the entries.
- The bit is `bit` when each operand is of a two-state type in every part and `logic` otherwise.
- Both operands are read.
- `===` and `!==` compare the same operands part by part (§11.2.2, §11.4.5), an `x` or a `z` bit matching the same bit alone, so the bit they give is always `0` or `1`.
- The relational operators, and as operators of this row the wildcard ones, take no unpacked operand, and operands of types that are not equivalent are an error at the comparison

**Implemented by**

- `comparison`
- `unpacked_equality`
- `logical_equality`
- `wholly_two_state`
- `wildcard_eq`

**Tests**

- `tests/typing_sv.rs::wildcard_equality`
- `tests/typing_sv.rs::equality_of_unpacked_values_compares_each_part`
- `tests/typing_sv.rs::equality_of_unpacked_values_takes_equivalent_types_alone`
- `tests/typing_sv.rs::equality_of_unpacked_values_is_read_in_a_constant_function`
- `tests/typing_sv.rs::equality_of_unpacked_values_reads_both_operands`
- `tests/typing_differential.rs::equality_of_unpacked_values_match_verilator`

### 1800-2017 §11.4.7

**Rules**

- The logical implication `->` and the equivalence `<->`

**Implemented by**

- `logical`

**Tests**

- `tests/typing_sv.rs::implication_and_equivalence`

### 1800-2017 §11.4.11

**Rules**

- A conditional with equivalent unpacked branch types keeps the aggregate type and reads the branch selected by a known condition.
- Under an ambiguous condition both arms are read, as the arms of a real or a string conditional are, and compared for logical equality (§11.4.5): two arms of an unpacked type that agree give their common value;
- two arrays that differ, neither associative and both holding the same number of elements, are combined element by element: an element that agrees with the one at its position is kept, and one that does not takes what Table 7-1 gives the type of the element;
- the elements correspond by position, whatever bounds each array was declared with (§6.22.2), and the element is what one index reads (§7.4.5), so a row of a matrix and a vector are each kept or defaulted as a whole;
- every other pair of arms that differ gives what Table 7-1 gives the type itself: the default of each member of a struct (Table 6-7), and no element for an associative array and for two dynamic arrays or two queues of different lengths;
- a part with an unknown bit compares unknown, which is not equal, so two arms of one value that holds one differ, and the element that holds it takes its default.
- Under an ambiguous condition two string arms give their common value if equal and `""` otherwise (Table 7-1).
- As an extension, iapyx also converts a bare packed integral arm beside a string before applying this rule.
- A real that is no number takes the branch a nonzero real takes

**Implemented by**

- `conditional`
- `ambiguous_branches`
- `differing_arms`
- `arms_agree`
- `string_branches`
- `truth`

**Tests**

- `tests/typing_sv.rs::conditional_of_array_values_keeps_the_array_type_in_patterns`
- `tests/typing_sv.rs::an_ambiguous_condition_with_unpacked_branches_gives_the_common_value_or_the_default`
- `tests/typing_sv.rs::an_ambiguous_condition_combines_arrays_of_one_length_element_by_element`
- `tests/typing_sv.rs::an_ambiguous_condition_combines_the_arrays_of_a_constant_function_element_by_element`
- `tests/typing_sv.rs::an_ambiguous_condition_with_unpacked_branches_is_read_in_a_constant_function`
- `tests/typing_sv.rs::an_ambiguous_condition_with_unpacked_branches_reads_both_arms`
- `tests/typing_sv.rs::a_branch_of_the_string_type_makes_a_conditional_a_string`
- `tests/typing_sv.rs::a_real_that_is_no_number_takes_the_branch_a_nonzero_real_takes`

### 1800-2017 §11.4.13

**Rules**

- `inside`: integral operands at the width of the widest and with the wildcard equality, a range by its two bounds, and a string literal as the operand or as a member being the unsigned constant it stands for;
- beside a string of the string type, each member by `==` and each bound of a range by `<=`, as those operators compare the operand with it: two strings, or a string and an integral value, by their characters after the conversion an assignment to a string makes, and a range in the order Table 6-9 gives;
- what the operators do not take is an error at the operand or at the member (§6.16).
- The operand shall be singular: an unpacked array or struct is an error at the operand.
- A member that is an unpacked array is traversed down to its singular elements, and the operand is inside it when it is inside one of them;
- a range bound takes no array.
- A `$` endpoint leaves that end unbounded; a range with `$` at both ends is an error at the range. Only the finite bounds contribute to the comparison width and signedness. In `q[x inside {[lo:$]}]`, the upper endpoint stays open for every queue length.
- `case ... inside` follows the same rule (§12.5.4).
- Membership against a string uses `==` (§11.4.13), so context-determined arithmetic in an integral selector uses its own width before string conversion (§6.16).
- Verilator 5.054 uses 64 bits for `inside` and can disagree with its own `==` and `case`

**Implemented by**

- `inside`
- `inside_type`
- `compare_strings`
- `operands_of`

**Tests**

- `tests/typing_sv.rs::inside`
- `tests/typing_sv.rs::inside_unbounded_ranges`
- `tests/typing_sv.rs::inside_rejects_a_range_unbounded_on_both_sides`
- `tests/typing_sv.rs::open_range_bounds_in_a_queue_index_do_not_count_from_the_queue`
- `tests/typing_sv.rs::inside_compares_the_full_width_and_signedness`
- `tests/typing_sv.rs::inside_keeps_wildcards_on_the_set_member_beside_a_string`
- `tests/typing_sv.rs::inside_sizes_integral_members_together_beside_a_string`
- `tests/typing_sv.rs::inside_evaluates_its_selector_once_beside_a_string`
- `tests/typing_sv.rs::inside_reads_the_selector_as_a_string_at_its_own_width`
- `tests/typing_sv.rs::inside_compares_computed_selectors_with_strings_at_their_own_width`
- `tests/typing_sv.rs::inside_compares_strings_by_their_characters`
- `tests/typing_sv.rs::inside_beside_a_string_reports_what_cannot_compare`
- `tests/typing_sv.rs::inside_traverses_an_unpacked_array_member_and_rejects_an_aggregate_operand`
- `tests/typing_sv.rs::a_case_inside_traverses_an_array_item_and_rejects_an_aggregate_selector`
- `tests/typing_differential.rs::known_expressions_match_both_references`
- `tests/typing_differential.rs::inside_of_strings_match_verilator`
- `tests/typing_differential.rs::inside_of_string_literals_match_verilator`
- `tests/typing_differential.rs::inside_of_strings_in_constant_functions_match_verilator`

### 1800-2017 §11.4.14

**Rules**

- A constant streaming concatenation packs its operands in source order. An unpacked array of a fixed size gives its elements from the left bound on, and an unpacked struct its members in the order declared, each taken apart in turn (§11.4.14.1). `>>` preserves their bit order. `<<` reverses the blocks and preserves the bits within each block, including a short final block (§11.4.14.2).
- A stream that is the source of an assignment, or of an assignment-like context (§10.8), to a wider integral target is left-justified and filled with zeros on the right (§11.4.14). A cast is not such a source: it extends on the left, as Verilator does.
- Verilator 5.054 left-justifies a stream in a procedural assignment and a `return`, and extends it on the left in the value of a `localparam` and in the argument of a subroutine. Both are assignments or assignment-like contexts (§10.8), so iapyx left-justifies it there too.
- Verilator 5.054 reads a stream of an unpacked operand at run time and faults where one is the value of a constant (`Unknown node type in emitInitializerBody`); Icarus Verilog 13.0 is not compared.
- A string gives its bytes, a dynamic array and a queue their elements from index 0, and an associative array its entries in the order of its keys (§6.24.3), so the width of the stream is that of what they hold. The index type gives that order: a wildcard index orders its keys as unsigned values, whatever the signedness of each (§7.8.1). A stream inside another adds the bits it holds and none when it holds none. A whole stream that holds no bit gives one zero bit, which a target is filled with zeros from, as no value here has no bits.
- Such a stream is read as the source of an assignment, as the operand of a cast that writes a type or a size, and inside a stream that is read there (§11.4.14). The initializer of a parameter or a specparam, an argument a formal gives its type, a default of one and a `return` are such sources. What encloses the stream gives the type of the result, so a query of that type does not run the operand. A parameter or a specparam with no written type takes the type of the value instead, in a module and in a constant function (§6.20.2).
- Anywhere else no type gives the width of such a stream, and it is reported at the operand: in an operator, a concatenation, a condition of a statement or of a generate construct, a `case`, a range, an argument of a system function such as `$bits`, `$signed` or `$clog2`, and a cast that takes its type from its operand (`signed'`, `const'`). A stream whose operands all have a fixed width is read in each of these.
- The local, unpinned 5.050 build of Verilator (not the pinned 5.054) streams a queue and a dynamic array at run time and refuses a string and an associative array (`Unsupported: Stream operation on a variable of a type`); Icarus Verilog 13.0 refuses every stream. With a target as wide as the stream Verilator and iapyx agree. With a wider one they differ: for the bytes 1, 2, 3 of a queue in an assignment to 32 bits Verilator gives `00010203`, where §11.4.14 left-justifies to `01020300`, and for `int'({<<byte{v}})` of the bytes 1, 2 it gives `02010000`, where iapyx extends on the left as it does for a cast of any stream. Measured on 2027-01-01.
- The default block size is one bit. An explicit size is a positive constant integral expression or the width in bits of a simple type. A typedef or type parameter can name a packed type, a real type, or an unpacked aggregate with a fixed width.
- A range after an operand, `array with [range]`, gives the stream the elements the range names, as a slice of the array does (§11.4.14.4): one index, two bounds in the direction the array counts its elements in, or a base and a count with `+:` or `-:`. The array has one unpacked dimension and is no associative array. A fixed-size array is counted by its declared indices, from its left bound on, and a dynamic array and a queue from 0, where `$` is the last index of a queue (§7.10.1). Each bound is an integral expression read where the stream is, so a variable of a constant function can count the elements. The range gives the width of the operand and no type does, so the stream is read where a dynamically sized one is.
- When the stream is read, the indices the range names shall lie within the bounds of a fixed-size array and be nonnegative for a dynamic array or a queue (§11.4.14.4). A violation is an error at the range, as are a bound that is not known, a negative count, and two bounds against the direction a fixed-size or a dynamic array counts in. The clause asks for positive values in a dynamic array or a queue, and its own example starts at 0, `payload with [0 +: len]`, so 0 is read as an index. Past the elements a dynamic array or a queue holds, the range still gives as many elements as it names, each the value of an element that does not exist (Table 7-1), `0` in a two-state type and `x` in a four-state one.
- A count of zero names no element even if the base lies outside the array. Two bounds of a queue with the left above the right also name none (§7.10.1). A `with` range in an unselected conditional arm is never read.
- The range is read immediately before its array is streamed (§11.4.14.4): a call in the range runs first, and the stream takes the elements the array holds after it.
- For `{>>{A with [1:2]}}`, Icarus Verilog 13.0 reports a syntax error and Verilator 5.054 reports `Unsupported: with[] stream expression`. Verilator 5.054 accepts the slice `{>>{A[1:2]}}`, which failed on the unpinned 5.050 build. The differential test gives Verilator the selected elements explicitly, `{>>{A[1], A[2]}}`. Measured on 2027-01-01.

**What is not done**

- A `dynamically sized bit-stream operand` in a stream that stands anywhere else, an operand with a range after it among them, which is reported at the operand.
- A `stream as the target of an assignment` in a constant function (§11.4.14.3), which would take the stream apart into its operands, one with a range after it among them. It is reported where it stands, alone and as an operand of a concatenation that is assigned.
- `a $ in a range that holds a call`, after an operand that holds one too or where the call changes the length the queue is counted from.

**Implemented by**

- `streaming`
- `stream_slice_size`
- `stream_parts`
- `stream_with`

**Tests**

- `tests/typing_sv.rs::streaming_concatenation`
- `tests/typing_sv.rs::streaming_takes_fixed_size_unpacked_aggregates_apart`
- `tests/typing_sv.rs::streaming_takes_dynamically_sized_operands_whole`
- `tests/typing_sv.rs::a_stream_takes_associative_entries_in_the_order_of_the_index_type`
- `tests/typing_sv.rs::many_wildcard_keys_of_both_signednesses_are_read_in_one_order`
- `tests/typing_sv.rs::an_empty_nested_stream_adds_no_bit`
- `tests/typing_sv.rs::a_dynamically_sized_stream_is_not_read_as_an_operand`
- `tests/typing_sv.rs::a_condition_does_not_read_a_dynamically_sized_stream`
- `tests/typing_sv.rs::an_untyped_parameter_of_a_constant_function_keeps_every_bit_of_its_stream`
- `tests/typing_sv.rs::a_stream_of_a_typed_pattern_is_read_in_each_assignment_of_a_body`
- `tests/typing_sv.rs::a_type_query_does_not_run_a_stream_given_to_an_argument`
- `tests/elaboration.rs::a_stream_of_a_string_is_read_by_an_initializer_and_not_by_a_condition`
- `tests/elaboration.rs::streaming_a_string_takes_its_width_in_each_instance`
- `tests/elaboration.rs::a_stream_keeps_an_unparenthesized_conditional_operand`
- `tests/sdf_annotate.rs::an_increment_starts_from_the_converted_value_at_each_corner`
- `tests/typing_sv.rs::a_stream_is_left_justified_in_a_wider_assignment_target`
- `tests/typing_sv.rs::streaming_operands_that_are_not_read_are_reported_at_the_operand`
- `tests/typing_sv.rs::a_stream_as_the_target_of_an_assignment_is_reported_where_it_stands`
- `tests/typing_differential.rs::streams_of_unpacked_operands_match_verilator`
- `tests/typing_differential.rs::streams_of_dynamically_sized_operands_match_verilator`
- `tests/typing_sv.rs::a_with_range_gives_a_stream_the_elements_it_names`
- `tests/typing_sv.rs::a_with_range_names_as_many_elements_as_it_counts`
- `tests/typing_sv.rs::a_with_range_checks_bounds_only_when_elements_are_read`
- `tests/typing_sv.rs::a_with_range_is_read_before_its_array`
- `tests/typing_sv.rs::a_with_range_that_names_no_elements_of_its_array_is_an_error`
- `tests/typing_sv.rs::a_with_range_that_is_not_read_is_reported_where_it_is_written`
- `tests/elaboration.rs::a_with_range_streams_the_elements_each_instance_names`
- `tests/typing_differential.rs::with_ranges_match_verilators_stream_of_the_elements_they_name`
- `tests/typing_sv.rs::streaming_slice_sizes_use_the_bits_of_a_type`
- `tests/typing_sv.rs::invalid_streaming_slice_sizes_are_reported_at_the_size`
- `tests/elaboration.rs::streaming_uses_the_slice_type_of_each_instance`
- `tests/elaboration.rs::streaming_slice_size_cannot_skip_a_nonconstant_read`
- `tests/typing_differential.rs::known_expressions_match_both_references`

### 1800-2017 Annex A.8.1, A.8.4; §11.4.12, §11.5.1

**Rules**

- The one select after a concatenation and after a replication: a bit select, a part select and an indexed part select of the operands as one unsigned vector, unsigned and of the select's width, extended to its context as a leaf;
- a position outside the vector, and every position of an unknown index, reads `0` when every operand is two-state and `x` otherwise.
- An operand is two-state by the state its expression gives the vector, as the elaborator's evaluator reads it (§11.3.4, §6.11.2): a name, a select, a cast to a data type or a call by its type;
- a `signed'` or `unsigned'` cast by the state its operand would give a concatenation;
- an operator, a conditional (its predicate too), a nested concatenation or a replication when each of its operands is, where the arm a known condition leaves is typed and not run (§11.4.11), so an unknown bit only its evaluation would produce is not seen;
- a number literal standing as the operand never (§5.7), and inside an operator when its value holds no unknown bit;
- and an operand whose value holds an unknown bit never, even when a later operator masks it.
- The type of an operator's result has a two-state element when each operand's type has one.
- Empty braces `{}` give an unpacked array zero elements (§10.10, §10.10.2, footnote 35 of Annex A.8.1). Without an unpacked array target they are an error at the braces. A vector or string concatenation needs at least one operand (§11.4.12).
- An assignment target reaches through parentheses, the three corners of a `min:typ:max` and the result arms of a conditional (§10.8). The predicate and items inside a concatenation have their own contexts.
- A failed target type leaves its own diagnostic. A hierarchical target determines the meaning of its braces after resolution (§23.6).

**Implemented by**

- `concat`
- `replication`
- `selected`
- `operand_two_state`
- `concatenated_two_state`
- `result_vector`
- `flag`
- `empty_braces_of`
- `type_before_target`

**Tests**

- `tests/typing_sv.rs::a_select_after_a_concatenation_or_a_replication_reads_one_unsigned_vector`
- `tests/typing_sv.rs::concatenation_selects_preserve_the_state_type_of_the_operands`
- `tests/typing_sv.rs::computed_and_cast_operands_of_a_concatenation_have_the_state_type_of_their_operands`
- `tests/typing_sv.rs::computed_operands_without_a_value_take_their_state_from_their_types`
- `tests/typing_sv.rs::empty_braces_are_an_error_where_no_unpacked_array_takes_them`
- `tests/typing_sv.rs::empty_braces_an_unpacked_array_takes_are_not_reported_as_empty`
- `tests/typing_sv.rs::the_target_of_one_assignment_does_not_excuse_the_empty_braces_of_another`
- `tests/typing_differential.rs::known_expressions_match_both_references`
- `tests/typing_differential.rs::empty_braces_no_unpacked_array_takes_are_refused_as_the_references_refuse_them`

### 1800-2017 §5.6.3, §20.6.1, §20.6.2, §20.9

**Rules**

- `$typename` returns a string describing the resolved type of its argument (§20.6.1). A type parameter reflects its instance override. Variables, array indices, queue methods and function calls supply their types without being evaluated, including when the result type is `string`.
- iapyx uses the spelling of its resolved data types, including signing, dimensions and aggregate members. For example, `typedef logic [5:0] word_t` gives `logic [5:0]` for both the type and a variable declared with it. Verilator 5.054 prints `logic[5:0]` and uses scoped names for enum and struct typedefs. Icarus Verilog 13.0 rejects a parameter initialized by `$typename(4'd7)` and reports an undefined system function when called at run time.
- `$bits` of a fixed-size bit-stream expression or type, a net or a variable among them by its declared type, and of a value of the string type, 8 for each of its characters, reading the value where the type alone has no size, and of a type parameter written with a packed dimension as a packed array of it (A.2.2.1);
- a pop that is the argument of `$bits` is read for its type, and its value only where the width depends on it: of a queue of strings the element is read for its characters and removed, and of a queue of `int`, whose type has its width, nothing is read and the queue keeps its element, as Verilator 5.054 reads it at run time (§7.10.2);
- `$countones`, `$onehot`, `$onehot0`, `$isunknown`, of an integral value or of an unpacked value of bit-stream types, of a fixed size or dynamically sized: the elements of a fixed-size array from the left bound of the outermost range on, of a dynamic array or a queue from index 0 on and the stored values of an associative array, the members of a struct as declared and the characters of a string, eight bits each, give the bits of the stream, a bit that is `x` or `z` being none of them one (§6.24.3);
- `$countbits` with the control bits `'0`, `'1`, `'x` and `'z`, a control expression read by its least significant bit, and an `int` for the count;
- the bit-vector queries refuse named arguments, omitted arguments and data type keywords (Annex A.8.2), and a control of `$countbits` that is no integral value is an error at the control;
- each name is matched as written, and a name in another case is rejected at the call, in a constant function whether or not the statement runs

**Implemented by**

- `typename`
- `bits_function`
- `bit_query`
- `evaluate_parts`
- `stream_parts`
- `is_bit_stream`
- `countbits`
- `query_arguments`
- `type_or_expression`

**Tests**

- `tests/typing_sv.rs::typename_of_a_type_or_expression`
- `tests/typing_sv.rs::typename_does_not_evaluate_its_operand`
- `tests/typing_sv.rs::typename_reports_bad_calls_at_the_source`
- `tests/typing_sv.rs::typename_bounds_the_expansion_of_nested_aggregate_names`
- `tests/typing_differential.rs::typename_queries_match_verilator`
- `tests/elaboration.rs::typename_uses_the_operand_type_of_each_instance`
- `tests/typing_sv.rs::bits_requires_a_bit_stream_type`
- `tests/typing_sv.rs::bits_of_a_net_or_a_variable_reads_the_declared_type`
- `tests/typing_sv.rs::bits_of_a_string_value_count_its_characters`
- `tests/typing_differential.rs::bits_of_a_string_value_match_both_references`
- `tests/typing_differential.rs::bits_of_strings_in_constant_functions_match_verilator`
- `tests/typing_sv.rs::bits_of_a_pop_from_a_const_aggregate`
- `tests/typing_differential.rs::bits_of_a_pop_matches_verilator_at_runtime`
- `tests/typing_sv.rs::bit_query_functions`
- `tests/typing_sv.rs::countbits_counts_the_bits_a_control_bit_names`
- `tests/typing_sv.rs::countbits_typing_reports_invalid_calls`
- `tests/typing_sv.rs::countbits_typing_checks_every_control`
- `tests/typing_sv.rs::countbits_typing_reads_a_string_literal_control_both_ways`
- `tests/typing_sv.rs::countbits_typing_matches_the_name_as_written`
- `tests/typing_sv.rs::bit_vector_queries_read_a_fixed_size_unpacked_value`
- `tests/typing_sv.rs::bit_vector_queries_read_an_unpacked_value_in_a_constant_function`
- `tests/typing_sv.rs::bit_vector_queries_of_an_unpacked_value_are_typed_where_no_value_is_read`
- `tests/typing_differential.rs::isunknown_of_unpacked_values_match_verilator`
- `tests/typing_sv.rs::bit_query_typing_checks_the_types_inside_aggregate_operands`
- `tests/typing_sv.rs::bit_query_typing_reports_a_real_operand_at_the_operand`
- `tests/typing_sv.rs::bit_vector_queries_read_a_dynamically_sized_value`
- `tests/typing_sv.rs::bit_vector_queries_read_a_dynamically_sized_value_in_a_constant_function`
- `tests/typing_sv.rs::bit_vector_queries_of_a_dynamically_sized_value_are_typed_where_no_value_is_read`
- `tests/typing_differential.rs::isunknown_of_dynamically_sized_values_match_verilator_at_runtime`
- `tests/elaboration.rs::bit_queries_read_dynamically_sized_operands_in_constant_expressions`
- `tests/typing_sv.rs::bit_queries_read_a_string_literal_as_an_integral_value`
- `tests/typing_sv.rs::bit_predicates_return_a_two_state_bit_of_each_operand`
- `tests/typing_sv.rs::bit_query_typing_rejects_a_named_argument`
- `tests/typing_sv.rs::bit_query_typing_takes_one_written_argument`
- `tests/typing_sv.rs::countbits_typing_rejects_a_control_that_is_no_control_bit_at_the_control`
- `tests/typing_sv.rs::array_query_functions_read_the_dimensions`
- `tests/typing_sv.rs::bits_and_array_queries_take_a_type_keyword`
- `tests/typing_sv.rs::a_type_named_with_packed_dimensions_is_a_packed_array_of_it`
- `tests/typing_sv.rs::size_queries_refuse_a_named_argument_an_omitted_one_and_a_with_clause`
- `tests/typing_differential.rs::known_expressions_match_both_references`
- `tests/typing_sv.rs::constant_system_functions_typing_match_the_name_as_written`
- `tests/typing_sv.rs::a_misspelt_system_function_in_an_index_is_reported_whether_or_not_the_statement_runs`

### 1800-2017 §13.4

**Rules**

- Constant functions support ports in the header, default arguments, declarations with initial values, `for` with a declaration, compound assignment, `++`, and `return`.
- In a default argument, an earlier formal hides a declaration of the same name in the enclosing scope (§13.5.3, §23.9, §6.5). A constant call can use the formal's type in `$bits(P)`. Reading the formal's value in the default produces a diagnostic at the name (§13.4.3, §11.2.1), in a call that supplies the argument and in the operand of `&&`, `||` or `->` that is not read as well. A call in a function body that is typed but not run checks its defaults as a direct call does.
- a concatenation that is assigned (§10.4.1, §11.4.12; Annex A.8.5) gives each operand its bits as an assignment to the operand alone converts them: a two-state operand takes `0` for an `x` or a `z`, a signed one its bits, and an enum the bits of its base type without a cast, as an enum in an expression is of that type (§6.19.4); an operand is a variable, an element of a fixed-size array, of a dynamic array, of a queue or of an associative array, a member of a struct or of a tagged union, a byte of a string, or a select of one of these, and an index that names no element takes nothing while the bits that were its own are dropped;
- such a concatenation is the left operand of an assignment operator and of `++` and `--`, written before it or after it (§11.4.1, §11.4.2; Annex A.6.2): it is read as one unsigned vector of its operands before the right-hand side is, the operator is applied in its width, and the result is given out as an assignment gives it;
- the right-hand side of such an assignment is one for a vector of the width of the concatenation: a real is rounded, an assignment pattern is one for that vector, and a string variable or an unpacked value is an error at the right-hand side; an operand that is a real, a string, an unpacked array or struct or a slice of a queue is an error at the operand, and so is a `const` variable;
- an assignment to a member of a local struct, to a member of a struct that is an element of an array, to a member of a packed struct as a part select of its bits, to a member nested in either, with a select inside the member, by a compound assignment or `++`, and with a whole struct assigned before or after;
- an index before the member that names no element gives no member a value, and the right-hand side is still read in the member's type;
- a `foreach`: each loop variable takes, in nested loops, the indices of one dimension of an array the function names, from the left bound of its range to its right bound, over a fixed-size unpacked array of one or more dimensions, over an argument, over a constant of the scope, over a member of a struct or an element of an array a path names, and over the packed dimensions of an integral value, an integer atom type having the implicit range of its width and an enum the range of its base;
- an empty loop variable skips its dimension, fewer loop variables than dimensions iterate the first ones only, a header that names none runs the body not at all, over a dynamic array or a queue the body runs once for each element the array holds when the loop starts, and not at all over an empty one, and so do the loops over a dynamic array, a queue or the keys of an associative array in a later dimension, at the element the loop variables before them select when each loop starts, for as many levels as the array has and under a fixed-size, a dynamic, a queue or an associative dimension alike, a loop over a dimension that follows an empty loop variable being reported as unsupported at its loop variable;
- a loop variable is an `int` of its loop alone, or of the index type of an associative array, and its value at the end of a pass gives the next index, more loop variables than dimensions are an error, and a second loop variable of one name is an error at the second, a loop variable that hides the receiver name is an error at that variable, receiver subscripts see the implicit loop variables, and the header is checked even in an untaken statement or call;
- a pattern-matching case (§12.6, §12.6.1) reads its selector once. The first integral constant, wildcard (`.*`) or variable pattern (`.v`) that matches and whose optional `&&&` guard is true selects the statement. A variable takes the selector's type and value for that arm. Constant patterns compare as the items of a `case` do, at the width of the longest of the selector and the constant patterns and as unsigned when one is unsigned (§12.5), and the case keyword determines how they compare unknown bits. Icarus Verilog 13.0 and Verilator 5.054 reject this syntax before evaluation.
- a `matches` in the condition of an `if` (§12.6.2), alone or as a term joined by `&&&`, takes the same patterns as a pattern-matching case. The terms are read in order up to the first that does not hold, and the variables of a pattern are read by the terms after it and by the first branch, where they hide a local of the same name; the `else` branch and the statements after do not see them, a first branch that is a null statement included: in `if (c matches .t) ; else s`, `s` is the `else` branch. A constant that is the whole pattern compares as an item of a `case` does. Icarus Verilog 13.0 reports a syntax error for this condition.
- the predicate of a conditional operator (§12.6.3) takes the same terms, a `matches` or terms joined by `&&&`, in any expression, a constant function's or a parameter's. The variables of a pattern are read by the later terms and the first branch alone. A predicate with a term that fails is false, the later terms not run; with none that fails and one that is ambiguous it is ambiguous, and the branches combine as §11.4.11 has them. Neither Icarus Verilog 13.0 nor Verilator 5.054 reads `&&&` here, so there is no differential test.
- a structure pattern (§12.6) matches a packed or an unpacked struct member by member, nested to any depth: by position, one pattern for each member, or `member: pattern` in any order, the members left out ignored. A constant in it shall be integral and compares with its member alone, at the width of the longer of the two and as unsigned when one is unsigned, the case keyword's do-not-cares passed over. Each variable takes its member's type and value, and a name bound twice in one pattern is an error.
- a `case`, a `casez` and a `casex` compare the selector with the expressions of the arms in order and run the first arm that matches: integral expressions at the width of the longest, and as unsigned when one is unsigned; as reals when a real is among them, an integral expression read on its own (§12.5);
- beside a string each expression is read on its own, a string and an integral value compare by their characters and two integral values by their bits as unsigned values, and an `x` or a `z` bit equals no bit of a string (§12.5, §6.16);
- `casez` and `casex` pass over the bits that are do-not-cares to them in each integral expression, beside a string too (§12.5.1);
- every arm is typed before the selector is read, and a real beside a string, or an unpacked array, is an error at it;
- a `case ... inside` compares the selector with each arm as `inside` compares a member of its list, a value by the wildcard equality and a range `[low:high]` by its two bounds, the integral operands at the width and signedness they share, and runs the first arm the selector is inside;
- an arm whose comparison is unknown is not one it is inside, the arms after the one that runs are typed and not read, and the selector shall be integral or a string (§12.5.2, §11.4.13);
- a call of a function as a statement, `f(x);`, `void'(f(x));` or `f;`, runs the function as a call read for a value does, with each argument read in the type of its port, and does without the value it gives;
- a function declared `void` is called this way alone, its name having the type `void` and no value, a task and a system task are not called, and a cast to `void` as a statement of what is no call, `void'(x + 1);`, is an error at its operand, where the statement runs and where it does not (§13.4.1, A.6.10, §6.24);
- a constant system function is called as a statement, `$clog2(x);` or `void'($clog2(x));`, its arguments evaluated and its value done without, and `void'(f);` calls a function by its name alone as `f;` does (§13.4.1, Annex A.8.2);
- a method that gives a value and needs no argument, written as a statement without its parentheses (Annex A.8.2), `s.len;`, `e.next;`, `q.size;` and `P.len;`, as a statement of its own and under `void'`, is read as the expression it stands in is and its value is done without, on a variable of the function, an argument, a member or an element of one, a `const` variable and a constant of the scope, where the statement runs and where it does not, and a mistake in it is reported once as the call with the parentheses is;
- a path that is a statement of its own and is one name alone, `s;`, is a call by its name of what is no task or function (A.6.10, A.8.2): an error at the name where the name is a variable of the function, an argument, a `const` variable, a constant of the function or of the scope, or a name of an enum, where the statement runs and where it does not, as Verilator 5.054 refuses it at compile time; a function is called by its name alone as before.
- a function whose return type is a string, an unpacked struct, a fixed-size unpacked array, a dynamic array, a queue or an associative array, written through a typedef or inline (§13.4.1; §6.16, §6.8, §7.4 to §7.10): `return expression;` converts the expression to the return type as an assignment does and a value of another type is an error at the expression, the variable of the function's name has the return type in the body and is assigned and read as a local of that type, and a function that ends without a `return` or an assignment to its name gives the default value of the return type;
- the call gives a value of the return type wherever an expression is read: a member, an element, a method or a select after it reads that value as it reads a constant's, an index or a key that names no element gives the default value of the element type, the value is passed whole to a formal of its type, a name that is no method and a member a struct does not have are errors at the name, a method that writes what it is called on is reported as on the value of any expression, and the call is typed where no value is read and checked where it is not taken

**Implemented by**

- `predicate_holds`
- `pattern_predicate`
- `case_matches`
- `function_return_type`
- `call_function`
- `bind_arguments`
- `frame`
- `selection_path`
- `store`
- `member_selection`
- `foreach_loop`
- `foreach_level`
- `foreach_elements`
- `foreach_keys`
- `foreach_selected`
- `foreach_dimensions`
- `case`
- `matches`
- `case_inside`
- `inside_members`
- `call_statement`
- `call_at`
- `called_function`
- `function_called_by_name`
- `value_method_statement`
- `name_alone`
- `value_alone`
- `assign_concat`
- `concat_value`

**Tests**

- `tests/typing_sv.rs::a_matches_condition_selects_a_branch_and_binds_its_variables`
- `tests/typing_sv.rs::a_matches_predicate_of_a_conditional_operator_selects_a_branch`
- `tests/typing_sv.rs::misuses_of_a_matches_predicate_of_a_conditional_operator_are_errors`
- `tests/typing_sv.rs::a_failed_matches_predicate_is_reported_once`
- `tests/typing_sv.rs::misuses_of_a_matches_condition_are_errors`
- `tests/typing_sv.rs::a_null_first_branch_of_a_matches_condition_leaves_the_else_branch`
- `tests/typing_sv.rs::a_matches_condition_stands_in_recursive_and_skipped_calls`
- `tests/typing_sv.rs::constant_functions_of_ieee_1800`
- `tests/typing_sv.rs::calls_bind_actuals_to_formals_in_both_typing_modes`
- `tests/typing_sv.rs::a_default_reads_an_earlier_argument_before_a_name_of_the_declaring_scope`
- `tests/typing_sv.rs::each_call_in_an_operand_that_is_not_run_reads_a_default_for_itself`
- `tests/typing_sv.rs::function_defaults_follow_the_declared_type`
- `tests/typing_sv.rs::nested_packed_assignments_update_only_the_selected_bits`
- `tests/typing_sv.rs::a_constant_function_assigns_a_member_of_a_struct`
- `tests/typing_sv.rs::writes_to_struct_members_report_their_target`
- `tests/typing_sv.rs::struct_member_writes_check_assignment_compatibility`
- `tests/typing_sv.rs::constant_array_writes_diagnose_values_above_the_allocation_limit`
- `tests/typing_differential.rs::struct_member_assignments_match_both_references`
- `tests/typing_sv.rs::a_concatenation_target_gives_each_operand_the_bits_of_its_type`
- `tests/typing_sv.rs::a_concatenation_target_takes_an_operator_and_a_step`
- `tests/typing_sv.rs::a_concatenation_target_reports_an_operand_or_a_source_it_cannot_take`
- `tests/typing_sv.rs::a_concatenation_target_is_typed_in_a_function_that_does_not_run`
- `tests/typing_differential.rs::concatenation_targets_under_an_operator_match_verilator`
- `tests/typing_sv.rs::a_constant_function_iterates_with_foreach`
- `tests/typing_differential.rs::foreach_loops_match_both_references`
- `tests/typing_differential.rs::foreach_loops_of_several_dimensions_match_verilator`
- `tests/typing_sv.rs::a_foreach_iterates_the_elements_of_a_dynamic_array_and_a_queue`
- `tests/typing_sv.rs::a_foreach_iterates_a_dynamic_array_or_a_queue_nested_in_another_dimension`
- `tests/typing_sv.rs::foreach_headers_are_checked_without_executing_the_loop_or_call`
- `tests/typing_sv.rs::a_constant_function_reports_a_jump_outside_a_loop_and_a_return_without_a_value`
- `tests/typing_differential.rs::foreach_over_nested_dynamic_arrays_and_queues_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_foreach_iterates_an_associative_array_nested_in_another_dimension`
- `tests/typing_differential.rs::foreach_over_nested_associative_arrays_match_verilator_at_runtime`
- `tests/typing_sv.rs::a_case_selects_by_a_string_in_a_constant_function`
- `tests/typing_sv.rs::a_string_case_reports_the_arm_that_cannot_compare`
- `tests/typing_sv.rs::a_case_with_dont_cares_passes_over_the_bits_of_each_integral_expression`
- `tests/elaboration.rs::a_case_selects_one_arm_as_a_generate_construct_and_in_a_constant_function`
- `tests/elaboration_differential.rs::a_case_of_reals_in_a_constant_function_matches_both_references`
- `tests/elaboration_differential.rs::unknown_bits_beside_a_string_in_a_case_match_as_icarus_matches_them`
- `tests/typing_sv.rs::case_rejects_a_type_name_before_selecting_an_arm`
- `tests/typing_sv.rs::a_case_inside_compares_each_arm_as_inside_does`
- `tests/typing_sv.rs::a_case_inside_reports_what_cannot_compare`
- `tests/typing_differential.rs::cases_inside_match_verilator`
- `tests/elaboration.rs::pattern_case_constants_use_the_parameters_of_each_instance`
- `tests/typing_sv.rs::case_matches_selects_the_first_matching_pattern_with_a_true_guard`
- `tests/typing_sv.rs::case_pattern_constants_compare_as_case_items_do`
- `tests/typing_sv.rs::case_pattern_variables_have_the_selectors_type_and_live_in_one_arm`
- `tests/typing_sv.rs::case_pattern_types_and_constants_are_checked_even_in_untaken_arms`
- `tests/typing_sv.rs::structure_patterns_match_member_by_member`
- `tests/typing_sv.rs::structure_patterns_are_checked_against_the_selectors_type`
- `tests/typing_sv.rs::a_signed_member_does_not_make_its_packed_struct_signed`
- `tests/typing_sv.rs::a_tagged_pattern_of_no_tagged_union_is_an_error_at_the_pattern`
- `tests/typing_differential.rs::case_patterns_against_the_pinned_references`
- `tests/typing_differential.rs::cases_of_strings_match_verilator`
- `tests/typing_sv.rs::a_call_of_a_function_is_a_statement_of_a_constant_function`
- `tests/typing_sv.rs::call_statements_of_a_constant_function_report_what_breaks_a_rule`
- `tests/typing_sv.rs::call_statements_are_typed_where_no_value_is_read`
- `tests/typing_sv.rs::a_method_that_gives_a_value_is_called_as_a_statement_without_its_parentheses`
- `tests/typing_sv.rs::a_name_alone_in_a_statement_of_a_constant_function`
- `tests/typing_differential.rs::methods_that_give_a_value_without_parentheses_match_verilator_at_runtime`
- `tests/typing_differential.rs::size_without_parentheses_matches_both_references_at_runtime`
- `tests/typing_differential.rs::the_references_refuse_a_name_alone_in_a_statement`
- `tests/typing_sv.rs::a_constant_function_reports_a_name_declared_twice_in_one_scope`
- `tests/typing_sv.rs::a_constant_function_returns_a_string`
- `tests/typing_sv.rs::a_constant_function_returns_a_struct_or_an_array`
- `tests/typing_sv.rs::a_constant_function_returns_a_queue_a_dynamic_array_or_an_associative_array`
- `tests/typing_sv.rs::a_function_that_returns_an_aggregate_reports_what_breaks_a_rule_where_it_is_written`
- `tests/typing_sv.rs::a_function_that_returns_an_aggregate_is_checked_where_nothing_runs`
- `tests/typing_sv.rs::a_function_that_returns_an_aggregate_is_typed_by_its_return_type`
- `tests/typing_differential.rs::functions_that_return_an_aggregate_match_verilator_at_runtime`
- `tests/typing_differential.rs::names_declared_afresh_in_a_function_match_both_references`

### 1800-2017 §6.23

**Rules**

- A type reference in a declaration or cast takes the self-determined type of an unevaluated expression or the data type written as its operand.
- It preserves declared bounds, signing and aggregate identity.
- Hierarchical names and elements of dynamic objects are illegal in the expression.
- Two type references are compared by `==` and `!=`, and by `===` and `!==` alike, in a constant expression, in a constant function and in the initializer of a variable, to one `bit`: for `==` and `===`, `1` when the two types match under §6.22.1, as a type key of an assignment pattern matches, and `0` otherwise.
- A `case` whose selector and items are all type references selects the first arm that holds a type matching the selector's, else the `default`, else nothing, as a generate construct (§27.5) and as a statement of a constant function; there `casez` and `casex` select as `case` does.
- Each operand gives the type of its expression and no value is read.
- A type reference beside another operator, `==?` and `!=?` among them, or beside an operand that is not a type reference, is an error at the type reference or at that operand, and so is one anywhere else in an expression.
- A type reference beside a value in a `case` is an error whichever item would match: at the item that is not one where the selector is a type reference, and at the type reference where the selector is a value.

**Implemented by**

- `type_reference`
- `path`
- `selection`
- `type_comparison`
- `type_reference_in`
- `compared_type`
- `case_of_types`
- `binary`
- `matches_type`

**Tests**

- `tests/typing_sv.rs::type_references_use_the_operand_type_without_reading_its_value`
- `tests/typing_sv.rs::type_references_preserve_array_bounds_members_and_enum_identity`
- `tests/typing_sv.rs::type_reference_errors_point_to_the_invalid_operand_or_declaration`
- `tests/typing_sv.rs::type_references_compare_by_the_matching_rules`
- `tests/typing_sv.rs::a_type_comparison_reads_no_value_and_stands_in_a_constant_expression`
- `tests/typing_sv.rs::a_type_reference_is_compared_with_another_by_equality_alone`
- `tests/typing_differential.rs::type_reference_declarations_match_verilator`
- `tests/typing_differential.rs::type_reference_comparisons_match_verilator`
- `tests/elaboration.rs::a_case_equality_of_type_references_is_read_where_an_equality_is`
- `tests/elaboration.rs::a_case_over_type_references_selects_the_first_arm_whose_type_matches`
- `tests/elaboration.rs::a_case_over_type_references_reads_the_types_of_its_instance_up_to_the_match`
- `tests/elaboration.rs::a_type_reference_beside_a_value_in_a_case_is_an_error_whichever_item_matches`
- `tests/elaboration_differential.rs::a_case_over_type_references_selects_the_arm_verilator_selects`
- `tests/elaboration_differential.rs::a_type_reference_beside_a_value_in_a_case_is_refused_beside_verilator`

### 1800-2017 §8, §25

**Rules**

- Classes, virtual classes and interfaces as types

**What is not done**

- `class`, `virtual` interface

### 1800-2017 §18

**Rules**

- Randomize and its constraints

**What is not done**

- `randomize`

### 1364-2005, 1800-2017 §4.3, §26

**Rules**

- A name or a type in another scope: a hierarchical name, a name qualified by a package

**What is not done**

- a `hierarchical name`, a `type in another scope`

## Totals

60 rows: 53 done, 4 partial, 3 not started.

## Reference disagreements

The references are Icarus Verilog 13.0 and Verilator 5.054, the versions
[`tools/oracle/pins.toml`](../tools/oracle/pins.toml) pins. Where they
disagree, the standard decides and the disagreement is recorded here.
`tests/typing_differential.rs` checks four-state expressions against
Icarus Verilog and compares the two references on their shared known-value
cases. The individual probes below name the versions they used.

### The width of an untyped parameter

A parameter with no written type has the type of its expression. Icarus
Verilog keeps what `+`, `-`, `*`, `**` and a shift carry past the width
Table 5-22 gives the expression; Verilator and this crate truncate. In an
assignment context the two agree, since the operands are extended to the
target's width before the operator runs.

| Expression, untyped | Icarus Verilog 13.0 | Verilator 5.054 and this crate |
|---|---|---|
| `8'hFF + 8'h01` | 9 bits, `0x100` | 8 bits, `0x00` |
| `8'd200 * 8'd100` | 16 bits, `20000` | 8 bits, `32` |
| `8'hFF + 8'shFF` | 9 bits | 8 bits |

IEEE 1364-2005 §5.4.1, Table 5-22, gives `max(L(i), L(j))` for
`+ - * / %`. Shifts take the width of the left operand, `L(i)`.
Integral exponentiation takes the width of its base (§5.1.1). The
differential test compares those expressions with Icarus Verilog in the
two assignment contexts alone.

### `$clog2` of a negative value

| Expression | Icarus Verilog 13.0 | Verilator 5.054 and this crate |
|---|---|---|
| `$clog2(-4'sd3)` | 32 | 4, the bits its unsigned reading needs |

IEEE 1364-2005 §17.11 defines `$clog2` for a nonnegative argument. This
crate reads the argument's bits as Verilog reads an unsigned value; such
an expression is not compared with Icarus Verilog.

### `$clog2` of a real

A real operand is rounded to the nearest integer, away from zero at a
half (IEEE 1364-2005 §4.8.2), before §17.11 is applied to it. Icarus
Verilog 13.0 counts the bits of that integer at any magnitude, and prints
`x` for a NaN or an infinity, which name no integer. Verilator 5.054
agrees with it for an operand below 2^32, reads other values from 2^32
on, `0` for most of them, and `0` for a NaN or an infinity. Measured on
2026-12-18:

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `$clog2(0.5)`, `$clog2(1.5)`, `$clog2(2.5)`, `$clog2(3.5)` | 0, 1, 2, 2 | the same | the same |
| `$clog2(2.0**31 + 2.0**30)` | 32 | 32 | 32 |
| `$clog2(2.0**32)` | 32 | 0 | 32 |
| `$clog2(2.0**32 + 2.0)` | 33 | 1 | 33 |
| `$clog2(2.0**65)` | 65 | 0 | 65 |
| `$clog2(2.0**127)` | 127 | 0 | 127 |
| `$clog2(1e40)` | 133 | 0 | 133 |
| `$clog2(1.0/0.0)`, `$clog2(0.0/0.0)` | x | 0 | x |

This crate reads a real operand as Icarus Verilog 13.0 does. An operand
that rounds to an integer below 2^32 is compared with both references and
the others with Icarus Verilog alone, in
`tests/typing_differential.rs::clog2_of_a_real_matches_the_references`.
A negative real gives 0 here. Both references print 32 for `-2.5`, and
for `-1e40` Icarus Verilog 13.0 prints 134 and Verilator 5.054 prints 0;
the standard sets no value for a negative argument, so such a call is
compared with neither.

### A literal wider than 32 bits

| Literal, untyped | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `5000000000` | 34 bits, `5000000000` | 33 bits, `-3589934592` | 32 bits, `705032704` |
| `'h1_0000_0000` | 34 bits, `4294967296` | 32 bits, `0` | 36 bits, `4294967296` |
| `'d4294967296` | 33 bits, `4294967296` | 33 bits, `4294967296` | 33 bits, `4294967296` |
| `'d4_294_967_297` | 33 bits, `4294967297` | 33 bits, `4294967297` | 33 bits, `4294967297` |
| `'d8589934593` | 34 bits, `8589934593` | 34 bits, `8589934593` | 34 bits, `8589934593` |
| `'d18446744073709551615` | 64 bits, `18446744073709551615` | 64 bits, `18446744073709551615` | 64 bits, `18446744073709551615` |
| `'sd4294967296` | 34 bits, `4294967296` | 33 bits, `-4294967296` | 33 bits, `-4294967296` |

Table 5-22 gives an unsized constant number the width of an integer, 32
bits, and this crate truncates the decimal literal to it. An unsized based
number is at least 32 bits and as wide as its digits (IEEE 1800-2017
§5.7.1). For the hexadecimal literal above, the crate and Icarus Verilog
agree on the value, and Verilator truncates. For an unsigned based decimal
(`'d`), all three preserve the magnitude. A signed based decimal (`'sd`)
takes that same width and interprets its highest bit as the sign, as
Verilator does; Icarus adds a clear sign bit in the example above.
The based decimal measurements were taken on 2026-12-19 using untyped
parameters printed with `%0d` and `$bits`. The differential test
`tests/typing_differential.rs::known_expressions_match_both_references`
also compares the unsigned based decimals with both references.
A literal in a constant expression of elaboration, a parameter initializer,
a range bound or a generate condition, is read by the same evaluator, so
elaboration gives these values too; so, since #539, is the decimal a
process expression or a net declaration assignment lowers, through the
evaluator's reader, `decimal`. What each reference prints for a decimal
past 32 bits, in a constant expression and in an assignment, is in
[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).

### The size of a real variable

For `real r;`, Icarus Verilog 13.0 reports 1 for `$bits(r)` and
Verilator 5.054 reports 64. IEEE 1800-2017 §20.6.2 restricts the argument to the
bit-stream types defined in §6.24.3. That list excludes real types, so
iapyx diagnoses the call. `$realtobits(r)` gives its 64-bit encoding.

For a net or a variable of a fixed-size type, both references read the
declared type and do not evaluate the operand: Icarus Verilog 13.0 and
Verilator 5.054 both print `8` for `$bits(n)` of `wire [7:0] n`, `5` for
`$bits(v)` of `logic [4:0] v`, `3` for `$bits(n[3:1])` and `13` for
`$bits({n, v})`, measured on 2026-12-18. `bits_function` answers the same
here, alone, selected, concatenated, as an unpacked array and for an
integer atom type. Elaboration reads that type for a `$bits` operand that
names a net, a variable or a specparam in a parameter initializer, a
declaration range, a generate condition, an instance override or a
defparam, where its own evaluator reads a value and cannot read one of
those; what each reference does there, with a real, a string or an
undeclared operand, is in
[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).

### The operand of a bit-vector query

IEEE 1800-2017 §20.9 takes a bit-stream expression, and §6.24.3 counts an
unpacked array of bit-stream types among the bit-stream types and
excludes the real types; a value of the string type is of no fixed size.
`$bits` of a value of the string type reads the value, 8 for each of its
characters, as both references read it; the type `string` alone has no
size and is an error as it is for the queries below (see
[A string in `$bits`, `inside` and `case`](#a-string-in-bits-inside-and-case)).

`$countones`, `$onehot`, `$onehot0`, `$isunknown` and `$countbits` read an
unpacked value of bit-stream types, of a fixed size or dynamically sized,
as one stream. Each array element and struct member contributes its bits
recursively, including each stored value of an associative array. Each
character of a string contributes eight bits. An empty
one holds no bit, so `$onehot0` gives 1 of it and the others 0.
`$countones` counts the bits that are one,
`$onehot` asks whether exactly one is and `$onehot0` whether at most one
is, `$isunknown` whether any is `x` or `z`, and `$countbits` counts the
bits of its control values; a bit that is `x` or `z` is none of them one,
as of an integral operand. The result has the type it has of an integral
operand, `int` for the counts and one `bit` for the rest, and is read
in a constant, in a constant function and as an operand of a larger
expression; where no value is read, the type alone is given. Measured on
2026-12-18 and 2026-12-21:

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `$countones(A)` of `localparam int A[2] = '{1, 2}` | does not read the array parameter; of an unpacked array variable, `` `$countones`'s argument must be numeric. `` | rejects: `Operator COUNTONES expects a numeric LHS operand, but it has data type 'int$[0:1]'`, with `ONEHOT`, `ONEHOT0` and `COUNTBITS` for `$onehot`, `$onehot0` and `$countbits`; `$isunknown(A)` reads `0` | 2; `$isunknown(A)` is 0 |
| `$isunknown(B)`, `$isunknown(L)`, `$isunknown(M)` and `$isunknown(S)` for `byte B[3]`, `logic L[2]` holding an `x`, `int M[2][2]` and a struct of a `byte` and a `bit [3:0]`, in a function and in an `initial` block | refuses the call: `` `$isunknown`'s argument must be numeric. ``; a struct is `sorry: Unpacked structs not supported.` | reads `0` for each, an `x` being 0 there | 0, 1, 0 and 0 |
| `$countbits(1.5, '1)` and `$countones(1.5)` | rejects the parameter initializer | accepts with `REALCVT` at the operand and reads `1` | an error at `1.5`: `` `$countbits` requires a bit-stream expression `` |
| `$countones(S)`, `$countbits(S, '1)`, `$onehot(S)`, `$onehot0(S)` and `$isunknown(S)` of `localparam string S = "ab"` | rejects each: `constant function $countones() does not support a string argument (1).`, with the query's name | rejects the four others: `Operator COUNTONES expects a numeric LHS operand, but it has data type 'string' (IEEE 1800-2023 11.3)`, with `COUNTBITS`, `ONEHOT` and `ONEHOT0` for the others; `$countbits` and `$countones` also stop it with an internal error, `Number operation called with non-logic (double or string) argument`; `$isunknown(S)` reads `0`, of a parameter, of a string literal and of `""` | 6, 6, 0, 0 and 0 |
| `$countones(q)` of `int q[$] = '{1, 2}` and `$countones(d)` of `int d[] = '{3, 5}` in a constant function, and `$isunknown` of a queue, a dynamic array, an associative array and a string in an `initial` block | parses the queue, the dynamic array and the strings and refuses each call, in a function body and in an `initial` block: `` `$countones`'s argument must be numeric. `` and `` `$isunknown`'s argument must be numeric. ``; an associative array is `syntax error` | rejects the counts: `Operator COUNTONES expects a numeric LHS operand, but it has data type 'int$[$]'`, with `'int$[]'` for a dynamic array, `'string'` for a string and `'string$[0:1]'` for an array of strings; where a constant is needed, a call that names a queue or a dynamic array is `Expecting expression to be constant`, its `Location of non-constant CONSQUEUE`; at run time `$isunknown` reads `0` of each | 2 and 4; `$isunknown` is 0 of each |

A string literal is an unsigned integral constant (§5.9). No reference
reads a count of a dynamically sized bit-stream, and Verilator 5.054 reads
`$isunknown` of one in its two-state world alone: a string holds no
unknown bit, and the counts and the unknown bits of the other kinds are
checked against the standard in `tests/typing_sv.rs` alone.
`tests/typing_differential.rs::isunknown_of_dynamically_sized_values_match_verilator_at_runtime`
compares eleven cases of `$isunknown` of a string, a queue, a dynamic
array, an associative array and an aggregate that holds one, without an
unknown bit, with Verilator 5.054 at run time. All five queries visit the
stored values of an associative array directly. Their results are
independent of key order, including for wildcard indices with mixed
signed and unsigned keys. In a process expression a reference to a string
or an array of strings under a query is still reported as unsupported at
the operand, as [elaboration-coverage.md](elaboration-coverage.md) records.

No reference reads the other four queries of an unpacked value, and
Verilator 5.054 reads `$isunknown` of one in its two-state world alone. So
the counts and the unknown bits are checked against the standard in
`tests/typing_sv.rs`, and
`tests/typing_differential.rs::isunknown_of_unpacked_values_match_verilator`
compares fourteen cases of `$isunknown` over aggregates without an unknown
bit with Verilator 5.054 alone. The real operand is an error of the design
at the operand. Arrays and structs with a member or element that is not a
bit-stream type also produce a language error at the operand, including
when a nested member or element has type `real` or `chandle`. All five
bit-vector queries classify their value operands alike. An unpacked union,
including a tagged union, gives no bit stream and is an error at the operand.
[Elaboration coverage](elaboration-coverage.md) records the outcomes of
both references and of elaboration, which uses this evaluator in parameter
initializers and constant functions.

### A part-select past the declared range

For `localparam logic [7:0] V = 8'b10100101;`, `V[9:6]` is `xx10` in
this crate and in Icarus Verilog 13.0, and `0010` in Verilator 5.054, which
also warns `SELRANGE`. IEEE 1800-2017 §11.5.1 makes the bits outside the
declared range `x`, so the crate follows the standard and Icarus Verilog.

### Out-of-range and unknown selects of packed values

IEEE 1800-2017 §11.5.1 fills bits outside the declared range with `0` for
a two-state base and `x` for a four-state base. If the index contains
`x` or `z`, the fill applies to every bit of the result. The results
below use binary displays and the exact `localparam` declarations in the
[SystemVerilog typing regressions](../iapyx/tests/typing_sv.rs).

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `BB[2]`, `BY[7]` | `1` | `1` | `1` |
| `BB[7:4]` | `1010` | `1010` | `1010` |
| `BB[9]`, `BB[9:9]`, `BY[9]`, `SH[20]`, `IN[40]` | `x` | `0` | `0` |
| `BB[9:6]`, `BB[6 +: 4]` | `xx10` | `0010` | `0010` |
| `LL[9]`, `N[40]`, `T[70]` | `x` | `0` | `x` |
| `LL[9:6]`, `LL[6 +: 4]` | `xx10` | `0010` | `xx10` |
| `BY[9:8]` | `xx` | `01` | `00` |
| `IN[40:33]` | `xxxxxxxx` | `00101101` | `00000000` |
| `LO[70]` | `x` | `1` | `0` |
| `PA[3]` | unsupported parameter | `00010010` | `00010010` |
| `PA[4]` | unsupported parameter | `01111000` | `00000000` |
| `PA[5:3]` | unsupported parameter | `xxxxxxxxxxxxxxxx00010010` | `000000000000000000010010` |
| `PL[4]` | unsupported parameter | `01111000` | `xxxxxxxx` |
| `B[2]` | unsupported parameter | `0101` | `0000` |
| `BB[2'bxx]` | `x` | internal error, `toUInt with 4-state 2'bxx` | `0` |
| `LL[2'bxx]` | `x` | internal error, `toUInt with 4-state 2'bxx` | `x` |
| `IN[1'bx]` | `x` | internal error, `toUInt with 4-state 1'bx` | `0` |
| `N[1'bx]` | `x` | internal error, `toUInt with 4-state 1'bx` | `x` |
| `PA[2'bxx]` | unsupported parameter | `Selection index is constantly unknown or tristated` | `00000000` |
| `PL[2'bxx]` | unsupported parameter | `Selection index is constantly unknown or tristated` | `xxxxxxxx` |

Icarus reports “packed array parameters are not supported yet” for the
`PA`, `PL`, and `B` declarations. In a separate Icarus probe,
`bit [3:0][7:0] PA = 32'h12345678;` and `logic [3:0] index = 4;` are
variables, and `PA[index]` prints `xxxxxxxx`. Verilator warns
`SELRANGE` for the out-of-range selects except `PA[4]`, `PL[4]`, and
`B[2]`.

### A select after a bit select

IEEE 1364-2005 §5.2.1 and Annex A.8.4, and IEEE 1800-2017 §11.5.1 and
Annex A.8.4, let a second select follow an element of an unpacked array,
which is a value of a type of its own, and let a bit select follow a part
select, which leaves a vector. A bit select leaves one bit, a scalar, which
has no bit range, so no select reads it again. For `localparam [7:0] V =
8'hA5; localparam P = 1; localparam int A[2] = '{1, 2}; localparam logic
[1:0][3:0] K = 8'hA5;`:

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `A[1][5]`, `A[0][31]`, `A[1][1:0]`, `A[1][1+:2]` | does not read the parameter | `0`, `0`, `10`, `01` | the same |
| `K[1][2]`, `K[1][1:0]` | does not read the parameter | `0`, `10` | the same |
| `V[3:1][1]`, `V[3:1][1:0]` | `0`, `1`: the last select alone, `V[1]` and `V[1:0]` | `1`, `2` | `1`, `2` |
| `V[1][0]`, `V[P][0]`, `V[2 +: 1][0]`, `V[3:1][1][0]`, `A[1][5][0]`, `K[1][2][0]` | `1`, `1`, `1`, `1`, does not read the parameter: the last select alone | rejects: `Illegal bit or array select; type does not have a bit range, or bad dimension` | reports `a bit select reads one bit, which no select reads again` at the second select |

Icarus Verilog 13.0 reads only the last select of a chain, so its values
are not a reading of the construct. A scalar of a declaration keeps the
reading `elaboration-coverage.md` records for `F[0+:1]`. The same rule
selects what a constant function writes. The regression is
`tests/typing_sv.rs::a_bit_select_leaves_one_bit_which_no_select_reads_again`.

A select is read up to the widest a value may be, an indexed part select
and a fixed part select alike: `V[0+:1048576]` and `V[1048575:0]` of a
`localparam [7:0] V` are one value of 1048576 bits, and a wider select is
reported where it is written, `the select is too wide`. The regression is
`tests/typing_sv.rs::a_select_is_read_up_to_the_widest_value`.

### A select after a concatenation or a replication

IEEE 1800-2017 Annex A.8.1 lets one select follow a concatenation and a
multiple concatenation. §11.4.12 makes the operands one unsigned vector and
§11.5.1 reads the select from it as from a vector, with the default of the
type where it reaches outside. Concatenating only two-state operands produces
a two-state vector, so an out-of-range bit reads `0`. Any four-state operand
makes it read `x`. Replication preserves the state type of the operand list.
Icarus Verilog 13.0 reports a syntax error at every such select, and Verilator
5.054 reads it in the language of IEEE 1364-2005 as well, whose Annex A.8.1
takes none. The differential cases for these selects are compared with
Verilator alone in `tests/typing_differential.rs`. For `localparam [7:0] u8 = 8'hA5;` and
`localparam [3:0] u4 = 4'h3;`, so that `{u8, u4}` is `1010_0101_0011`:

| Expression | Verilator 5.054 | This crate |
|---|---|---|
| `{u8, u4}[7:4]`, `{u8, u4}[11:8]`, `{u8, u4}[5]`, `{u8, u4}[7]` | `0101`, `1010`, `0`, `0` | the same |
| `{2{u4}}[6:3]`, `{x4, u4}[6:3]` of `4'b1x01 x4` | `0110`, `x010` | the same |
| `{u8, u4}[9+:4]`, which names bit 12 | `0101`; warns `SELRANGE` | `x101` |
| `{u8, u4}[12]`, `{u8, u4}[13:11]` | `0`, `001`; warns `SELRANGE` | `x`, `xx1` |
| `{u8, u4}[0-:4]`, `{u8, u4}[-2+:4]`, which reach below bit 0 | `xxxx`, `xxxx` | `1xxx`, `11xx` |
| `{u8, u4}[-1]` | `x` | `x` |
| `{u8, u4}[1'bx]`, `{u8, u4}[1'bx+:4]` | internal error, `toUInt with 4-state 1'bx` | `x`, `xxxx` |

For `localparam bit [3:0] A = 0, B = 0;`, both this crate and Verilator
give `{A,B}[7:4]` and `{2{A}}[7:4]` the type `bit [3:0]`, and both
`[8]` reads give zero. Replacing `B` with a four-state `logic [3:0]`
changes the concatenation's part-select type to `logic [3:0]`.

Which operands count as two-state is one rule, the one the table row above
states. The typing layer applies it to every concatenation, and since
[#519](https://github.com/2AMLogic/iapyx/issues/519) the elaborator's
constant evaluator reads a concatenation, a replication and the select
after them through the typing layer wherever it reads a constant, so there
is no second reader of the rule. Each expression carries the state it gives
the operator or the concatenation it stands in:

- a name, a select of one, a cast to a data type or a call gives the state of its type,
  so `bit'(x)` is two-state where `logic'(x)` and `integer'(x)` are not,
  `$bits`, `$clog2`, `$countones` and `$countbits` are as an `int`,
  `$onehot`, `$onehot0` and `$isunknown` as a `bit`, and a constant
  function as its declared return type;
- a `signed'` or `unsigned'` cast keeps the state its operand would give a
  concatenation, including the computed state of an operator and the
  four-state classification of a bare number literal;
- an operator, a conditional (its predicate too), a nested concatenation
  or a replication is two-state when each of its operands is;
- a number literal is of a four-state type whatever its digits (§5.7), so
  it never makes the vector two-state where it stands as an operand,
  alone or in its parentheses or as the typical expression of
  `min:typ:max`, and inside an operator it is two-state when its value
  holds no unknown bit;
- an operand whose value holds an unknown bit is four-state, even when a
  later operator masks it, as `(A / 8'd0) & 8'd0` is.

For `localparam bit [7:0] A = 8'h5A, B = 8'hA5` and
`logic [7:0] C = 8'h5A`, with the select `[9+:8]`, which names one bit
above the 16-bit vector `{A, B}`:

| Operand | Type | Value |
|---|---|---|
| `{A, B}`, `{A + 8'd0, B}`, `{A & 8'hFF, B}`, `{~A, B}`, `{A[7:0], B}`, `{ {A, B} }`, `{byte'(C), B}` | `bit [7:0]` | `00101101` |
| `{signed'(A + 8'd0), B}`, `{unsigned'(A + 8'd0), B}` | `bit [7:0]` | `00101101` |
| `{A ? B : A, B}` | `bit [7:0]` | `01010010` |
| `{A == B, B}`, `{bit'(8'h5A), B}`, a nine-bit vector | `bit [7:0]` | `00000000` |
| `{8'h5A, B}`, `{(8'h5A), B}`, `{(8'h01:8'h5A:8'hFF), B}`, `{C, B}`, `{signed'(8'h5A), B}` | `logic [7:0]` | `x0101101` |
| `{A + C, B}` | `logic [7:0]` | `x1011010` |
| `{A + 8'hx0, B}`, `{A / 8'd0, B}`, `{logic'(A), B}` | `logic [7:0]` | `xxxxxxxx` |
| `{(A / 8'd0) & 8'd0, B}` | `logic [7:0]` | `x0000000` |

Icarus Verilog 13.0 reports a syntax error at each such select. The
readings of Verilator 5.054, which holds no `x`, are in
[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).
The result of `inside` and of the streaming concatenation stays of a
four-state type; elaboration reads neither in a constant expression, so the
two layers have no shared reading of one.

The typing layer sees an unknown bit only where it evaluates. Typed
without evaluation, as a process expression is, `A / 8'd0` has the
two-state type of its operands, and so has the select after a
concatenation of it.

#### The arm a known condition leaves

A conditional evaluates the branch its condition selects and not the other
(IEEE 1800-2017 §11.4.11), so an unknown bit that only the branch left
would produce is not seen, whether an operator, a nested concatenation or a
call would produce it. The branch left is still typed: its width and its
signedness count for the result, and a name it does not declare is
reported. A call in this branch contributes its declared return type without
running its body. A replication count still supplies the width of the branch.
For `localparam bit Y = 1'b1, N = 1'b0;` and the `A`, `B`, `C`
and `X` above:

| Expression | Type | Value |
|---|---|---|
| `{Y ? A : (A / 8'd0), B}[9+:8]`, `{N ? (A / 8'd0) : A, B}[9+:8]` | `bit [7:0]` | `00101101` |
| `{Y ? A : {A / 8'd0}, B}[9+:8]`, `{N ? {A / 8'd0} : A, B}[9+:8]` | `bit [7:0]` | `00101101` |
| `{Y ? A : $clog2(X), B}[40+:8]`, `{N ? $clog2(X) : A, B}[40+:8]` | `bit [7:0]` | `00000000` |
| `{Y ? (A / 8'd0) : A, B}[9+:8]`, the branch selected | `bit [7:0]` | `xxxxxxxx` |
| `{Y ? A : C, B}[9+:8]`, `{N ? C : A, B}[9+:8]`, an arm of a four-state type | `logic [7:0]` | `x0101101` |

Icarus Verilog 13.0 reports a syntax error at each such select. Verilator
5.054 reads `00101101`, `00101101` and `00000000` for the first three rows
and `0xxxxxxx` and `xx101001` for the branch selected by `[9+:8]` and by
`[9:2]`: it holds no `x` outside a constant vector, so it reads the same
above a four-state arm. Elaboration reads these rows through this
evaluator, which
[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
records. Measured on 2026-12-18.

#### The state of an untyped parameter

An untyped parameter takes the type of its value (IEEE 1364-2005 §3.11;
IEEE 1800-2017 §6.20.2), so `localparam P = A + B` is `bit [7:0]` and
`P[9]` reads `0`, as a select of `A` does. A value that holds an unknown
bit gives it a four-state type, since a two-state type would turn the `x`
into `0` (§11.4.3, §6.11.2): `localparam Q = A / 8'd0` is `logic [7:0]`,
and so is an `int` result that holds an unknown bit, as `localparam N =
$clog2(X)` is `logic signed [31:0]` and `x`. A number literal is of a
four-state type, so `localparam P = A + 8'd0` is `logic [7:0]`.
`$signed(P)` and `$unsigned(P)` preserve that state. The concatenation
`{A + 8'd0, B}` and the replication `{2{A + 8'd0}}` each infer
`bit [15:0]` from the state their operands contribute. A specparam reads
the same.

Icarus Verilog 13.0 prints `xxxxxxxx` for `Q` and `x` for `N`, and so does
Verilator 5.054: both keep the unknown bits in an untyped parameter. A
select outside a parameter does not say which state either gives its type:
Icarus Verilog 13.0 reads `x` for every one, `A[15:8]` of the declared
`bit [7:0]` included, and Verilator 5.054 warns `SELRANGE` and reads the
parameter's own bits, `P[15:8]` being `11111111`. Elaboration reads these
parameters the same way, which
[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
records. Measured on 2026-12-18.

For the four-state cases in the table, Verilator warns `SELRANGE` when
a select reaches above the vector and can give a different value. Measured
on 2026-12-17. The same select after a concatenation in a constant
expression of elaboration is read through this evaluator since
[#519](https://github.com/2AMLogic/iapyx/issues/519), and a select after a
name by the elaborator's own evaluator; either way
[elaboration-coverage.md](elaboration-coverage.md) records it.

#### A replication with a count of zero

A replication with a count of zero has no bits and is legal only within a
concatenation that has an operand of a positive size (IEEE 1800-2017
§11.4.12.1). There the concatenation ignores it: it adds nothing to the
width and leaves the state type of the vector to the operands that remain,
so `{ {0{C}}, B }[8]` reads `0` where `{ {2{C}}, B }[16]` reads `x`.
Alone, alone in its own braces or in their parentheses, beside operands
that are all ignored, and as the list a replication of a positive count
repeats, it is an error; its own operands are still read, so a real among
them is reported, and a select of it is refused, as not read yet. Icarus Verilog 13.0
reads the concatenations with another operand and rejects the rest with
`Concatenation repeat may not be zero in this context`; Verilator 5.054
reads the same and rejects the rest with `Replication value of 0 is only
legal under a concatenation`. Before #519 the evaluator refused
`{ {0{u4}}, u8 }`, which the standard and both references read, and read
`{3{ {0{u4}} }}` and `{2{ {0{u4}}, {0{u4}} }}` as a vector whose type
and value had different widths. The regression is
`tests/typing_sv.rs::a_replication_with_a_count_of_zero_is_ignored_beside_an_operand_of_a_positive_size`.

### Empty braces that no unpacked array takes

`{}` is the unpacked array concatenation of no elements (IEEE 1800-2017
§10.10; footnote 35 of Annex A.8.1: it "shall not be used in any other
form of concatenation"). An unpacked array concatenation stands only as
the source of an assignment-like context (§10.8) whose target is an
unpacked array, and has no self-determined type (§10.10.2); braces
anywhere else are a vector or a string concatenation, which has at least
one operand (§11.4.12, Annex A.8.1). So empty braces that no unpacked
array takes are an error, which this crate reports at the braces. Before
#1473 it read them as a vector of no operand with no diagnostic, and
`$bits({})` as 1. Measured on 2027-01-01, each form in a module of its
own, with `iverilog -g2012` and `verilator --lint-only -Wno-fatal`:

| Form | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `int z = {};` and `logic [7:0] z = {};` in a module | `Concatenation/replication may not have zero width in this context.` | `Unsupported/Illegal: empty queue ('{}') in this assign context` | the error, at the braces |
| `int x; x = {};` in a constant function | the same error | the same error | the error, at the braces |
| `return {1'b1, {}};` in a constant function | the same error | `empty queue ('{}') in this context` | the error, at the inner braces |
| `string s = {};`, `real r = {};`, `return q == {};` for an `int q[$]` | the same error | `empty queue ('{}') in this context` | the error, at the braces |
| `return $bits({});` in a constant function | reads it: `P = 0` | `empty queue ('{}') in this context` | the error, at the braces |
| `localparam int P = {3{}};` | `syntax error` | `syntax error, unexpected '}'` | the error, at the inner braces |

The references disagree on `$bits({})`. Icarus Verilog gives the braces
no bits and prints 0; Verilator refuses them. The standard decides for
the refusal: the argument of `$bits` is a data type or an expression
(§20.6.2), the braces are no vector concatenation, which A.8.1 gives an
operand, and as an unpacked array concatenation they have no
self-determined type for the query to read and no array target. Neither 0
nor 1 is a width of theirs. The last row is a syntax error in both
references, since A.8.1 gives a replication a concatenation to repeat and
`{}` is none; this crate parses the braces and reports them as the others.

In a constant function, `q = {}` gives a queue or dynamic array zero
elements. A fixed array parameter or formal checks that count against its
declared size. A supplied argument takes the same context whether the
function or any of the operands needs hierarchy resolution. The array
rules above (§10.10) also cover defaults of formals, pattern entries and
the initializer in `new[n](...)`. A `default` entry of a
pattern is no assignment-like context (§10.8), so `'{default: {}}` is the
error whatever the pattern is for, as Verilator refuses it for an
`int q[2][$]`. What an array takes is decided for one assignment at a
time, and the condition of a conditional and the operands beside the braces
are read as anywhere else. A target named through a hierarchy, as the `u.a`
of `u.a = {};`, decides once its path resolves. The regressions are
`tests/typing_sv.rs::empty_braces_are_an_error_where_no_unpacked_array_takes_them`,
`tests/typing_sv.rs::empty_braces_an_unpacked_array_takes_are_not_reported_as_empty`,
`tests/typing_sv.rs::the_target_of_one_assignment_does_not_excuse_the_empty_braces_of_another`,
`tests/elaboration.rs::empty_braces_that_no_unpacked_array_takes_are_one_error_at_the_braces`,
`tests/elaboration.rs::what_stands_beside_the_empty_braces_of_an_array_parameter_is_still_read`,
`tests/elaboration.rs::a_hierarchical_target_decides_what_its_empty_braces_are_once_it_resolves`
and `tests/cli.rs::empty_braces_that_no_unpacked_array_takes_are_rejected_at_the_braces`,
and `tests/typing_differential.rs::empty_braces_no_unpacked_array_takes_are_refused_as_the_references_refuse_them`
runs five of the forms in both references.

### A part-select of a packed array of signed structs

For `typedef struct packed signed { logic [3:0] x; logic [3:0] y; } S;` and
`typedef S [1:0] SA;` with `localparam SA V = 16'h80F0;`, all three read an
element in its own type and the array as a whole as unsigned: `V[1]` is
-128, `V < 0` is false and `V[1] < 0` is true in Icarus Verilog 13.0, in
Verilator 5.054 and in this crate. A part-select of two elements is where
they part ways.

| Expression | Icarus Verilog 13.0 | Verilator 5.054 and this crate |
|---|---|---|
| `V[1:0]` | -32528, signed | 33008, unsigned |
| `V[0 +: 2] < 0` | true | false |

An index gives the declared element type. An ordinary or indexed slice gives
an unsigned packed array of the selected elements, including a slice of one
element (IEEE 1800-2017 §7.4.6 and §11.5.1). Icarus Verilog 13.0 misreads
packed struct array parameters and aborts on member access, so the typing
differential suite checks these expressions with Verilator alone.

For dimension queries, Verilator 5.054 keeps the element bounds of an
ordinary slice but counts bits for an indexed slice. For four-bit struct
elements declared over `[3:2]`, it gives 1 for `$size(V[3:3])` and 4 for
`$size(V[3 +: 1])`. This crate gives 1 for both, consistent with §7.4.6 and
with slang 12.2.0. For a variable base, the result type takes its right
bound from the declared dimension and its size from the slice width.
`tests/typing_sv.rs::packed_struct_array_slices_keep_the_selected_dimension`
covers both directions and the constant-function assignment path.

For a signed four-bit struct element holding `4'hA`, `t[i] /= 2.0` and
`t[i] = t[i] / 2.0` both store −3 (`4'hD`) in iapyx and Verilator 5.054.
Slang 12.2.0 stores `4'h5` with the compound assignment and `4'hD` with
the expanded assignment. The Verilator differential case returns the stored
bits through `logic [7:0]`. With a packed array of signed structs as the
function return type, Verilator infers a signed localparam from the call,
while iapyx and slang infer an unsigned localparam.

### The dimensions of a packed array of unions

For `typedef union packed { logic [3:0] u; } U;` and `typedef U [1:0] UA;`
with a variable `UA uv = 8'hA5;`, both references and this crate read the
same bounds and elements: `$left(uv)`, `$size(uv)`, `$left(uv, 2)` and
`$size(uv, 2)` are 1, 2, 3 and 4, and `uv[1]` is four bits holding `4'hA`.
They part ways on the count.

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `$dimensions(u)` | 1 | 0 | 1 |
| `$dimensions(uv)` | 2 | 1 | 2 |

IEEE 1800-2017 §7.4.1 lets a packed array repeat any packed type, with the
element's dimensions after the array's own, and §20.7 has the array query
functions read them in that order. A packed union has a single size in bits
(§7.3.1): the one bit range `[width-1:0]` that a packed struct or an
integer atom type also has, and which counts as a dimension here and in
Icarus Verilog. Verilator answers the queries of that second dimension
without counting it, so this crate reports 2.
`tests/typing_sv.rs::packed_arrays_of_other_elements_keep_their_element_and_bounds`
pins `$dimensions(uv)`, and the differential suite has no `$dimensions`
case on a union array.

An ordinary slice of a `[1:0]` array of `logic signed [3:0]` follows the
signed structs above: `SE[1:0] < 0` is false in Verilator 5.054 and in this
crate, and true in Icarus Verilog 13.0.

### Type references in declarations

IEEE 1800-2017 §6.23 permits an expression's type in a declaration or cast.
Icarus Verilog 13.0 rejects `typedef type(sample) sample_t;` at the type
reference. Verilator 5.054 accepts it and checks the bounds, widths, signs
and cast values in `type_reference_declarations_match_verilator`.
Verilator also accepts `type(sample) v;` and `typedef type(q[0]) t;` for
a queue `q`. This crate diagnoses both. Section 6.23 requires `var` for
the variable declaration and forbids elements of dynamic objects in the
operand.

The reference uses the same expression typing as the rest of the evaluator.
For two `bit [7:0]` variables, `type(a+b)` gives `bit [7:0]` here and in
Verilator 5.054, since the type of an operator's result has a two-state
element when each operand's type has one (§11.3.4). For `bit [7:0] a` and
the literal `8'd0`, `type(a+8'd0)` gives `logic [7:0]` here: a number
literal is of a four-state type whatever its digits (§5.7). Verilator
5.054 gives that expression `bit [7:0]`: `type(a + 8'd0) == type(bit
[7:0])` is `1` there and `0` here. The case is in no differential test, and
`tests/typing_sv.rs::type_references_compare_by_the_matching_rules`
records this crate's reading.

### The comparison of two type references

IEEE 1800-2017 §6.23 compares two type references by equality and
inequality, `==` and `!=`, and by case equality and case inequality, `===`
and `!==`. Footnote 40 of A.8.4 allows a type reference beside no other
operator. `type(a) == type(b)` is `1` when the two types match under
§6.22.1, as the type key of an assignment pattern matches a slot, and `0`
otherwise; `!=` gives the other bit. A type has no unknown bit, so `===`
gives what `==` gives and `!==` what `!=` gives. The result is one `bit`.
A predefined-width integer
matches the bit vector of its width, signing and state, so `type(i) ==
type(bit signed [31:0])` is `1` for an `int` and `type(i) ==
type(logic signed [31:0])` is `0`; the declared bounds count, so `bit signed
[31:0]` and `bit signed [0:31]` differ; a packed array of two dimensions is
not the vector of its width; `real` matches `realtime`; a string matches a
string; a struct or an enum matches its own declaration and the typedefs of
it; two unpacked arrays match when their dimensions and base type do, a
fixed range by its bounds; two dynamic arrays, two queues whatever bound, and
two associative arrays of the same index type match each other. Each operand
gives the type of its expression and no value is read, as in a declaration:
a variable, a select, a call that is not made and a data type. Grouping
parentheses around a reference change nothing.

Verilator 5.054 reads the comparison in a parameter initializer, in a
constant function and at run time, and the 66 cases of
`type_reference_comparisons_match_verilator` follow it alone, since Icarus
Verilog 13.0 does not parse a type reference. Verilator 5.054 makes
`shortreal` one type with `real`, so `type(r) == type(shortreal)` is `1`
there for a `real` `r` and `0` here, as for a type key. It gives a string
literal a two-state type: `type("a") == type(bit [7:0])` is `1` there and
`0` here, where a string literal is typed as the unsigned constant row §2.6
reads it as, `logic [7:0]`. That case is in no differential test. It does
not parse `(type(a)) == (type(b))`, which this crate reads. For
`type(a) == 3` it reports a syntax error; this crate reports the operand
that is not a type reference.

### A `case` over type references

The example of IEEE 1800-2017 §6.23 is a generate `case (type(bus_t))` with
the items `type(bit[12:0])` and `type(real)`. The selector and every item
are type references, and the first item whose type matches the selector's
(§6.22.1) is taken, else the `default`, else no block. Syntax 27-1 gives the
construct constant expressions, and A.8.4 lists a type reference under
`constant_primary`.

The `case` statement of a constant function selects in the same way. The
grammar does not derive it: §12.5 gives the statement an `expression`, and
A.8.4 lists no type reference under `primary`. Nor does it derive
`if (type(a) == type(b))` there. Verilator 5.054 reads both, and so does
this crate. It reads `casez` and `casex` over type references as `case`,
again as Verilator does: §12.5.1 has them pass over do-not-care bits, and a
type has none. A `casez` or a `casex` generate construct stays a syntax
error (§27.5), here and in both references.

`a_case_over_type_references_selects_the_arm_verilator_selects` compares the
arms with Verilator alone, since Icarus Verilog 13.0 does not parse a type
reference. The two part in these programs, measured on 2026-12-23:

- `case (1) 1: return 1; type(int): return 2; endcase` in a constant
  function: Verilator takes the first item and reads no later one. This crate
  reports the type reference, which §6.23 compares with another alone. Both
  refuse the same `case` as a generate construct, and both refuse a value
  among the items of a `case` over a type reference, whichever item matches.
- An item after the match that names nothing, as in a generate
  `case (type(int)) type(int): ...; type(missing): ...`: Verilator refuses
  it. This crate reads no item of a generate `case` after the match, a type
  or a value. In a constant function it reports the name.
- `case ((type(a))) (type(b)): ...`: Verilator does not parse the
  parentheses, as in a comparison.

A `case`, an `if` or an initializer over type references that is not read as
a constant, as in an `initial` block, is reported as not elaborated yet.

### Array queries with a type argument

IEEE 1800-2017 §20.7 allows a data type as the first argument. Verilator
5.054 accepts `$size(int)` and `$dimensions(int)`, returning 32 and 1.
Icarus Verilog 13.0 rejects the type argument. Given `int s;`, both
references return 32 for `$size(s)` and 1 for `$dimensions(s)`.

### The scale of time a scope declares

`localparam time T = 10ns` in a module with no `timescale` and no
`timeunit`: Icarus Verilog 13.0 keeps `0` (its default precision is one
second), Verilator 5.054 keeps `10000`. The standards leave the default to
the tool; this crate's default is `1ns / 1ps`, as Verilator's here.
A flat scope reads `timeunit` and `timeprecision` by the rule elaboration
reads them by (§3.14.2), and passes over a declaration that rule refuses,
which elaboration reports. The regression is
`tests/typing_sv.rs::a_flat_scope_and_elaboration_read_one_scale_of_time`.

### An ambiguous condition with real branches

With an unknown condition, the evaluator keeps equal real branch values
and returns 0.0 when the values differ. Icarus Verilog 13.0 returns 1.5 for
`1'bx ? 1.5 : 1.5` and 0.0 for `1'bx ? 1.5 : 2.5`. The regression also
covers an unknown condition with one integral branch converted to real.

### An ambiguous condition with string arms

IEEE 1800-2017 §11.4.11 evaluates both arms when the predicate is ambiguous
(`x` or `z`) and compares them for logical equality (§11.4.5). Equal arms
give their common value. For unequal string arms, the nonintegral rule uses
Table 7-1, whose entry for `string` is the empty string (`""`). Table 11-20
gives the bitwise merge for integral arms. With `S` and `T` both holding
`"ab"` and `U` holding `"cd"`, either ambiguous predicate yields `"ab"` for
arms `S : T` and `""` for arms `S : U`.

Section 6.16 requires a cast to convert a packed integral value to a
string. In `X ? S : string'(66)` the arms are both strings, `"ab"` and
`"B"`, so the result is `""`. The bare form `X ? S : 66` falls under the
equivalent-type requirement of §11.4.11 and the arm types differ. As an
extension, iapyx accepts a bare packed integral arm in either position and
converts it as if explicitly cast to `string`, dropping zero bytes. It then
applies the same string rule. A known predicate evaluates the selected arm.

| Conditional, of `localparam logic X = 1'bx, Z = 1'bz` and `localparam string S = "ab", T = "ab", U = "cd"` | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `X ? S : T`, `Z ? S : T`, in a parameter of the type `string` | refuses the parameter: `The expression '(X)?(S):(T)' cannot be implicitly cast to the target type.` | `ab`, `ab` | `ab`, `ab` |
| `X ? S : U`, `Z ? S : U`, in a parameter of the type `string` | refuses it the same way | `cd` for `X`, the condition reading as 0; the build stops for `Z`: `%Error-UNSUPPORTED: Unsupported: don't know how to deal with tristate logic in the conditional expression` | `""` for both predicates |
| `X ? S : 16'h6162`, `X ? 16'h6162 : S`, `X ? S : 32'h00006162`, and the same three with `Z`, in a parameter of the type `string` | refuses each | `ab` for each | `ab` for each: the byte that is 0 gives no character |
| `X ? S : 16'h6364`, `X ? S : 66`, `X ? 66 : S`, and the same three with `Z`, in a parameter of the type `string` | refuses each | `cd`, `B`, `ab` for `X`; the build stops for `Z` as above | `""` for each |
| `return X ? S : U;` in a function returning `string` | `a` and then the character 0x60, called from an initial block: the characters merged as the vector below | `cd`, for `Z` too, called from an initial block | a constant function storing the conditional in a local string returns length 0 for both predicates. Elaboration rejects the `string` return type shown here |

Icarus Verilog 13.0 merges bits in a parameter with no written type.
For both predicates it gives `16'h6X6X` for arms `S : U`,
`32'h0000XXX2` for `S : 66`, and `16'hXX6X` for `S : "a"`. Its `%s`
format prints the unknown bits as zero. Verilator 5.054 treats `X` as
zero and its handling of `Z` depends on the expression, as shown above.

The regressions are
`tests/typing_sv.rs::a_branch_of_the_string_type_makes_a_conditional_a_string`
and
`tests/elaboration.rs::an_ambiguous_string_conditional_returns_the_common_string_or_the_empty_string`.
Measured on 2026-12-20 with `iverilog -g2012` and `vvp -n`, and with
`verilator --binary --timing -Wno-fatal -Wno-lint -Wno-style --top-module top`.

### An ambiguous condition with unpacked branches

IEEE 1800-2017 §11.4.11 applies the rule of the string arms to arms of an
unpacked type: under a predicate that is `x` or `z` both arms are evaluated
and compared for logical equality (§11.4.5). Arms that agree give their
common value. What arms that differ give depends on their type.

Two arrays that are not associative and hold the same number of elements
are combined element by element. An element that matches the one at its
position is returned, and one that does not gives the value Table 7-1 gives
the type of the element. For `int D[2]` holding `'{1, 2}` and `E[2]` holding
`'{1, 4}`, `1'bx ? D : E` is `'{1, 0}`: the first element is kept and the
second is the default of an `int`. A dynamic array and a queue of those
values keep both elements too, and two that differ in both positions give
`'{0, 0}`, of size 2.

The elements correspond by position, whatever bounds each array was
declared with (§6.22.2). For `logic [3:0] A[2:1]` holding `'{4'hc, 4'ha}`
and `B[-1:0]` holding `'{4'hd, 4'ha}`, `A[2]` stands beside `B[-1]`, and
`1'bx ? A : B` is `'{4'hx, 4'ha}`. The element is what one index of the
array reads (§7.4.5), and it is kept or defaulted as a whole. The vectors
`4'hc` and `4'hd` differ in one bit and give `4'hx`, not the `4'b110x` that
Table 11-20 gives two integral arms. Of the matrices `'{'{1, 2}, '{3, 4}}`
and `'{'{1, 2}, '{3, 5}}` the second row differs, and the result is
`'{'{1, 2}, '{0, 0}}`: the 3 that agrees is not kept.

Every other pair of arms that differ gives the value Table 7-1 gives the
type itself. A struct takes the default of each member, which Table 6-7
gives each part: `x` in a four-state integral part, 0 in a two-state one,
0.0 in a real, the empty string and the first name of an enumeration. Its
members are not combined one by one, so two structs that differ in one
member give the default of every member. An associative array holds no
element, and neither do two dynamic arrays or two queues of different
lengths.

Each pair of parts compares under `==`, so an `x` or a `z` bit in either is
not equal, and two arms of one value that holds such a bit differ. For
`logic [3:0] W[2]` holding `'{4'b1x00, 4'ha}`, `1'bx ? W : W` is
`'{4'hx, 4'ha}`: the element with the unknown bit takes its default and the
other is kept. For `logic U[2]` holding `'{1'bx, 1'b0}` the result is
`'{1'bx, 1'b0}`: the first element is the default of a `logic` and the
second is the bit both arms hold. Two associative arrays agree when each key
of one names an entry of the other whose element agrees, whatever the order
of the entries.

Both arms are evaluated, as the arms of a real or a string conditional are,
so an arm that reads a variable, or pops a queue through its index, runs: for
`int a[2][2]` and `idx` holding `{0, 1}`, `1'bx ? a[idx.pop_front()] :
a[idx.pop_front()]` leaves `idx` empty and gives two rows that differ in
each element, so `'{0, 0}`, and `1'b1 ? ... : ...` pops once and gives the
first row. A known predicate reads the arm it selects and types the other
alone.

| Conditional, of `int D[2] = '{5, 6}` and `E[2] = '{7, 8}` | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `F = 1'bx ? D : E;` in an initial block | `error: Array D needs an array index here.` | `F` is `7 8`, the false arm | `F` is `0 0` |
| `F = 1'bx ? D : D;` in an initial block | the same error | `5 6` | `5 6` |
| `localparam int F[2] = 1'bx ? D : E;` | `sorry: unpacked array parameters are not supported yet` | `7 8` | `0 0` |
| `F = 1'bz ? E : D;` | `error: Array E needs an array index here.` | `%Error-UNSUPPORTED: Unsupported: don't know how to deal with tristate logic in the conditional expression` | `0 0` |
| the same with a `localparam logic X = 1'bx` for the condition | `error: Array D needs an array index here.` | the same unsupported error | `0 0` |
| `G = 1'bx ? S : T;`, `s_t` an unpacked struct | `sorry: Unpacked structs not supported.` | the same unsupported error | the default of `s_t` |
| `g = c ? d : e;` in an initial block, of `logic c = 1'bx`, `int d[2] = '{1, 2}` and `e[2] = '{1, 4}` | `error: Array d needs an array index here.` | `g` is `1 4`, the false arm | `1 0` in a constant function: the element that agrees, and the default of the other |

Verilator 5.054 treats `x` as 0 where both arms are names, as it does for a
string conditional, and refuses the other forms. For `1'bx ?
a[idx.pop_front()] : a[idx.pop_front()]` it pops once and gives the first
row, `5 6`. For arms of a variable-size type it takes the false arm too:
with `d` a dynamic array of two elements and `e` one of one element,
`f = 1'bx ? d : e;` gives `f.size()` 1, where this crate gives 0. So the
values are checked against the standard in `tests/typing_sv.rs` alone, and
no differential case reads the form. The constant function of the last row
is read through elaboration too, in
`tests/elaboration.rs::an_ambiguous_array_conditional_keeps_the_elements_that_agree`.

Measured on 2026-12-21 with `iverilog -g2012` and `vvp -n`, and with
`verilator --binary -Wno-fatal -Wno-lint -Wno-style --Mdir obj_dir`. The row
of `d` and `e` was measured on 2027-01-01 with `iverilog -g2012` and with
`verilator --binary -Wno-fatal`.

### Unpacked tagged unions

For `typedef union tagged { void Empty; string Text; byte Num; } choice_t;`
and `u = tagged Num n;`, Icarus Verilog 13.0 rejects the typedef with a
syntax error. Verilator 5.054 reports both the `void` member and the
`tagged` expression as unsupported. Measured on 2027-01-01 with
`iverilog -g2012 -tnull` and `verilator --lint-only -Wno-fatal`.

`tests/typing_differential.rs::unpacked_tagged_choices_match_explicit_branches`
therefore gives the references a separate integer discriminator, string
and byte. All six calls agree on the branch result, including the signed
byte conversion of 255 to −1. The typing tests check the union operations
themselves against IEEE 1800-2017 §7.3.2, §11.9 and §12.6.

### A tagged union expression with no type from its context

IEEE 1800-2017 §11.9 says the type of a tagged union expression shall be
known from its context, and names an assignment to a variable whose type
is known, a cast, and another expression its type is known from. §10.8
lists the assignment-like contexts and what one reaches through:
parentheses, the expressions of a `min:typ:max` and the second and third
operands of a conditional. It says a static cast is none.

This crate reads an expression that nothing gives a union as an error of
the language, at the expression:
`` `tagged` makes a value of a tagged union, and nothing around it gives the type of the union: write it in a cast ``.
Three readings are its own, as the standard gives no more than the
examples of §11.9:

- A `const` cast passes the type of its operand through unchanged
  (§6.24.1), so it has the type its operand has and gives its operand
  none: `u_t x = const'(tagged Word 1)` is the error, and
  `const'(u_t'(tagged Word 1))` is read.
- The selector of a `case` is evaluated once and before its items
  (§12.5), and the left-hand operand of `inside` is compared with each
  member in turn (§11.4.13), each of which may be of another type. Each
  gives the items and the members its union and takes none from them:
  `case (tagged Word 1)` and `(tagged Word 1) inside {W}` are the error.
- An arithmetic or a bitwise operator does not require its operands to be
  of one type, so `W + tagged Word 1` is the error beside a union as
  beside a number, where `W == tagged Word 1` is read.

Neither reference decides any of them. Measured on 2027-01-01 with
`iverilog -g2012 -tnull` and `verilator --lint-only -Wno-fatal` on six
modules, a typed parameter, a signing cast, a `const` cast under a typed
parameter, two tagged operands of `==`, an operand of `+` and a
`min:typ:max`: Icarus Verilog 13.0 reports a syntax error in the typedef
of each, and Verilator 5.054 reports `Unsupported: void (for tagged
unions)` and `Unsupported: tagged union` for each.

Elaboration reads the initializer of an integral parameter in the width
of its type and not in the type, so `localparam int Q = tagged Valid 1;`
is reported there in the words above, where this layer, given the
target, reports
`` `tagged` makes a value of a tagged union, and the target has type `int` ``.
Both are errors of the design, and `int` names no union.

### An assignment pattern with no type from its context, and one for a union

IEEE 1800-2017 §10.9 says an assignment pattern has no self-determined
data type, and can be one of the sides of an assignment-like context when
the other side has one. With a type written before it, it is an
assignment pattern expression, which has a self-determined type and is
not restricted to such a context. §10.8 lists the assignment-like
contexts and what one reaches through: parentheses, the expressions of a
`min:typ:max` and the second and third operands of a conditional. It
says no other context is one, and names a static cast as none.

So this crate reads a pattern in a branch or in a corner in the type of
the target around it, and reports a pattern that no assignment-like
context reaches as an error of the language, at the pattern:
`` an assignment pattern has no type of its own, and nothing here gives it one: write the type before it, as in `T'{...}` ``.
§10.9.1 and §10.9.2 give a pattern to an array and to a structure. A
union is neither, so a pattern for one is an error at the pattern too:
`` an assignment pattern constructs an array or a structure, and `union { int a, bit b }` is neither ``.

| Source | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `localparam int A[2] = 1 ? '{1, 2} : '{3, 4};` | `sorry: unpacked array parameters are not supported yet.` | `A` is `1 2` | `1 2` |
| `localparam int A[2] = ('{1, 2} : '{3, 4} : '{5, 6});` | the same | `3 4`, the `typ` corner | `3 4` |
| `localparam int A[2] = 0 ? B : '{3, 4};`, `B` an `int` array of two | the same | `3 4` | `3 4` |
| `a = c ? '{1, 2} : '{3, 4};` in a function, `a` an `int` array of two | `sorry: I do not know how to elaborate assignment patterns using old method.`, then an internal fault | reads it | reads it |
| `localparam bit P = (B == '{1, 2});` | `sorry: unpacked array parameters are not supported yet.` | `P` is 1 | the first error |
| `localparam P = '{1, 2};` | the internal fault | `Unsupported: Assignment pattern applies against non-struct/union data type: 'LOGIC_IMPLICIT'` | the first error |
| `localparam P = '{1, 2} + a;` | the internal fault | `Unsupported/Illegal: Assignment pattern member not underneath a supported construct: ADD` | the first error |
| `localparam int P = $bits('{1, 2});` | `P` is 1 | the same, of `ATTROF` | the first error |
| `localparam a_t A = a_t'('{1, 2});`, `a_t` an `int` array of two | the internal fault | the same, of `CAST` | the first error |
| `if ('{1, 2}) x = 1;` in an initial block | the internal fault | the same, of `IF` | the first error |
| `localparam int A[2][2] = '{default: 0 ? '{5, 6} : '{3, 4}};` | a syntax error, as for every keyed pattern | the same, of `COND`, for each branch | the first error, for each branch |
| `localparam int A[2][2] = '{0: 0 ? '{5, 6} : '{3, 4}, 1: '{7, 8}};` | the same syntax error | `3 4 7 8` | `3 4 7 8` |
| `localparam u_t U = '{a: 5};`, `u_t` an unpacked union | `sorry: Unpacked structs not supported.` | `Assignment pattern cannot be used for union (IEEE 1800-2023 10.9)` | the second error |
| `localparam u_t U = '{a: 8'd3};`, `u_t` a packed union of two bytes | a syntax error | the same error | the second error |
| `localparam u_t U = '{8'd3, 8'd4};`, the same union | `U` is 4, in 8 bits | the same error | the second error |
| `v = '{a: 5};` in an initial block, `v` an unpacked union | `sorry: Unpacked structs not supported.` | the same error | the second error |

The references part from the standard on two rows. Verilator 5.054 gives
a pattern beside `==` the type of the other operand, where §10.8 admits
no operand of a comparison:
`tests/typing_differential.rs::verilator_gives_a_pattern_beside_an_equality_the_type_of_the_other_operand`
pins both readings. Icarus Verilog 13.0 reads a positional pattern for a
packed union as one for a structure of its members and keeps the low
bits
(`tests/typing_differential.rs::iverilog_reads_a_positional_pattern_for_a_packed_union_as_one_for_a_structure`),
and for one value reports `Struct assignment pattern expects 2
element(s) in this context`. A `default` that reaches a member that is a
union is no pattern for it: its value is assigned to the member
(§10.9.2), which a packed union takes and an unpacked one does not.

Elaboration reads the value of a typed parameter in the parameter's type
where the value reaches a pattern, at its top, in a branch or in a corner,
so `localparam logic [1:0] Q = 1 ? '{1, 0} : '{0, 1};` is `2'b10` there as
here, in a default, an instance override and a `defparam`.

A pattern as the target of an assignment, `'{a, b} = c;` (§10.9; Annex
A.8.5), takes its type from the right-hand side, which shall have one of
its own: `'{a, b} = '{3, 4};` is an error at the value. What the
references make of a pattern target is under
[An assignment pattern as the target of an assignment](#an-assignment-pattern-as-the-target-of-an-assignment).

Measured on 2027-01-01 with `iverilog -g2012` and `vvp -n`, and with
`verilator --binary -Wno-fatal`.

### Equality of unpacked values

IEEE 1800-2017 §11.2.2 lets the equality operators `==`, `!=`, `===` and
`!==` compare unpacked values of equivalent types (§6.22.2). Queue bounds
do not affect equivalence, even when the queues are array elements.
Each pair of elements or members compares under
`==`, and the results combine as `&&` combines them: a pair that differs
gives `0`, and otherwise a pair that is ambiguous gives `x`, so an `x` or a
`z` bit in either operand is not equal to itself. A fixed dimension
corresponds by length, so `int A[2]` compares with `int B[-1:0]`, two
variable-size arrays of different lengths differ, and two associative arrays
agree when each key of one names an entry of the other whose element agrees.
The bit is `bit` when each operand is of a two-state type in every part, and
`logic` otherwise. `===` and `!==` walk the same parts and compare each bit,
an `x` or a `z` included (§11.4.5), so their result is known. The relational
and wildcard operators take no unpacked operand.

| Comparison, of `localparam int D[2] = '{5, 6}`, `E[2] = '{7, 8}`, `F[2] = '{5, 6}`, `G[3] = '{5, 6, 7}`, `H[-1:0] = '{5, 6}`, `logic L[2] = '{1'bx, 1'b0}`, `L2[2]` of that value and `L3[2] = '{1'bx, 1'b1}`, of `s_t` a struct of an `int` and a `byte` with `S = '{1, 2}`, `T = '{1, 2}` and `U = '{1, 3}`, and of `s2_t`, a struct declared apart with the same members | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `D == E`, `D != E`, `D == F` and `D != F` | `sorry: unpacked array parameters are not supported yet`; of two arrays in an initial block, `error: Array vd needs an array index here.` | `0`, `1`, `1` and `0` | the same |
| `D == H` | the same | `1` | `1` |
| `D == G`, `D != G` | the same | `%Error: Comparison requires matching data types`, `Left-hand data type: 'int$[0:1]'` and `Right-hand data type: 'int$[0:2]'` | an error at the comparison: `` `==` compares operands of equivalent types, not `int $ [0:1]` and `int $ [0:2]` `` |
| `S == T`, `S == U`, `S == S2` | `sorry: Unpacked structs not supported.` | `1`; `%Error: Internal Error: ... Unknown node type in emitInitializerBody: EQ` for `S == U` where a parameter holds it, and `0` for it in an initial block; `Comparison requires matching data types` for `S == S2` | `1`, `0`, and an error at the comparison for `S == S2` |
| `L == L2`, `L == L3` | the same as the arrays | `1` and `0`: it reads `x` as 0 | `x` and `0` |
| `D === F` | the same; of two arrays in an initial block, `error: Array d needs an array index here.` | `1` | `1` |
| `L === Z` and `L !== Z`, `Z[2] = '{1'b0, 1'b0}` | the same as the arrays | `1` and `0`: it reads `x` as 0 | `0` and `1` |
| `D < F` | the same | `%Error: Operator LTS expects a numeric LHS operand, but it has data type 'int$[0:1]'` | an error: `` `<` needs integral or real operands `` |
| `int d[] = '{1, 2}`, `e[] = '{1, 2}`, `f[] = '{1}`, `q[$] = '{1, 2}`, `r[$] = '{1, 2}` and `a[string]`, `b[string]` each holding `k` in an initial block: `d == e`, `d == f`, `q == r`, `a == b`, and `a == b` after `b["j"] = 2` | not measured: it stops on the dynamic array declarations, `error: Type names are not valid expressions here.` | `1`, `0`, `1`, `1`, `0` | the same |
| `d == D`, `d == q`, `L == bit G[2]`, `D == byte G[2]`, `D == 5`, `D == S` | it stops on the declarations, as in the rows above | `Comparison requires matching data types` | an error at the comparison for each |
| `q == r` for `int q[$:3]` and `int r[$:5]` both holding `'{1, 2}`, also for `[$:1]` and `[$]` alone or inside `[2]` | the compiler aborts on queue equality and rejects a queue as an array element | the C++ build fails for all three comparisons because it has no matching `operator==` | `1` for equal contents under both `==` and `===` (§6.22.2, §11.2.2). Queues of different lengths differ. |
| `$typename(D == F)`, `$typename(l == l)` of two `logic` arrays | not measured | `bit`, `logic` | `bit`, `logic` |

Verilator 5.054 reads the form with the rules of a two-state simulator.
This crate follows the four-state rules above for `x` and `z`. Case equality
compares string and real parts of unpacked values as under `==`. The rows
of `===` and `!==` were measured on 2026-12-28. The comparisons across
queue bounds were checked on 2027-01-02.

The regressions are
`tests/typing_sv.rs::equality_of_unpacked_values_compares_each_part`,
`tests/typing_sv.rs::equality_of_unpacked_values_takes_equivalent_types_alone`,
`tests/typing_sv.rs::equality_of_unpacked_values_is_read_in_a_constant_function`
and
`tests/typing_sv.rs::equality_of_unpacked_values_reads_both_operands`,
`tests/typing_sv.rs::case_equality_of_unpacked_values_compares_each_bit`,
and `tests/typing_differential.rs::equality_of_unpacked_values_match_verilator`
compares 30 cases with Verilator 5.054 alone. Measured on 2026-12-21 with
`iverilog -g2012` and `vvp -n`, and with `verilator --binary -Wno-fatal
-Wno-lint -Wno-style --Mdir obj_dir`.

`===` and `!==` between two strings, or a string and an integral value, use
plain `case` matching and give a `bit` (Table 11-1). Known characters
compare as for `==` and `!=`. Any `x` or `z` in the integral operand
makes the operands unequal. Verilator 5.054 reads string case equality; Icarus Verilog 13.0 refuses them, `=== operator may not
have REAL or STRING operands`, against the table. A real operand is an error,
as the table has it, where Verilator 5.054 reads `1.5 === 1.5`. The
regressions are
`tests/typing_sv.rs::case_equality_of_strings_compares_their_characters` and
`tests/typing_differential.rs::case_equality_of_strings_matches_verilator`,
which compares 10 cases with Verilator 5.054. Measured on 2026-12-28.

### An index outside the range of a constant array

For `localparam int A[2] = '{1, 2};`, `A[2]` is 0 in this crate: IEEE
1800-2017 §11.5.1 gives an index outside the declared range, or one with
an `x` or a `z`, the default value of the element type, which Table 6-7
makes `0` for `int` and `x` for `integer`. Verilator 5.054 prints `1` for
`A[2]`, `4` for `B[4]` where `localparam int B[3:0] = '{4, 3, 2, 1};` and
`10` for `C[4]` where `localparam int C[0:3] = '{10, 20, 30, 40};`: the
value is whatever stands next in memory, with a `SELRANGE` warning. For an
index of `1'bx` it stops with an internal error. Such reads are not in the
differential test; `tests/typing_sv.rs::an_index_outside_an_array_constant_reads_the_default_value`
checks them against the standard.

### An assignment to an element of an array in a constant function

For `int L[3] = '{7, 8, 9}; L[i] = v;` in a constant function, the element
the index names in the declared range takes the value converted to the
element's type, the other elements keep theirs, and a select inside the
element writes its bits (IEEE 1364-2005 §5.2.1, §10.3.5; IEEE 1800-2017
§11.5.1, §13.4). Verilator 5.054 reads it from an initializer pattern, with
`+=` and `++`, through a variable index of two dimensions and after a whole
array is assigned. Icarus Verilog 13.0 reads it with a literal index or an
argument, in a loop, over a range with a nonzero or a descending bound, and
into a narrower element type.
`tests/typing_differential.rs::array_element_assignments_match_both_references`
compares the forms both read with each of them, and the IEEE 1800 forms are
compared with Verilator alone. Where the references do not follow:

- A select inside the element, as `L[1][2] = 1'b1` for `logic [3:0] L[2]`:
  Verilator 5.054 reports `Select LHS isn't simple variable`, and Icarus
  Verilog 13.0 leaves the element as it was. This crate writes the bit.
- An element of a two-dimensional array written through a variable index,
  as `L[i][j] = 9` with `i` and `j` arguments: Icarus Verilog 13.0 aborts
  (`assert: eval_tree.cc:216: failed assertion lval.len() == wid`). A literal
  index it reads.
- An index outside the declared range, or one with an `x` or a `z`, leaves
  the array unchanged. This crate still evaluates the right-hand side,
  using the element's type for a plain assignment and the operator's rules
  for a compound assignment. Icarus Verilog 13.0 also leaves the array
  unchanged and warns `ignoring out of bounds l-value array access` or
  `ignoring undefined l-value array access`.
  Verilator 5.054 ignores a literal index outside the range, but an index
  that is an argument writes into another element: `L[i] = 5` with `i` 2 for
  `int L[2] = '{1, 2}` leaves `5, 2`, and with `i` -1 leaves `1, 5`, where
  this crate and Icarus Verilog keep `1, 2`. An index of `1'bx` stops it
  with `Internal Error: ../V3Number.cpp:1118: toUInt with 4-state 1'bx`.

`tests/typing_sv.rs::a_constant_function_assigns_an_element_of_an_array`
checks these against the standard.

A local declared `const int a[2] = '{10, 20};` can be read after
initialization. IEEE 1800-2017 §6.20.6 prohibits a subsequent write to
`a[0]`. Icarus Verilog 13.0 diagnoses the write and separately rejects
the array initializer pattern during constant evaluation. Verilator 5.054
accepts the write with `--lint-only`. This crate diagnoses the write at
`a[0]`.

An enum element requires a value of the same enum type or an explicit cast
(IEEE 1800-2017 §6.19.3). Both references reject an integer literal or a
member of another enum and accept a member of the destination enum.
For `+= 1`, `++` and `--` on an enum element, Verilator 5.054 diagnoses
the implicit conversion of the arithmetic result. Icarus Verilog 13.0 aborts.
A string element also rejects an implicit conversion from `real` (§6.16).
For `string a[1]; a[0] = 2.5; return 1;`, Icarus Verilog 13.0 aborts
and Verilator 5.054 accepts the assignment with a real-to-integer warning
when warnings are nonfatal.

An assignment from a variable declared `string` to an `int`, `real`,
`shortreal` or `realtime` element requires an explicit conversion (§6.16).
For `string s = "12"; a[i] = s;` at a valid index, Icarus Verilog 13.0
diagnoses the implicit conversion and Verilator 5.054 reports an internal
error during constant evaluation. Both accept `a[i] = "12"` and
`a[i] = int'(s)` for an integer element, and `a[i] = s` for a string
element. The regression
`tests/typing_sv.rs::array_element_writes_check_assignment_compatibility_even_when_the_index_misses`
checks the destination type for valid, out-of-range and unknown indices.

The differential cases use SystemVerilog syntax.
`tests/typing.rs::a_constant_function_local_keeps_its_unpacked_range`
checks that a write to a local declared as `integer L[0:2]` produces the
same value in Verilog-2005 and SystemVerilog.

### A concatenation as the target of an assignment in a constant function

IEEE 1364-2005 Annex A.8.5 and IEEE 1800-2017 Annex A.8.5 give a
`variable_lvalue` as a variable with its selects or as a concatenation of
`variable_lvalue`s in braces, and §9.2 of the first and §10.4.1 of the
second assign one with `=`. The concatenation is one unsigned vector
(§5.1.14; §11.4.12), so the right-hand side is read in the sum of the
widths of the operands, as that of any assignment is read in the width of
its target (§5.4.1; §11.6.1), and the first operand takes the most
significant bits. `{c, s} = a + b` keeps the carry of two four-bit operands
in `c` for that reason. The text of the two standards was not at hand when
this was written: the clauses are cited as the grammar annex and this
crate's other rows cite them.

Before this was read, `{r, q} = a;` in a constant function was reported as
`an assignment to a concatenation in a constant function is not supported
yet`, in Verilog-2005 as in IEEE 1800, and no row listed it.

Measured on 2027-01-02 with the pinned pair, Icarus Verilog 13.0
(`iverilog -g2012`, `vvp -n`) and Verilator 5.054 (`verilator --binary
-Wno-fatal`). Each form is a statement of a constant function a
`localparam` calls:

| Form | Icarus Verilog 13.0 | Verilator 5.054 | iapyx |
|---|---|---|---|
| `{r, q} = a`, a narrower or a wider right-hand side, a signed one, `{c, s} = a + b`, `{v[5:2], {n, b}} = ...`, the name of the function as an operand, `x` and `z` bits, `{hi, lo} = {lo, hi}` | the value | the same value | the same value |
| an element of an array, a member of a packed struct, an enum, `byte` and `shortint`, `int` and `integer` as operands | the value | the same value | the same value |
| `{v, v} = 8'h5c`, then `v` | `5`: the first operand is written last | `12`: the last operand is written last | `12` |
| `{v[5:2], v[3:0]} = 8'b1111_0000` with `v` zero before | `60` | `48` | `48` |
| `{m[5], a} = 8'h9c` with `m` of two elements holding `1` and `2` | `m` as it was and `a` is `c`, with `ignoring out of bounds l-value array access` | `m[1]` is `9` | `m` as it was |
| `{a, b} += 1`, `-=`, `<<=`, `>>=`, `^=`, `*=`, `++{a, b}`, `--{a, b}` | `sorry: Assignment operators inside a constant function are not currently supported if the LHS is a concatenation` | the value | the same value |
| `{a, b}++` | the same `sorry` | a syntax error | the value |
| `{a, b} = '{1, 0, 1, 0, 1, 0, 1, 1}`, `{a, b} = '{default: 1}` | a syntax error, or `sorry: I do not know how to elaborate assignment patterns using old method` | `8'hab`, `8'hff` | the same values |
| `{a, 2'b00} = 8'h12` | `Constant values not allowed in l-value expressions` | `Expecting expression to be constant, but can't determine constant` for the call | an error at `2'b00` |
| `{{a, b}[3:0], a} = 8'hcd` | refused | refused | an error at `{a, b}[3:0]` |
| `{(a), b} = 8'h12` | read | read | an error at `(a)` |
| `{a, x} = 8'h12` with `real x` | `concatenation operand can not be real` | `Expected integral input to CONCAT` | an error at `x` |
| `{a, P} = 8'h12` with a parameter `P`, `{a, c}` with a `const` variable `c` | refused | refused | an error at the operand |
| an element of a queue or a byte of a string as an operand | an internal fault, or another value | `can't determine constant` | the value |

Where the pair differs, or differs from this crate:

- **Two operands that name the same bits.** The standards give one
  assignment and say nothing of an order among its operands. This crate
  writes them in source order, as it reads the operands of an expression,
  which is the order Verilator writes them in; Icarus Verilog writes from
  the right. `overlapping_concatenation_targets_differ_between_the_references`
  holds the three readings.
- **An operand whose index names no element.** A write through an invalid
  index does nothing (IEEE 1800-2017 §7.4.6), so the operand takes nothing
  and the bits that were its own are dropped, here and in Icarus Verilog.
  Verilator writes them into another element of the array, where it
  ignores the same index in an assignment to the element alone. The same
  test holds the three readings.
- **A parenthesized name among the operands.** Annex A.8.5 gives a
  `variable_lvalue` no parentheses. `(a) = 1;` is a syntax error in both
  references and `a parenthesized expression is not a left-hand side` in
  this crate's parser, so parentheses around an operand are an error here
  too. Both references read `{(a), b} = 8'h12;`.
- **A postfix `++` or `--`.** Annex A.6.2 gives `variable_lvalue
  inc_or_dec_operator`, and a concatenation is a `variable_lvalue`, so
  this crate reads `{a, b}++` as it reads `++{a, b}`. Neither reference
  reads the postfix form of a concatenation.
  `the_references_part_from_the_grammar_of_a_concatenation_target` holds
  this and the item before it.
- **An enum among the operands.** Both references give the enum its bits
  without a cast, where both refuse `e = 2'b01` for want of one (§6.19.3).
  The operand of a concatenation is an expression, in which an enum is of
  its base type (§6.19.4), so this crate gives it the bits too.

Two readings are this crate's own, for want of a reference that
evaluates the form where a constant is needed:

- the operands are resolved, each index read, before the right-hand side
  is, as the left-hand side of any assignment is here, and an index
  computed from `$` is fitted to the queue a pop on the right-hand side
  leaves (§7.10.1, §7.10.2). An operator and a step read the operands when
  every index has been evaluated, so an element the index of a later
  operand pops, as in `{q[1], d[q.pop_back()]} += 1`, reads the default of
  its type. No call in an index runs twice;
- an index that is the size of a queue appends the element (§7.10.1), and
  an operand after it that names the same index writes that element:
  `{q[1][7:4], q[1][3:0]} = 8'hab` appends one element to a queue of one,
  as it does in Verilator 5.054 at run time. Icarus Verilog 13.0 aborts on
  a select of an element of a queue there. `$` names the element that is
  last before the first operand is written. An element of a dynamic array
  or a key of an associative array is written as an assignment to it alone
  writes it, and so is a byte of a string.

An operand can hold no bits, as a packed tagged union of one `void` member
does (§7.3.2). It takes none, and the other operands take theirs.

`concatenation_targets_that_append_an_element_match_verilator` compares the
operands that append with Verilator 5.054 at run time.

What a concatenation may not name is an error in a statement that does not
run too: a literal, a replication or a select of a concatenation among the
operands, a replication `{2{a}}` in place of the concatenation, a constant
of the scope, the value of a method, as `q.size`, and an operand whose type
is not integral, in Verilog-2005 as in SystemVerilog. Both references
refuse `{2{a}} = 1;`. The operands are checked by their declared types, and
in a branch that is not taken no index or bound is read, as the condition
can guard them too: a select of a real, as `x[0]`, a slice of an unpacked
array, as `q[0:1]`, and a select of one bit, as `v[0][0]`, are errors there,
and a member of an element of a slice of a packed array, as `p[1:0][0].x`,
is a variable. The right-hand side does not decide which of these is
reported. Both references refuse `{x, b} = 1;` and `{x[0], b} = 1;` with
`real x` in a branch that is not taken
(`untaken_real_operands_of_a_concatenation_target_are_refused_by_both`).

In such a branch a part select has a width only where it is written in
numbers, as in `v[0+:1]` or `v[3:2]`. Then `v[0+:1][0]` is an error, `v[0+:2][0]`
is not, also where `v` has one bit, and an assignment pattern is checked for
the width of the concatenation. A width that a parameter or a call gives, and
the bounds of a reversed select, are left to where the statement runs, with an
assignment pattern on the right-hand side as with any other source: `if (0)
{a[0+:width()], b} = '{default: 1};` does not call `width`. The indices and the
bounds are checked for the calls in them, each on its own, and a variable with a
pattern in an index is typed whole, so that `v[type(r)'{1, 2}]` with an unpacked
`r` and `v['{1, 1}]` are errors there as where the statement runs. No bound is
read for it, in the index either: a bound, and the size of a cast or the count
of a replication in an index, that is not written in numbers is checked for its
type alone. So neither `b[idx_t'{1, 0}]` among the operands nor the member in
`p[0+:width()][0].x` has a bound read, and `v[v[W-2:0] + idx_t'{1, 0}]` is no
error where `W > 1` guards it
(`a_guarded_bound_beside_an_index_of_a_typed_pattern_is_not_read`).

The concatenation is integral whatever its width, so a source with a pattern in
it is checked for that where the width is not known too: `{a[0+:W], b} =
type(r)'{1, 2};` and the same with `+=` are errors where `r` is an unpacked
array. The values of a pattern without a type are checked as single bits, and
so are its keys, except that how many bits it gives and whether an index is past
the last one are left to where the statement runs. The value of a type key is
checked where the indices leave a bit for it at every width the concatenation
can have: `{a[0+:W], b} = '{0: 1, 1: 0, 2: 1, logic: x};` may have no such bit,
and reads no `x` where `W` is 2. A source without a pattern
has only its calls checked in such a branch, as that of any assignment has.

In a call that is not evaluated, as in
`0 && f()`, the bounds are read, as those of every assignment in the function
are. `the_width_of_a_part_select_in_a_concatenation_target_is_the_one_written`
compares the written widths with both references: Verilator refuses
`{a[0+:1][0], b}` in a branch that is not taken, and Icarus Verilog refuses any
second select of a vector of one dimension, but only where the statement runs.

An assignment pattern on the right-hand side is one for a vector of the
width of the concatenation (§10.9), as Verilator reads it. The vector is
two-state where every operand is and four-state otherwise, as the type of
the concatenation is where it is read (§11.4.12), so `{a, b} = '{bit: 1,
default: 0}` sets every bit of two `bit` vectors. Neither reference reads a
type key there.

An operator and a step read an operand whose index names no element as an
expression reads it. An unknown key of an associative array reads the
`default` a pattern gave the array, so `{a, aa[k]} += 1` carries into `a`
where that default is all ones, and the write through the key does nothing.

A streaming concatenation on the left-hand side (§11.4.14.3) is not read,
alone or as an operand of a concatenation; the §11.4.14 row lists it. The
variables beside a stream are checked as those of any concatenation are.

An assignment pattern after its type, `{T'{a, b}, c} = v;`, is a
`variable_lvalue` too (Annex A.8.5; §10.9), so as an operand it is a gap and
no error: it is reported as unsupported where the statement runs, and the
§10.9 row lists it. Verilator 5.054 reads the operand in a constant function
and Icarus Verilog 13.0 gives a syntax error there (2027-01-02). A pattern
without a type has none to take from a concatenation, and is an error at the
pattern.

Neither operand keeps the rest of the statement from being checked where it does
not run: with `t'{a, b}` or `{>>{b}}` beside it, `v[q.size(1)]` is an error, and
so is the call in an index inside the operand or on the right-hand side. The
width is then not known, so the right-hand side is checked as it is for a width
that a parameter gives
(`an_unread_operand_of_a_concatenation_target_leaves_the_others_checked`).

### An assignment to a member of a struct in a constant function

For `s_t s = '{1, 2, 3}; s.a = v;` in a constant function, where `s_t` is
an unpacked struct, the member takes the value converted to its type and
the other members keep theirs; a member of a packed struct is a part select
of the struct's bits, which a select inside the member writes, and a
two-state member takes `x` and `z` as zero (IEEE 1364-2005 §5.2.1,
§10.3.5; IEEE 1800-2017 §6.3.1, §7.2.1, §11.5.1, §13.4). Both references
read a member of a packed struct: assigned a value, with `++` and `+=`,
through a bit or part select inside the member, of an element of a packed
array by a compound assignment, as a whole, with the whole struct assigned
before or after, and inside a packed struct that is itself a member.
Verilator 5.054 also reads the unpacked forms:
several members, a compound assignment and `++`, a member of an element of
an array by an argument's index, a member nested in a struct, a member
assigned a whole struct, and a whole struct assigned before or after.
`tests/typing_differential.rs::struct_member_assignments_match_both_references`
compares the packed forms with each reference, and the unpacked forms are
compared with Verilator alone. Where the references do not follow:

- A select inside a member of an unpacked struct, as `s.a[3] = 1'b1`:
  Verilator 5.054 reports `Select LHS isn't simple variable`, and Icarus
  Verilog 13.0 reads no unpacked struct. This crate writes the bit.
- A member of a packed struct that is an element of an unpacked array, as
  `a[1].x = 4'hF` for `pk_t a[2]`: Verilator 5.054 reports the same
  `Select LHS isn't simple variable`, and Icarus Verilog 13.0 rejects the
  assignment (`cannot be implicitly cast to the target type`). This crate
  writes the member.
- A member of an element of a packed array that a variable names, as
  `q[i].x = 4'hF` with `i` an argument: Icarus Verilog 13.0 aborts
  (`Array index expressions must be constant here`, then an assertion in
  `collapse_array_indices`). This crate writes the member.
- An index outside the declared range before the member, as `q[2].x = 4'hF`
  for `pk_t q[1:0]`: Icarus Verilog 13.0 leaves the value unchanged, as this
  crate does, and Verilator 5.054 writes into another element (`16'h12F4`
  for `16'h1234`). The case is not in the differential test.
- An unknown bit written to a member: Verilator 5.054 prints `X` for the
  function's result, and Icarus Verilog 13.0 prints a decimal for a struct
  that still holds an unknown bit (`16` for `pk_t p; p.x = 1;`). A two-state
  member is not compared either: for `struct packed { logic [3:0] x; bit
  [3:0] y; }` and `p.y = 4'b1x0z`, Icarus Verilog 13.0 gives `8'h18`, the
  conversion of the member's type that IEEE 1800-2017 §6.3.1 requires, and
  Verilator 5.054 prints `X`.

A member of a constant of the enclosing scope is not the function's to
assign: `S.a = 1` reports `S` as none of the variables a constant function
assigns, at the left-hand side.

`tests/typing_sv.rs::a_constant_function_assigns_a_member_of_a_struct`,
`tests/typing_sv.rs::writes_to_struct_members_report_their_target` and
`tests/typing_sv.rs::struct_member_writes_check_assignment_compatibility`
check these against the standard; the last also checks assignment
compatibility in the member's declared type (§6.16, §6.19.3), for a member
reached through an index that names no element too, and that a string
member is counted in the size of its struct.

### A `foreach` in a constant function

For `foreach (L[i])` in a constant function, the loop variable takes the
indices of one dimension of the array from the left bound of its declared
range to its right bound: 5, 4, 3, 2, 1 for `int L[5:1]` and -2, -1, 0, 1
for `int L[-2:1]` (IEEE 1800-2017 §12.7.3, §13.4). The loop variables match
the unpacked dimensions of the array first and the packed dimensions of its
element after, where an integer atom type has the implicit range of its
width (§6.3.2): `foreach (v[i])` over an `int` runs 32 passes in Icarus
Verilog 13.0, in Verilator 5.054 and in this crate, and over `logic
[3:0][7:0]` it runs four. Both references read the loop over a
one-dimensional array of a local: filled and summed, over a descending, an
ascending, a nonzero and a negative range, over a `byte` element converted
to its type, with `continue`, `break` and `return`, with a loop variable
that shadows a local and is restored after, and over a packed array, a
vector, an integer atom type and an enum.
`tests/typing_differential.rs::foreach_loops_match_both_references`
compares these with each reference, and
`tests/typing_differential.rs::foreach_loops_of_several_dimensions_match_verilator`
compares the rest with Verilator alone. Where the references do not follow:

- An element of a multidimensional array that a variable index names, as
  `L[i][j]` in `foreach (L[i, j])`: Icarus Verilog 13.0 aborts on an
  assertion in `eval_tree.cc`. Verilator 5.054 reads a loop of two and three
  dimensions, an empty loop variable, fewer loop variables than dimensions,
  a nested `foreach`, a loop over an argument, over a constant of the scope
  and over an element a path names, as `L[1][j]`.
- A loop variable that the body assigns: the next index follows the value
  at the end of the pass in both references. For `foreach (L[i]) begin n =
  n * 10 + i; i = i + 2; end` over `int L[6]`, both return 3, the passes 0
  and 3. The standard says nothing of it; this crate does the same.
- A string: Verilator 5.054 iterates its characters (five passes for
  `"abcde"`), and Icarus Verilog 13.0 runs none. A real gives no pass in
  Icarus Verilog 13.0 and an error in Verilator 5.054. IEEE 1800-2017
  §12.7.3 iterates the dimensions of an array, and `string` (§6.16) and the
  real types (§6.3.3) are not arrays. This crate reports an error at the
  name, as it does for a one-bit `logic` or `bit` and for a packed struct,
  which both references reject too.
- A dynamic array or a queue: the loop runs over the elements the array
  holds, as the row of §7.5, §7.8, §7.10 reads them, and Verilator 5.054
  reads the same loop at run time for the examples
  `dynamic_arrays_and_queues_match_verilator_at_runtime` compares, whose
  loop bodies change no array's size. In the example that appends to the
  queue it iterates, Verilator 5.054 visits the appended element. IEEE
  1800-2017 §12.7.3 defines the results as undefined if a dynamically
  sized array changes dimensions during iteration and warns of possible
  invalid indices. This crate chooses to keep the bound it takes when the
  loop starts, as the row of §13.4 reads.
  [Dynamic arrays and queues](#dynamic-arrays-and-queues) records the
  measured results.
  Icarus Verilog 13.0 reports `sorry: I don't know how to initialize +d`
  where the function is a constant, and aborts on an assertion where it
  runs at run time.
- A dynamic array or a queue in a dimension after the first the loop
  variables name, as `j` in `foreach (d[i, j])` over `int d[][]`: the loop
  over it runs once for each element the array holds when that loop starts,
  at the element the loop variables before it select, and keeps that bound
  while it runs, as the loop over the first dimension does. The dimension
  before it may be fixed-size, dynamic, a queue or associative, and a
  fixed-size or a packed dimension may follow it. A declared index in a
  fixed-size dimension selects its element by position from the left bound
  (§7.4.2), including ascending nonzero and negative ranges, descending
  ranges and fixed dimensions between two dynamic dimensions. The
  differential test `foreach_over_nested_dynamic_arrays_and_queues_match_verilator_at_runtime`
  compares 19 calls with Verilator at run time, including a descending
  fixed-size outer dimension. Their loop bodies preserve the size of any
  array a loop over it is running on. Where the body changes that size, the
  results are undefined (§12.7.3), and Verilator 5.054 reads them otherwise
  than this crate: over `int d[][]` of three rows of two elements, a body
  that at `j == 0` gives the row it iterates `new[5]` makes 15 passes there
  and 6 here, and one that at `i == 0 && j == 0` gives the whole array
  `new[1]` makes 1 pass there and 2 here. This crate keeps the bound each
  loop took when it started, as
  `a_foreach_iterates_a_dynamic_array_or_a_queue_nested_in_another_dimension`
  checks. A loop variable after an empty one names no index of the
  dimension before it to select the elements of a nested array by, so such
  a loop variable is reported as unsupported where it is written, even in
  an untaken statement or call. Excess loop variables are diagnosed there
  too. Verilator 5.054 gives `foreach (d[, j])` over `int d[2][]` two passes,
  where the rows hold three and four elements.
- An associative array in a dimension after the first the loop variables
  name, as `j` in `foreach (a[i, j])` over `int a[2][string]`: the loop
  over it runs once for each key the array holds when that loop starts, at
  the element the loop variables before it select, in the order of the
  index type and with the loop variable of that type, as the loop over the
  keys of the first dimension does
  ([Associative arrays](#associative-arrays)). The differential test
  `foreach_over_nested_associative_arrays_match_verilator_at_runtime`
  compares 33 calls with Verilator 5.054 at run time, which in a parameter
  initializer rejects the call (`Expecting expression to be constant`), as
  for the first dimension; Icarus Verilog 13.0 reads no associative array.
  Verilator 5.054 reports `Illegal 'foreach' loop on WILDCARDARRAYDTYPE data
  type` at the loop variable over the wildcard index type in a later
  dimension, which this crate reports as an error there (§7.8.1); and where a
  loop variable over an associative array follows an empty one, as `j` in
  `foreach (a[, j])` over `int a[2][string]`, it generates a model that does
  not compile. This crate reports `j` as unsupported there, as over a
  dynamic array.
- The receiver's subscripts see the implicit loop variables, even where an
  enclosing local has the same name. With `int a[2][1][bit]; bit p = 1;`,
  entries at `a[0][0][0]` and `a[1][0][1]`, and
  `foreach (a[p][i,p]) n += 1 + p;`, both this crate and Verilator 5.054
  add 1 to `n`, using the loop variable's initial value, and leave the
  enclosing `p` at 1. Key selection is repeated at each row with the
  current loop variables. The differential test covers this case, a
  subscript with no enclosing declaration, and a string key shadowing an
  enclosing integer. A loop variable that hides the receiver itself, as
  `a` in `foreach (a[i,a])` over `int a[2][int]`, is diagnosed at the
  loop variable even in an untaken statement or call, as checked by
  `foreach_headers_are_checked_without_executing_the_loop_or_call`.

`tests/typing_sv.rs::a_constant_function_iterates_with_foreach` checks the
indices, the nested loops, the scope of a loop variable, the budget a pass
costs, and the errors: more loop variables than dimensions at the first
with none, a second loop variable of one name at the second, and a loop
variable read after its loop. Both references report the last two as
errors too.

### Assignment compatibility in declarations, calls and pattern defaults

IEEE 1800-2017 §6.16 distinguishes a string literal from an expression
of type `string`. With `localparam string S = "12";`, the literal
`"12"` and the explicit cast `int'(S)` both initialize an `int` to
`0x3132` (12594). The expression `S` requires an explicit conversion
for an integral or real target, including an input port or a pattern
element (§10.8, §10.9, §13.5). Under §6.19.3, a value assigned to an
enum must have the same enum type or be explicitly cast to it.

| Assignment | iapyx | Icarus Verilog 13.0 | Verilator 5.054 |
|---|---|---|---|
| `localparam color_t C = 7;` for `typedef enum { RED, BLUE } color_t;` | Rejects the integer. `color_t'(7)` gives 7. | Gives 7 | Rejects with `ENUMVALUE` |
| `localparam int P = S;` | Rejects the string | Gives 12594 | Internal error |
| `localparam real R = S;` | Rejects the string | Gives 12594.0 | Internal error |
| `f(S)` for a constant function returning its `input int v` | Rejects the argument | Gives 12594 | Internal error |
| `localparam string T = 2.5;` | Rejects the real | Rejects the implicit cast | Accepts with a `REALCVT` warning when warnings are nonfatal |
| `'{default: S}` for an `int` array element or struct member | Diagnoses `S` at the default | Does not parse the keyed pattern | Internal error |

`tests/typing_sv.rs::declarations_check_assignment_compatibility_before_conversion`
checks the diagnostic and its source range, along with the values of
compatible literals and explicit casts.

### Packed writes to two-state locals in constant functions

With `int v = 0`, writing `1'bx` to `v[3]` or `4'bx1z1` to `v[3:0]`
leaves `$isunknown(v)` at `0` in Icarus Verilog 13.0 and at `1` in
Verilator 5.054. IEEE 1800-2017 §6.3.1 and §6.8 require conversion of `x`
and `z` to zero in a two-state destination.
`tests/typing_sv.rs::packed_writes_to_two_state_locals_convert_unknowns`
checks bit and part selects of two-state scalars and fixed-size array
elements, alongside a four-state case that keeps the unknown bits.

### An assignment pattern of the wrong count

For `localparam int A[2] = '{1, 2, 3};` Verilator 5.054 reports `Assignment
pattern with too many elements`, and for two values in a pattern for three
elements `Assignment pattern missed initializing elements`, both errors at
the pattern. This crate reports an error at the pattern too, as IEEE
1800-2017 §10.9 gives a positional pattern one value per element. Verilator
accepts `localparam int A[2] = 5;` without a diagnostic, and reports
`types are not assignment compatible` for the same assignment to a struct
constant; this crate reports the error for the array as well (§6.22).

### A keyed assignment pattern that breaks a rule

For `localparam int A[4] = '{0: 1, 2: 3};` Verilator 5.054 reports
`Assignment pattern missed initializing elements: 1` and `...: 3`, two errors
at the pattern; for a key outside the range, `'{4: 1, default: 0}`, it
reports `Assignment pattern with too many elements`, also at the pattern.
For a repeated key it reports `Assignment pattern key used multiple times: 0`
at the second key, for two `default` entries `Multiple '{ default: } clauses`
at the pattern, for a key with an `x` or a `z` `Assignment pattern key cannot
contain X or Z` at the key, and for a key that reads a variable `Assignment
pattern key is not a constant expression` at the key. This includes a function
input used as a key, even when the caller supplies a literal. A function input
can supply the entry value for a constant key. A pattern that mixes
values with no key and keyed entries, `'{1, default: 0}`, is a syntax error.
No form of Annex A.6.7.1 mixes the two, so this crate reports it as an error
at the first entry of the other form.

This crate reports each as one error: an entry whose index is repeated,
outside the declared range or not a known constant is an error at its index,
a second `default` at the entry, and elements that no entry and no `default`
give a value in one error at the pattern that names them. IEEE 1800-2017
§10.9 makes each of them an error and says nothing of the message or of
where it is reported. Icarus Verilog 13.0 does not parse a keyed pattern, so
the values are compared with Verilator alone.

The same holds for a struct. With `typedef struct { int a; byte b;
logic [7:0] c; } agg_t;`, Verilator 5.054 reports `Assignment pattern
missed initializing elements: 'int' 'a'` at the pattern of `'{c: 1}` and then
aborts, `Assignment pattern key 'z' not found as member` at the key of
`'{z: 1, default: 0}`, `Assignment pattern contains duplicate entry: a` at
the second key of `'{a: 1, a: 2, default: 0}`, `Multiple '{ default: }
clauses` at the pattern of `'{default: 1, default: 2}`, and for a key that is
not a name, `'{1 + 1: 2, a: 1, default: 0}`, `Assignment pattern key not
supported/understood: ADD` at the key. A `default` no member takes is not
checked: `'{a: 1, b: 2, c: 3, default: 1.5}` builds. This crate reports a
key that names no member at the key, a member named twice at the second
key, a second `default` at the entry, and members that no entry and no
`default` give a value in one error at the pattern that names them, in the
order of the declaration. A data type as the key is the next section.

### A data type as the key of a pattern

IEEE 1800-2017 §10.9.2 gives an explicit member name precedence over every
type key. An unnamed member takes the last type key that matches under
§6.22.1, then falls back to `default`. For example,
`'{int: 1, int: 2, default: 0}` assigns 2 to an `int` member in both iapyx
and Verilator 5.054. A default of exactly the member's type initializes the
whole member, even when a type key matches inside it. A default that needs
assignment conversion does so only when no type key matches inside the
member.

Otherwise the keys reach into a member no entry names (§10.9.2, recursive
application): the member takes the last type key of its own type as a
whole, else the `default` when it is of the member's type or is a pattern,
else each of its members or elements takes, in the same way, the last type
key of its type, else the `default`, which a part of another type takes
with its conversion, at every depth. For `typedef struct { int x; byte y; }
inner_t;` and `typedef struct { inner_t a; byte b; } outer_t;`,
`'{int: 7, default: 0}` gives `(7, 0), 0`, `'{int: 7, byte: 3}` gives
`(7, 3), 3`, `'{default: 7}` gives `(7, 7), 7`, and `'{int: 7}` is an
error at the pattern that names member `a.y` of `outer_t` as having no
value. A part read inside the member is an error at its own value, a type
key no part takes is not read, and an entry is read once per type it
gives a value to. A member declared before the unnamed one that has no
value is named first, as the pattern has no `default`.

In a constant function, a typedef key uses the nearest declaration visible
at the pattern. For a struct with an `int` and a `byte` member, a local
`typedef byte slot_t;` makes `'{slot_t: 7, default: 2}` give the members
2 and 7. With only the module's `typedef int slot_t;`, the values are 7
and 2. Leaving a block restores the enclosing declaration. Forward typedefs
in a constant function are reported as unsupported at the declaration.

With `bit signed [31:0] x` and `bit signed [0:31] y`, the flat pattern
`'{int: 7, default: 0}` gives `(7, 0)` in iapyx under §6.22.1(e).
Verilator 5.054 gives `(0, 0)`. The range test records the standard result.
Both evaluators assign `1.5` to a `realtime` member from `real: 1.5`.

A single packed dimension over a scalar `logic signed` typedef is a
simple bit vector (§6.11.1). For a `[3:0]` member of this type, iapyx
and Verilator 5.054 both assign `4'b1001` from `default: 9`. The
differential test compares the member bits because an inferred local
parameter holding that member compares below zero in Verilator and above
zero in iapyx. With bounds `[63:0]`, the unsigned four-state vector
matches a `time` key under §6.22.1(e).

A packed array of structs, unions or enums matches a type key only when
the element type and declared bounds match (§6.22.1). Typedef aliases
preserve declaration identity, and a plain vector of the same width has
its own type.

Verilator 5.054 accepts the bare numeric keywords as type keys. It rejects
`string: "x"`, `chandle: null`, an inline signing such as `int unsigned:`,
and an inline range such as `logic [7:0]:`. For a typedef key it reports
`Assignment pattern key 'T' not found as member`. The grammar in §10.9 and
Annex A.2.2.1 specifies a `simple_type`. In iapyx, use a typedef name for
a modified type or a `chandle`. As an extension to the grammar, iapyx also
accepts the bare `string` key illustrated in §10.9.2.

Verilator 5.054 reads the value of an entry no member takes, for the names
it uses: `'{bit: nosuch, int: 2, default: 3}` fails with `Can't find
definition of variable: 'nosuch'`, as an unused `default` does; this crate
reads neither. And `shortreal` and `realtime` are one type to Verilator
5.054, which warns `SHORTREAL` and promotes: `'{time: 5, shortreal: 1.5,
realtime: 2.5}` gives both real members 2.5, where this crate gives the
`shortreal` member 1.5 and the `realtime` member 2.5. After it reports a
member left without a value while a type key of another type stands in the
pattern, `'{int: 1, byte: 2, logic: 3}` for a `logic [7:0]` member,
Verilator 5.054 aborts with `Internal Error: ../V3Ast.h:320:Cannot delete
nullptr node`.

No reference reads a type key of an array. For `localparam int A[2] =
'{int: 1, default: 0};` Verilator 5.054 reports `Unsupported: Data-type key
in array assignment pattern`, and for `'{T: 1, default: 0}`, where `T` is
a typedef, `Assignment pattern key is not a constant expression (IEEE
1800-2023 10.9)`. Icarus Verilog 13.0 does not parse a keyed pattern. So
this crate follows IEEE 1800-2017 §10.9.2 alone, with the rules above: an
index gives its element a value whatever the order of the entries, the last
matching type key gives every other element a value, a key no element takes
is not read, and the `default` gives a value to what no key does. A key that
is one name is a type where that name is visible as one, and an index where
it is visible as a value. Each element keeps its declared type and its
value takes the conversion of that type. A type key is read as a keyword, as
one name, or as one name followed by dimensions: `'{T[1:0]: '{5, 6},
default: '{0, 0}}` names the data type that `type ( T[1:0] )` names (§6.23)
and matches an element or a member of that type as a name does, the bounds
and the element's type included (§6.22.1), as a whole, beside index keys
and a `default`, and reaching into an unnamed member. A select that is no
constant range is an error at the select, as it is in `type ( ... )`. For
`'{T[1:0]: 1, default: 0}`, where `T` is a typedef of `int`, the key names
`int [1:0]`, which no element of `int A[2]` has, so the entry is not read
and the `default` gives both elements 0. No reference reads it: Verilator
5.054 reports `Unsupported: Data-type key in array assignment pattern` at
`T[1:0]`, in a pattern for an array and for a struct, and Icarus Verilog
13.0 does not parse a keyed pattern. So these values are checked against
the standard in
`tests/typing_sv.rs::type_keys_written_with_dimensions_give_slots_of_that_type_their_values`
and are in no differential test.

An element of an aggregate type, as the row of a two-dimensional array,
takes a type key as its whole type where one matches, else the keys reach
into its elements as they do into the members of a struct: `localparam int
A[2][2] = '{int: 7, default: 0};` and `'{default: 7}` give every element
the one value, and `'{0: R, int: 7}` gives the second row two values of 7.
A `default` of another array type gives the whole element where its
elements are equivalent and no type key reaches inside, as before. For
`typedef logic [1:0][3:0] word_t;`, `'{nibble_t: 1, default: '0}`,
where `nibble_t` is `logic [3:0]`, gives `8'h11`.

For an array of packed structs, a `default` of the struct's own type
supplies the whole element. A scalar default reaches each member because
the struct has its own members (§6.11.1, §10.9.1, §10.9.2). For a packed
struct of two `byte` members, `'{default: 1}` and
`'{byte: 1, default: '0}` each give the element `16'h0101`.
The test `packed_struct_array_defaults_are_matched_member_by_member`
records the difference from Verilator 5.054. It converts `1` and
`8'h12` to `16'h0001` and `16'h0012` where iapyx gives `16'h0101`
and `16'h1212`. For a struct of two `logic [3:0]` members it gives
`8'ha5` for `default: 8'ha5` where iapyx gives `8'h55`. Both give
`16'h1234` for a default of the two-byte struct type with that value.
Icarus Verilog 13.0 rejects these array parameters.

### A pattern as the value of an entry of a pattern

IEEE 1800-2017 §10.9.2 lets the value of an entry be an assignment pattern
of its own, which has the type of the element or member the entry gives a
value to. Verilator 5.054 reads it: for a two-dimensional array, an array of
structs, a struct with a struct or an array member, by position, by index or
member key, and as the value of a `default` that fills whole elements, it
gives the values the differential cases compare. Icarus Verilog 13.0 refuses
the parameter (`sorry: unpacked array parameters are not supported yet`); it
reads the same pattern assigned to an array variable at run time, which is
not a constant expression. So the cases are compared with Verilator alone.

A `default` that is a pattern is read in the type of each element or member
no other entry names, and fills it as a whole, as a default of exactly that
type does, even when a type key matches inside that member: for
`typedef struct { int x; s_t s; } o_t;`, `'{int: 7, default: '{6, 7}}` gives
`(7, 6, 7)` in Verilator 5.054 and in this crate.

A nested pattern with another count is `Assignment pattern with too many
elements` at the pattern in Verilator 5.054, and an error at the pattern
here, as at the top of an initializer. A `default` that is a pattern is
applied to every member no entry names, a member of an integer type too:
for `typedef struct { int a; int b[2]; } q_t;` and `'{default: '{1, 2}}`,
the pattern the member `a` takes gives 2 values where `int` has 32 bits, an
error at the pattern here. Verilator 5.054 treats the pattern as one flat
value there and reports `Assignment pattern missed initializing elements: 0`
and as many more, numbered from 0, as its error limit allows.

### A replication in an assignment pattern

A positional pattern takes a replication, `'{N { value, ... }}`, as `N`
copies of the values of its list, where it stands among the other values
(IEEE 1800-2017 §10.9). For `int A[5] = '{2{1, 2}, 9};` the elements are 1,
2, 1, 2 and 9 in this crate and in Verilator 5.054. The count is read as the
count of a replicated concatenation is (§11.4.12): a constant, known,
nonnegative integer, and one that is not is an error at the count. Each
value is read once for each element or member type its copies give a value
to, and every copy is charged. A pattern with the wrong number of values is
an error at the pattern, as a positional pattern without a replication is.
A replication beside a keyed entry is a mixed pattern, which Verilator 5.054
rejects as a syntax error too.

Verilator 5.054 reads a replication beside other values and beside another
replication, a count that is a parameter or a conditional expression, a
nested pattern that is replicated for an array of structs or a
two-dimensional array, and one inside a nested pattern, in a parameter, in a
variable's initializer and in a local of a constant function. The 32 cases
from `AGRPA[0]` to `AGRM()` are compared with it alone: Icarus Verilog 13.0
does not parse a replication in a pattern, not in a positional pattern it
reads assigned to an array variable at run time.

The two part ways elsewhere. Verilator 5.054 reports `Pattern replication
value of 0 is not legal.` for a count of zero, where this crate takes no
value from it while another entry gives one, as §11.4.12 lets a replication
of zero count stand beside another operand, and reports an error at the
replication otherwise. It rounds a real count to the nearest integer, so
`int A[3] = '{2.5{1}};` builds, where this crate reports at `2.5` that a
real is not an integer. It requires the count to be constant
where the pattern stands: `int L[4] = '{n{1}};` with `n` a function input or
a local is `Expecting expression to be constant`, as a key is, where this
crate reads the value `n` has at the call. A count with an `x` aborts it
(`Internal Error: ... toUInt with 4-state`). These are checked against the
standard in `tests/typing_sv.rs` alone. The typing evaluator also reads a replicated pattern in an
instance's array parameter override, in the declared type of the parameter
and the scope of the parent instance.

### Assignment patterns with an explicit type

IEEE 1800-2017 §10.9 and Annex A.6.7.1 allow the expression to specify the
pattern's type. Icarus Verilog 13.0 rejects `pair_t'{1, 2}` at parse time.
Verilator 5.054 accepts the prefix. For an inferred packed struct parameter
`localparam P = pair_t'{1, 2};`, Verilator rejects the member read `P.a`.
The typing evaluator retains the struct type. The differential compares the
packed value of `P` and reads the fields through an explicitly declared
`pair_t` parameter. It also records a signing difference. In
`localparam int WIDE = byte'{default: 1'b1};`, the typing evaluator
sign-extends the signed byte to −1 (§6.11.3, §10.9). Verilator
zero-extends the eight bits to 255. Module typedef elaboration is tracked
separately in #178.

An inferred parameter takes its packed bounds or fixed unpacked dimensions
from the pattern type (§6.20.2). With `T` naming `logic [0:3]`,
`localparam V = T'{1'b1, 1'b0, 1'b0, 1'b0};` gives `V[0] == 1` and
`$left(V) == 0`. Verilator 5.054 also reads `V[0]` as 1 and reports
`$left(V) == 3`. For `localparam byte A[2] = '{7, 8};`,
`localparam B = type(A)'{2, 3};` gives `B[1] == 3`. Verilator accepts
that declaration in lint mode. Its generated C++ fails to compile when
the program prints `B[1]` because the initializer has too many braces
for a scalar.

A typed pattern can be a method receiver or take a select (Annex A.8.2,
A.8.4). With `int q[$]`, `type(q)'{4, 5}.size()` gives 2.
`byte'{default: 1'b1}[3:0]` gives 15. Verilator 5.054 rejects the dot
and bracket in these forms. In a constant function, an untaken return
still checks the assignment to the result and the operands of its operators
without executing the entries (§13.4.3). Both iapyx and Verilator reject
`if (0) return type(r)'{1, 2};` and `if (0) return 2 + type(r)'{1, 2};`
for an `int` result and `int r[2]`.

### An assignment pattern as the target of an assignment

IEEE 1800-2017 §10.9 and Annex A.8.5 make an assignment pattern a
`variable_lvalue` and a `net_lvalue`, alone or after its type (A.6.7.1
`assignment_pattern_variable_lvalue`, `assignment_pattern_net_lvalue`).
Measured on 2027-01-01 and 2027-01-02 with Icarus Verilog 13.0
(`iverilog -g2012`) and Verilator 5.054 (`verilator --binary -Wno-fatal`,
and `--lint-only` for what it refuses), with `typedef int a_t[2]; int a, b; int c[2] = '{3, 4};`:

| Write | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Why |
|---|---|---|---|---|
| `'{a, b} = c;` in a process or a function | syntax error | `Unsupported/Illegal: Assignment pattern member not underneath a supported construct: ASSIGN` | a constant function gives `a` 3 and `b` 4, `10*a+b` is 34, and 43 for `'{b, a}` | §10.9 lets a pattern be one side of an assignment whose other side has a type of its own. Neither reference reads it, so the regression checks the values §10.9 gives |
| `a_t'{a, b} = c;` and `a_t'{b, a} = c;` | syntax error | prints `3 4`; functions called at run time return 34 and 43 | 34 and 43 | as Verilator 5.054 |
| `a_t'{a, b} = '{3, 4};` | syntax error | 34 | 34 | the value has no type of its own and is read in the type written (§10.9) |
| `a = 3; b = 4; a_t'{b, a} = '{a, b};` | syntax error | 33: `b` takes `a`, then `a` takes the `b` just written | 43: the two are swapped | the right-hand side is a value before the assignment writes (§10.4.1), and §10.9 gives the pattern expression on the right the value a variable initialized with it would hold |
| `a_t'{a, y} = c;` with `byte y` | syntax error | reads it, with the warning `WIDTHEXPAND` at `y` | an error at `y`: it has 8 bits and the element it takes has 32 | §10.9 requires of each member as many bits as the element it takes has |
| `r_t'{b} = c;` with `typedef real r_t[1]; r_t c = '{513.0}; byte b;` | syntax error | reads it, and the C++ it writes does not compile | an error at `b`: a real is no bit-stream type | §10.9 requires of `b` as many bits as its element has, and a real has no number of bits as a bit stream (§6.24.3) |
| `pair_t'{x, y} = r;` with `typedef logic [1:0][3:0] pair_t; real r = 3.0;` | syntax error | reads it, with the warning `REALCVT`, and prints 0 and 3 | an error at `r` | §10.9 requires of a right-hand side with a type of its own as many bits as the type of the pattern has |
| `q_t'{d} = c;` with `typedef int q_t[1][$]; int d[2];` and three elements in `c[0]` | syntax error | `ARRAYSEL is not an unpacked array, but is in an unpacked array context` | an error at `d` where the write runs; two elements are written | a fixed array takes as many elements as it has (§7.6) |
| `q_t'{q} = c;` with `typedef int q_t[1][$]; int q[$:1];` and three elements in `c[0]` | syntax error | keeps 11 and 22 of 11, 22 and 33, with a warning that the bounded queue overflows | an error at `q` where the write runs; two elements are written | the element has 96 bits and `q` holds 64 of them (§10.9). An ordinary assignment to `q` keeps the two (§7.10.3) |
| `b_t'{a, b} = q;` with `typedef int b_t[$:1];` and three elements in `int q[$]` | syntax error | gives `a` and `b` 0, with the same warning | an error at `q` on the right where the write runs | §10.9 requires of a right-hand side with a type of its own as many bits as the type of the pattern has |
| `s_t'{s} = c;` with `typedef bit s_t[1]; string s;` | syntax error | reads it with the warning `WIDTHTRUNC`, and the C++ it writes does not compile | an error at `s` | a string has whole bytes (§6.16), and the element has one bit |
| `a_t'{a, q.size} = c;` with `int q[$];` | syntax error | reads it, and the C++ it writes does not compile | an error at `q.size` | each member of the pattern is a `variable_lvalue` (A.6.7.1), and `q.size` calls a method (A.8.2) |
| `a_t'{a, b};` and `'{a, b};` as statements | syntax error | syntax error at `;` | syntax error at `;` | a pattern calls no subroutine, so it is a statement only as the target of a write (A.6.2, A.6.9) |
| `for (; 0; type(q)'{4, 5}.size()) ;` with `int q[$];` | syntax error | syntax error at the pattern | parsed as a method call | a step takes a `function_subroutine_call` (A.6.8), and a typed pattern is a primary a method is called on (A.8.2, A.8.4) |
| `{pair_t'{a, b}, d} = c;` with `typedef logic [1:0] pair_t; logic a, b, d; logic [2:0] c = 3'b101;` in a process | syntax error | prints `1 0 1` | parsed; elaboration reports the pattern, as a target, as not elaborated yet | an operand of a concatenation target is a `variable_lvalue` (A.8.5) |
| `a_t'{a, b} <= c;` | syntax error | prints `3 4` | parsed; a constant function has no nonblocking assignment (§13.4.3), and elaboration reports the target as not elaborated yet | |
| `assign a_t'{a, b} = c;` and `assign '{a, b} = c;` for nets, `typedef logic [31:0] a_t [2]; wire [31:0] a, b; wire [31:0] c[2];` | syntax error | syntax error at the type, and at `'{` | parsed; elaboration reports the target as not elaborated yet | A.8.5 gives `net_lvalue` the pattern |

On 2027-01-02, Verilator 5.054 at run time and iapyx in a constant
function agreed on packed targets. For a two-bit target,
`bits_t'{x, y} = 1 ? '{1'b1, 1'b0} : '{1'b0, 1'b1};` gave `10*x+y` the
value 10. For two four-bit rows, `rows_t'{x, y} = '1;` gave `16*x+y` the
value 255. With `s ? '1 : '0` on the right the result was 255 for
`s = 1` and 0 for `s = 0`. Both literals take the target width (§5.7.1).

The typing layer checks the rules of §10.9 where it types the statements
of a function body. Elaboration does not lower a pattern target yet: in a
process and in a continuous assignment it reports the target where it
stands ([elaboration coverage](elaboration-coverage.md)), so no write is
dropped and none is read as a concatenation of bits.

### A pattern for a packed value

A packed struct, a packed array, a vector and an integer atom type take an
assignment pattern too (IEEE 1800-2017 §10.9, §6.3.2, §7.4.1). A positional
pattern gives a packed struct one value per member and a packed array or a
vector one value per element of its first packed dimension; an integer atom
type has the elements of its implicit range, one bit each. A replication
stands in it as in a pattern for an unpacked aggregate. Each value is read
in the type of its member or element and converted to it, and the parts are
assembled into one packed value, the first the most significant, as the
members of a declaration are laid out (§7.2.1, §7.4.3). The first value goes
to the left bound of the range, whichever way the range runs (§7.4.1), as to
the first element of an unpacked array.

For a packed struct, a member key, a type key and a `default` give the
members their values as for an unpacked struct (§10.9.2), and for a packed
array, a vector or an atom type, an index key, a type key and a `default`
as for a fixed-size unpacked array. A pattern written for a packed member or
element inside a pattern for an aggregate has that packed type. Icarus
Verilog 13.0 reads a positional pattern for a packed struct and for the
bits of a vector, and neither a keyed pattern nor a replication; it reads no
member of a struct parameter in a constant expression (`A hierarchical
reference (P.a) is not allowed in a constant expression`). Verilator 5.054
reads a replication, a name key, a `default` and an index key for a packed
struct and a vector, and a pattern for a packed array and an atom type. It
reads no type key: `Assignment pattern key 'n_t' not found as member` for a
struct, packed or not, and `Unsupported: Data-type key in array assignment
pattern` for an array or a vector, and for an unpacked array of a packed
struct type it reads no name key inside the nested pattern
(`Assignment pattern key 'lo' not found as member`). The 18 comparisons of
`P` to `N` are made with both references, 4 of a vector of an ascending
range with Icarus Verilog 13.0 alone, and 39 of the rest with Verilator
5.054 alone.

A value narrower than an element of a packed struct type takes the
conversion of an assignment (§10.8), as in any pattern. In a replication
Verilator 5.054 reads it otherwise: for an array of four such elements and
`'{2{4'h1, 4'h2}}` it reports `Assignment pattern missed initializing
elements: 2` and `: 3`, where values as wide as an element give one per
element in both. The narrow values are checked against the standard in
`tests/typing_sv.rs` alone.

A pattern shall give one value to each element, a bit included. Both
references reject `logic [3:0] V = '{2'b11, 2'b00};` (`Packed array
assignment pattern expects 4 element(s) in this context` in Icarus Verilog
13.0, `Assignment pattern missed initializing elements: 1` and `: 0` in
Verilator 5.054), and this crate reports 2 values for 4 elements at the
pattern.

The references part ways on a vector of an ascending range. For `logic [0:3]
U = '{1'b1, 1'b0, 1'b1, 1'b1};` Icarus Verilog 13.0 gives `1011`, the first
value at the left bound, as this crate does by §10.9 and §7.4.1; Verilator
5.054 gives `1101`, the first value at the right bound, and for `'{0: 1'b1,
default: 1'b0}` it gives `0001` where an index key names the left bound
here. The 4 comparisons of `U` are made with Icarus Verilog 13.0 alone.

A pattern constructs an array or a structure (IEEE 1800-2017 §10.9), so a
pattern for a `real`, a `string`, a `chandle`, an `event`, an enum or a
scalar of one bit is an error at the pattern.
For a real Verilator 5.054 reports `Unsupported: Assignment pattern applies
against non-struct/union data type: 'real'` and Icarus Verilog 13.0 aborts;
for a scalar of one bit `... data type: 'logic'` and `scalar type is not a
valid context for assignment pattern`. For an enum, Verilator 5.054 gives
the pattern the bits of the base type and reports `Implicit conversion to
enum ... (IEEE 1800-2023 6.19.3)`, and Icarus Verilog 13.0 reports `sorry: I
do not know how to elaborate assignment_pattern expressions for ... type
yet`. For `string S = '{"a"}`, measured on 2026-12-31, Verilator 5.054
reports `Unsupported: Assignment pattern applies against non-struct/union data
type: 'string'` and Icarus Verilog 13.0 `sorry: I don't know how to elaborate
assignment_pattern expressions for string type yet`. A union is neither an
array nor a structure, and a pattern for one is an error at the pattern
too: see "An assignment pattern with no type from its context, and one for
a union".

### An array assigned to an array of other bounds

For `localparam logic [3:0] D[3:0] = '{4, 3, 2, 1};`, Verilator 5.054 gives
the first element of `localparam logic [3:0] E[0:3] = D;` the value of
`D[3]`, and the first element of a function port `input logic [3:0] a[4]`
called with `D` the same: an array takes the values in order from the left
bound, whichever bounds it declares, as a matching type takes an assignment
(IEEE 1800-2017 §6.22.1, §11.8.2). This crate reads it the same way
(`tests/typing_sv.rs::a_constant_function_reads_an_element_of_an_array`).
That copy is not in the differential test, which passes an array to a port
of its own bounds and compares the element read alone.

### Queues with different bounds

A queue's bound limits writes (§7.10.5). Two queue dimensions match and
are equivalent regardless of the bound (§6.22.1(f), §6.22.2(a) and (e)).
For `int a[2][$:1]` and `int b[2][$]` with `b[0]` holding `'{1, 2, 3}`,
`a = b` keeps `'{1, 2}` in `a[0]`. So does passing `b` to an
`input int x[2][$:1]`. Copying back to an unbounded queue leaves room for
a third element. The conditional `c ? a : b` preserves all three elements
when it selects `b`. Only a bounded destination drops the third.

Measured on 2027-01-02 with `iverilog -g2012` and
`verilator --binary -Wno-fatal`. Icarus Verilog 13.0 rejects queues as
array elements. Verilator 5.054 agrees on the fixed arrays above at run
time and warns on overflow. It differs in two cases, in addition to
[queue equality](#equality-of-unpacked-values).

- With `int b[2][]`, Verilator accepts `a = b`. This crate rejects it.
  Only the outer dimension can change array kind on assignment (§7.6).
  A dynamic array and a queue are different kinds (§6.22.2(e)).
  Both tools reject `byte b[2][$]` because the element widths differ.
- With `[$]` or `[int]` in place of `[2]` on both sides, Verilator's C++
  build fails for lack of a matching `operator=`. The queue elements
  remain equivalent (§6.22.2(e), §7.6), so this crate keeps the first two
  elements in each bounded queue (§7.10.5).

### Unknown bits assigned to an array of two-state packed structs

For `typedef struct packed { bit [2:0] a; bit b; } pair_t;`, a positional
pattern assigning `4'b1x1z` to a `pair_t` element stores `4'b1010` under the
four-state to two-state conversion (IEEE 1800-2017 §6.3.2, §7.2.1, §10.9).
Icarus Verilog 13.0 reports those bits and a false `$isunknown` for the
element of an unpacked array variable. This crate gives the same result for
an unpacked array parameter
(`tests/typing_sv.rs::assignment_pattern_converts_two_state_packed_struct_elements`).
Verilator 5.054 reports a true `$isunknown` and a false case comparison
against `4'b1010` for the parameter.

### A real assigned to a string in a pattern

For `localparam string A[1] = '{2.5};`, iapyx diagnoses `2.5` at the
pattern element. The implicit conversion to string takes an integral
expression (§6.16), and each positional item follows assignment conversion
(§10.8, §10.9). Verilator 5.054 warns with `REALCVT` and stores a single
byte `03` after converting the real to an integer. Icarus Verilog 13.0
declines unpacked array parameters and fails to compile the corresponding
array variable initialized with the pattern.

The same holds for a `default` of a struct: for `typedef struct { real r;
string s; logic [3:0] v; } t_t;` and `localparam t_t T = '{default: 1.5};`,
iapyx diagnoses `1.5`, the value for the member `s`. Verilator 5.054 emits
C++ that does not compile, `could not convert ‘2’ from ‘long long unsigned
int’ to ‘std::string’`: it converts the real to the integer 2 for the string
member. With an integral `default`, `'{default: 1}`, it builds, and so does
`'{s: "x", default: 1.5}`, whose `default` gives only the real and the
vector a value.

### A block parameter with the name of its enclosing function

A recursive call can use the function's name. If a named block inside
the function declares a local parameter of that name, iapyx finds the
parameter by the scope lookup rule in IEEE 1800-2017 §23.8 and reports
an error at the call. Icarus Verilog 13.0 rejects the call too.
Verilator 5.054 accepts the same program with `--lint-only`.

### The type a signing cast gives

`signed'(x)` and `unsigned'(x)` give what a packed array of one dimension,
`[$bits(x)-1:0]`, would hold after being assigned `x`, of `bit` elements for
a two-state `x` and of `logic` otherwise (IEEE 1800-2017 §6.24.1). The
dimensions, members and enum names of the operand's type do not survive the
cast, so for `V` an array of two 4-bit packed structs
`$dimensions(signed'(V))` is 1 and `$size(signed'(V))` is 8, as Verilator
reads it (`tests/typing_differential.rs::known_expressions_match_both_references`,
on the packed struct arrays with Verilator alone).

The result of a one-bit cast is `[0:0]`, as that of a signing function is,
and the references disagree: for `logic [0:0] V`, `$dimensions` of
`signed'(V)` and of `unsigned'(V)` is 1 here and 0 in Icarus Verilog 13.0 and
in Verilator 5.054. This crate follows §6.24.1
(`tests/typing_differential.rs::one_bit_signing_cast_shapes_are_pinned_against_both_references`).

### A size cast of a signed operand in a constant function

IEEE 1800-2017 §6.24.1 gives a size cast the signedness of the expression
it casts: `4'(x)` of a negative `x` is negative, and `12'(x)` sign-extends
`x`. In the initializer of a parameter, Icarus Verilog 13.0, Verilator
5.054 and this crate read it so; the 19 cases with a size cast of
`known_expressions_match_both_references` are compared with each of them.
In a constant function the two references part ways. For
`localparam signed [7:0] sc_signed = -8'sd100;` and
`localparam [7:0] sc_unsigned = 8'hFD;`, where each function casts its
input `v`:

| Call | Icarus Verilog 13.0 | Verilator 5.054 and this crate |
|---|---|---|
| `sc_value(sc_signed)`, which returns `4'(v)` | -4 | -4 |
| `sc_assigned(sc_signed)`, which assigns `4'(v)` to an `integer` | -4 | -4 |
| `sc_wide(sc_signed)`, which returns `12'(v)` | -100 | -100 |
| `sc_value(8'h9C)`, whose argument an input declared `signed` takes | -4 | -4 |
| `sc_negative(sc_signed)`, which returns `4'(v) < 0` | 0 | 1 |
| `sc_wide_negative(sc_signed)`, which returns `12'(v) < 0` | 0 | 1 |
| `sc_compared(sc_signed)`, which assigns `4'(v) < 0` to a `reg` | 0 | 1 |
| `sc_half(sc_signed)`, which returns `4'(v) / 2` | 2147483646 | -2 |
| `sc_shift(sc_signed)`, which returns `4'(v) >>> 1` | 2147483646 | -2 |
| `sc_plain_value(sc_unsigned)`, which returns `4'(v)` | 13 | 13 |
| `sc_plain(sc_unsigned)`, which returns `4'(v) < 0` | 0 | 0 |

Icarus Verilog 13.0 keeps the signedness when the function returns the
cast or assigns it to a variable, and reads the cast as unsigned when a
comparison, a division or a shift takes it as an operand. The division and
the shift give the 32 bits `0111…1110`, which is 2147483646 read as
unsigned, where -2 is `1111…1110`. The standard decides, and this crate
keeps the signedness as Verilator does. The 12 calls are compared with
Verilator alone in
`tests/typing_differential.rs::size_casts_in_constant_functions_match_verilator`,
and `tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
holds each form of a size cast to one value in a parameter and in a constant
function, where elaboration reads both through this evaluator. Measured on
2026-12-18.

### The methods of a string and of an enum value

Icarus Verilog 13.0 reads `len` alone of the methods of a string (of the
others it says `Unknown or unsupport string method`) and no method of an
enum value: it reads `E.name` as a name it cannot bind and `E.next` as a
hierarchical reference. It gives an empty string literal four NUL
characters, where IEEE 1364-2005 §2.6.1 makes `""` the one NUL character,
and it aborts on an assertion when two `len` calls are added in the
initializer of a sized `localparam`. Neither is a case. The `len` of four
strings that are not empty is compared with both references in
`tests/typing_differential.rs::string_lengths_match_both_references`.

Verilator 5.054 does not read `first`, `last`, `next` and `prev` in the
initializer of a parameter (`Expecting expression to be constant, but
variable isn't const: 'CONSARRAY_0'`), takes one argument of `compare` and
of `icompare`, and does not parse a method called on a string literal. The
four methods are read in constant functions, and the other methods on
string parameters, in the 32 comparisons of
`tests/typing_differential.rs::string_and_enum_methods_match_verilator`;
the cases where the references disagree are covered in
`tests/typing_sv.rs`. The standard specifies the sign of the return value
for `compare` and `icompare` (§§6.16.6–7). This crate returns the
difference of the two bytes at the first position where they differ, as the
pinned Verilator does, and the comparisons there include it. A method
called on the result of a method, as `s.toupper().len()`, parses as a
member expression of a call ([`syntax.md`](syntax.md)); the evaluator
reports it as an expression it does not read.

Where the references and the standard part:

- `S.len` written without parentheses is a call whose argument list is
  omitted (Annex A.8.2, `method_call_body`). Verilator 5.054 reads it, as
  this crate does; Icarus Verilog 13.0 refuses it. A method that needs an
  argument, as `getc`, is an error without parentheses.
- The same method as a statement, `s.len;` or `void'(s.len);`, is the call
  with its value done without (A.6.10). Verilator 5.054 reads it at run
  time, as this crate does in a constant function; Icarus Verilog 13.0
  refuses it as `Enable of unknown task ``s.len''`, and reads `q.size;` of
  a queue and `d.size;` of a dynamic array with the warning `method function
  'size' is being called as a task`. Measured on 2026-12-28;
  [A call as a statement](#a-call-as-a-statement-and-a-pattern-as-an-argument-of-a-call)
  has the table.
- `atoi`, `atohex`, `atooct` and `atobin` scan the leading digits and
  underscores of the string (§6.16.9) and stop at the first other byte.
  This crate reads `"  -12ab".atoi()` and `"0x1A".atohex()` as 0.
  Verilator 5.054 skips white space and a sign, and a `0x` prefix, and gives
  -12 and 26. The two are not in the comparisons.
- `compare` and `icompare` take exactly one string argument (§§6.16.6–7).
- `atoreal` scans the decimal prefix, stopping at whitespace or other
  characters outside the number syntax (§6.16.10 and Annex A.8.7). Slang
  12.2.0 and iapyx read `"1e1_0"` as 10,000,000,000 and return 0 for
  `".5"` and `" 2.5"`.
- `next` and `prev` take an `int unsigned` step count (§6.19.5.3, §6.19.5.4),
  so `-1` is 4294967295 steps. A value no name stands for gives the default
  initial value of the base type (`'x` of a four-state base, 0 of a
  two-state one); a member whose value has `x` bits is a name, and has a
  successor. Verilator 5.054 does not read these in a parameter initializer
  (above), so they are checked in `tests/typing_sv.rs` alone.

Measured on 2026-12-18.

### A range after an enum name

IEEE 1800-2017 §6.19 and Annex A.2.2.1 let a name of an enum carry a
range of one or two `integral_number`s and an optional value: `[n]` appends
`0` to `n - 1` to the identifier and `[n:m]` appends `n` to `m`, in the
order written, so `[4:2]` declares `A4`, `A3` and `A2`. A written value is
that of the first name of the sequence and each next one is one more than
the name before it, as for a name without a range; the last name is the one
the next declaration continues from. The names are constants of the enum's
type and members of its list, so `num`, `first`, `last`, `next`, `prev` and
`name` count them. Each bound is an integral number, read as a constant is:
`2'd5` is 1. Both references read the form alike. Measured on 2026-12-21:

| Declaration | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `typedef enum logic [3:0] { A[3] = 1, B, C[2:4] = 8 }` | `A0` 1, `A1` 2, `A2` 3, `B` 4, `C2` 8, `C3` 9, `C4` 10 | the same | the same |
| `{ A[4:2] = 8 }`, `{ A[3:1] = 4 }` and `{ A[3:3] = 8 }` | `A4` 8, `A3` 9, `A2` 10; then 4, 5, 6; then `A3` 8 alone | the same | the same |
| `{ Z = 5, A[2], B }`, the range without a value | `A0` 6, `A1` 7, `B` 8 | the same | the same |
| `A[2'd2]`, `A[4'h3]`, `A['d3]`, `A[8'sd3]` and `A[1_0]` | read | read | read alike |
| `A[2'd5] = 1` | one name, with `warning: Numeric constant truncated to 2 bits.` | one name: `A4` is not found | one name |
| `A[N]` for a parameter, `A[1 + 2]` and `A[-1]` | `syntax error` for the first two, and `Negative value used in enum name sequence.` | `syntax error, unexpected IDENTIFIER, expecting INTEGER NUMBER` for the first two, and `... unexpected '-' ...` | an error at the bound |
| `A['1] = 3` | `A0` is 3 | `A0` is 3 | error at `'1`. Annex A.2.2.1 requires an `integral_number`, and Annex A.8.7 gives unbased unsized literals a separate grammar production |
| `A[2'sb11:0]` | reports a negative value | accepts the declaration | error at `2'sb11`, whose signed value is −1 (§6.19) |
| `A[0] = 1` | `Zero count used in enum name sequence.` | `Width of bit range is huge; vector of over 1 billion bits` | an error at the range |
| `typedef enum logic [1:0] { A[3] = 3 }` | `Enumeration name A1 has an inferred value that overflowed.` | `A0` is 3, and nothing is reported | an error at the name, as for a name without a range |
| `{ A[2] = 1, A0 = 7 }` | `Duplicate enumeration name 'A0'.` | `Duplicate declaration of enum value: A0` | an error at the second declaration |
| `enum { A[2] = 3 } e;`, the enum the type of a variable and no typedef | `A0` and `A1` are names of the scope | the same | the same, under [An enum written as the type of a declaration](#an-enum-written-as-the-type-of-a-declaration) |
| a typedef with a range, local to a constant function | not read: it binds no local name of a constant function | not read: `Expecting expression to be constant` at the call | read |

In both module and function-local typedefs, an initializer can use any earlier
generated member. For example, `typedef enum { K[2], J = K1 + 1 } t;` gives
`J` the value 2.

A range names at most 65 536 names here, a limit of the tool: the standard
sets none. Icarus Verilog 13.0 does not parse a name qualified by its enum
type, `er_t::P1`, so the 16 cases of
`tests/typing_differential.rs::enum_name_ranges_match_both_references` are
unqualified names, and a sum of two of them is not among them: Icarus
Verilog keeps the carry of `+` past the width of Table 5-22. Measured with
`iverilog -g2012` and `vvp -n`, and with `verilator --binary -Wno-fatal
-Wno-lint -Wno-style --Mdir obj_dir`.

### An enum written as the type of a declaration

IEEE 1800-2017 §6.19 declares the names of an enum in the scope where the
enum type is declared. A typedef gives the obvious case; an enum written in
place, as the type of a variable, a net, a port of a module's header, a
parameter of a header's list or of a body, or a function's return
type, binds its names the same way, as constants of the enum's type, and the
initializer of the same declaration reads them. Each such declaration is a
type of its own. `bind_enum_names` in `iapyx/src/typing/declaration.rs`
binds them for a typedef and for a data declaration alike, and through
`MapScope::add_ports` for the parameters and the ports of a header. Measured
on 2026-12-21, and for a header on 2026-12-22:

| Declaration | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `enum { A, B = 5, C } e;` | `A` 0, `B` 5, `C` 6, `$bits(A)` 32 | the same | the same |
| `enum { D[2] = 6, E } ed [2];` | `D0` 6, `D1` 7, `E` 8, `$size(ed)` 2 | the same | the same |
| `enum { A, B } e = B, f = A;` | `$bits(e)` 32; at run time `e` is 1 and `f` is 0 | the same | the names; a variable has no constant value |
| `const enum { K0 = 4, K1 } c = K1;` | `K0` 4, `K1` 5; `c` is no constant | the same | the same |
| `parameter enum { U = 3, V } pu = U;` | `U` 3, `V` 4, `pu` 3 | the same | the same |
| `wire enum logic [1:0] { N0, N1 } w = N0;` | `N0` 0, `N1` 1, `$bits(w)` 2 | the same | the same |
| `wire enum { N0 = 4, N1 } w = N0;`, a two-state base | `N0` 4, `N1` 5 | `Net 'w' data type must be 4-state integral or array/union/struct of such (IEEE 1800-2023 6.7.1)` | the names, as for any net: the net's own rule is elaboration's |
| `function enum { R = 7, S } h(); return R; endfunction` | `h()` 7, `S` 8 | the same | the same |
| `input enum { I0 = 2, I1 } port` of a module's header | `I0` 2, `I1` 3, `$bits(port)` 32 | the same | the same since 2026-12-22: `MapScope::add_ports` declares the port and binds the names, where name resolution's scope tree (`inline_members`) bound them alone before; see the row of §12.3.3 and §23.2.2 |
| ANSI header with an inline `enum { A, B = 5, C }`, packed inputs and `output logic [3:0] y, wire b, c, output logic [7:0] z, tri e, f` | `B` 5, `$bits(p)` 32 for the enum port, `$size(d)` 8 and `$left(d)` 7 for `input logic [width()-1:0] d` with a module function returning 8, `$bits(m)` 12 for the multidimensional input, and output widths 4, 1, 1, 8, 1, 1 | the same | the same in `ports_of_a_header_match_both_references` (20 expressions, 40 comparisons) |
| `parameter enum { A, B = 5, C } E = B, F = C` of a header's list, with `localparam int X = B + C + int'(F)` | `X` 11, `$bits(E)` 32, `$bits(F)` 32 | the same | the same: `F` continues the declaration and has the enum's type |
| `input wire [width()-1:0] d = seven()` with `localparam int W = 8` before the functions returning `W` and `W - 1`, and an instance leaving `d` unconnected | prints a width of 8 and a value of 7 | prints the same width and value | resolves the range to eight bits and accepts the input default |
| `input a, output reg b = a` | rejects the signal read with `-g2005` and accepts it with `-g2012` | accepts both language modes in lint | requires a constant in Verilog-2005 and accepts the initializer in SystemVerilog |
| SystemVerilog `output wire q = 1` | rejects the procedural assignment to a wire | accepts it in lint | the flat scope checks assignment compatibility and accepts this net initializer |
| `inout wire q = 1` and `inout wire q, r = 1` | rejects the default on either port | rejects both defaults | reports the initializer expression in both cases |
| `input logic a, input logic b = a` with an instance leaving `b` unconnected | rejects the signal read in the input default | accepts the input default in lint mode | rejects the read under the constant-expression rule of §23.2.2.4, also when `b` inherits its direction |
| the same header, with `A.next()` in a parameter initializer | aborts, ``assert: elab_expr.cc:3297: failed assertion sub_expr`` | `Can't find definition of task/function: 'next'` | read, 5: the names are constants of the enum's type here, so the methods of an enum are read on them |
| `module top(interface b, input int x);` | `syntax error`, `Errors in port declarations.` | `Unsupported: Interfaced port on top level module`; read under an instance that connects it | `an interface port` is reported as unsupported where it is written, and the port is bound to no type (§25) |
| `function automatic int f(); enum { X, Y = 4, Z } l; return l.first() + X + Y + Z; endfunction`, called at run time | crashes with a segmentation fault | `f(1)` is 9 | read: the names are the function's, after the declaration and in the block that holds it |
| the same `f` in a constant expression | crashes | `Location of non-constant TYPEDEF` | read |
| `function automatic int g(input enum { P = 2, Q } p); return P + Q + int'(p); endfunction`, then `g(P)` | ``Unable to bind parameter `P' in `top'`` | `Can't find definition of variable: 'P'` | `P` is not a name of the scope; the names of an argument's enum are bound nowhere, so no caller can write a value of that type |
| `g(3)` | `This assignment requires an explicit cast.` | `Implicit conversion to enum` (ENUMVALUE) | the argument is of another type than the port (§6.19.3) |
| `struct { enum { M = 9, N } m; int y; } s; localparam R0 = M;` | `Unpacked structs not supported` | `Can't find definition of variable: 'M'` | `M` is not a name of the scope |
| `typedef struct packed { enum logic [3:0] { M = 9, N } m; logic [3:0] y; } s_t; localparam R0 = M;` | `M` 9, `N` 10, `$bits(M)` 4 | `Can't find definition of variable: 'M'` | `M` is not a name of the scope: an enum among the members of a struct binds nothing, in a typedef as in a data declaration |
| `enum { A, B } e1; enum { A, B } e2;` and `int A; enum { A, B } e;` | `'A' has already been declared in this scope.` | `Duplicate declaration of enum value: A` | reported at the second declaration of `A`, and of `B`, and the first binding stands, as for any name a scope declares twice; see "A name declared twice in a scope" |
| `localparam R0 = A; enum { A, B } e;` | `R0` is 0 | `R0` is 0 | an error at `A`: the items of a scope are read in order |

The 30 cases of
`tests/typing_differential.rs::enums_written_in_declarations_match_both_references`
are the rows both references read alike: 60 comparisons with zero
mismatches. The forms of a constant function are checked against the
standard in `tests/typing_sv.rs` alone. Measured with
`iverilog -g2012` and `vvp -n`, and with `verilator --binary -Wno-fatal
-Wno-lint -Wno-style --Mdir obj_dir`.

### A name declared twice in a scope

A name is declared once in a scope: a second declaration of it is an error
at the second declaration, and the first stands. Elaboration and name
resolution reported it already (`duplicate_object` in
`iapyx/src/elab/mod.rs`, `declare` in `iapyx/src/names/build.rs`). The
typing layer reports it as of 2026-12-21: its flat scope through
`MapScope::declared_twice` in `iapyx/src/typing/scope.rs`, for every
binding `add_item` in `iapyx/src/typing/declaration.rs` makes, and the body
of a constant function through `declared_twice` and `function_body` in
`iapyx/src/typing/const_fn/validate.rs`, when the function is first read,
in an untaken call as where a value is read. The text of the standard was
not at hand in this session: the rule is that of the name spaces of the
standards, and where each gives it was not confirmed. What the references
do was measured on 2026-12-21 with Icarus Verilog 13.0 (`iverilog -g2012`)
and the pinned Verilator 5.054 (`verilator --lint-only -Wno-fatal`, through
`tools/oracle/verilator`):

| Program | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `int a; int a;`, `wire c; wire c;`, `parameter T = 1; localparam T = 2;`, `localparam A = 1; parameter A = 2;` | `'a' has already been declared in this scope.`, with `It was declared here as a variable.` or `as a parameter.` | `Duplicate declaration of signal: 'a'` | `` `a` is declared twice in this scope `` at the second `a`; `T` stays 1 and `A` stays 1 |
| `enum { A, B } e1; enum { A, B } e2;`, `int A; enum { A, B } e;` | `'A' has already been declared in this scope.`, `It was declared here as an enum type or value.` | `Duplicate declaration of enum value: A` | the same, at `A` of the second enum, and at `B` |
| `function automatic int f(); return 1; endfunction int f;` | `'f' has already been declared in this scope.` | `Unsupported in C: Variable has same name as function: 'f'` | reported at the second `f` |
| `typedef int T; wire T = 1;` | `syntax error` | `Unsupported in C: Variable has same name as TYPEDEF 'T': 'T'`, and `Data type used where a non-data type is expected: 'T'` | reported at the `T` of the net |
| `wire \a ; int a;` | `'a' has already been declared in this scope.`, `It was declared here as a net.` | `Duplicate declaration of signal: 'a'` | reported as `` `a` is declared twice in this scope `` (§2.7.1) |
| `module m #(parameter W = 1, W = 2)`, `#(parameter W = 1)(input W)`, and `#(parameter W = 1)` with `parameter W = 2;` or `localparam W = 2;` in the body | `'W' has already been declared in this scope.`, `It was declared here as a parameter.` | `Duplicate declaration of signal: 'W'`, with the location of the first | reported at the second `W`, and the first stands, as for any item of the scope (see "The parameters of a module's header") |
| `input a; wire a;` | read | read | no report: a port declared in the body of a module with a non-ANSI header is no item of a flat scope, which reads the ports of an ANSI header alone (`add_ports`) |
| in `f`: `int x; int x;`, an argument `input int x` and `int x;`, `input int x` twice, `localparam P = 1; int P = 2;` | `'x' has already been declared in this scope.`, `It was declared here as a variable.` or `as a parameter.` | `Duplicate declaration of signal: 'x'` | reported at the second declaration, at the first read of `f` |
| in `f`: `typedef int t; int t = 4;` | `syntax error`, `Syntax error in variable list.` | `Unsupported in C: TYPEDEF 't' has the same name as variable: 't'`, and `Data type used where a non-data type is expected: 't'` | reported at the second declaration, at the first read of `f` |
| `function automatic int f(input n); integer n;`, a port of the header | `'n' has already been declared in this scope.` | `Duplicate declaration of signal: 'n'` | reported at the `n` of `integer n` |
| `function automatic int f(); input [7:0] n; int n;`, a ranged port followed by a scalar declaration | `Vectored port ''n'' [7:0] has a scalar net declaration` | `Non-ANSI I/O declaration of signal conflicts with type declaration: 'n'` | reported at the `n` of `int n` |
| `function integer fact; input n; integer n;`, a port the body declares without a type | `fact(5)` is 120 | the same | the same: the port takes its type from the declaration (IEEE 1364-2005 §10.3.1) |
| in a function body, `input [7:0] a, n; reg [7:0] n;`, `input signed n; reg signed n;`, and `input signed n; integer n;` | the calls in `names_declared_afresh_in_a_function_match_both_references` return 8, −1 and 7 | the same | the compatible variable declaration completes the port |
| `input integer a, b; integer b;` | rejected | rejected | reported at the second `b`, whose port declaration inherits `integer` |
| `input [7:0] n; reg [0:7] n;` | rejected | accepted | reported at the second `n` because the declared packed bounds differ (IEEE 1364-2005 §12.3.3) |
| `function automatic int f(); int f = 2; return f; endfunction` | `f()` is 2 | the same | the same: the name of the function is no declaration a local repeats |
| a local `x` in a block, in each arm of a branch, a loop variable over a local `i`, the variable of a `foreach` over a local `s` | read alike | read alike | read alike: `names_declared_afresh_in_a_function_match_both_references` compares 12 expressions, 24 comparisons with zero mismatches |

The rejection cases were checked separately with each reference. The
differential test compares values for programs both references accept.
Port completion is checked when the signature is read. Duplicate names
among body locals are checked when the function is read in a constant
expression.

### The parameters of a module's header

The parameters of the `#( ... )` list of a module's header are constants of
the module's scope, declared before its ports and the items of its body
(IEEE 1364-2005 §12.2.1, §3.11; IEEE 1800-2017 §A.1.3.1, §6.20.2,
§6.20.3). `MapScope::add_ports` in `iapyx/src/typing/declaration.rs` reads
them first, through `read_parameters`, `add_parameters` and
`bind_parameters`, with the reader of a parameter declaration the body uses
(`Evaluator::parameter`). A name alone in the list continues the declaration
before it and has its type. The active keyword persists across a new data
type until another explicit `parameter` or `localparam` changes it. The text of the standard was not at hand
in this session: the rules are cited by the sections the parser cites for
the list (§12.2.1, §A.1.3.1), by §3.11 for a parameter declaration and by
§6.20.2 and §6.20.3 for value and type parameters. What the references do
was measured on 2026-12-22 with Icarus Verilog 13.0 (`iverilog -g2012` and
`vvp -n`) and the pinned Verilator 5.054 (`verilator --binary -Wno-fatal
-Wno-lint -Wno-style`), through `tools/oracle`:

| Program | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `#(parameter W = 8, parameter int N = W + 1, localparam int L = W * 2, parameter type T = logic [3:0], parameter int K = 3, parameter integer I = -7, parameter signed [3:0] S = -1, parameter bit [3:0] B = 3, parameter logic [7:0] V = 8'hA5, parameter int unsigned U = -1, parameter [3:0] F = 4'hB, G = 9, parameter signed [7:0] H = -4'd3, J = 8'd9)` with `input logic [W-1:0] a, output T y, input logic [N-1:0] b` | each expression in `parameter_ports_of_a_header_match_both_references` | the same | the same: 22 expressions, 44 comparisons, no mismatch |
| the same list with an untyped `N = W + 1` and `L = W * 2` | `$bits(N)` 33 and `$bits(L)` 64 | 32 and 32 | 32 and 32, with Verilator and Table 5-22; see "Reference disagreements" on the carry Icarus Verilog keeps; compared with Verilator alone in `aggregate_parameter_ports_of_a_header_match_verilator` |
| `#(parameter signed [7:0] S = -4'd3, T = 8'd9, parameter [3:0] V = 1, W = 9, parameter int W8 = 8'd7, N = W8 + 32'd1, parameter logic [7:0] P = 8'h0F, Q = P + 32'd1)`: a name alone continues a typed declaration | `S` -3, `T` 9 in 8 signed bits, `W` 9 in 4 bits, `$bits(N)` 32, `Q` 16 in 8 bits | the same | the same in `a_name_alone_in_a_parameter_port_list_continues_the_declaration_before_it` |
| `#(int W = 8'd7, N = W + 32'd1, logic [7:0] P = 8'h0F, Q = P + 32'd1)`: a `data_type` alone | `$bits(W)` 32, `N` 8, `Q` 16 in 8 bits | the same | the same |
| `#(parameter W = f(), N = g())` where `g` returns `$bits(a)` of a port declared after the parameters | `W` 8, `N` 8 | the same | the same, through the types the header resolved: `defaults_of_parameter_ports_call_module_functions` |
| `#(parameter W = M, M = 4)`: a default reads a parameter declared after it | rejects it: `Unable to bind parameter \`M\``, `A symbol with that name was declared here. Check for declaration after use.` | reads `4 4` | `` `M` is not a name this scope knows `` at the use, as a body parameter reads in order |
| `#(parameter W = $bits(a), L = $left(a))(input logic [7:0] a)`: a default reads the type of a port | rejects it: `Unable to bind wire/reg/memory \`a\`` | reads `8 7` | `` `a` is not a name this scope knows `` at the default: the parameters are read before the ports, and only a callee sees a port the header resolved later |
| `#(parameter W = v + 1)(input logic [7:0] v)`: a default reads a port's value | rejects it: `Unable to bind parameter \`v\`` | rejects it: `Expecting expression to be constant, but variable isn't const: 'v'` | `` `v` is not a name this scope knows `` at the default |
| `module m #()(input logic [7:0] a)` | `syntax error` | reads `$bits(a)` as 8 | reads the header and declares no parameter |
| `module m #(parameter W = 8, N = 2 * W);` instantiated `#(.W(3))`, and `module m #(parameter W = 8)(a, b);` with `output [W-1:0] y` | `9`; `W` 8 and `$bits(y)` 8 | the same | declares `W` and `N` with no port list, and `W` and no port of a header of names |
| `#(parameter int N, parameter W = N * 2)` instantiated without and with `#(.N(3)` | `Missing value for parameter \`N\`.`; then `3 6 6` | `Parameter without default value is never given value (IEEE 1800-2023 6.20.1): 'N'` and `Expecting expression to be constant, but variable isn't const: 'N'`; then `3 6 6` | `N` has the type it writes and no value: a read reports `` `N` is a variable: a constant expression may only read `` where it is read, and `$bits(N)` is 32 |
| `#(parameter U, parameter W = U + 1)`: neither a type nor a default, instantiated without and with `#(.U(4))`, and `#(parameter signed S, parameter int SW = $bits(S))` with `#(.S(8'sd5))` | `Missing value for parameter \`U\`.`; then `4 5 32`, `5 8` | `Parameter without default value is never given value`, `Expecting expression to be constant, but variable isn't const: 'U'`; then `4 5 32`, `5 8` | `U` is the scope's with no value and no type: each read of it reports `` `U` is a parameter port with neither a type nor a default value: an instance gives it its type and its value, and neither is known here `` at the name, where `W` and `$bits(U)` read it, and nothing at the declaration; the elaborator gives `U` the type and the value of the override, `4 5 32` and `5 8`, and reports `` parameter `U` has no value: `u` gives no override and the declaration has no default `` at the instance that gives none (§6.20.1), in `parameter_ports_without_a_type_or_a_default_match_both_references` |
| `#(parameter e_t G = 1)(input e_t p)` with `typedef enum { X, Y } e_t;` in the body | `syntax error` | `Reference to 'e_t' before declaration (IEEE 1800-2023 6.18)` | `` `e_t` is not a type this scope knows ``: a typedef the scope knows before the header gives its type |
| `#(parameter int W = 1, (* keep *) parameter J = 6, I = 7)` | `syntax error` | `1 6 7` | `1 6 7`, and `keep` is no name of the scope: the attribute is no assignment |
| `parameter logic [7:0] AV[2] = '{8'h01, 8'h23}`, `parameter struct { int a; byte b; } AS = '{1, 2}, AS2 = '{3, 4}`, `parameter byte AL[2] = '{5, 6}, AM[2] = AL` and `parameter enum { AA = 3, AB = 5, AC } AE = AB, AF = AC` | `sorry: Unpacked structs not supported.`, `sorry: unpacked array parameters are not supported yet.` | `AV[1]` 35, `$bits(AV)` 16, `AS.a` 1, `$bits(AS)` 40, `AL[0]` 5, `AM[1]` 6, `AE` 5, `AF` 6 | the same with Verilator alone: 15 expressions, 15 comparisons, no mismatch |
| `#(parameter type T = enum { A = 3, B }, parameter int W = B)` | `A` 3, `B` 4, `W` 4 | the same | the same, in `parameter_ports_enum_defaults_match_both_references` (6 comparisons) |
| `#(parameter time W = 2ns)` with `timeunit 1ps; timeprecision 1ps; localparam time V = 2ns;` and no timescale directive | `W` 0, `V` 2000 | `W` 2000, `V` 2000 | both 2000 under the module's time scale (§3.14.2, §5.8), as Verilator reads them (2 comparisons), including when a header default is retried |
| `#(localparam int K)`, `#(localparam int P = 1, K)`, and `#(localparam type K)` | rejects each missing localparam value | rejects each when instantiated without a value | an error at `K` requiring a default (§6.20.1); an overridable `parameter int K` still has its written type and no value |
| `#(localparam int P = 1, int K)` and `#(localparam int P = 1, type K)` | rejects the missing localparam default | rejects an attempted override of `K` because it is local | an error at `K`; a change of data type does not reset the localparam keyword |
| `#(parameter A[2], parameter int W = $bits(A))` with an instance supplying `.A('{1,2})` | unpacked array parameters are not supported | `W` 2 | `W` 2 from the implicit logic array type before the instance supplies a value |
| `#(parameter int P = int)`, `#(parameter int Q = 1, P = int)` and `localparam int P = int;` | rejects each | rejects each | an error at the default, as a value parameter requires a constant expression (§6.20.2); `#(parameter type P = int)` remains valid |
| `#(parameter int P = 1, signed K = 2)` and the same with `[3:0]` or `signed [3:0]` | syntax error | requires a parameter keyword for an implicit data type | an error at the signing or range; explicit `parameter signed [3:0] K = 2` and keywordless `logic signed [3:0] K = 2` remain valid (§A.1.3.1) |
| `#(parameter type A[2] = int, parameter int W = $bits(A))`, `#(parameter type T = int, A[2] = int)`, `#(parameter type A[2])`, and `localparam type A[2] = int;` in a body or in a constant function | rejects each: `sorry: unpacked array parameters are not supported yet.` | rejects the `[` as a syntax error in each but the continuation `T = int, A[2] = int`, where it stops with an internal error | an error at the dimension, as a type parameter is a name and an optional data type (§A.2.4, §6.20.3), and `A` is bound to no type; the dimensions of a value parameter remain its own: `type_parameters_take_no_unpacked_dimensions` |
| `module m #(N=2, M=3)();`, `#(N=2, parameter M=3)` and `#(N=2);` read as Verilog-2005 (`iverilog -g2005`, `verilator --lint-only --language 1364-2005`) | rejects each: omitting the initial `parameter` requires SystemVerilog | accepts each | an error at `N`, once, with `N` and `M` still bound, as Icarus Verilog reads the list; read as IEEE 1800 the same lists are valid in all three, and `#(parameter N=2, M=3)` is valid in both languages in all three: `a_verilog_header_requires_its_first_parameter_keyword` |

The references disagree on a list read as Verilog-2005 that starts with a
name, `#(N=2, M=3)`: Icarus Verilog 13.0 with `-g2005` rejects it and
Verilator 5.054 with `--language 1364-2005` accepts it. The standard
decides: the `module_parameter_port_list` of IEEE 1364-2005 §12.2.1
(§A.1.3) is `# ( parameter_declaration { , parameter_declaration } )`, and
each `parameter_declaration` starts with `parameter`, so only an element
after the first can be a name alone, continuing the
`list_of_param_assignments` before it. The list that starts with a
`list_of_param_assignments` is the `parameter_port_list` of IEEE 1800-2017
(§A.1.3). This crate reports the first name where the text is read as
Verilog-2005 and binds the names, so that what reads them reports nothing
more. The productions are cited without the text of the standards at
hand, as the rest of this section is.

A parameter port whose type the value of an instance's override gives is
reported where it is written, and waits for elaboration (#178). A type
parameter without a default, `#(type T)`, is bound by its name alone, to no
type of its own: a declaration that writes `T` as its type reports `` `T` is
not a type `` there. A default that reads the type of a port directly is an
error where the default stands; through a constant function of the body it
is read.

### The sign of a byte read from a string

IEEE 1800-2017 gives `getc` as `function byte getc(int i)` (§6.16.3) and
reads an index of a string as returning a byte, semantically equivalent to
`getc` (§6.16, Table 6-9). `byte` is an 8-bit two-state signed integer
(§6.11.1, Table 6-8 and §6.11.3). The typing layer reads that signed
`byte` through `getc`, an index of a named string, and an index after a
string concatenation or replication. Given `localparam string H = 24'h6162ff`
and `localparam string S = "ab"`, typing reads `H.getc(2)`, `H[2]`,
`{S, 8'hff}[2]` and `{2{H}}[5]` as -1. It also reads `int'(H.getc(2))` as
-1 because a wider type extends a signed value with its sign bit (§6.11.2).
A byte below 0x80 keeps its value, and an index outside the string reads 0.

Verilator 5.054 reads every spelling as an unsigned byte: it prints 255
for `H.getc(2)`, for `H[2]`, for `{S, 8'hff}[2]` and for
`int'({S, 8'hff}[2])`, and 0 for `H.getc(2) < 0`. A cast to `byte` and a
`getc` stored in a `byte` of a
constant function give -1 there, as here. So the seven calls that read
alike are compared in
`tests/typing_differential.rs::a_byte_of_a_string_is_signed_here_and_unsigned_in_verilator`,
and for the eight calls whose byte is at or above 0x80 the same test
records what each prints, side by side: what Verilator prints as measured,
and what this crate prints as the standard reads it.
`tests/typing_sv.rs::a_byte_read_from_a_string_is_a_signed_byte_through_getc_and_an_index`
checks all four forms at 0xff and also checks 0x80 and 0xfe through
`getc`, named-string indexing and concatenation indexing.
Of these four forms, elaboration reads the named-string index in a
parameter initializer through this layer's evaluator, and a concatenation
and the index after it likewise since #519, so
`localparam B = {S, 8'hff}[2]` gives -1 there too. The layers are one
reading, of `string_byte` in `iapyx/src/typing/methods.rs`, which
reads `localparam B = H[2]` as the signed 8-bit value -1.
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
reads one set of parameters in both layers, and
`tests/elaboration_differential.rs::a_byte_read_from_a_string_by_index_is_signed_here_and_unsigned_in_verilator`
records what Verilator prints for them.
Icarus Verilog 13.0 does not read the fixture: it refuses the parameter
with `The expression '24'd6382335' cannot be implicitly cast to the target type.`,
reads no method of a string but `len` (`Unknown or unsupport string
method: getc`), and reads no select after a concatenation (a syntax
error).

Measured on 2026-12-18.

### The methods of a string that write it

`putc`, `itoa`, `hextoa`, `octtoa`, `bintoa` and `realtoa` give no
value: each writes the string it is called on (IEEE 1800-2017 §6.16.2,
§6.16.11 to §6.16.15). This crate reads them as a statement of a constant
function, `s.putc(i, c);` or `void'(s.itoa(n));`, where the string is a
variable of the function, an argument it received, or an element or a
member of one. Read where a value is needed, the call is an error at the
method, and its type is `void` where none is asked for. The string is the
function's to assign: a constant of the scope, a hierarchical name or a
local declared `const` is reported at the receiver as the left-hand side
of an assignment is, on a branch the call does not run too.

- `putc` takes an `int` and a `byte`, and the byte replaces the character
  at the index. A character that is 0, a negative index and an index at or
  past the end of the string leave it unchanged: the clause says nothing
  of these, and slang (`master` at `93c005b`) and Verilator 5.054 read it
  so. An index of the receiver's own path that is outside the declared
  range or has an `x` names no element, as in an assignment, and writes
  nothing.
- `itoa`, `hextoa`, `octtoa` and `bintoa` take an `integer`, 32 bits and
  signed, and write it without leading zeros: `itoa` in decimal with a
  sign, and the others as the bits of the value, so a negative value is
  its two's complement, `ffffffff` for -1 in `hextoa` and `37777777770`
  for -8 in `octtoa`, as slang and Verilator 5.054 write it. An argument
  takes the conversion to the type of the formal one, as an assignment
  converts it: a `longint` keeps its low 32 bits, and a real is rounded,
  away from zero at a half. The standard and both references are silent
  on a value with an unknown bit; this crate writes `x` for a decimal,
  and `x` for a digit with such a bit, or `z` where every bit of the
  digit is `z`.
- `realtoa` takes a `real`. IEEE 1800-2017 §6.16.15 makes it the inverse
  of `atoreal`, as slang reads the clause. For a finite input this crate
  writes the fewest digits that `atoreal` reads back as the same value.
  Infinity and NaN produce nonnumeric strings, which `atoreal` reads as
  zero. The clause leaves the notation open. This crate follows the pinned
  Verilator's notation, exponential below 1e-4 and from one million, with
  a signed exponent of at least two digits, and decimal in between
  (`0.0001`, `1.5`, `-0.25`, `100000`, `1e+06`, `1.5e-07`).

Icarus Verilog 13.0 reads none of the six: `s.putc(i, c)` as a statement
is `Enable of unknown task`, and `s.itoa(n)` in a constant function
aborts on an assertion. Verilator 5.054 reads all six in a constant
function, and the 47 calls of
`tests/typing_differential.rs::string_methods_that_write_their_string_match_verilator`
are compared with it alone. It reports an internal error for a receiver
behind a select, as `names[1].putc(0, "Q")` or `st.s.itoa(5)`, which this
crate reads; those are in `tests/typing_sv.rs` alone. It keeps six
significant digits in `realtoa`, so `realtoa(123456789.0)` gives
`1.23457e+08` there, which `atoreal` reads as 123457000, where this crate
writes `123456789`, as §6.16.15 asks; that case is in `tests/typing_sv.rs`
alone too.

A cast to `void` has the type `void` and gives no value (§6.24):
`void'(s.itoa(5));` is one statement, and a value of that type initializes
no parameter of another type, as the call of a function declared `void`
does not (§13.4).

Measured on 2026-12-18.

### A string as an operand of a concatenation

A concatenation with an operand of the string type is a string (IEEE
1800-2017 §6.16, §11.4.12): each operand is converted to a string as an
assignment converts it, a string as it stands and an integral value as its
bytes without the zero bytes, and the characters are joined in
order. The width limit applies to the bytes left after conversion. A string
replication accepts an integral runtime expression as its count. A literal
such as `"Q"` gives a string in `{n{"Q"}}` when `n` is a variable or a
nonconstant function call, and a packed value when the count is constant
(Table 6-9). Zero copies of a string give the empty string. The evaluator
diagnoses a count containing X or Z. A single index after either expression
reads a byte starting at index zero and gives zero outside the string: the
signed `byte` that `getc` returns, as Table 6-9 makes the index equivalent
to `getc` (see [The sign of a byte read from a string](#the-sign-of-a-byte-read-from-a-string)).

Verilator 5.054 requires a constant result from a function call used as
the count, including `{copies(){"Q"}}` where `copies` returns `$urandom()`.
The typing evaluator accepts the call in a runtime expression and
diagnoses it in a constant initializer.

The result initializes a string, is read by the methods of a string and
compares as a string, and reaches an integral
target only by an explicit conversion, as a value of the string type does
(§6.16, §10.8). A parameter with no written type takes the type of its
value (IEEE 1364-2005 §3.11; IEEE 1800-2017 §6.20.2), which is `string`
here. A string literal alone is still the unsigned constant it stands for
(IEEE 1364-2005 §2.6.1): `{"a", "b"}` is a 16-bit vector, and `{S, "c"}`
of `localparam string S = "ab"` is `"abc"`. A method is not called on the
concatenation itself, as it is not on the result of a method; a parameter,
a local or an argument carries the string to it.

| Expression, of `localparam string S = "ab"` and `localparam string E = ""` | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `localparam T = {S, "c"};` | a vector of the characters: `$bits(T)` is 24, `%h` prints `616263` and `%s` prints `abc` | a string: `$bits(T)` is 24 and `%0d` prints `abc` | the string `abc`, in a parameter of the type `string` |
| `localparam string T = {S, "c"};` and `localparam string T = {2{S}};` | aborts: `internal error: I don't know how to elaborate(ivl_type_t) this expression` | `abc`, and `abab` | `abc`, and `abab` |
| `localparam [23:0] V = {S, "c"};` | refuses the parameter: `The expression '{S, "c"}' cannot be implicitly cast to the target type.` | stops with `Internal Error: ../V3Number.cpp: Number operation called with non-logic (double or string) argument` | an error at the initializer, as for a value of the string type |
| `{S, 8'h00}`, `{8'h00, S}` and `{S, 8'h00, S}`, each as a string | aborts as above | `ab`, `ab` and `abab`: a byte that is 0 gives no character | `ab`, `ab` and `abab` |
| `{32'h41, S}` | aborts as above | `Aab` | `Aab` |
| `{16'h6100, S}` and `localparam string T = 16'h6100;` | aborts as above; and refuses the assignment: `The expression '16'd24832' cannot be implicitly cast to the target type.` | `aab`, and `a`: a byte that is 0 gives no character, wherever it stands | `aab`, and `a` |
| `{E, "x"}`, `{S, E}` and `{E}`, each in a parameter with no written type | 16 bits `0078`, 24 bits `616200` and 8 bits `00`: the empty string is one NUL byte | 8 bits `78`, 16 bits `6162` and no bit | the strings `x`, `ab` and the empty string |
| `{S, "c"}[23:16]` | a syntax error: it reads no select after a concatenation | rejects: `Illegal bit or array select; type does not have a bit range, or bad dimension: data type is 'string'` | an error at the select: `` `string` has no bits to select `` |
| `{S, 8'hff}[2]` and `int'({S, 8'hff}[2])` | a syntax error: it reads no select after a concatenation | `255` and `255`: an unsigned byte, which a wider type takes extended with zeros | `-1` and `-1`: the signed `byte` of `getc`, extended with its sign bit (§6.16.3, Table 6-9, §6.11.1) |
| `{0{S}}` in a parameter initializer | refuses: `Concatenation repeat may not be zero in this context.` | the empty string | the empty string |
| `{S, "c"}` compared with `"abc"` and with `{"a", "bc"}` in a parameter initializer | `1` and `1`, as vectors of one width | `1` and `1`, as strings | `1` and `1` |
| `int'({S, "c"})` | `6382179` | `6382179` | `6382179`, a cast to an integral type keeping the low bytes (§6.24.1) |
| `24'({S, "c"})` | refuses it: `Cast base expression must be a vector type.` | stops with `Internal Error: ../V3Number.cpp: Number operation called with non-logic (double or string) argument` | an error at the operand: the operand of a size cast shall be an integral value (§6.24.1), as `8'(S)` is; `shortint'({S, "c"})` and `int'({S, "c"})` read the low bytes |
| `$bits({S, "c"})` | 24 | 24 | an error, as `$bits` of any value of the string type is: a string has no fixed size |
| `t = {s, "c"};` and `{s, "c"} == "abc"` in a constant function | aborts: `eval_tree.cc: failed assertion lv.len() == rv.len()` | the string, and `1` | the string, and `1` |

Icarus Verilog 13.0 reads the characters of a string operand as a vector
in a parameter with no written type, and stops where a string is the
target, where the operand is in a constant function, or where a comparison
joins two of its vectors of different widths. So the 18 cases in parameter
initializers of
`tests/typing_differential.rs::string_concatenations_match_both_references`
are compared with both references, each comparison of two sides of as many
characters, and the 25 calls of constant functions of
`tests/typing_differential.rs::string_concatenations_in_constant_functions_match_verilator`
with Verilator 5.054 alone. A size cast of the string is an error in this
crate, as Icarus Verilog 13.0 refuses it (§6.24.1), and the bound of the
characters is in `tests/typing_sv.rs` alone. Slang (`master` at `2c2de69`) reads the
conversion as §6.16 asks and drops every byte that is 0, as Verilator 5.054
and this crate do, and warns that strings and integers cannot be mixed in
a concatenation (`ConcatWithStringInt`, "use a cast if this is desired"),
a form both references read. Since
[#519](https://github.com/2AMLogic/iapyx/issues/519) the elaborator reads a
concatenation through this evaluator in a parameter initializer as a
constant function does, and an integral parameter refuses the string as it
does here; before, the elaborator's own evaluator reported the operand as
unavailable in a parameter initializer.
[elaboration-coverage.md](elaboration-coverage.md)
records both readings. Measured on 2026-12-18.

### A relational comparison of strings

The relational operators `<`, `<=`, `>` and `>=` take two string
expressions or a string expression and a string literal (IEEE 1800-2017
§6.16, Table 6-9, §11.4.4). A string literal beside a string is converted
to a string, a byte that is 0 giving no character. At the first byte
where the strings differ the smaller byte is less, and a string that is
a prefix of the other is less. This is the order whose sign `compare`
gives (§6.16.6). The result is a two-state `bit`, verified by type
identity in addition to its width. Ordering a string with an integral
or real operand is an error at the comparison. An integral value can
be explicitly converted to a string before ordering. String equality
with `==` and `!=` converts an integral operand to a string and returns
`logic`. The case equalities return `bit` and preserve unknown integral
bits for matching (Table 11-1). The wildcard equalities take no string.
The comparison is read in a local parameter, in a parameter with no written type, typed on a
variable that has no value, and in a constant function: of two
arguments, of a local and an argument, of an element of an array of
strings and of a member of a struct, in a loop and in a branch.

The references can disagree when the two sides have different numbers
of characters, and the standard decides:

| Expression, of `localparam string S = "ab"` and `localparam string E = ""` | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `S <= "ab"`, `S < "ho"` and `E < "a"` | 1, 1 and 1 | 1, 1 and 1 | 1, 1 and 1 |
| `S < "abc"` and `{S, "c"} < "abd"` | 1 and 1 | 1 and 1 | 1 and 1 |
| `S < "b"` and `"b" > S` | 0 and 0: the characters as vectors of one width, the shorter filled with zeros | 1 and 1 | 1 and 1 |
| `S < "ab\0"`, `S <= "ab\0"` and `"a\0" < S` | 1, 1 and 1: the literal keeps its byte that is 0 | 0, 1 and 1 | 0, 1 and 1 |
| `S < 8'h63`, `S > 8'h63` and `8'h63 > S` | 0, 1 and 0 | 1, 0 and 1 (extension) | errors at the comparison (Table 6-9) |
| `S < 32'h616200` and `32'h616200 > S` | 1 and 1 | 0 and 0 (extension) | errors at the comparison (Table 6-9) |
| `"ab" < "b"`, two literals and no string of the string type | aborts: `eval_tree.cc: failed assertion lv.len() == rv.len()` | 0, as vectors | 0, as vectors (IEEE 1364-2005 §2.6.1) |
| `S == 5` | aborts as above | 0 | 0 |
| `a < b` of two arguments `"ab"` and `"b"`, in a constant function | 0 | 1 | 1 |

In a constant function the reading of Icarus Verilog 13.0 depends on
where the strings come from: `"ab" < "b"` is 0 through two arguments and 1
through a local and a literal, and `"" < "ab"` is 0 through two arguments;
it declines the unpacked struct that the fixture of the calls declares.
In a process it reads two string variables in the order §6.16 gives, a
string beside an integral variable as vectors, and it aborts on an
assertion where a string stands beside a number literal, as `t > 5`. So
the 29 cases of `string_relations_match_both_references` are cases
where both references agree (58 comparisons), including strings of
different lengths. The 35 cases of `string_orders_match_verilator`
and the 22 calls of `string_orders_in_constant_functions_match_verilator`
compare legal operands with Verilator 5.054 alone (57 comparisons).
`tests/typing_sv.rs` checks the rest against the standard. The elaborator's own evaluator reports the
comparison as not elaborated yet in a parameter initializer, and a
constant function reads it, as
[elaboration-coverage.md](elaboration-coverage.md) records. Measured on
2026-12-18.

### A string in `$bits`, `inside` and `case`

A value of the string type has no size of its type. `$bits` reads its
value and gives 8 for each of its characters (IEEE 1800-2017 §20.6,
§6.16), the empty string giving 0; the type `string` alone,
`$bits(string)` or a typedef of it, has none and is still an error, as
Icarus Verilog 13.0 reports one. A string literal is the integral constant
it stands for, so `$bits("ab")` is 16 as it always was. A string variable
has no value to size in a constant expression: the call has the type `int`,
a variable's initializer that writes it type-checks, and a parameter
initializer reports the variable as one a constant expression may not
read, as Verilator 5.054 refuses it.

The array query functions read a string value the same way, as the packed
constant of its characters (IEEE 1364-2005 §2.6.1; IEEE 1800-2017 §5.9):
`$size` is 8 for each character and 8 for a string of none, `$left` and
`$high` are that less one, `$right` and `$low` 0, `$increment` 1 and
`$dimensions` 1, where §20.7 gives the `string` type no dimension of its
own. Icarus Verilog 13.0 reads `$size(S)`, `$left(S)`, `$right(S)`,
`$high(S)`, `$low(S)` and `$increment(S)` of `localparam string S = "abc"`
as 24, 23, 0, 23, 0 and 1 and counts no dimension; Verilator 5.054 answers
24 to each of them. Elaboration follows the standard and, where it leaves
room, Icarus Verilog 13.0, and counts the range as one dimension
([elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)).
An element of an unpacked array of strings reads that element's bytes.
`tests/typing_sv.rs::array_queries_of_a_string_value_read_its_bytes` is
the regression of the typing layer.

`inside` uses the equality operator `==` on each member of its list and the
relational operators on the bounds of a range (§11.4.13). Where the
operand or a member is of the string type, the operand is compared with
each member and each bound as those operators compare the two of them
(§6.16, Table 6-9): two strings, or a string and an integral value, by
their characters after the conversion an assignment to a string makes, and
a range in the order a prefix is less. So an integral member is converted
as `==` converts it, and a bound shall be a string or a string literal, as
the relational operators require; a bare integral bound, which Verilator
5.054 reads as no match, is an error at the bound, as `S < 1` is. Two
integral operands are compared as they are without a string: at the common
width and signedness of the integral operands in the set, with the member
on the right of `==?`. The selector is evaluated once. A string literal as the
operand or as a member is the unsigned constant it stands for (IEEE
1364-2005 §2.6.1). Before this was read, `inside` passed over a member
written as a string literal and an operand written as one without reading
them, so `"a" inside {"a"}` read 0.

For a string member, §11.4.13 uses `==`. The integral selector's arithmetic
therefore runs at its own width before §6.16 converts the result to a
string. At eight bits, `((8'h61 << 4) >> 4)` gives `8'h01` and
`8'hff + 8'h01` wraps to zero, which converts to the empty string.
Verilator 5.054 widens the arithmetic to 64 bits for `inside`, giving
`64'h61` and `64'h100` respectively. Its `==` and constant-function
`case` (§12.5) use the selector's own width and agree with this crate.

A `case` of a constant function whose selector, or one of the expressions
of an arm, is of the string type compares the selector with each of them
in order and runs the first arm that matches (§12.5, §13.4), by their
characters as `inside` compares; with no arm that matches and no `default`,
the statement after the `case` runs. An `x` or a `z` bit of an integral
expression equals no bit of a string, where `inside` reads it as 0; `casez`
and `casex` pass over the bits that are do-not-cares to them (§12.5.1).
[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
records where the references part. A `case ... inside` beside a string is
read as the next section records. In a pattern-matching case (§12.6.1), a string selector can bind to a
pattern variable. For example, `.s &&& s.len() == 3` selects a
three-character string. Constant expression patterns require integral
values (§12.6).

Measurements from 2026-12-18 and 2026-12-19 use
`localparam string S = "ab", E = "", A = "a"`.

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `$bits(S)`, `$bits("ab")` and `$bits({S, "c"})` | 16, 16 and 24 | the same | the same |
| `$bits(E)` | 8 | 0 | 0 |
| `$bits(s)` of an argument `"Hello, World"` and `$bits(t)` of a local `"abcd"` of a constant function | 1 and 1 | 96 and 32 | 96 and 32 |
| `$bits(v)` of `string v`, in a parameter initializer | 1 | refuses: `Expecting expression to be constant, but variable isn't const: 'v'` | an error at `v`: a variable in a constant expression |
| `$bits(string)` | `Invalid data type for $bits()` | internal error, `AstNode is not of expected type` | an error at the argument: a fixed-size bit-stream type is required |
| `S inside {"ab", "c"}`, `S inside {"c"}` and `E inside {""}` | `sorry: "inside" expressions not supported yet` | 1, 0 and 1 | 1, 0 and 1 |
| `S inside {16'h6162}`, `S inside {24'h610062}` and `"ab" inside {S}` | the same | 1, 1 and 1 | 1, 1 and 1 |
| `S inside {["aa":"ac"]}` and `S inside {[L:H]}` of `localparam string L = "aa", H = "ac"` | the same | 1 and 1 | 1 and 1 |
| `S inside {"aa", [1:2]}` | the same | 0 | an error at `1` (Table 6-9) |
| `((8'h61 << 4) >> 4) inside {A}` | the same | 1 | 0 |
| The same selector with `{A, 64'h0}` or `{64'h0, A}` | the same | 1 in both orders | 0 in both orders |
| `(8'hff + 8'h01) inside {E}` | the same | 0 | 1 |
| The same selector with `{E, 8'h55}` or `{8'h55, E}` | the same | 0 in both orders | 1 in both orders |
| `1.5 inside {S}` | the same | internal error, `Number operation called with non-logic (double or string) argument` | an error at `1.5` |
| `"a" inside {"a"}` and `8'h61 inside {"a", 8'h62}`, integral operands alone | the same | 1 and 1 | 1 and 1; 0 and 0 before the literals were read |
| `case (s) "ab": return 1; "c", "d": return 2; S: return 3; default: return 0;` of `"ab"`, `"c"` and `"d"` | aborts: `net_func_eval.cc: failed assertion item_val.len() == case_val.len()` | 1, 2 and 2 | 1, 2 and 2 |
| `case (x) S: return 5; "a": return 1; default: return 0;` of an `int x` given `16'h6162` and `97` | aborts as above | 5 and 1 | 5 and 1 |
| `casez (s) "ab": return 1; default: return 0;` of `"ab"` | aborts as above | 1 | 1 |

The 5 cases of `bits_of_a_string_value_match_both_references` are compared
with both references (10 comparisons); Icarus Verilog 13.0 prints 8 for an
empty string and 1 in a constant function, and keeps the carry of a
difference of two `$bits` past the width of an untyped parameter, so
those are left out. The 10 cases of
`bits_of_strings_in_constant_functions_match_verilator`, the 33 of
`inside_of_strings_match_verilator`, the 10 of
`inside_of_string_literals_match_verilator`, the 20 calls of
`inside_of_strings_in_constant_functions_match_verilator` and the 33 calls
of `cases_of_strings_match_verilator` are compared with Verilator 5.054
alone (106 comparisons). `inside_of_strings_match_verilator` excludes the
bare integral bounds and the computed selectors in the table where the
64-bit widening changes membership. The rule test
`inside_compares_computed_selectors_with_strings_at_their_own_width`
checks each of those selectors against a string alone and against a mixed
set in both orders. `tests/typing_sv.rs` checks the rest against the
standard. The elaborator's own evaluator reports `$bits` of a string value
and `inside` as not elaborated yet in a parameter initializer, and a
constant function reads all three, as
[elaboration-coverage.md](elaboration-coverage.md) records.

### `case ... inside` in a constant function

A `case ... inside` of a constant function compares the selector with each
arm as the `inside` operator compares a member of its list (IEEE 1800-2017
§12.5.2, §11.4.13): a value of an arm by the wildcard equality, as this
crate reads it, so an `x`, `z` or `?` of the arm matches any bit of the
selector; a range `[low:high]` by its two bounds, with the selector inside
where both comparisons are true and not inside where either is false or
unknown. The first arm the selector is inside runs; with no arm that
matches, the `default` runs, else the statement after the `case`. The
integral selector, the values and the bounds are compared at the widest of
their widths, signed only where all are signed, as the members of an
`inside` set are. Beside a string of the string type a member compares by
`==` and a range in the order of Table 6-9, and a bound shall be a string
or a string literal. Every arm is typed before the selector is read, once,
and the arms after the one that runs are not read. Before this was read, a
range was reported as unsupported at the range, where it had been passed
over in silence and its arm never matched, and a value of an arm compared
by `==` alone.

Neither reference reads a range where a constant is needed. Measured on
2026-12-19 with the pinned builds, for
`function automatic int f(input int x); case (x) inside [1:2], 5: return 1; default: return 0; endcase endfunction`
and `localparam P = f(1);`:

| Expression | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `f(1)`, `f(2)`, `f(3)` and `f(5)` in a parameter initializer | a syntax error: it does not parse `case ... inside` | `Expecting expression to be constant`, at `Location of non-constant INSIDERANGE` | 1, 1, 0 and 1 |
| The same calls from an `initial` block at run time | the same | 1, 1, 0 and 1 | 1, 1, 0 and 1 |
| `case (x) inside 3'b1??: return 1; 3'b0?1: return 2; default: return 0;` of a `logic [2:0] x` given `3'b101`, `3'b001` and `3'b011`, in a parameter initializer | the same | 0, 0 and 0 | 1, 2 and 2 |
| The same calls at run time | the same | 1, 2 and 2 | 1, 2 and 2 |

So the ranges and the wildcards are checked against the standard in
`tests/typing_sv.rs` alone. The 21 calls of `cases_inside_match_verilator`,
whose arms hold values with no wildcard bit, are compared with Verilator
5.054 alone and match. Verilator 5.054 at run time reads a `?` of an arm
as the wildcard equality does, as §11.4.13 gives, and in a constant
function reads no arm with a `?` as matching; this crate follows the
standard and its run-time reading.

### Unbounded endpoints of an `inside` range

For the integral and string operands supported here, IEEE 1800-2017
§11.4.13 and §12.5.2 give the same membership test in an expression and
in a case item. `[$:hi]` compares only against `hi` and `[lo:$]` only
against `lo`. An unknown comparison against a finite bound still gives X.
§11.4.13 allows `$` at one end of a range beside a finite bound at the
other, so this crate reports `[$:$]` as an error, as slang 12.3.0 in
IEEE 1800-2017 mode does. Verilator 5.054 instead warns `INSIDETRUE`,
that it is always true, and under `-Wno-fatal` builds it and returns 1.

Measured on 2026-12-30 with Icarus Verilog 13.0 and Verilator 5.054.
Icarus reports a syntax error for the open-ended expression ranges.

| Probe | Verilator | iapyx |
|---|---|---|
| `-2` and `0` in `[$:-1]`, and `3` and `2` in `[3:$]` | 1, 0, 1, 0 | Same four parameter comparisons in `known_expressions_match_both_references` |
| `(4'd15 + 4'd1) inside {[$:4'd0]}` | 0, with a warning that the addition is widened to 32 bits | 1. The selector and finite bound both have width four, so the sum wraps to zero |
| A `string` parameter in `[$:"bb"]` or `["bb":$]` | Rejects the unbounded endpoint | Compares the string to the finite bound in character order (§6.16) |
| A run-time `case (x) inside` with arms `[$:-1]`, `[3:$]`, then `default`, returning 1, 2, 3 respectively | Returns 1 for −2, 0 and 3, although its stand-alone one-sided expressions distinguish these inputs | Returns 1, 3 and 2, selecting the first matching arm |

### An index of a string

IEEE 1800-2017 reads `Str[index]` in Table 6-9 (§6.16) as "a byte, the
ASCII code at the given index", 0 for an index out of range, "semantically
equivalent to `Str.getc(index)`" (§6.16.3). So an index of a string value,
`S[1]` of `localparam string S = "ab"` or `v[n]` of `string v`, has the
type `byte`, signed (§6.11.1), and the value `getc` gives: 98 for `S[1]`,
and 0 for `S[2]` and for `S[-1]`. The index is converted to a signed 32-bit
`int`, the argument type of `getc` (§6.16.3). Unknown bits above the 32nd
are dropped, so `S[64'hxxxx_xxxx_0000_0001]` is 98. An index with an `x`
among the 32 kept bits reads 0.

An unbased literal takes the 32-bit index width in this crate. Parentheses
and the unary operators `+`, `-` and `~` pass that width to the literal
(Table 5-22, §11.4.6). Other index expressions are self-determined
(`S[1 ? '1 : '1]` is 98). Both this crate and Verilator 5.054 return 0 for
`S[('1)]` and `S[+'1]`, 98 for `S[-'1]` and 97 for `S[~'1]`.
For the five expressions below, Verilator's results correspond to applying
the unary operators at one bit. That selects byte 0 or 1 of `"ab"`. The
32-bit results are negative, so each index reads 0 here.

| Expression | Index in this crate | Byte in this crate | Byte in Verilator 5.054 |
|---|---:|---:|---:|
| `S[~('0)]` | -1 | 0 | 98 |
| `S[~'0]` | -1 | 0 | 98 |
| `S[-(-'1)]` | -1 | 0 | 98 |
| `S[~(~'1)]` | -1 | 0 | 98 |
| `S[~-'1]` | -2 | 0 | 97 |

`S[8'hff + 8'd2]` reads index 1, as Verilator 5.054 reads it,
while the same expression as the argument of `getc` is context-determined
(§11.6, §6.16.3) and reads index 257: the two spellings differ there by the
width the standard gives the argument, and Verilator reads both as 1.

This crate reads the byte's value from a constant string, including a
parameter or a constant function's local, argument, array element or struct
member. A variable has the type alone. A wider type sign-extends the byte
(§6.11.2), a second select reads a bit of it, and a type reference reads
its type. The select after a concatenation or a replication with an
operand of the string type is read by the same path (see
[A string as an operand of a concatenation](#a-string-as-an-operand-of-a-concatenation)).
A string has no other select: a range or a part select is an error at the
select, `` `string` has no bits to select ``.

In a constant function, `s[i] = c` converts the right-hand side to a byte
and replaces character `i` using the same write as `putc` (§6.16.2). An
unknown or out-of-range index has no destination. A zero byte leaves the
character intact. Compound assignments and increments read the signed byte
at that index. A packed select of the byte updates only the selected bits.

For `s = "ab"; s[1] = "X"` in a constant function, Icarus Verilog 13.0
returns an unknown value for `s[1]`. Verilator 5.054 rejects the indexed
lvalue during constant evaluation (`GETCREFN`) and updates the character
at run time. The differential test compares iapyx's parameter values
with Verilator's run-time calls, including zero bytes, writes outside the
string, compound assignments and increments.
The test compares the three result bytes individually via `getc`
(§6.16.3). After writing `8'hff` to the last character of `"abc"`,
both tools read the bytes `61 62 ff`. Casting that string to `int`
in Verilator's run-time function yields `32'hffff_ffff`, while the
packed character representation in iapyx yields `32'h0061_62ff`
(§6.16, §6.24.1).

Verilator 5.054 reads the index as this crate does in 34 calls of
`tests/typing_differential.rs::an_index_of_a_string_matches_verilator`:
the byte of a string parameter, of the empty string and of an index outside
the string, of a local, of an argument and of a local a loop indexes, in
constant functions too, and the byte cast to `byte` and to `int`. It reads
the byte unsigned, as it reads `getc` (see
[The sign of a byte read from a string](#the-sign-of-a-byte-read-from-a-string)):
for `nh[2]` of `localparam string nh = 24'h6162ff` it gives 255, where this
crate, reading the signed `byte` of the standard, gives -1. The same test
checks each side's output for four calls affected by byte signedness and
the five unary indexes in the table above.

Elaboration reads the index of a string in a parameter initializer through
this layer's evaluator, which reads the index through `getc_index`
in [`iapyx/src/typing/methods.rs`](../iapyx/src/typing/methods.rs), as
`Evaluator::string_index_for` in
[`iapyx/src/typing/expr.rs`](../iapyx/src/typing/expr.rs) calls it: the
index cut to 32 signed bits, an unbased literal as wide as that `int`, and
any other index self-determined. Until 2026-12-19 the elaborator's own
evaluator read the index whole and an unbased literal as one bit, so
`localparam A = S[64'h1_0000_0001]`, `S[64'h1_0000_0000]` and
`S[64'hxxxx_xxxx_0000_0001]`
gave 0 where this layer gives 98, 97 and 98, and `S['1]` gave 98 where this
layer gives 0. Verilator prints 98, 97, 98 and 0 for the four in a
parameter initializer, as both layers do now: measured on the 5.050 build of
the host that made the change, where the pinned 5.054 reads
`ns[64'h1_0000_0001]`, `ns[64'hxxxx_xxxx_0000_0001]` and `ns['1]` as this
crate does in
`tests/typing_differential.rs::an_index_of_a_string_matches_verilator`, and
`tests/elaboration_differential.rs` compares the elaborator's values of its
differential case `an index of a string cut to the int of getc`
with Verilator. Of the five unary indexes in the table above the elaborator
read Verilator's byte before and reads 0 now, as this layer does.
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
holds both layers to one value for an index at or beyond bit 32, unknown
bits above the 32nd, an unbased literal under each of `+`, `-`, `~` and the
parentheses, a name of a constant and a self-determined sum.

Icarus Verilog 13.0 reads `S[1]` in a parameter initializer as one bit of
the vector of the characters, `16'h6162`: `$bits` is 1 and `S[1]` is 1,
`S[2]` is 0 and `S[-1]` is `x`. It aborts on an assertion where a sum, as
`S[1] + S[0]`, or a comparison, as `S[1] == 98`, takes such an index. At
run time it reads `v[n]` and `v[1]` as 98 and `v[5]` as 0, as Verilator
5.054 does. The standard decides; what it prints for the three plain indexes
is recorded in the same test.

Elaboration reads the byte of a string parameter in a parameter initializer
through this layer's evaluator, which reads it with `string_byte` in
[`iapyx/src/typing/methods.rs`](../iapyx/src/typing/methods.rs): the
signed `byte`, where Verilator 5.054 reads it unsigned.
`tests/elaboration.rs::elaboration_and_typing_give_one_parameter_value_in_each_agreeing_family`
checks that both layers read 0x80, 0xfe and 0xff as signed 8-bit values
and return 0 for an unknown or out-of-bounds index. It also checks sign
extension of 0x80 and 0xff to 12 bits and of 0xff to `int`.

Measured on 2026-12-18.

### An index of a path in a statement a constant call does not run

IEEE 1800-2017 §13.4.3 has a constant function call evaluated during
elaboration, by running the function on its constant arguments. This crate
reads the clause so that a value has to be constant only where that run
reads it. A statement the run does not reach reads nothing, so an index of
a path there has no value to be constant, whatever ends the path: a method
that returns a value, a type query, a member, or nothing after the select.
The names in the index shall still resolve, and the index needs a constant
value where the statement runs.

Measured on 2026-12-18 with the pinned builds, `verilator --binary
-Wno-fatal -Wno-lint -Wno-style` and `iverilog -g2012`, on

    module m;
      int i;
      typedef enum { A, B, C } e_t;
      function automatic int f();
        <locals>
        <statement>
        return 1;
      endfunction
      localparam int N = f();
      initial $display("N=%0d", N);
    endmodule

for each `<statement>` below, with the locals the row names:

| Statement | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `if (0) return b[i].len();`, and the same with `b[i + 1]`, of `string b[2]` | accepts, `N` is 1 | accepts, `N` is 1 | accepts, `N` is 1 |
| `if (0) return a[i].num();`, `a[i].num`, `a[i].first()`, `a[i].last()`, `a[i].next()`, `a[i].next` of `e_t a[2]` | accepts | accepts | accepts |
| `if (0) return c[i];`, `c[i + 1]`, `c[d[i]]` of `int c[2]`, `d[2]`, and `if (0) c[i] = 1;` | accepts | accepts | accepts |
| `if (0) return b[missing].len();`, `a[missing].next()`, `a[missing].next`, `a[missing].num()` | accepts | rejects: `Can't find definition of variable: 'missing'` | rejects: `` `missing` is not a name this scope knows `` |
| `return b[i].len();` | aborts: `assert: net_func_eval.cc:1176: failed assertion id != NOT_BUILT_IN` | stops: `Internal Error: ../V3Simulate.h:331: No value found for node.` | rejects at `i`: `` `i` is a variable `` |
| `return c[i];` | rejects: `` A reference to a non-local net or variable (`i') is not allowed in a constant function. `` | stops with the same internal error | rejects at `i` |
| `if (0) return i;` | accepts | accepts | rejects at `i` |
| `return c[$CLOG2(1)];` of `int c[2]` | rejects: `$CLOG2 is not a built-in function, so cannot be used in a constant function.` | rejects: `Unsupported or unknown PLI call: '$CLOG2'` | rejects: `` `$CLOG2` is not a system function; did you mean `$clog2`? `` |
| `if (0) return c[$CLOG2(1)];` | accepts, `N` is 1 | rejects: `Unsupported or unknown PLI call: '$CLOG2'` | rejects with the same words |
| `if (0) return c[$random()];` | accepts, `N` is 1 | accepts, `N` is 1 | accepts, `N` is 1 |
| `if (0) return c[$nosuch()];` | accepts, `N` is 1 | rejects: `Unsupported or unknown PLI call: '$nosuch'` | accepts, `N` is 1 |

Icarus Verilog 13.0 checks none of a branch it does not take, so it
also accepts the unknown name there. Verilator 5.054 resolves every name
and accepts each statement it does not run. This crate follows Verilator
5.054 on the name: an unknown name is an error wherever it is written. It
still diagnoses a bare read of a module variable in a branch that is not
run, where both references accept it;
`tests/elaboration.rs::checking_untaken_paths_respects_local_scopes_and_does_not_evaluate_them`
pins that.

Outside an `if` whose condition is decided, Icarus Verilog 13.0 reads every
statement of the body: after `return`, in a `case` arm that is not
selected, in a loop body that is not entered, and in the arm of `?:` or
the operand of `&&` that it does not read, it rejects `c[i]` as a
reference to a non-local variable, as it rejects `i`. Verilator 5.054
accepts each. This crate runs none of those statements either, so it
checks the index of a path in them for its names alone.

Verilator 5.054 alone reads an element of a local array of unpacked
structs: it accepts `if (0) return s[i].c.len();` of `s_t s[2]` for
`typedef struct { string c; } s_t;`. Icarus Verilog 13.0 refuses the struct
type itself (`sorry: Unpacked structs not supported.`).

A system function name is case-sensitive (IEEE 1800-2017 §5.6.3), so
`$CLOG2` names nothing, in an index as anywhere else, while a runtime system
function such as `$random` names one whose value is not constant. Icarus
Verilog 13.0 reads none of a branch it does not take, so it accepts the
misspelt name there. Verilator 5.054 rejects the misspelt name in the
statement it does not run and accepts `$random()` in it. This crate follows
Verilator 5.054 on both: the misspelt name is reported whether or not the
statement runs, with the same words at the call, and a runtime system
function in an index is reported only where the statement runs. A name that
is no system function of the standard, as `$nosuch`, is reported where the
statement runs, and accepted where it does not run: this crate has no list
of every system function of the standard, so it cannot tell such a name
from one it has not read yet.

`tests/typing_sv.rs::an_index_in_an_untaken_branch_is_checked_for_names_alone`
checks the accepted statements against the standard,
`tests/typing_sv.rs::an_unknown_name_in_an_index_is_reported_whatever_ends_the_path`
and `tests/typing_sv.rs::local_receiver_indices_are_validated_in_untaken_branches`
the unknown name,
`tests/typing_sv.rs::a_misspelt_system_function_in_an_index_is_reported_whether_or_not_the_statement_runs`
the misspelt system function in both statements,
`tests/typing_sv.rs::a_runtime_system_function_in_an_index_of_an_untaken_statement_is_accepted`
the runtime system function, inside a type query too, and
`tests/typing_sv.rs::an_index_of_a_statement_a_constant_call_runs_needs_a_constant_value`
the value that a statement the call runs reads.

### A real converted to an integral value

IEEE 1364-2005 §4.8.2 rounds a real converted to an integer to the nearest
integer, away from zero at a half, and §5.4.1 writes that integer in the
target's width in two's complement; a size cast does the same in the cast's
width (IEEE 1800-2017 §6.24.1). A negative real is extended with ones above
bit 127 as below it, and a real beyond 128 bits keeps every bit of the
integer it rounds to. For `localparam real R = -2.5;`:

| Expression | Icarus Verilog 13.0 | Verilator 5.054 and this crate |
|---|---|---|
| `200'(-2.5)` and `200'(R)` | refuses the size cast: `Cast base expression must be a vector type.` | `fffffffffffffffffffffffffffffffffffffffffffffffffd`, which is -3 |
| `localparam [199:0] A = -2.5;` | the same bits | the same bits |
| `200'(2.0**128)` | refuses the size cast | `00000000000000000100000000000000000000000000000000` |
| `localparam [199:0] D = 2.0**128;` | the same bits | the same bits |
| `200'(1e40)` | refuses the size cast | `00000000000000001d6329f1c35ca500000000000000000000` |
| `localparam [199:0] F = 1e40;` | the same bits | the same bits |
| `localparam [199:0] G = 1.0/0.0;` | `xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx` | `00000000000000000000000000000000000000000000000000` |
| `localparam bit [199:0] H = 1.0/0.0;` | `xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx` | `00000000000000000000000000000000000000000000000000` |

Icarus Verilog 13.0 refuses a size cast whose operand is a real, so a cast
is compared with Verilator 5.054 alone; for the same real given to a
parameter of the same width it prints the bits Verilator 5.054 prints, and
both are compared there. For a NaN or an infinity the two references part
ways. A NaN and an infinity name no integer to round to, so a four-state
value is `x`, as Icarus Verilog 13.0 gives it, and a two-state type holds no
`x` (IEEE 1800-2017 §6.11.2) and takes `0`, as Verilator 5.054 gives it.
The standard decides, and this crate reads both so. The 88 cases of
`tests/typing_differential.rs::reals_converted_to_wide_values_match_the_references`
are 82 comparisons with Verilator 5.054 and 41 with Icarus Verilog 13.0,
and `tests/typing_sv.rs::a_size_cast_of_a_negative_real_is_extended_with_ones_beyond_128_bits`,
`tests/typing_sv.rs::a_size_cast_keeps_every_bit_of_a_real_beyond_128_bits`
and `tests/typing_sv.rs::a_nan_or_an_infinity_is_unknown_in_a_wide_size_cast`
check the same forms against the standard. Measured on 2026-12-18.

The integer a size cast rounds a real to is signed. IEEE 1800-2017 §6.24.1
casts an integral expression, and a real is none, so it leaves the
signedness of `N'(x)` of a real `x` open. Icarus Verilog 13.0 refuses the
cast and Verilator 5.054 reads it signed; this crate reads it as Verilator
does, in a parameter initializer and in a constant function, in the typing
layer and in the elaboration evaluator alike. For `localparam real R = -0.5;`:

| Expression | Icarus Verilog 13.0 | Verilator 5.054 and this crate |
|---|---|---|
| `4'(R)` | refuses the size cast: `Cast base expression must be a vector type.` | -1 |
| `4'(R) < 0` | refuses the size cast | 1 |
| `4'(R) / 2` | refuses the size cast | 0 |

The 16 expressions of
`tests/typing_differential.rs::size_casts_of_a_real_operand_match_verilator`,
six of them calls of constant functions, are compared with Verilator alone,
`tests/typing_sv.rs::casts_convert_to_the_cast_type` reads the same forms
against the standard, and
`tests/elaboration.rs::size_casts_are_read_by_the_typing_layer_where_a_constant_is_read`
reads them where elaboration reads a constant, through this evaluator.
Measured on 2026-12-18.

### `$rtoi` of a real beyond the range of an `integer`

`$rtoi` truncates a real toward zero into the 32 bits of an `integer`
(IEEE 1364-2005 §17.4), and §17.4 says nothing of a real beyond the range
of one. Of `1e10`, `1.5e18` and `1e30` Icarus Verilog 13.0 prints the low
32 bits of the truncated integer, `1410065408`, `2065039360` and `0`, and
Verilator 5.054 prints `-2147483648` for each. This crate keeps the low 32
bits at any magnitude, as elaboration reads the same call, and a NaN or an
infinity is `x`, as Icarus Verilog 13.0 prints it. An integral argument
is extended by its signedness or truncated to its low 32 bits directly,
with `x` and `z` bits reading zero, as in elaboration.
`tests/typing.rs::conversion_functions` checks it. `$itor` of a real
argument is an error at the argument, `` `$itor` needs an integral
argument, and this is a real ``: §17.4 gives `$itor` an integer, where
Icarus Verilog 13.0 rounds the argument to an integer first and Verilator
5.054 stops with an internal error (#524; measured on 2026-12-19, and
`tests/typing_sv.rs::itor_takes_an_integer_and_reports_a_real_argument`
checks it). The elaboration record of `elaboration-coverage.md` has both
readings. Measured on 2026-12-18 for `$rtoi`.

### An integral value with an unknown bit read as a real

IEEE 1800-2017 §6.12.2 and IEEE 1364-2005 §4.8.2 specify that assignment
to a real treats each `x` or `z` bit as zero. Assignment to a `real` or
`shortreal` variable keeps the other bits and the signedness of the integral
value. A mathematical function, `$itor`, `$realtobits`, a real operator,
a real conditional and a cast to `real` read the bits the same way.
Icarus Verilog 13.0 and Verilator 5.054 print the same for an unsigned
one, `0` for `$ln(8'hx1)`, `0.693147` for `$ln(X)` and `1` for `$itor(8'hx1)`
with `localparam X = 4'bx010`, `0` for `localparam real R = 'x` and `1`
for `1.0 + 'x`; of a signed one with an unknown bit, Icarus Verilog 13.0
prints `-0.000000` and Verilator 5.054 the known bits with the sign,
which this crate reads and the elaboration record of
`elaboration-coverage.md` has. Icarus Verilog 13.0 refuses `$realtobits`
of such an argument, where Verilator 5.054 gives the bits of the real.
This crate read NaN before #524. Measured with `tools/oracle` on
2026-12-19; `tests/typing_sv.rs::mathematical_functions_and_conversions_read_an_unknown_bit_as_zero`
and `tests/typing.rs::real_operands_make_a_real_result` check it.

In a constant function, assigning or initializing a `shortreal` variable,
returning a `shortreal` or passing a `shortreal` argument gives 9.0 for
`4'b1x01`. Both pinned references agree. For `4'sb1x01` assigned to a
`shortreal` variable, Icarus Verilog 13.0 gives -3.0 and Verilator 5.054
gives -7.0. This crate reads the signed bits `1001` as -7.0.
`tests/typing_sv.rs::shortreal_assignments_read_unknown_bits_as_zero`
checks these conversions and direct binary32 rounding. The unsigned
assignment also runs in `known_expressions_match_both_references`.

### What Icarus Verilog 13.0 does not read

Checked against Verilator alone, because Icarus Verilog refuses them or
stops on them: `inside`, the streaming concatenation, `<->`, `const'`, a
size cast of a real operand (`Cast base expression must be a vector
type.`), a
select after a concatenation or a replication, whose bracket it reports as
a syntax error, a
member of a struct parameter in a constant expression, the dimension
argument of an array query on a variable, a cast to an enum type (it
aborts), and a power whose two operands are one bit wide or whose exponent
is zero-sized, signed or a compound expression (it aborts). It also refuses
a parameter of an unpacked array type (`sorry: unpacked array parameters
are not supported yet`) and of an unpacked struct type (`sorry: Unpacked
structs not supported`), so the constants an assignment pattern writes and
the elements and members of them are compared with Verilator alone. It does
not parse an assignment pattern with an index key or a `default` at all (a
positional one it reads, a replication in one it does not), so a keyed
pattern and the elements it gives values are compared with Verilator alone
as well. A variable of a packed
array of an enum, a named vector, a signed vector, an integer atom type or
a packed union it reads as Verilator 5.054 does, but not a parameter of
one: it prints the flat bounds and zero values, and for an `int` element it
aborts on an assertion. The elements and dimensions of such arrays are
compared with Verilator alone. In a constant function it aborts on an
element of a multidimensional array that a variable index names, so a
`foreach` of several dimensions is compared with Verilator alone too. Of
the methods of a string that write it, it reads none: `s.putc(i, c)` as a
statement is `Enable of unknown task`, and `s.itoa(n)` in a constant
function aborts on an assertion, so those calls are compared with
Verilator alone. A string that a concatenation with an operand of the
string type gives in a constant function it stops on with an assertion
too, so those calls are compared with Verilator alone, while a comparison
of two such concatenations in a parameter initializer it reads as vectors
of their characters and is compared with both references where the two
are of as many characters, since otherwise it aborts. It reads no `inside`
expression at all (`sorry: "inside" expressions not supported yet`), so
`inside` is compared with Verilator alone, and it aborts on an assertion
where a constant function runs a `case` with a string selector
(`net_func_eval.cc: failed assertion item_val.len() == case_val.len()`),
so those calls are compared with Verilator alone too. Of `$bits` of a
string value it reads a string parameter and prints 1 for a string local
or argument of a constant function. An index of a string
parameter it reads in a parameter initializer as one bit of the vector of
the characters, where the standard reads a byte, so those calls are
compared with Verilator alone.

### Unpacked array concatenations

For an empty queue `int q[$]`, the assignments `q = {q, 7}` and
`q = {3, q}` leave 3 and 7 in that order (§7.10.4). On 2027-01-01
Icarus Verilog 13.0 rejected the queue operand and could not elaborate
`a = {1, 2}` for a fixed-size array in a constant function. Verilator
5.054 evaluated the fixed-size array and rejected a constant call that
constructs a queue. The test `unpacked_concatenations_match_verilator`
compares fixed-size arrays in constant expressions and runs the queue
and dynamic array functions in Verilator at run time. iapyx evaluates
all of them as constants. Elaboration of a run-time assignment remains
separate (see [elaboration coverage](elaboration-coverage.md)).

Given `localparam int A[3] = {257, 2, 3}`, `localparam int C[3] = {4, 5, 6}`
and `typedef byte triple_t [3];`, iapyx and slang 12.3.0 evaluate
`localparam triple_t D = {1'b1} ? {A} : {C};` to 1, 2 and 3.
Each splice converts the elements individually (§10.10). Verilator 5.054
reports missing elements 1 and 2.
Icarus Verilog 13.0 rejects the unpacked array parameters. With braces
only in the condition, `{1'b1} ? A : C` gives a whole array whose `int`
elements are not equivalent to `byte` (§7.6). Both iapyx and slang reject
that assignment.

For `{'1, 1'b1}` assigned to either `int A[2]` or `int q[$]`, iapyx gives
1 and 1. Each item is self-determined (§10.10), so the unbased unsized
literal is one unsigned bit (§5.7.1) before conversion to `int`. Verilator
5.054 fills the first element with ones and gives −1 and 1 in both cases.
The test `unpacked_concatenations_convert_self_determined_items` covers both.

For `int aa[int]` with `aa[3] = 1` and `aa[1] = 2`, `q = {aa}` contributes
2 then 1 (§7.8, §10.10). Icarus Verilog 13.0 rejects the associative
declaration. Verilator 5.054 accepts the assignment but the generated
model fails to compile. The differential test uses
`foreach (aa[k]) q.push_back(aa[k]);` in Verilator for these nonnegative
keys and evaluates the direct concatenation in iapyx.

### Dynamic arrays and queues

IEEE 1800-2017 §10.9.1 gives array assignment patterns index keys. For
`int d[] = '{1: 6, 0: 2}`, iapyx constructs two elements, 2 and 6.
For `'{3: 8, default: 5}`, it constructs 5, 5, 5 and 8. A queue with
only a default has size zero. Icarus Verilog 13.0 reports a syntax error
at the keyed pattern. Verilator 5.054 rejects index and default keys on
dynamic arrays and queues, including bounded queues. The differential
test `keyed_dynamic_patterns_against_the_pinned_references` checks those
diagnostics on the same functions that iapyx evaluates. In a separate
measurement, slang 12.3.0 in IEEE 1800-2017 mode evaluated the four
functions to 226, 455, 0 and 239, matching iapyx.

For a function local `int a[2][] = '{default: 3}`, or `[$]` in place of
`[]`, iapyx reads `a[1].size()` as 0. Icarus Verilog 13.0 reports a syntax
error, and Verilator 5.054 passes lint and fails to build a model. The
differential test
`defaults_through_variable_size_dimensions_against_the_pinned_references`
checks all three outcomes.

A dynamic array and a queue hold the elements a positional assignment
pattern or an assignment of another array gives them (IEEE 1800-2017
§7.5.1, §7.6, §7.10.1, §10.9), indexed from 0. `size` gives the number of
elements (§7.5.3, §7.10.2). An index past the elements the array holds, a
negative one or one that is not known reads the default value of the
element type. A write at the index just past a queue's last element
appends it if the queue has room (§7.10.2). A write to part of that
element starts with its default value, then applies the remaining member,
array, string or packed selects. Other out-of-range writes give no element
a value. The last-element index `q[$]` selects the last element of a queue
and of no other array (§7.10.1): a read takes that element, and the default
value of the element type where the queue holds none. On the left-hand side
of an assignment it names the element that is last when the write happens,
so a pop on the right-hand side is read first, and a queue that holds none
takes no element from the write. A bounded queue holds elements up to its
bound as an index, and keeps the first of any more (§7.10.3). A slice
`q[lo:hi]` of a queue gives a queue of the same type with the elements at
the indices from `lo` to `hi` (§7.10.1): `$` in either bound is the index
of the last element, a range that reaches past the first or the last
element gives the elements the queue holds there, and a range that names
none gives a queue that holds none. The bounds are read in order, the low
one first, as constant integers where a value is read, and a bound that is
not known is an error at the bound. The slice is a value of its own: a
select after it reads it, an assignment gives it to a queue, to a bounded
queue or to a dynamic array as it gives any array, and it shares nothing
with its queue. On the left-hand side of an assignment, a slice gives
the elements at the indices from its low to its high bound those of the
right-hand side, a `$` in a bound naming the last element when the write
happens (§7.10.1): as many elements as the slice names, from a pattern, a
queue, a slice of another queue and of the same one, a fixed-size array or
a dynamic array, each converted to the element type without truncating
the outer source length to a bounded destination. The width limit is
checked against the net change in width of the slice. It is written on a
local, an argument, a member of a struct, an element of an array and a
queue inside a queue, and the queue keeps its size. This crate reports the
slice as unsupported if either bound is outside the queue, the bounds are
reversed or the number of source elements differs from the slice length.
In the examples below, Verilator 5.054 kept the queue size in all three
cases. It copied only the elements that fit a mismatched slice, wrote the
last element when both bounds exceeded the last index, and left the queue
unchanged for reversed bounds. This crate also reports a slice as
unsupported in a compound assignment, with `++`, with a select after it,
or as the receiver of a method that writes the array.

The methods that write the two are read in a constant function (§7.10.2):
`push_back`, `push_front` and `insert` give a queue the item in the
element's type, and an `insert` at the end appends; `delete` removes every
element or the one at its index, and empties a dynamic array;
`pop_front` and `pop_back` remove the first or the last element and give
it. They are called as statements on a variable of the function, a member
of one or an element of one, and a pop is also read as the whole of the
value an assignment, an initializer or a `return` takes, by a compound
assignment and as a condition. When a pop shortens the destination queue
of an assignment, an ordinary index keeps its evaluated position. An
index equal to the new length appends if the bound permits, and a larger
index ignores the write. An index or slice bound computed from `$` counts
from the new last element, as a lone `$` does (§7.10.1). The other bound
of the slice is an ordinary index unless it has a `$` of its own. A
compound assignment reads the old element before the pop and writes the
result at the new position. A plain assignment reads no old element, so
an inactive member or an unknown bound is reported only if the write
itself meets it. An index or bound that would run a call again to obtain
the new position is reported as unsupported at the select.

A pop in a larger expression removes the element where the call appears, before
the operands after it are read and before the element the assignment
gives a value to is chosen again, as `q.pop_back() + q.size()` gives the
element and a size one less; a branch of a conditional that is not taken
pops nothing, and the receiver of the pop is resolved once, after a pop
written in one of its indices. A method called through a select that
appends an element to a queue is reported as unsupported at the call. An
index that is negative or past the end leaves a queue as it is. A pop of
a queue that holds no element gives the default value of the element type. Each element a
method adds counts against the width limit, and a `delete` or a pop gives
its width back. Outside a constant function no variable holds the queue a
method writes, so a pop of a constant of the scope is reported as
unsupported at the method.

`new [ size ]` gives a dynamic array its elements (§7.5.1): as many as the
size names, each the default value of its type; with a value in
parentheses, the elements in order of the array that value names and the
default for the rest (§7.6); the parentheses hold one such array, and any
other value there, or none, is an error. The size is a constant, known,
nonnegative integer, read in the context of a `longint`, so that its operands
take 64 bits before any arithmetic. A declaration initialized at run time is
typed alone: its elements are not made and no budget is charged. `new` is read in a constant function, by an assignment
and in the initializer of a local, and typed where a variable is
initialized at run time; outside a constant function it is no constant
expression. The grammar admits `new[...]` directly after the `=` of a
variable initializer or a blocking assignment (§7.5.1, Annex A.2.4,
A.6.2). The parser rejects grouping around the allocation and its use in
expressions, including in statements a constant function skips. Both pinned
reference parsers make the same distinction in
`tests/conformance.rs::pattern_entries_and_dynamic_array_allocations_match_the_reference_parsers`
in `iapyx-syntax`.

The array query functions read the outermost dimension of a dynamic array
and of a queue by the elements it holds (§20.7, §7.5.1, §7.10.1): the
dimension is `[0:size-1]`, so `$size` gives the number of elements, `$left`
and `$low` give 0, `$right` and `$high` the index of the last element and
-1 where the array holds none, and `$increment` gives -1 at every length
as §20.7 specifies for dynamic arrays and queues.
A bounded queue reads by what it kept. The elements are those of a
constant of the scope and, in a constant function, of a local, an argument,
a member of a struct, an element of an array and a slice, after the methods
that write the array and after a `new`, as for `size`. Only `$size`,
`$right` and `$high` of the outermost dynamic dimension need to read
the argument's value. Dimension counts, fixed dimensions and the remaining
queries are answered by the type. Where the length is unavailable,
`$right` and `$high` keep the bound unknown, and a known empty array still
reads -1. For a dynamic array or queue
expression, `$size`, `$right` and `$high` of the outermost dimension are typed
`int` without a value, as `size` is, and report an error when a constant is
required but unavailable; where the constant is only optional, as in a
replication count or an indexed part-select base, the typing falls back to
the runtime reading, as `q.size()` does. Given `typedef int dyn_t[]`, both
`$size(dyn_t, 2)` and `$dimensions(dyn_t)` are errors at the type operand.
The same rule applies to a queue typedef and to a `type` reference. For an
array expression, the counts and fixed dimensions remain available, and
selecting a nested dynamic array or queue dimension is an error (§20.7–20.7.1).
`Evaluator::array_query` and `Evaluator::read_dimension` in
`iapyx/src/typing/system.rs` read them. `$bits` of either is an error, as
before. Neither reference reads a constant of either type:

| Construct | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `localparam int E[] = '{4, 5, 6};` | `sorry: unpacked array parameters are not supported yet` | `Expecting expression to be constant, but can't convert a CONSDYNARRAY to constant` | 3 elements, read by index and by `size` |
| A pattern, an element write, `size`, a `foreach` in a function | compiles, and aborts in `vthread.cc` where the function runs | reads them at run time, as `dynamic_arrays_and_queues_match_verilator_at_runtime` compares | reads them in a constant function and in an initializer |
| A `foreach` in a function whose body appends to the queue it iterates: `int q[$] = '{1, 2}; int n = 0; foreach (q[i]) begin n++; if (i == 0) q[q.size()] = 3; end return 100 * n + q.size();` | compiles, and aborts in `vthread.cc` where the function runs, so it gives no value | `303`: 3 passes and 3 elements at the end; it visits the appended element | `203`: 2 passes and 3 elements at the end; the bound taken when the loop starts |
| The same over `int q[$] = '{1, 2, 3}` with `q.delete(2)` for `q[q.size()] = 3` | the same abort, so no value | `302`: 3 passes and 2 elements at the end; it retains the pass count of the start | `302`: the bound taken when the loop starts, and the element `delete(2)` removes left out of the size |
| `size` of a fixed-size array | not measured | `Unknown built-in array method 'size'` | an error at the name |
| `q.push_back(1)`, `d.delete()`, the other methods, a pop as the whole of an assignment, an initializer, a `return` or a condition | not measured | reads them at run time, as `methods_that_write_an_array_match_verilator_at_runtime` compares, and warns where a bounded queue overflows | read in a constant function |
| `int q[$] = '{1, 2}; q[2] = q.pop_back();`, also with a struct member, a bounded queue or `+=` | not measured | all four leave one element, `1`, in the queue (5.054) | all four leave one element, `1`, in the queue; the former append index is now past the end |
| `q.delete;`, `d.delete;`, `q.pop_front;`, `q.pop_back;` and `x = q.pop_front;`, a method that writes an array called without parentheses: as a statement, and a pop as the value of an assignment, an initializer, a `return`, a compound assignment and a condition, and as one operand of a larger expression | reads them at run time in a function of the static lifetime, as the 10 calls of `methods_without_parentheses_match_both_references_at_runtime` compare, with the warning `method function 'pop_front' is being called as a task` for a pop that is a statement; in an automatic function it compiles them and aborts in `vthread.cc` where the function runs, as it does with the parentheses | reads them at run time, a pop under `void'( ... )` and a member, an element and an entry of an associative array as the receiver too, as the 26 calls of `methods_that_write_an_array_without_parentheses_match_verilator_at_runtime` and the same 10 compare | read in a constant function as the calls with their parentheses are, the same 36 values |
| `x = q.pop_front + 10 * q.pop_front;` on `int q[$] = '{4, 5, 6}`, two pops in one expression | `54`: the left operand is popped first | `45`: the right operand is popped first | `54`: each pop is read where it is written, with its parentheses and without them; in `tests/typing_sv.rs` alone |
| `x = q.pop_front;` of an `int` queue that holds no element | `x`, with the warning `pop_front() on empty queue` | `0` | `0`, the default value of the element type |
| `$bits(q.pop_front())` of a queue of strings and of a queue of `int`, `$bits(q.pop_front)` without the parentheses, `$bits(g())` of a function that gives a string, and a pop of a queue that holds none | aborts in `vthread.cc` where the function runs | `16001` for `string q[$] = '{"abcdefghijklmnopqrst", "bc"}`: the element of 20 characters is read and removed; `3202` for `int q[$] = '{1, 2}` and without the parentheses: the width of `int` is read from its type and the element is kept; `24` for the call of the function, and `24001` for the queue of one string, whose second pop finds none and gives a string of no character | the same values, in the 5 calls of `bits_of_a_pop_matches_verilator_at_runtime` |
| `q.push_back;`, a method that takes arguments called without parentheses | not measured | not measured | an error at the method name, where the function runs and where it does not |
| `q.size;` and `d.size;`, and `void'(q.size);`, a method that gives a value called without parentheses as a statement, in a function of the static lifetime | reads them at run time, with the warning `method function 'size' is being called as a task`, as the 3 calls of `size_without_parentheses_matches_both_references_at_runtime` compare | reads them at run time, in the same 3 calls and with `a.num;`, `a.size;` and a member, an argument and a constant of the scope as the receiver among the 14 of `methods_that_give_a_value_without_parentheses_match_verilator_at_runtime` | read in a constant function as the expression it stands in is, the value done without, the same values |
| `q.insert(1'bx, 9)` and `q.delete(1'bx)`, an index with an unknown bit | the queue is left as it is | not measured | the queue is left as it is |
| `q.pop_front()` of a queue of unpacked structs as a condition | not measured | not measured | the diagnostic a condition on an unpacked struct gets |
| `q.pop_front() + 1`, a pop as an operand of a larger expression: an operand of an arithmetic operator, a comparison and a concatenation, an argument of a call, an index, a branch of a conditional, the right operand of `&&`, `||` and `->` that the left one does not decide, and a condition, of a local, an argument, a member, an element and a queue inside a queue | not measured | reads them at run time: the 34 calls of `pops_as_operands_of_a_larger_expression_match_verilator_at_runtime` give the same values with Verilator 5.054, `q[2] += q.pop_back() + 1` of `{1, 2, 3}` giving `{1, 2, 7}`, `s.q[s.q.pop_front()]` on `{1, 3, 7}` giving 7, and `q[q.pop_front():$]` on the same elements giving `{7}`. On `pop_in_both_indices()`, 5.050 gives 132 and 5.054 gives 172 | read where they are written, the same 34 values |
| `q.pop_front()` of a queue of `logic` that holds no element | not measured | reads `0` | the default value of the element type, `x` |
| `q[q.size()].push_back(7)`, a method through a select that appends | not measured | reads it at run time, to a result of its own | unsupported at the call |
| `d.delete(0)`, an index for the `delete` of a dynamic array | `The 1 arguments passed to .delete method does not match its requiring 0 arguments` | an error | an error at the call |
| `q[$]` read and written: `int q[$] = '{3, 7, 9}; q[$] = 5;`, by `+=` and `++`, with a select inside the element, through a member and an argument, and of a queue of queues | a read compiles, and aborts in `vthread.cc` where the function runs; a write through `$` aborts on an assertion in `elab_lval.cc` where it is elaborated; a queue of queues is `not yet supported`, and a struct member `sorry: Unpacked structs not supported` | reads them at run time, as `the_last_element_of_a_queue_and_the_other_forms_of_new_match_verilator_at_runtime` compares | the same values |
| `int q[$] = '{1, 2, 3}; q[$] = q.pop_back();`, the same with `pop_front`, and `q[$] += q.pop_back()` | aborts on an assertion in `elab_lval.cc` where it elaborates the write | `20013`, `20021` and `20016`: it reads the `$` of the left-hand side after the right-hand side | the same three values |
| `q[$-1]`, `$` as an operand in an index of a queue | a syntax error | reads and writes it at run time, as `dollar_as_an_operand_of_a_queue_index_matches_verilator_at_runtime` compares | the same values |
| `q[$+1]`, `q[$/2]` and `q[q[$-2] + $ - 1]`, `$` under another operator in a constant function | a syntax error | `Unsupported: Unbounded ('$') outside of queue or string operations` (measured on 2026-12-30 with 5.054) | read as §7.10.1 gives them, checked in `tests/typing_sv.rs` alone |
| `q[$-1] = q.pop_back()`, `q[$-1] += q.pop_back()` and `q[$-1:$] = '{q.pop_back(), 99}` on `int q[$] = '{10, 20, 30}` | syntax errors at the assignments | leaves `{30, 20}`, `{50, 20}` and `{30, 99}` respectively, counting from the length after the pop | the same three results (§7.10.1, §7.10.2), compared at run time on 2027-01-01 |
| `q[$-1] += q.pop_back() + q[0]` on the same queue | syntax error | writes 50 to index 0 | writes 60 to index 0. The compound assignment reads 20 before the pop and adds 30 and 10. The write counts from the shortened queue (§7.10.1, §7.10.2). Measured on 2027-01-01. |
| `q[q[0]:$-0] = '{q.pop_front(), 9}` and `q[q[0]:$] = '{q.pop_front(), 9}` on `int q[$] = '{0, 1, 2}` | syntax errors at the assignments | leaves `{1, 0}` for both: it reads `q[0]` after the pop | leaves `{0, 9}` for both. The low bound keeps the 0 it had before the pop, as an ordinary index does, and the slice is `[0:1]` at the write (§7.10.1). Pinned in `a_queue_slice_write_whose_other_bound_reads_the_popped_queue`. |
| `int q[$] = '{1, 2, 3}; q[q.size() - 1] = q.pop_back();` | compiles, and aborts in `vthread.cc` where the function runs | `20013`: the queue is `{1, 3}`, the index being read after the right-hand side | `30123`: the queue is `{1, 2, 3}`; an ordinary index keeps its position and a write at the new length appends |
| `d[$]` of a dynamic array and `a[$]` of a fixed-size array | not measured | `Unsupported: Unbounded ('$') outside of queue or string operations` | an error at the `$` |
| `d = new[3];` for a size of 0, 1, 7 and 1000 and a computed size, `int d[] = new[3];`, a second `new` after a write and after a `delete`, for `int`, `bit`, `byte` and `real` elements, and `d = new[5](a)` from a dynamic array, to a larger and a smaller array and from the array itself | runs them at run time, in the same 18 calls | runs them at run time, in the same 18 calls | the same values, in a constant function |
| `string d[]; d = new[2];` and `rec_t d[]; d = new[2];`, `int d[][]; d = new[2];`, and `d = new[5](a)` from a fixed-size array and `d = new[2](q)` from a queue | `has no method "len(...)"` for an element of a dynamic array of strings, a syntax error at a dynamic array of structs, `Dynamic array of type ... is not yet supported`, an assertion in `elab_expr.cc` for the fixed-size source and one in `vvp_darray.cc` at run time for the queue | reads them at run time, in the same 29 calls | the same values, in a constant function |
| `d = new[2](7)`, a value that is not an array in parentheses | compiles, and aborts in `vthread.cc` where the function runs | emits a call of `renew_copy` that matches no declaration of its model, which does not compile (5.054) | an error, as §7.5.1 requires an array there; checked against the standard in `tests/typing_sv.rs` alone |
| `logic d[]; d = new[2];` and `logic q[$];` read through `q[$]` while it holds no element | not measured | reads `0`, its model being zero-initialized | the default value of the element type, `x` |
| `q = new[3]` for a queue | not measured | `dynamic new() not expected in this context (data type must be dynamic array)` | an error at the `new` |
| `localparam int D[] = new[3];` | not measured | `syntax error, unexpected =-then-new, expecting ';'` | a syntax error at the allocation in the parameter initializer |
| `localparam int N = f();` for a function that gives a dynamic array its elements with `new` | aborts on an assertion in `vthread.cc` where it evaluates the call | `Expecting expression to be constant, but can't determine constant for FUNCREF 'f'` | reads the call |
| `f(new[4])`, `new` as an argument of a call | not measured | `syntax error, unexpected new, expecting ')'` | an error at the `new` |
| `d = new[-2]` | aborts with `std::length_error` where the function runs | `d.size()` then reads `-2` | an error at the size |
| `b = q[1:2]`, a slice of a queue, and `b = d[1:2]` of a dynamic array | compiles, and aborts in `vthread.cc` where the function runs | the slice of `int q[$] = '{1, 2, 3, 4}` reads `{2, 3}`; of a dynamic array `Illegal range select; type already selected, or bad dimension: data type is 'int$[]'` | the same slice, as `queue_slices_match_verilator_at_runtime` compares; of a dynamic array an error |
| `q[5:9]`, a range whose low bound is past the last element, and `q[-9:-1]`, one whose high bound is negative, of `int q[$] = '{3, 7, 9}` | compiles, and aborts in `vthread.cc` where the function runs | `{9}` for the first and the whole queue for the second (measured on 5.050, which is not the pinned build) | a queue that holds none for both, the range naming no element the queue holds; checked against the standard in `tests/typing_sv.rs` alone |
| `e[0:$]`, a slice of a queue that holds none, and `int b[$:1]; b = q[0:$]`, a slice assigned to a bounded queue | compiles, and aborts in `vthread.cc` where the function runs | the model aborts with a segmentation fault on the first, and keeps `{3}` alone of three on the second, where a pattern assigned to it keeps the first two (measured on 5.050, which is not the pinned build) | a queue that holds none; and the first two elements, as an assignment of the whole queue keeps them (§7.10.3); checked against the standard in `tests/typing_sv.rs` alone |
| `q[1:2] = '{7, 8}`, a slice on the left-hand side of an assignment: from a pattern, a queue, a slice of another queue and of the same one and a dynamic array, with `$` in a bound, after a pop and after growth, on an argument, a member, an element, a queue inside a queue and a bounded queue, in a loop, and for `bit`, `byte`, `string` and struct elements | compiles, and aborts in `vthread.cc` where the function runs | reads them at run time, as `queue_slices_written_match_verilator_at_runtime` compares | the same 24 values, in a constant function |
| `q[2:3] = {7}` and `q[2:3] = {7, 8, 9}` on `int q[$] = '{0, 1, 2, 3, 4, 5}` | not measured | `{0, 1, 7, 3, 4, 5}` and `{0, 1, 7, 8, 4, 5}`, respectively | unsupported at the slice for either source length |
| `q[6:7] = {7, 8}`, `q[8:9] = {7, 8}` and `q[3:1] = {7, 8}`, each on the same initial queue | not measured | `{0, 1, 2, 3, 4, 7}` for both out-of-range writes and `{0, 1, 2, 3, 4, 5}` for the reversed bounds | unsupported at the slice |
| `q[1:2] = a` from `int a[2]`, a fixed-size array, and `b[0:1] = q` of `int b[$:1]` from an unbounded queue | not measured | its model does not compile: it cannot convert the right-hand side to the queue it assigns | the same reading as from a queue, as an assignment of a whole array makes it |
| `q[2:2] = 7`, a right-hand side that is no array | not measured | its model does not compile | an error at the value |
| `q[1:$].size()`, a method called on a slice | a syntax error | `Range ':', '+:' etc are not allowed in the instance part of a dotted reference` (measured on 5.050, which is not the pinned build) | the number of elements of the slice, as a select after a slice reads it; checked against the standard in `tests/typing_sv.rs` alone |
| `$size(d)`, `$left(d)`, `$right(d)`, `$high(d)`, `$low(d)` and `$increment(d)` in a function, for `int d[] = '{10, 20, 30}'`, a queue of four, a bounded queue that kept two, an argument, a member of a struct, an element of an array, a queue inside a queue, a slice, after `push_back`, a pop, a `delete` and a `new`, and for `bit`, `string` and struct elements | takes none of it whole: a queue passed to a function asserts in `draw_ufunc.c`, `new` giving a dynamic array its elements and a fixed-size array assigned to one assert in `elab_expr.cc`, a struct is `not supported`, and a call standing in a `$display` aborts in `vthread.cc` | `3`, `0`, `2`, `2`, `0` and `-1` for the three elements, and the same reading of the others by the elements each holds; it cannot pass a queue of queues to a function, its model not compiling | the same values, in a constant function; compared with Verilator alone in `array_queries_of_dynamic_arrays_and_queues_match_verilator_at_runtime` |
| The same, of an array that holds none and of one that holds one element | reads `0`, `0`, `-1`, `-1` and `0` of a dynamic array that holds none and the right bound `0` of one that holds one element, in a function it runs | `0`, `0`, `-1`, `-1`, `0`, `-1`; and `1`, `0`, `0`, `0`, `0`, `-1` | the same |
| `$increment` of a dynamic array and of a queue that hold none, one, and two or more elements | `-1` and `0`; `0` and `0`; the number of elements less one, and `0` | `-1` for each | `-1` for each (§20.7); covered by the rule tests and compared with Verilator in `array_queries_of_dynamic_arrays_and_queues_match_verilator_at_runtime` |
| `$size(m, 2)` for `int m[][]` whose rows hold one, two and three elements | not measured | `3`, the size of the last row | an error at `m` even during type checking (§20.7.1): the requested dimension is nested and dynamically sized |
| `localparam int N = $size(D);` for `localparam int D[] = '{1, 2, 3}` | `sorry: unpacked array parameters are not supported yet` | `Expecting expression to be constant, but can't convert a CONSDYNARRAY to constant` | 3 |
| `int n = $size(q); int m = $right(d); int k = $increment(q);` for a queue and a dynamic array of the module, read at run time | reads `0`, `-1` and `0` | accepts them, and reads `0`, `-1` and `-1` | typed `int` without a value, as `q.size()` is; `$right` and `$high` also have no value; `$left`, `$low` and `$increment` read `0`, `0` and `-1` without a value |
| `$bits(d)` of a dynamic array | not measured | `Unsupported: $bits for dynamic array`, then an internal fault | an error at `d` |
| A `foreach` whose loop variable takes the elements of a dynamic array or a queue in a later dimension, `foreach (d[i, j])` over `int d[][]` of rows of 1, 2 and 3 elements, the body writing and then summing the elements; under a fixed-size array, a queue and an associative array, above a fixed size and a packed dimension, at three levels | not measured | reads them at run time, as `foreach_over_nested_dynamic_arrays_and_queues_match_verilator_at_runtime` compares | reads them in a constant function |
| `foreach (d[i, j])` over `int d[][]` of three rows of two elements whose body gives the row it iterates `new[5]` at `j == 0`, `n` counting the passes | not measured | `15` | `6`: the bound taken when the loop over each row starts |
| The same whose body gives the whole array `new[1]` at `i == 0 && j == 0` | not measured | `1` | `2`: the loop ends after the row that is left |
| `foreach (d[, j])` over `int d[2][]` whose rows hold three and four elements, `n` counting the passes | not measured | `2` | the loop variable `j` is reported as unsupported: the empty slot names no index of the first dimension |

`tests/typing_differential.rs::dynamic_arrays_and_queues_match_verilator_at_runtime`
compares 28 calls with Verilator alone (pinned to 5.054 in CI), at run
time there and as constants here, and
`tests/typing_differential.rs::queue_slices_match_verilator_at_runtime`
compares 21 calls that slice a queue the same way, and
`tests/typing_differential.rs::queue_slices_written_match_verilator_at_runtime`
compares 24 calls that write a slice of a queue on the left-hand side of
an assignment the same way.
`tests/typing_differential.rs::foreach_over_nested_dynamic_arrays_and_queues_match_verilator_at_runtime`
compares 19 calls of a `foreach` over a dynamic array or a queue in a later
dimension the same way. The values of module-scope constants
of either type, larger bounds and diagnostics are checked against the
standard by the rule tests in `tests/typing_sv.rs`.

The two resizing loops in the table were measured on 2026-12-19 with the
pinned builds, `verilator --binary -Wno-fatal -Wno-lint -Wno-style` and
`iverilog -g2012`, each function run from an `initial` block in a
reference and evaluated as a constant here; in a parameter initializer
Verilator 5.054 rejects each call (`Expecting expression to be constant,
but can't determine constant for FUNCREF`). Each result is
`100 * n + q.size()`, `n` counting the passes. IEEE 1800-2017 §12.7.3
specifies undefined results when a dynamically sized array changes
dimensions during iteration and warns that invalid indices may occur.
This crate chooses to keep the bound it takes when the loop starts, as the
row of §13.4 reads. In the growing example Verilator 5.054 visits the
appended element; in the shrinking example it retains the original pass
count, with the last loop index past the end of the queue. Neither loop
is in a test.

The nested `foreach` rows were measured on 2026-12-20 with the pinned
Verilator 5.054, `verilator --binary -Wno-fatal`, the functions run from an
`initial` block there and evaluated as constants here, as
[A `foreach` in a constant function](#a-foreach-in-a-constant-function)
reads.

The rows of a method called without its parentheses were measured on
2026-12-22 with the pinned builds, `verilator --binary -Wno-fatal -Wno-lint
-Wno-style` at 5.054 and `iverilog -g2012` at 13.0, the functions run from
an `initial` block in a reference and evaluated as constants here. The two
pops in one expression and the pop of a queue that holds none are
statements of an `initial` block on a queue of the module, which both
references run; the fixtures of the two differential tests pop once in an
expression and pop no queue that holds none, so each call has one value in
both. A method call takes its argument list optionally (Annex A.8.2), and
`delete`, `pop_front` and `pop_back` take no argument they require (§7.5.3,
§7.9.2, §7.10.2): `Evaluator::bare_array_write` in
`iapyx/src/typing/methods.rs` reads a path that ends in one of them where a
value is read and `Frame::bare_array_write` in `iapyx/src/typing/const_fn.rs`
where it is a statement, each through the reading of the call with its
parentheses, and `Frame::bare_write_target` checks the variable it writes
where no value is read. The clauses were checked against the text of
IEEE 1800-2017 in review; §7.9.2 gives `map.delete;` as its example.

The row of a method that gives a value, called without parentheses as a
statement, was measured on 2026-12-28 the same way. A method call takes its
argument list optionally (Annex A.8.2) and a statement may be a call (A.6.10;
§13.4), so `Frame::value_method_statement` in `iapyx/src/typing/const_fn.rs`
reads the path as the expression it stands in is and does without the value.
Before, the statement was refused as a call of the name the path starts with.

`$bits` reads its argument for its type first (`bits_function` in
`iapyx/src/typing/system.rs`), and its value only where the type alone has
no size: a pop of a queue of strings gives its element for its characters and
removes it, in Verilator 5.054 at run time as here, and a pop of a queue of
`int` is not read and removes nothing. Measured on 2026-12-28, with the
functions run from an `initial` block in the reference and evaluated as
constants here; Icarus Verilog 13.0 aborts in `vthread.cc` where it runs
these automatic functions. A queue of unpacked structs is not in the table:
Verilator 5.054 reports an internal error on it, and this crate reads `$bits`
of a popped struct from its type, 40 for `struct { int a; byte b; }`, the
element kept.

The array query rows were measured on 2026-12-19 with the pinned builds,
the functions run from an `initial` block in Verilator 5.054 and those it
takes called as statements in Icarus Verilog 13.0.
`tests/typing_differential.rs::array_queries_of_dynamic_arrays_and_queues_match_verilator_at_runtime`
compares 23 calls with Verilator alone, including all six functions over
arrays of no elements, one element and multiple elements. The values of a
constant of either type, of a bounded queue and the errors are checked
against the standard by the rule tests in `tests/typing_sv.rs`.

A miscounted method in a statement that does not run is refused too, of a
string, an enum and an array alike: `if (0) q.push_back();`, `if (0) x =
q.size(3);`, `if (0) x = s.getc;`. Verilator 5.054 refuses each of the 12
functions of
`verilator_refuses_a_miscounted_method_in_a_statement_that_does_not_run`;
Icarus Verilog 13.0, asked of the same bodies on 2026-12-25, reads all but
the one of an associative array, which it refuses for another reason
(`Type names are not valid expressions here`).

A method of a constant of the scope is counted there too, and a name that
is no method of the value it is written after is an error of the language
there, in the same words as where the statement runs: `if (0) x =
P.len(3);` and `if (0) x = P.bogus();` for a string constant `P`, `if (0)
x = E.next(1, 2);` for an enum constant, `if (0) x = q.bogus();` and `if
(0) x = q.len();`, a method of another kind of value, and, without the
parentheses, `if (0) x = s.bogus;`. A path that is a statement of its own
and ends in such a name is refused the same way, `if (0) s.bogus;`, `s.bogus;`,
`if (0) e.bogus;`, `if (0) P.bogus;`, `if (0) E.bogus;`, and on a struct or
a member of one, `if (0) t.bogus;`, `if (0) t.a;` and `if (0) t.name.bogus;`.
The declaration pass (`Frame::check_method_arguments`) checks these paths
before the function runs, as it does for an array of the function. The wording
is `` `bogus` is not a method of a value of type `string` ``, where before a
path in an expression and a path that is a statement of its own on another
value than an array were refused as a value that has no method. Name
resolution (`validate.rs`) reports invalid names before the declaration pass,
which types the receiver and reports its own errors once. The evaluator
handles unsupported methods such as `q.min()`, types used as receivers and
other receiver types when their statements are typed. The declaration pass
checks methods on the result of a call, a cast or a parenthesized expression
in `check_expression_method`. Verilator 5.054
refuses each of the 27 functions of
`verilator_refuses_a_name_that_is_no_method_in_a_statement_that_does_not_run`,
naming the method, as `Unknown built-in queue method 'bogus'`, or the
count. Icarus Verilog 13.0, asked on 2026-12-25 of the bodies that declare
no queue, which it refuses in an automatic function for another reason
(`Queue of type ... is not yet supported`), reads each one at run time, and
where the statement runs refuses a name that is no method of a string or of
an enum (`Method bogus is not a string method.`, `Unknown enumeration
method e.len.len().`).

A path that is a statement of its own and is one name alone, `x;`, `arg;`,
`P;` or `A;`, is a call by its name of what is no task or function (A.6.10,
A.8.2), and this crate reports one error at the name, `` `x` is a variable of
the function, not a task or a function, and no statement can call it ``, in
a statement that runs and in one that does not (`Frame::name_alone`); before,
the error came only where the statement ran, as a call the constant function
may not make. Verilator 5.054 refuses each at compile time, ``Found
definition of 'x' as a VAR but expected a task/function`` and ``Found
definition of 'A' as a ENUMITEM but expected a task/function``, and
`s2[0];` as a syntax error, a select being no task name; Icarus Verilog 13.0
refuses `Enable of unknown task` where the statement runs and reads a
statement that does not run. `tests/typing_differential.rs::the_references_refuse_a_name_alone_in_a_statement`
holds the 9 functions.

### Associative arrays

An associative array holds the entries a write gives it by key (IEEE
1800-2017 §7.8), and none until then. A key is read in the index type, as an
assignment converts it. A wildcard array compares the unsigned bit
patterns of its keys after zero extension (§7.8.1). A read of a key no write
gave an element takes the default value of the element type, or the value
of a `default` entry where a pattern gave the array one, and adds no
entry, so `num` counts the keys written. A write gives the key an entry, and
a compound assignment and `++` read the element first. `num`, `size`,
`exists`, `delete`, `first`, `last`, `next`, `prev` and `foreach` are read
in a constant function, and `num`, `size` and `exists` of a local parameter
too. `size` gives what `num` gives, the number of entries (§7.9.1). `delete`
is read with its parentheses and, for every entry, without them:
`a.delete;` is the call `a.delete()` (Annex A.8.2).

An array with the wildcard index type `*` shall not be used in a `foreach`
or with a method that gives an index (§7.8.1): its keys are integral values
of no one type, so no loop variable and no argument has the type of each.
`first`, `last`, `next` and `prev` of one are errors at the method name,
before their arguments are counted or read, and a `foreach` over one at the
loop variable of its dimension. Each is a rule of the language and no gap
of this crate, so each is reported where the function runs, in a call that
is not taken and in a function the initializer of a runtime variable
calls. The section names the array methods of §7.12 for the methods that
give an index; `first`, `last`, `next` and `prev` are the methods of §7.9
that do, through the variable that is their argument, and Verilator 5.054
(`Array method 'first' not legal on wildcard associative arrays`) and
slang, read for this on 2026-12-22, refuse them for the wildcard index type
alike. The elements of such an array, `num`, `size`, `exists` and `delete`
are read as before.

An assignment pattern gives the array its entries (§10.9):
`a = '{"x": 1, "y": 2}` gives the keys `"x"` and `"y"` an entry each, in
the order they are written, the key a constant read as an index of the
array is, in the index type of a declared one and integral for the
wildcard `*`, and the value converted to the element type; `'{}'` gives
none. It is read by an assignment and in the initializer of a local of a
constant function, over a member of a struct, an element of an array and
an entry that is an array of a fixed size, and in a local parameter. A
key that is not known, a key two entries give a value and a value that
cannot take the element type are errors where they are written, as in a
pattern for a fixed-size array, and a value without a key is an error at
the pattern. A type key is an error at the key (§10.9.1).

A `default: value` entry gives no key an entry. Its value, converted to
the element type, is what a read of a key without an entry takes from
then on, in place of the default value of the element type: of a key no
write gave an element, of one a `delete` removed and of a key that is not
known. It is written alone, after the entries or before them, once; a
second one and a value that cannot take the element type are errors where
they are written. `num`, `exists`, `first`, `last`, `next`, `prev`,
`foreach`, a bit-vector query and `inside` read the entries alone. A
write that reads the element first starts from the value: `++`, a
compound assignment, a select inside the element, a member of a struct
element and a method that writes an array the entry holds. `delete`
leaves it, with a key and without one; a whole array assigned to another
and an `input` argument take it with the entries; a pattern without a
`default`, the empty one included, ends it. `==` and `!=` compare the
entries alone, so two arrays of the same entries agree whatever each
reads for a key without one. The value counts against the width limit as
an element without a key does.

IEEE 1800-2017 §7.8.6 and §7.9.11 specify the value read for a nonexistent
entry or an index containing X or Z. Section 7.8.7 covers allocation on
a read-modify-write. For an associative array of fixed-size arrays or
unpacked structs, a scalar default that cannot initialize the whole
element is matched recursively (§10.9.1). For example,
`int a[int][2] = '{default: 7}` gives both elements of a missing row
the value 7. A whole-entry write charges the key and the assigned value.
A partial write or array method charges the width of the completed entry.

A `default` that reaches an associative array it does not take as a whole,
`'{default: 3}` for `int a[2][string]` or for a struct member
`int m[string]`, is applied to it recursively (§10.9.1), as
`'{default: 3}` written for that array: the array has no entry, and 3 is
what a key without an entry reads (§7.9.11). Where type keys alone give the
element its value, as in `'{int: 3}`, the array is empty and has no
`default` of its own, and the value of the key is checked but not
evaluated. No pinned reference checks the value read: Icarus Verilog 13.0
reads neither form (it rejects the array declaration as a syntax error and
does not support unpacked structs), and Verilator 5.054 fails to build the
model of either, where the C++ assigns the value to the whole array. The
expected value rests on the standard alone: §10.9.1 and §10.9.2 apply a
`default` recursively to an unmatched array or structure, and §7.9.11
makes it the value of a nonexistent entry.

For `typedef struct packed { byte hi; byte lo; } pair_t;` and
`pair_t rows[1][string] = '{default: 1}`, a missing key reads
`16'h0101` because each member takes 1. With a `pair_t` default of
`16'h1234` the key reads `16'h1234`. The same rules apply to an
associative array held by a struct member. For the variable `rows`
above, Icarus Verilog 13.0 reports a syntax error and Verilator 5.054
reports an internal error while building the model.

`first`, `last`, `next` and `prev` find a key in the order of the index
type and write it into the variable that is their argument, giving 1, or
give 0 and leave the variable as it is (§7.8): `first` the smallest key and
`last` the largest, and `next` and `prev` the smallest key greater than, or
the largest key smaller than, the value their argument reads. Where the
argument is of an integral type smaller than the index type, the method
gives -1 in place of 1 and the argument takes the key truncated to fit it
(§7.9.8): `string aa[int]; byte ix; aa[1000] = "a";` makes `aa.first(ix)`
-1 and `ix` the low eight bits of 1000, 232, the example of the section.
The two types decide, so a key that fits the argument gives -1 too; an
argument as wide as the index type or wider, of either signing, gives 1,
a call that finds no key gives 0, and `next` and `prev` start from the
value the argument reads, extended to the index type. Verilator 5.054
reads no such call (`Unsupported: Non-variable on LHS of built-in method
'first'`), so the rule is checked against the standard alone. The
argument is a variable, a member of a struct or an element of an array: a
bit-select or a part-select of a packed value, a member of a packed
struct included, is an error at the argument, as the formal is `ref`
(§13.5.2) and Verilator at 5.050, the build on the measuring host, refuses it. `foreach`
runs its body once for each key the array holds when the loop starts, in
that order, the loop variable having the index type (§12.7.3). In a
dimension after the first the loop variables name, as `j` in
`foreach (a[i, j])` over `int a[2][string]`, the loop over the keys runs at
each pass of the loop before it, over the keys the element the loop
variables before it select holds when that loop starts (§12.7.3): an entry
the loop before gives a later element is visited, one the loop over it
gives the array it iterates is not, and an entry the body deletes is still
visited. The wildcard index type takes no loop variable in a later
dimension either, an error there as in the first (§7.8.1), and a loop
variable over an associative array after an empty one is reported as
unsupported, as over a dynamic array.

The rows were measured on 2026-12-20 with Verilator at 5.050, the build
this host has and not the pinned one (the pinned 5.054 run is CI's), with
`verilator --binary
-Wno-fatal -Wno-lint -Wno-style`, each function run from an `initial` block
there and evaluated as a constant here. Icarus Verilog 13.0 reads none of
it: `int a[*];` is a syntax error, and `int a[string];` reports `Type names
are not valid expressions here` and `Dimensions must be constant`. The rows
of `size`, of the wildcard index type's `first`, `last`, `next`, `prev` and
`foreach`, of an argument narrower than the index type and of a `delete`
without parentheses were measured on
2026-12-22 with the pinned Verilator 5.054 and the same options. The text
of the standard was not at hand in that session: §7.8.1, §7.9.1 and §7.9.8
are cited as they are recalled, the example of §7.9.8 with them, and no
reference reads a call the last of them describes.

| Construct | Verilator at 5.050 | This crate |
|---|---|---|
| An element written and read by key, of a local, a member of a struct and an element of an array, for integral, real, string and struct elements, with a select inside the element, by a compound assignment and `++`, in a loop and in a branch, of a string, an `int`, a `byte` and an enum index type and of the wildcard `*` | reads them at run time | the same values, in a constant function, as the 33 calls of `associative_arrays_match_verilator_at_runtime` compare |
| `a[8'd200]`, `a[200]`, `a[3]` and `a[8'd3]` of `int a[*]`; `a[-1]` and `a[32'd4294967295]`; `a[64'd1]` and `a[1]` | one entry for each pair | one entry for each pair |
| `a[8'sd255]` and `a[-1]` of `int a[*]` | distinct keys (255 and 4294967295) | distinct keys. Deleting `8'shff` removes `8'hff` and preserves `-1` in either insertion order |
| `int a[byte]; a[200] = 5;` read as `a[-56]` | `5`: the key is converted to the index type | `5` |
| `int a[string]; a[65] = 1;` read as `a["A"]`, and `int a[int]; a[2.7] = 1;` read as `a[3]` | the same entry | the same entry, the key converted as an assignment converts it |
| `int r = a["none"];`, a read of a key no write gave an element, then `a.num()` and `a.exists("none")` | `11`: the read gives the entry one | `0`: the read takes the default and adds no entry |
| `logic l[string];` and `l["k"] === 'x` | `0`: it reads `0` for a four-state element | `1`: the default value of the element type |
| `a.num`, `a.num()`, `a.exists(k)`, `a.delete(k)` and `a.delete()` | reads them at run time | reads them in a constant function, `delete` as a statement and as `void'( ... )` |
| `a.exists(a[0].pop_back())` on an empty `int a[int][$]` | true, as when the pop is assigned to a temporary first | true in both forms. The pop creates entry zero |
| `a[receivers.pop_front()].exists(a[1][keys.pop_front()].pop_back())` for receiver index 1 and key 0 | false, with one entry in `a[1]` after the call | true. The lookup sees entry zero created in the selected receiver. Each index queue loses one element in both implementations |
| `a.delete;`, a `delete` without parentheses, of a local, a member of a struct and an element of an array | reads it, to an array that holds no entry (5.054) | reads it, to an array that holds no entry, as `methods_that_write_an_array_without_parentheses_match_verilator_at_runtime` compares |
| `int a[int]; a['x] = 5;` and `integer a[integer]; a['x] = 5;` | the entry of key 0 in both, `num` 1 and `exists('x)` 1 | of `int`, whose conversion turns `x` into 0, the entry of key 0 (§6.3.2); of `integer` no entry: `num` 0 and `exists('x)` 0 |
| `b = a`, a whole array assigned, and `f(a)` for an `input` argument whose element the function writes | the copy shares nothing with `a` | the copy shares nothing with `a` |
| `a.first(s)`, `a.next(s)`, `a.last(s)` and `a.prev(s)` for `int a[int]` with the keys 1, 5 and 9; `first`, `next`, `last` and `prev` of a string, a `byte` and an enum index type, over a local, an argument and a member of a struct, into a local, an argument and a member, as a statement, as `void'( ... )` and in a condition | `1`, then `5` and `9`, then `9` and `5`: the keys in ascending order; the strings of a string index in ascending order | the same values, in a constant function, as the 9 calls of `associative_array_iterators_match_verilator_at_runtime` compare |
| `a.next(k)` and `a.prev(k)` where `k` is no key of the array, as 6 of the keys 1, 5 and 9, and 0 before the first | `0`, and `k` unmodified: it looks the given index up first | the key that follows or precedes it, `9` of `6`, and 0 only where none does |
| `int a[int]` with the keys -9, -1, 0 and 7, and `int a[byte]` with a negative key: `first`, `last`, `next` and `prev` | `-1` for `first` and `0` for `last` of the four, and `0` for the key after `-56` of two | the keys in ascending order: `-9` and `7`, then `-1`, `0` and `7` |
| `a.first(keys[0])`, the variable an element of an array | `1`, and `keys[0]` still empty: the key is not written | the key is written into the element |
| `a.first(k[31:0])` and `a.first(k[7])` of `logic [63:0] k`, `a.first(p.x)` of a packed struct, `a.first(keys[0][7:0])` and `a.first(m[1])` of `logic [3:0][7:0] m`; `a.first(s.x)` of an unpacked struct, `a.first(keys[0])` and `a.first(us[0].x)` | `Unsupported: Non-variable on LHS of built-in method 'first'` for each of the first five; it reads the last three | an error at the argument for each of the first five, which select bits; the last three take the key |
| `foreach (a[i])` over `int a[int]` with the keys 3, 30 and 100, and over `int a[string]` | the keys `3`, `30` and `100` in that order, and the elements in ascending order of their keys; over `int a[*]` it reports `Illegal 'foreach' loop on WILDCARDARRAYDTYPE data type` | the same order, the loop variable of the index type; the wildcard is an error at the loop variable (§7.8.1), as the 10 calls of `foreach_over_associative_arrays_match_verilator_at_runtime` compare |
| A `foreach` whose body assigns its loop variable, `if (i == 2) i = 3;`, and one whose body deletes an entry | `1234`: each pass takes the next key of the array; the loop ends after the pass that deleted the entry, `1350` of the keys 1, 2, 3 and 4 | `1234`, as Verilator; `11223044`: the keys are read when the loop starts, and the deleted entry is still visited |
| `foreach (a[i, j])` over `int a[2][string]`, under a queue, a dynamic array and an associative array, over `int a[2][2][string]` and `int a[string][2][int]` at three levels, above `logic [3:0]`, with the bounds `[4:5]` before it, over a member of a struct, an element of an array, an argument and a type named by a typedef, for a string, an `int`, a `byte` and an enum index type, over arrays that hold no entry, with `break`, `continue`, `return` and an assigned loop variable, and a loop whose body gives a later element an entry before its loop starts and one whose body gives an entry to the array it iterates | reads them at run time, as `foreach_over_nested_associative_arrays_match_verilator_at_runtime` compares; in a parameter initializer it rejects the call (`Expecting expression to be constant`) | the same 28 values, in a constant function |
| `foreach (a[i, j])` over `int a[2][int]` with the keys -9, -1 and 7 in one row and 0 and -5 in the other, and over `int a[2][byte]` with the keys -56, 7 and 2 | `1701091005` and `275`: the other keys of a row first and the negative ones after them | the keys of each row in ascending order, `109170510` and `527` |
| A `foreach` whose body deletes an entry of the array it iterates, `if (j == 2) a[i].delete(3);` over the keys 1, 2, 3 and 4 | `112230`: the loop ends after the pass that deleted the entry | `11223044`: the keys are read when the loop starts, and the deleted entry is still visited |
| `foreach (a[i, j])` over `int a[2][*]` | `Illegal 'foreach' loop on WILDCARDARRAYDTYPE data type` at `j` | an error at the loop variable `j` (§7.8.1) |
| `a.first(k)`, `a.last(k)`, `a.next(k)` and `a.prev(k)` of `int a[*]` | `Array method 'first' not legal on wildcard associative arrays` at the method, and alike for each of the four | an error at the method name (§7.8.1), as `verilator_refuses_a_key_iterator_and_a_foreach_for_the_wildcard_index_type` shows Verilator 5.054 refuses each of the five programs |
| `a.size()` and `a.size` of `int a[string]`, `int a[int]`, `int a[byte]`, `int a[longint]` and `int a[*]`, empty, after writes, a `delete` of a key and of every entry and a pattern with a `default`, over a member of a struct, an element of an array, an `input` argument and an entry that is a queue, in a condition and under `$bits` | the number of entries, an `int` of 32 bits, as `a.num()` gives | the same 11 values, in a constant function, as `size_of_associative_arrays_matches_verilator_at_runtime` compares |
| `a.size(1)` | `The 1 arguments passed to .size method does not match its requiring 0 arguments` | an error at the call: the method takes no arguments |
| `localparam int A[string] = '{"x": 5, "y": 6}; localparam int N = A.size();` | `Expecting expression to be constant, but can't convert a CMETHODHARD 'size' to constant` | `2`: a local parameter holds its entries |
| `string aa[int]; byte ix; aa[1000] = "a"; status = aa.first(ix);`, an argument of an integral type smaller than the index type | `Unsupported: Non-variable on LHS of built-in method 'first'` | `status` -1 and `ix` the low eight bits of the key, 232, as the example of §7.9.8 gives |
| `foreach (a[, j])` over `int a[2][string]`, a loop variable over an associative array after an empty one | generates a model that does not compile | unsupported at the loop variable `j`, as over a dynamic array |
| `int a[string] = '{"x": 1, "y": 2};` and `int a[int] = '{1: 1, 5: 5};` | two entries each | the same two entries, read by key in a constant function |
| `int a[*] = '{default: 3, 1: 1};` and `int a[string] = '{"x": 1, default: 0};` | one entry each: a `default` gives none | one entry each |
| `a = '{"x": 3, "x": 4};` | one entry, of value `4`: the last entry of a key wins | an error at the second key, as in a pattern for a fixed-size array |
| `a = '{int: 5};` | `Operator SETASSOC expected non-datatype key but 'int' is a datatype.` | error at the key |
| `a = '{default: 9};` read as `a["x"]`, and after `a.delete()`, after `b = a`, after `a = '{"x": 1}` and after `a = '{}'`; `a["z"]++` after `a = '{"x": 1, default: 9}'` | `9`, also after the `delete` and in the copy `b`; `0` after each pattern with no `default`; `10` | the same values |
| A `default` alone, after the entries and before them, for `int`, `byte`, `real`, string, struct and queue elements and the wildcard `*`, over a member of a struct and an element of an array, `'{default: '{default: 3}}` for `int a[2][string]`, read by key, by `num`, `exists`, `first` and `foreach`, after `++`, `+=`, `delete`, a copy, an `input` argument and a pattern as one, and a pattern without a `default` | reads them at run time | the same 27 values, in a constant function, as `defaults_of_associative_array_patterns_match_verilator_at_runtime` compares |
| `a[7].x = 1` after `'{default: '{3, 4}}` for a struct element, `a[7][3:0] = 4'h1` after `'{default: 8'hA5}`, and `a["k"].push_back(4)`, `a["k"][$] = 9` and `a["k"].pop_front()` after `'{default: '{1, 2, 3}}` for a queue element | the new entry starts from the `default`: `y` is `4`, the element `8'hA1`, and the queue holds four elements, `9` as its third, and two after the pop | the same values |
| `a == b` for `'{"x": 1, default: 9}` and `'{"x": 1, default: 8}`, and for `'{"x": 1}`; `'{default: 9} == '{"x": 9, default: 9}` | `1` and `1`: the entries are compared alone; `0` | the same values |
| `a = '{"x": 1, default: 9}; a.delete();` and then `a["x"] * 10 + a.num()` | `91`: the read gives the key an entry | `90`: the read takes the `default` and adds no entry |
| `a = '{default: 1, "x": 1, default: 2};` | `Multiple '{ default: } clauses` | an error at the second `default` entry |
| `int a[int][2] = '{default: '{3, 4}};` | `Internal Error: ../V3Slice.cpp:332: Array initialization should have been removed earlier` | the `default` is an array of two elements, and `a[7][0] = 1` leaves `a[7][1]` at `4` |
| `int a[2][string] = '{default: 3};` and `int a[string][string] = '{default: 3};` | `Item is incompatible with the array type.` for the first, and a model that does not compile for the second | unsupported at the pattern |
| `a = '{"x": 1, "y": 2}` by an assignment and in the initializer of a local, of a string, an `int`, a `byte` and an enum index type and the wildcard `*`, over a member of a struct and an element of an array, for `int`, string and struct elements, with a key and a value converted to the index type and the element type, the empty pattern, after a `delete`, read by key, by `first`, `next` and `foreach`, and through an `input` argument | reads them at run time | the same 21 values, in a constant function, as `assignment_patterns_for_associative_arrays_match_verilator_at_runtime` compares |
| `'{k: 5, 7: 6}` for a local `k` of the function, and `'{P: 5, 7: 6}` for a parameter | an internal error for the local (`Node has no type`), and the two entries for the parameter | an error at the key for the local, which is a variable; the two entries for the parameter |
| `int a[string][2]; a = '{"x": '{1, 2}, "y": '{3, 4}};` | `Internal Error: ../V3Slice.cpp:332: Array initialization should have been removed earlier` | `241`: two entries, each read by key as an array of two elements |
| `int a[string]; a = '{"x": 1.9, "y": 8'h12};` | `38`: the value converted to the element type | `38` |
| `localparam int A[string] = '{"x": 5, "y": 6};` and `'{"x": 5, default: 7}`, read by key | `Expecting expression to be constant, but can't convert a SETASSOC to constant` for both | the entries read by key, and where there is none the value of the `default`, `7`, or the default value of the element type without one |
| `int a[string] = '{"x": 1, 2};`, a keyed and a positional entry in one pattern | a syntax error | unsupported at the positional entry |
| `function automatic int g(ref int a[string]);`, and `const ref`, an argument the callee writes | reads it, the caller seeing the write | an error: a constant function takes `input` ports alone |
| `$size(a)`, `$left(a)`, `$right(a)`, `$high(a)`, `$low(a)`, `$increment(a)` and `$bits(a)` of `int a[string]` | `0` for each; `$dimensions(a)` 2 and `$unpacked_dimensions(a)` 1 | `$size` and `$bits` an error; `$left` 0, `$right` -1, `$high` -1, `$low` 0 and `$increment` 1 from the type; `$dimensions` 2 and `$unpacked_dimensions` 1 |
| `a.size()` | the number of entries, and 0 of an array that holds none | the same, the number of entries (§7.9.1) |
| `localparam int A[*] = '{1, 2};` | `Missing pattern key` | an error at the pattern: each entry has its key |

The five rows of a `foreach` over an associative array in a later
dimension were measured on 2026-12-20 with the pinned Verilator 5.054,
`verilator --binary -Wno-fatal`, the functions run from an `initial` block
there and evaluated as constants here, as
[A `foreach` in a constant function](#a-foreach-in-a-constant-function)
reads. `tests/typing_differential.rs::foreach_over_nested_associative_arrays_match_verilator_at_runtime`
compares 33 calls with Verilator alone; the negative keys and the
deleted entry are checked against the standard by the rule tests in
`tests/typing_sv.rs`.

The rows of an assignment pattern were measured on 2026-12-20 in the same
way, with Verilator at 5.050.
`tests/typing_differential.rs::assignment_patterns_for_associative_arrays_match_verilator_at_runtime`
compares 21 calls with Verilator alone: no key of the fixture is an
expression, no pattern writes a key twice or a type key, and no entry is
an array of a fixed size, which Verilator at 5.050 does not read as this
crate does. Those forms are checked against the standard by the rule
tests in `tests/typing_sv.rs`.

The 5.050 column records the historical measurements from 2026-12-21.
Separate probes with the pinned Verilator 5.054 returned 77 for both
scalar-default examples, a row of two integers and a struct of two integers.
Icarus Verilog 13.0 rejected both declarations.
`tests/typing_differential.rs::defaults_of_associative_array_patterns_match_verilator_at_runtime`
matches Verilator 5.054 on 29 calls, including popping the first element
of a default queue and assigning its last element. No function asks how
many entries its array holds after it read a key without one, and no entry is
an array of a fixed size. Those forms, a local parameter of the type, a
key that is not known, a `default` with an unknown bit, the width limit
and the errors are checked against the standard by the rule tests in
`tests/typing_sv.rs`.

`tests/typing_differential.rs::associative_arrays_match_verilator_at_runtime`
compares 33 calls with Verilator alone. The calls read no key before a
later one asks how many entries the array holds, and write no key that is
not known, since Verilator at 5.050 parts ways with this crate on both. The
four-state default, a key that is not known, the width limit and the
errors are checked against the standard by the rule tests in
`tests/typing_sv.rs`.

### The reduction methods of an unpacked array

`sum`, `product`, `and`, `or` and `xor` of a fixed-size array, a dynamic
array, a queue and an associative array are read in a constant expression
and in a constant function (IEEE 1800-2017 §7.12.3), by
[`iapyx/src/typing/reductions.rs`](../iapyx/src/typing/reductions.rs). The
`byte` elements 2, 3 and 5 give 10, 30, 0, 7 and 4 in that order. The other
array methods of §7.12, `min`, `sort` and `find` among them, are reported as
unsupported.

The iterator is in scope in both arms of a conditional projection and in
the right operand of `&&` or `||`, even when the left operand decides the
result (§11.4.7, §11.4.11). In `type(A.sum with (item.index))`, the result
has the index type of `A` (§6.23, §7.12.4). A constant function can also
use the iterator to select a queue to update. In
`a.sum with (q[item].pop_front())` the pop changes `q[item]`.

A method of the clause can write the iterator itself. §7.12 calls the
iterator a variable that designates the element, and says that a side
effect of the `with` expression may give unpredictable results: it makes
the write legal and fixes neither its value nor what it does to the array.
This crate gives the iterator a copy of each element, as Verilator 5.054
does. For `int q[2][$] = '{'{1, 2}, '{3, 4}}`,
`q.sum with (item.pop_front() * 10 + item.size())` is 42: the `size` after
the pop sees one element, and both queues still hold two afterwards. For
the keys 3, 6 and 9 of `a`, `ks.sum with (a.next(item) * 100 + item)` is
215 for `int ks[2] = '{3, 6}` and leaves `ks` as it was. The same holds for
`pop_back`, `first`, `last` and `prev`, for a named iterator, for a queue
or a key that is a member of a struct element (`item.q.pop_front()`,
`a.next(item.k)`), and for the elements of a constant. A variable of the
function with the iterator's name is hidden in the clause and never
written. The copy lives in `IteratorElement` in
[`scope.rs`](../iapyx/src/typing/scope.rs), and `Frame::through_iterator`
holds it as a variable of the function while the method writes it. Outside
a constant function a pop and a key iterator are unsupported for every
receiver, the iterator included.

`index(N)` counts the unpacked dimensions as §20.7 does, and §7.12.4 gives
no rule for a dimension the iterator has not stepped through. The iterator
stands for an element of the first dimension, so `v.index(2)` of a
two-dimensional array is an error at `2`, and a clause on the element,
whose own iterator has that index, reads it:
`A.sum(r) with (r.sum(c) with (10 * r.index + c.index))`.

An iterator declared in an enum initializer has its own scope, even when
the enum has already declared other members (§6.19). The iterator is a
value, so `item.index()` reads its index and `item::index()` is an error
at `::` (§7.12.4). An empty array gives zero in the projected type.
The evaluator checks the functions called by the clause without running
the clause (§13.4.3).

When an `inside` set contains both integers and strings, its comparisons
share the result of a projected reduction (§11.4.13). For both `a.sum`
and `(a).sum`, the projection runs once per element. The declaration pass
checks the operand of a bare reduction even if a select follows it in an
untaken statement, as in `if (0) return a.sum[0];`. As for other methods,
this pass skips type-query operands. In `return $bits(a.sum(1, 2));` the
argument count is checked only if the statement runs.

Only array manipulation methods bind an iterator (§7.12). A `with` clause
on an ordinary function call leaves its arguments subject to the usual
constant-expression checks.

The rows were measured on 2027-01-01 with the pinned Icarus Verilog 13.0
(`iverilog -g2012`) and Verilator 5.054 (`verilator --binary -Wno-fatal`).
Icarus Verilog has none of the methods: `a.sum()` is `has no method
"sum(...)"`, `a.sum` is `does not have a field named: sum`, and `a.and()`,
`a.or()`, `a.xor()` and a `with` clause are syntax errors
(`tests/typing_differential.rs::iverilog_has_no_reduction_method`).
`reductions_of_unpacked_arrays_match_verilator_at_runtime` compares 189
calls with Verilator at run time and finds no mismatch, and
`writes_through_the_iterator_of_a_reduction_match_verilator_at_runtime`
compares 18 calls that pop a queue or write a key through the iterator and
finds none. Icarus Verilog 13.0 answers a pop, a key iterator and an
`index(2)` in a `with` clause with `syntax error`, as it does any clause
(`iverilog_reads_no_write_through_an_iterator`).

| Construct | Verilator 5.054 | This crate | Clause |
|---|---|---|---|
| `a.sum(v) with (v * v.index)` of `int a[5:3] = '{10, 20, 30}` | 0 | 220, as a `foreach` over the declared indices sums it | §7.12.4: `index` gives the index of the element |
| `r = a.sum` for `bit [3:0] a[2] = '{15, 2}` and `logic [15:0] r` | 17; 1 for a queue of the same elements, and for `a.sum with (item)` | 1 | §7.12.3: the result has the type of the element |
| `$display("%0d %0d", q.sum, q.sum)` of `int q[$] = '{-5, 2}` | `-3 4294967293` | each is an `int`, -3 | §7.12.3: the result has the type of the element |
| `a.and` of `real a[2] = '{1.5, 2.25}` | 2 | an error at `and` | §7.12.3, §11.4.8: a bitwise operator takes no real |
| `a.sum(v) with (v.index)` of `int a[*]` | builds, and the model aborts when it runs | an error at `index` | §7.8.1: the keys have no one type |
| `a.sum(v)` without a `with` clause, `v` a declared variable | `The 1 arguments passed to .sum method does not match its requiring 0 arguments` | an error at `v` | §7.12: the argument names the iterator of a clause |
| `a.sum(1, 2)`; `a.sum(2) with (item)`; `a.sum()` of an array of unpacked structs | refuses each | an error at the call, at `2` and at `sum` | §7.12, §7.12.3 |
| `a.sum(v) with (v.index(1))` | `Unknown built-in array method 'index'` | the index | §7.12.4: the dimension is 1 where none is written |
| `A.sum(v) with (v.index(2))` of `int A[5:4][1:0]` | `Unknown built-in array method 'index'`, as for `index(1)` | an error at `2` | §7.12.4: the iterator steps through the first dimension alone |
| `ks.sum with (a.next(item) * 100 + item)` of `int ks[2] = '{5, 7}` and the keys 3, 6 and 9 | 12: `next` gives 0 for a key the array does not hold and leaves the iterator | 215 | §7.9.6: `next` finds the smallest key after the one given |
| `q.sum with (q[item.index].pop_front())` of `int q[2][$] = '{'{1, 2}, '{3, 4}}` | 3, both pops of `q[0]`; 4 for a queue or a dynamic array of the same queues | 4, one pop of each queue | §7.12.4: `index` gives the index of the element |
| `kb.sum with (w.first(item) * 100 + item)` of `byte kb[2]` and `int w[int] = '{300: 1}` | `Unsupported: Non-variable on LHS of built-in method 'first'` | -112: each copy takes 44 and the method gives -1 | §7.9.8: a key wider than the argument is truncated |
| `ks.sum with (a.first(item.index))` | reads it | an error at `item.index` | §7.9.4, §7.12.4: the argument is a variable that takes the key, and the index is a value |
| The five of an array that holds no element | 0 | 0 in the type of the result | none: the standard names no value |
| `localparam W = A.sum with (int'(item));` | refuses it as no constant, and evaluates it at run time | 17 for `bit [3:0] A[2] = '{4'd15, 4'd2}` | §11.2.1, §13.4.3 |

Verilator has two states alone here, so the bits of a reduction of unknown
bits are checked against the standard: `4'b10xz` and `4'b0101` give `xxxx`,
`xxxx`, `000x`, `11x1` and `11xx` (§11.4.3, §11.4.8).

### A call as a statement and a pattern as an argument of a call

In SystemVerilog a constant function can call a function as a statement,
written `f(x);`, `void'(f(x));` or, for a function that takes no argument
it does not omit, `f;` (IEEE 1800-2017 §13.4, A.6.10). The function runs as
a call read for a value runs, and the value it gives is done without; a
function declared `void` is called this way alone, its name having the type
`void` and no value (§6.24). An assignment pattern written as an actual
argument of a call has the type of the formal argument it is passed to, and
so has the default value of an omitted argument and an argument of a method
(§10.9, §13.5). `call_statement` in `iapyx/src/typing/const_fn.rs` reads
the statement and `Evaluator::argument_typed` in `iapyx/src/typing/constructs.rs`
the argument; each was reported as unsupported, or as a call a constant
function may not make, before.

| Construct | Verilator at 5.050 | Icarus Verilog 13.0 | This crate |
|---|---|---|---|
| `nothing();`, a function declared `void` called as a statement | reads it | reads it | reads it (§13.4, A.6.10) |
| `void'(nothing());`, the same call under a cast to `void` | reads it | `void casting user void function 'nothing' is not allowed`, an error | reads it |
| `g(2);` and `void'(g(2));`, a function that gives a value called as a statement | reads both, and warns `Ignoring return value of non-void function (IEEE 1800-2023 13.4.1)` of the first | reads both, and warns `User function 'g' is being called as a task` of the first | reads both, and the value is done without |
| `f('{3, 4})`, `f('{1: 8, default: 7})` and `f('{2{9}})` for `input int a[2]` | `34`, `78` and `99` | a syntax error where the argument stands | `34`, `78` and `99` |
| `s('{y: 6, x: 5})` and `s('{y: 9, default: 2})` for a formal of a struct type | `56` and `29` | does not parse it | `56` and `29` |
| `n('{1, 2, 3})` for `input int a[]` and `q('{1, 2})` for `input int q[$]` | reads the elements, three and two | does not parse it | reads the elements, three and two |
| a pattern as the default value of an omitted argument, `input int a[2] = '{3, 4}` | `34` | not measured | `34` |
| a pattern as an argument of a method, `q.push_back('{5, 6})` for `int q[$][2]` | not measured | not measured | the queue holds `{5, 6}` |

In Verilog-2005, `g(x);` is a task enable. When `g` names a function,
iapyx reports the call at the statement. Icarus Verilog 13.0 also rejects
this fixture with `-g2005` and accepts it with an ignored-return warning
under `-g2012`.

The grammar of a subroutine call statement admits a void cast before a
function call (A.6.10) without asking what the function returns, so this
crate reads `void'(nothing());` as Verilator at 5.050 does, and records that
Icarus Verilog 13.0 refuses it.

A method that gives a value may be written as a statement without its
parentheses (Annex A.8.2), `s.len;`, `e.next;`, `q.size;` and `P.len;`, and
under a cast to `void`, `void'(s.len);`. `Frame::value_method_statement` reads
the path as the expression it stands in is and does without the value, on a
variable of the function, an argument, a member or an element of one, a
`const` variable and a constant of the scope; a method that writes an array
is read before it, by `Frame::bare_array_write`. Before, each was refused as
`` `a call of `s` in a constant function` ``. Measured on 2026-12-28 with the
pinned builds, the functions run from an `initial` block in a reference and
evaluated as constants here:

| Construct, in a function a constant expression calls | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `s.len;`, `s.toupper;`, `s.atoi;`, `e.next;` and `e.name;`, a method of a string or of an enum called without parentheses as a statement | `Enable of unknown task ``s.len''`, an error | reads them at run time, the receiver as it was | reads them in a constant function, the value done without, the same 5 values |
| `q.size;`, `d.size;` and `void'(q.size);`, in a function of the static lifetime | reads them, with the warning `method function 'size' is being called as a task` | reads them at run time | reads them in a constant function, the same 3 values |
| `a.num;` and `a.size;` of an associative array | `Enable of unknown task`, an error | reads them at run time | reads them in a constant function |
| `void'(s.len);`, `t.name.len;`, `arg.len;`, `P.len;`, `s.substr(0, 1).len;`, and the statement in a branch and in a loop | not measured | reads them at run time | reads them in a constant function |
| `s;`, `x;`, `arg;`, `P;` and `A;`, a name alone that is no task or function, where the statement runs | `Enable of unknown task ``s''`, an error | ``Found definition of 's' as a VAR but expected a task/function``, an error | `` `s` is a variable of the function, not a task or a function, and no statement can call it ``, an error at the name |
| The same in a statement that does not run, `if (0) s;` | reads it | refuses it, as where the statement runs | an error at the name, as where the statement runs |
| `s.len(1);` and `s.getc;`, a wrong count of arguments and a method that needs its parentheses | not measured | refuses them | an error once, at the call or at the name, as `if (0) s.len(1);` is |

`tests/typing_differential.rs::methods_that_give_a_value_without_parentheses_match_verilator_at_runtime`
compares 14 calls with Verilator alone, of a local, an argument, a member of
a struct and a constant of the scope as the receiver, as a statement of its
own and under `void'`, after a method call, in a branch and in a loop, and
`tests/typing_differential.rs::size_without_parentheses_matches_both_references_at_runtime`
3 calls with both references. Icarus Verilog 13.0 reads no method of a
string or of an enum as a statement and no method of an associative array,
so the 5 values of the first row are checked against the standard by the
rule test in `tests/typing_sv.rs` alone.
`tests/typing_differential.rs::assignment_patterns_as_call_arguments_match_verilator_at_runtime`
compares 21 calls with Verilator alone: the positional, keyed, replicated,
converted and nested patterns, a pattern for a struct, a dynamic array, a
queue, an associative array, a packed vector and two-state elements, the
default values of omitted arguments, a pattern passed on by the callee, a
call in a loop and in a branch, and a named argument. Neither reference
reads such a call as a constant. A statement of a constant function that is
a cast to `void` of anything but a call, `void'(x);`, which the grammar of
A.6.10 does not admit, is an error at the operand.

A constant system function is called as a statement, alone or under `void'`,
and a function by its name alone under `void'` as without it. Measured on
2026-12-29 with the pinned builds:

| Construct, in a function a constant expression calls | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `$clog2(x);`, a system function as a statement | reads it, with the warning `Calling system function $clog2() as a task` | reads it | reads it, the value done without |
| `void'($clog2(x));`, and alike `$bits`, `$signed` and `$rtoi` | reads them | reads them | reads them |
| `void'(x + 1);`, `void'(x);` and `void'(1);`, no call | refuses them | refuses them | an error at the operand, or at the name of `x` |

`tests/typing_differential.rs::system_functions_as_statements_match_both_references_at_runtime`
compares 3 calls with both references, the functions run from an `initial`
block there and evaluated as constants here. A system function that is not
constant and a system task keep the reports they had.

### The name of a block in a constant function

The name of a block is declared in the scope the block stands in, for the
whole of that scope, before the block as after it (IEEE 1800-2017 §3.13 f),
§23.9): a name the scope declares is the one used, wherever the statement
stands. In a constant function a read of the name as a value is an error at
the read, in the body of the function before the block as after it, in an
arm that is not taken, in the index of a select and in the body of a loop
that opens a scope. `walk` in `iapyx/src/typing/const_fn/validate.rs`
declares the names when a function or a scope opens, from `block_names` in
`iapyx-syntax/src/ast.rs`, the one collection elaboration declares the same
names from. Before, a read before the block gave the value of the name the
scope around the function declares, with no diagnostic.

| Construct, in a function `f` that a constant expression calls, with `localparam int W = 9;` in the module | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `r = W; begin : W r = r + 1; end`, and the same read in a `begin ... end` without a name, in a named block the name reaches through, in an arm that is not taken, in the index of a select, in the body of a `for` that declares its variable and of a `foreach`, as the value of an initializer, of a range and of a local parameter | refuses: ``Unable to bind wire/reg/memory `W'``, or ``Unable to bind parameter `W' `` in a range and in a local parameter | refuses: `Found definition of 'W' as a BEGIN but expected a variable` | refuses at the read: `` `W` names a block, not a value `` |
| `r = W; W: r = 1;`, a label before a statement | a syntax error | refuses as above | refuses at the read, as above |
| `r = $bits(W); begin : W r = r + 1; end` | accepts | refuses as above | refuses at the read, as above |
| `r = G(4); begin : G r = r + 1; end`, a function of the module | refuses: ``No function named `G' found in this context (top.f).`` | refuses: `Found definition of 'G' as a BEGIN but expected a task/function` | refuses at the call: `` `G` names a declaration that is not a function `` |
| `begin T z; r = $bits(z); begin : T r = r + 1; end end` for `typedef logic [3:0] T;` in the module | a syntax error | reads it: `R` is `5` | reads it: `R` is `5` |
| `r = $bits(T); begin : T r = r + 1; end` and `r = T'(n); begin : T r = r + 1; end` | a syntax error | refuses: `Found definition of 'T' as a BEGIN but expected a variable` | refuses at the name: `` `T` names a block, not a value `` |

The argument of `$bits` is an expression or a data type (§20.6.2), and the
name of a block is neither, so this crate refuses `$bits(W)` with Verilator
5.054; [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
records that Icarus Verilog 13.0 reads it. A declaration names its type
among the types, so a block of the scope named the same keeps the type, as
Verilator 5.054 reads `T z;` and refuses the type query and the cast.
Icarus Verilog 13.0 reports a syntax error for each block named as a type.

The header of the function reads the names of the scope as a statement of the
body does. `check_header` in the same file reads the names of the range of
the type the function returns, of each port of the header and of each port the
body declares, and of each default, against the names the blocks of the body
declare, the index of a select included, after `declare_block_names` has
declared them; the ranges and the
defaults are evaluated where a call binds them, so the check reads the names
alone. Before, a header read of the name gave the value the scope around the
function declares, with no diagnostic. A type is still read as a type where a
block of the body has the name, and a function of the module that a block of
the body is named after is not called through the name, as in the body.

| Construct, in a function `f` that a constant expression calls, with `localparam int W = 9;` and a block `W` in the body | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `function automatic int f(input int k = W);`, called as `f()` and as `f(3)` | refuses: ``Unable to bind parameter `W' in `top.f'`` | refuses: `Found definition of 'W' as a BEGIN but expected a variable` | refuses at the name: `` `W` names a block, not a value `` |
| `function automatic int f(input logic [W-1:0] n);`, and `function automatic int f; input logic [W-1:0] n;` | refuses: ``Unable to bind parameter `W' in `top.f'`` | refuses as above | refuses at the name, as above |
| `function automatic logic [W-1:0] f(input int n);` | reads it | refuses as above | refuses at the name, as above |
| The same header range, the block `W` in a `begin ... end` without a name | refuses | refuses as above | refuses at the name, as above |
| The name in the index of a select, `V[W]` for `localparam logic [15:0] V`, in a default, in a range of an argument of the header and in a range of a port the body declares | refuses: ``Unable to bind parameter `W' in `top.f'`` | refuses as above | refuses at the name, as above |
| `V[W]` in the range of the return type | reads it | refuses as above | refuses at the name, as above |
| `function automatic int f(input int k = G(4));`, for `function automatic int G(input int k); return k; endfunction` in the module | refuses: ``No function named `G' found in this context (top.f).`` | refuses: `Found definition of 'G' as a BEGIN but expected a task/function` | refuses at the name: `` `G` names a declaration that is not a function `` |
| `function automatic int f(input logic [W-1:0] n, input int k = W);` with `begin : a begin : W r = 1; end end` in the body, called as `f(0)` | reads it: `$bits(n) + k` is `18` | reads it | reads it: `18` |
| `function automatic T f(input T n);` with `begin : T r = 1; end` in the body for `typedef logic [3:0] T;` in the module | a syntax error | reads it: `f(4'h9)` is `9` | reads it: `9` |

[elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
records that Icarus Verilog 13.0 reads the range of the return type, which
Verilator 5.054 refuses; the standard decides, and the name of the block is
declared for the whole of the scope the block stands in (§3.13 f), §23.9).

`tests/typing_sv.rs::a_header_of_a_constant_function_reads_the_name_of_a_block_of_its_body_as_the_body_does`
holds the readings,
`tests/elaboration_differential/a_header_read_of_a_block_name.rs::a_header_read_of_the_name_of_a_block_of_the_body_names_the_block_whichever_the_caller`
compares each with both references, for a constant call and for a call a process
makes, and
`tests/typing_sv.rs::a_block_name_is_declared_for_the_whole_of_its_scope_in_a_constant_function`
and `tests/typing.rs::a_block_name_is_declared_for_the_whole_of_its_scope_in_a_constant_function`
hold the readings, and
`tests/elaboration_differential.rs::a_block_name_of_a_function_is_declared_in_one_scope_whichever_the_caller`
compares the read before the block and `$bits(W)` with both references, for
a constant call and for a call a process makes. Measured on 2026-12-23.

### A method called on the value of an expression

A `primary` ends in a member, a method call or a select after any other
`primary` (IEEE 1800-2017 Annex A.8.1): after a call, `f().m` and
`f(1).g()`, after a parenthesized expression, `(v).a`, and after a cast,
`s_t'(y).a` (§6.24). This crate reads such a member, method or select in
`member_of_value` and `select_of_value`. Enum `first`, `last` and `num`
query the receiver's type and can be written without parentheses. A key
iterator can update a variable as part of a selector or method argument.
The evaluator then rereads the variable through its already resolved
selectors, including a grouped array such as `(b)`. Methods that write the
receiver require a directly named path: on such a value a method that
writes an array is reported as not read wherever it is typed, and one that
writes its string where no value is read, as a statement of its own,
`s.substr(0, 1).putc(0, "z");`, or under `void'`, and where one is read it
gives none, as on a path. The declaration walk checks the
receiver, member and argument count, along with nested method calls in the
arguments. A standalone subroutine call requires a callable member, so a
path that is a statement of its own and ends in a name after a dot is
refused at the name when the name is no method, on a string, an enum, a
struct or a constant of the scope, as on an array of the function, where
the statement runs and where it does not.

Verilator 5.054 reads at run time the 31 functions of
`methods_on_the_value_of_an_expression_match_verilator_at_runtime`: a
chain of string methods, `s.substr(0, 1).len()` and
`s.toupper().tolower().len()`, a parenthesized receiver, `(s).len()`, a
select of the value, `s.substr(0, 1)[0]`, a cast to an enum type,
`e_t'(2).name()`, the value a function gives, `ek(0).next()` for a
function that gives an enum value, `size`, `num` and `exists` on a
parenthesized queue, dynamic array and associative array, a key iterator
on one, and the call as a statement, under `void'`, as a step of a `for`
and in a condition. The comparisons include an enum query on a queue pop,
a select of a packed-struct return value and three cases where a key
iterator changes an array during evaluation. Verilator refuses a string cast as the
receiver, `string'(s).toupper()` (`Not expecting CVTPACKSTRING under a
DOT in dotted expression`), a select after a parenthesized expression,
`(q)[0]`, a string literal, `"abc".len()`, a concatenation, `{s, "g"}.len()`,
and a system function call, `$sformatf("%0d", 1).len()`
(`verilator_refuses_receivers_of_a_method`); the parser here refuses the
last four as it does, and reads the cast, which the grammar gives.
Verilator 5.054 accepts functions returning strings, packed structs and
queues as receivers at run time, and `iapyx::typing` reads each as the
§13.4 row says; a function that returns a string, a struct or an array has
its own differential test,
`functions_that_return_an_aggregate_match_verilator_at_runtime`. Icarus
Verilog 13.0 reports a syntax error for `s.substr(0, 1).len()`.

### Streaming slice sizes

For `{<< byte {16'h1234}}`, iapyx and Verilator 5.054 produce `16'h3412`.
Icarus Verilog 13.0 rejects streaming concatenations at parse time. Verilator
also matches the widths of packed typedefs, enums, fixed arrays, unpacked
structs and `real`. For `shortreal`, it warns that it promotes the type to
`real` and streams in 64-bit blocks. iapyx uses 32-bit blocks, the declared
width of `shortreal` (IEEE 1800-2017 §6.12 and §11.4.14.2). Measured on
2026-12-31.

### A cast of an unpacked array or struct to its own type

A cast of an expression that is assignment compatible with the cast's type
gives what a variable of that type holds once assigned the expression (IEEE
1800-2017 §6.24.1), and an unpacked array or struct is assignment compatible
with a type that matches its own or is equivalent to it (§6.22.2, §6.22.3).
This crate reads such a cast where a constant expression stands. Both
references reject the casts in the table below.

| Construct, in a function | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `a = type(a)'(b);` for `int b[2] = '{1, 2}; int a[2];` | refuses it: `syntax error`, `Malformed statement` | refuses it: `Operator CAST expects a numeric Cast expr operand, but it has data type 'int$[0:1]'` | `a` holds 1 and 2 |
| `a = a_t'(b);` for `typedef int a_t[2];` and the same variables | refuses it: `Array b needs an array index here.` | refuses it with the same error and `Unsupported: static cast to 'int$[0:1]' from 'bit[31:0]'` | `a` holds 1 and 2 |
| `a = s_t'(b);` for `typedef struct { int x; int y; } s_t; s_t b = '{3, 4}; s_t a;` | refuses the type: `sorry: Unpacked structs not supported.` | stops with `Internal Error: ../V3Width.cpp:3324: Unimplemented: Casting non-simple data type 'struct top.s_t'` | `a.x` is 3 and `a.y` is 4 |

The values are those of the plain assignment, `a = b;`, which Verilator
5.054 reads as this crate does: `12` and `34` for the first and the third
row folded as `a[0] * 10 + a[1]` and `10 * a.x + a.y`, and 7 and 9 under the
bounds `[0:1]` for an `int b[3:2] = '{7, 9}` assigned to an `int a[0:1]`.
`tests/typing_differential.rs::casts_to_an_equivalent_unpacked_type_match_the_plain_assignment`
runs the functions with the plain assignment in Verilator and compares them
with the casts read here, and
`tests/typing_differential.rs::the_references_refuse_a_cast_to_an_equivalent_unpacked_type`
holds what each reference says of the first and the third row. Measured on
2027-01-01.

When the queue bound and the range of its elements both change, the cast
and the plain assignment here still agree (§6.22.2, §6.24.1, §7.6).
Given `int b[$][3:2] = '{'{7, 9}, '{4, 5}, '{1, 2}};` and `int a[$:1][0:1];`,
both `a = type(a)'(b);` and `a = b;` keep the first two rows (§7.10.5)
and put 7 at `a[0][0]` and 9 at `a[0][1]`. Verilator 5.054 keeps two rows
on plain assignment but puts 9 first and 7 second. Icarus Verilog 13.0
rejects the declarations. Measured on 2027-01-02 and checked for Verilator in
`tests/typing_differential.rs::a_queue_cast_keeps_element_order_when_the_bound_and_ranges_change`.

For `int a[$:1] = '{1};` and `int b[$] = '{7, 8, 9};`, assigning
`const'(0 ? a : b)` to an unbounded queue keeps all three elements
(§6.24.1). Verilator 5.054 agrees at run time. Icarus Verilog 13.0 rejects
the `const'` syntax. Measured on 2027-01-02 and checked for Verilator in
`tests/typing_differential.rs::a_const_cast_of_a_queue_conditional_matches_verilator`.

### Bit-stream casts and casts between kinds of array

Each row is the body of a function. The pinned references read a cast to a
queue of an integral value and refuse the rest, so the other values are
checked against what Verilator makes of the same bits in a streaming
concatenation (IEEE 1800-2017 §11.4.14.3).

| Construct | Icarus Verilog 13.0 | Verilator 5.054 | This crate |
|---|---|---|---|
| `q = q_t'(32'h12345678);` for `typedef byte q_t[$]; q_t q;` | four elements, `12` first; in an automatic function `vvp` stops on a failed assertion in `vthread.cc` | the same four elements | the same |
| `a = b_t'(32'h12345678);` for `typedef byte b_t[4]; b_t a;` | refuses it: `sorry: This cast operation is not yet supported.` | refuses it: `Unsupported: static cast to 'byte$[0:3]' from 'bit[31:0]'` | `a[0]` is `12` and `a[3]` is `78` |
| `s = s_t'(32'h12345678);` for `typedef struct { shortint hi; shortint lo; } s_t; s_t s;` | refuses the type: `sorry: Unpacked structs not supported.` | stops with `Internal Error: ../V3Width.cpp:3324: Unimplemented: Casting non-simple data type 'struct top.s_t'` | `s.hi` is `1234` and `s.lo` is `5678` |
| `int'(a)` for `byte a[4] = '{1, 2, 3, 4};` | refuses it: `Array a needs an array index here.` | refuses it: `Unsupported: static cast to 'int' from 'byte$[0:3]'` | `01020304` |
| `q = q_t'(b);` for `typedef int q_t[$]; int b[2] = '{7, 9}; q_t q;` | refuses it: `Array b needs an array index here.` | refuses it: `Unsupported: static cast to 'int$[$]' from 'int$[0:1]'`; on the plain assignment `q = b;` it stops with `Internal Error: ../V3Decompose.cpp:281: dtypeComponents of non-aggregate type` | 7 and 9 |
| `st = string'(q);` for `byte q[$] = '{65, 66}; string st;` | refuses it: `sorry: This cast operation is not yet supported.` | accepts it, and the C++ it writes does not compile | `"AB"`: a string is a bit-stream type, a dynamic array of bytes (§6.24.3) |

No reference settles two shapes of a dynamically sized target. The cast
follows the rule that the first dynamically sized part takes every bit the
fixed-size ones leave (§6.24.3): `int a[][]` has one row, and in an array of
`struct { shortint head; byte data[]; }` every element takes its `head` and
an empty `data`. Measured on 2027-01-02.

## How the table is kept true

- On 2027-01-02,
  `bit_stream_casts_match_verilators_streams` compared sixteen calls of eight
  functions that cast with Verilator 5.054 running the same functions with a
  streaming concatenation or a copy of each element in place of the cast, and
  `bit_stream_casts_to_a_queue_match_the_references` four calls of two
  functions with Icarus Verilog 13.0 and Verilator 5.054. All agreed.
- On 2027-01-01,
  `casts_to_an_equivalent_unpacked_type_match_the_plain_assignment` compared
  four functions that cast an unpacked array or struct to a type equivalent
  to its own against Verilator 5.054 running the plain assignment. All four
  agreed. Both references reject the casts with explicit target types.
- On 2027-01-01,
  `with_ranges_match_verilators_stream_of_the_elements_they_name` compared
  12 streams containing a `with` range against Verilator 5.054 streaming
  the selected elements at run time. All 12 agreed.
- On 2027-01-01, `tagged_comparisons_match_the_packed_layout` checked five
  calls against both Icarus Verilog 13.0 and Verilator 5.054 and five
  more using `inside` against Verilator alone. Both references reject
  `tagged`, so they compared five-bit vectors with the tag above the
  four-bit payload (§7.3.2). All 15 comparisons agreed.
- On 2026-12-26,
  `methods_on_the_value_of_an_expression_match_verilator_at_runtime` made
  31 comparisons with zero mismatches against Verilator 5.054. Icarus
  Verilog 13.0 rejects the string method chain.
- On 2026-12-28,
  `functions_that_return_an_aggregate_match_verilator_at_runtime` made
  36 comparisons with zero mismatches against Verilator 5.054: a function
  that returns a string, a struct, a fixed-size array, a queue, a dynamic
  array or an associative array, read where a variable is initialized.
  Verilator 5.054 refuses the last three where a parameter is initialized,
  `can't determine constant for FUNCREF 'mkq'`, and a method called on the
  value of a function whose only `return` statements are in a `case`, which
  it takes for a function that returns an `int`. Icarus Verilog 13.0 aborts
  on a constant function that returns a string,
  `elab_expr.cc: failed assertion def`, and does not read unpacked structs
  or subroutine ports with unpacked dimensions, so it is not asked.
- A row that becomes done adds its test to the `Tests` of its block under
  the table in the same change and removes its `What is not done`.
- A construct a row lists as not done is written in backticks and has a
  probe in the test: a module text where it is written, which must report
  it as unsupported, at the construct.
- On 2026-12-18, Icarus Verilog 13.0 matched all 556 four-state expressions.
  On 2027-01-01, across 990 distinct known-value expressions, Icarus Verilog
  13.0 and Verilator 5.054 made 1,640 comparisons with zero mismatches.
  On 2026-12-19, the 18 calls
  of `array_element_assignments_match_both_references` made 36 more, the 14
  calls of `struct_member_assignments_match_both_references` 28 more, and
  the 18 calls of `foreach_loops_match_both_references` 36 more. The 16
  calls of `foreach_loops_of_several_dimensions_match_verilator` and the 12
  calls of `size_casts_in_constant_functions_match_verilator` made 28 more
  with Verilator alone. The 4 calls of `string_lengths_match_both_references`
  made 8 more with both references, and the 32 calls of
  `string_and_enum_methods_match_verilator` 32 more with Verilator alone. The
  17 calls of `clog2_of_a_real_matches_the_references` made 26 more: 9 with
  both references and 8 with Icarus Verilog alone.
  `known_expressions_match_both_references` asserts the two totals above
  against this record, so an added case fails the test until the record is
  made again. The command is in
  [`tools/oracle/README.md`](../tools/oracle/README.md).
- On 2026-12-18, the 88 cases of `reals_converted_to_wide_values_match_the_references`,
  a real converted to an integral value, made 123 comparisons with zero
  mismatches: 82 with Verilator 5.054 and 41 with Icarus Verilog 13.0, which
  refuses a size cast of a real and prints `x` where a two-state parameter
  takes `0`.
- On 2026-12-23, the 66 cases of `type_reference_comparisons_match_verilator`,
  a comparison of two type references, made 66 comparisons with zero
  mismatches, with Verilator 5.054 alone: Icarus Verilog 13.0 does not parse
  a type reference.
- On 2026-12-18, the 47 calls of
  `string_methods_that_write_their_string_match_verilator`, the methods of
  a string that write it in a constant function, made 47 comparisons with
  zero mismatches, with Verilator 5.054 alone: Icarus Verilog 13.0 reads
  none of those methods.
- On 2026-12-18, the 18 cases of
  `string_concatenations_match_both_references`, a concatenation with an
  operand of the string type in a parameter initializer, made 36
  comparisons with zero mismatches, 18 with each reference, and the 25
  calls of `string_concatenations_in_constant_functions_match_verilator`
  25 more with Verilator 5.054 alone.
- On 2026-12-18, the 29 cases of `string_relations_match_both_references`,
  comparisons of strings where the references agree, made 58 comparisons
  with zero mismatches, 29 with each reference. The suite also compares
  the 35 cases of `string_orders_match_verilator` and the 22 calls of
  `string_orders_in_constant_functions_match_verilator` with Verilator
  5.054 alone (57 comparisons). Icarus Verilog 13.0 compares the characters
  as vectors, which can give a different order for strings of different
  lengths.
- On 2026-12-18, the 5 cases of `bits_of_a_string_value_match_both_references`,
  `$bits` of a string value, made 10 comparisons with zero mismatches, 5
  with each reference, and the 10 cases of
  `bits_of_strings_in_constant_functions_match_verilator` 10 more with
  Verilator 5.054 alone: Icarus Verilog 13.0 prints 1 for `$bits` of a
  string local or argument of a constant function and 8 for an empty
  string. The 33 cases of `inside_of_strings_match_verilator`, the 10 of
  `inside_of_string_literals_match_verilator` and the 20 calls of
  `inside_of_strings_in_constant_functions_match_verilator` made 63 more,
  and the 33 calls of `cases_of_strings_match_verilator` 33 more, all with
  Verilator 5.054 alone: Icarus Verilog 13.0 reads no `inside` expression
  and aborts where a constant function runs a `case` with a string
  selector.
- On 2026-12-18, `an_index_of_a_string_matches_verilator` matched Verilator
  5.054 on 34 calls. It also checked both outputs for nine disagreements
  (four on byte signedness and five on unary index width), and the output
  of Icarus Verilog 13.0 for three plain indexes.
- On 2026-12-19, Verilator 5.054 matched iapyx on all 28 calls in
  `dynamic_arrays_and_queues_match_verilator_at_runtime`, including compound
  assignment and increment, a full bounded queue, and appends through
  members, fixed and variable-size arrays, strings and packed part selects.
  Verilator runs the functions at run time. Icarus Verilog 13.0 aborts on
  an assertion when running them, and neither reference reads a parameter
  of either type. The same day, `methods_that_write_an_array_match_verilator_at_runtime`
  matched Verilator 5.054 on 36 calls of the methods that write a dynamic
  array and a queue in a constant function: the pushes and `insert` with an
  out-of-range and a negative index, `delete` whole and by index, the pops
  of a value, a statement, a compound assignment and a condition, a full
  bounded queue, an element conversion, a string, a struct and the elements
  through members and fixed arrays. A pop of a four-state element from an
  empty queue is not compared, as Verilator reads 0. To reproduce the comparison from the repository
  root, run

  ```sh
  PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test typing_differential dynamic_arrays_and_queues_match_verilator_at_runtime -- --exact
  ```
- On 2026-12-19, `cases_inside_match_verilator` matched Verilator 5.054
  on 21 calls of a `case ... inside` in a constant function whose arms hold
  values, with the other 31 tests of `typing_differential` passing with the
  pinned pair. The rule tests `a_case_inside_compares_each_arm_as_inside_does`
  and `a_case_inside_reports_what_cannot_compare` in `tests/typing_sv.rs`
  check the ranges and the wildcards against the standard, which neither
  reference reads where a constant is needed.
- On 2026-12-19, `new_gives_a_dynamic_array_its_elements_as_both_references_do_at_runtime`
  matched Icarus Verilog 13.0 and Verilator 5.054 on 18 calls of `new` with
  a size, 36 comparisons with zero mismatches: the size by an argument and
  an expression, to 0, 1, 7 and 1000, `new` in the initializer of a local,
  a second `new` after a write and after a `delete`, `bit`, `byte` and
  `real` elements, and the copy from a dynamic array to a larger and a
  smaller array and from the array itself. Both references run the
  functions at run time. The same day,
  `the_size_of_new_is_read_in_a_wide_context_as_icarus_verilog_does_at_runtime`
  matched Icarus Verilog 13.0 on `new[4'd15 + 4'd1]`, sixteen elements, where
  Verilator 5.054 wraps the sum to none; the standard (§7.5.1) gives the size
  an integral value and does not wrap it, so this crate follows Icarus. The same
  day, `the_last_element_of_a_queue_and_the_other_forms_of_new_match_verilator_at_runtime`
  matched Verilator 5.054 on 29 calls with Verilator alone: `q[$]` read
  and written by an assignment, `+=` and `++`, with a select inside the
  element, through a member, an argument and a queue of queues, after
  growth, a pop and a `delete`, of a bounded queue and of a queue that
  holds no element, including the three calls whose right-hand side pops
  the queue the `$` of the left-hand side selects from; and `new` for
  `string` and struct elements, an array of dynamic arrays, and a copy
  from a fixed-size array and from a queue. Verilator does not compile
  `new` with a value that is not an array in parentheses, reads `0` for a
  four-state element and rejects `new` in a parameter and as an argument
  of a call. Icarus Verilog 13.0 aborts on an assertion where it runs a
  queue or evaluates in a parameter a function that uses `new`, where it
  elaborates a write through `$` and a `new` from a fixed-size array, and
  with `std::length_error` for a negative size. A value in parentheses that
  is not an array, the four-state defaults, a negative or unknown size and
  the diagnostics are checked against the standard in `tests/typing_sv.rs`.
  To reproduce the comparisons from the repository root, run

  ```sh
  PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test typing_differential new_gives_a_dynamic_array_its_elements_as_both_references_do_at_runtime -- --exact
  PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test typing_differential the_last_element_of_a_queue_and_the_other_forms_of_new_match_verilator_at_runtime -- --exact
  ```
- On 2026-12-20, `foreach_over_nested_associative_arrays_match_verilator_at_runtime`
  matched Verilator 5.054 on 33 calls of a `foreach` whose loop variable
  takes the keys of an associative array in a dimension after the first the
  loop variables of its array name, in a constant function: under a
  fixed-size array with the bounds [4:5], a queue, a dynamic array and an
  associative array, above a fixed-size and a packed dimension, at three
  levels, over a member of a struct, an element of an array, an argument
  and a type named by a typedef, with a string, an `int`, a `byte` and an
  enum index type, over arrays that hold no entry, and with `break`,
  `continue`, `return` and an assigned loop variable. Verilator runs the
  functions at run time and rejects the call in a parameter initializer;
  Icarus Verilog 13.0 reads no associative array. The negative keys of a
  row and an entry the body deletes, where Verilator reads otherwise, are
  checked against the standard in `tests/typing_sv.rs`. To reproduce the
  comparison from the repository root, run

  ```sh
  PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test typing_differential foreach_over_nested_associative_arrays_match_verilator_at_runtime -- --exact
  ```
- On 2026-12-21, `enum_name_ranges_match_both_references` matched Icarus
  Verilog 13.0 and Verilator 5.054 on the 16 cases of
  `tests/typing_differential.rs::enum_name_ranges_match_both_references`,
  names a range after an enum name declares, 32 comparisons with zero
  mismatches, 16 with each reference. To reproduce the comparison from the
  repository root, run

  ```sh
  PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test typing_differential enum_name_ranges_match_both_references -- --exact
  ```
- On 2026-12-21, `enums_written_in_declarations_match_both_references`
  matched Icarus Verilog 13.0 and Verilator 5.054 on the 30 cases of
  `tests/typing_differential.rs::enums_written_in_declarations_match_both_references`,
  the names of an enum a variable, an array, a `const` variable, a net, a
  parameter and a function's return type write as their type: 60 comparisons
  with zero mismatches, 30 with each reference. To reproduce the comparison
  from the repository root, run

  ```sh
  PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test typing_differential enums_written_in_declarations_match_both_references -- --exact
  ```

## Out of the table

Name resolution (scope tree, packages, hierarchical names), parameters
under override and `defparam`, generate constructs, and the elaborated
design are later parts of elaboration and have no rows here.
