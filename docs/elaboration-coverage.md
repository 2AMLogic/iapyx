# Elaboration coverage

Which sections of the language elaboration reads, section by section, and
how each status is known. The sections follow the clauses of IEEE
1364-2005 and IEEE 1800 that define them; a section Verilog-2005 already
had is read for both languages, and one of IEEE 1800 only when the text is
read as SystemVerilog. The representation the constructs elaborate into
is in [elaborated-design.md](elaborated-design.md).

The pinned suite's elaboration tests have per-tool results in
[elaboration-conformance.md](elaboration-conformance.md), with each iapyx
gap matched to the construct in the coverage table below.

## What a status means

| Status | Meaning |
|---|---|
| done | Every construct of the section elaborates into the design, and a probe of the section elaborates without a diagnostic. |
| partial | The common forms of the section elaborate; the row names what does not, and a probe of it is reported. |
| not started | The section's constructs are reported where they stand, under the section, and the rest of the design is elaborated around them. |

A status is a claim about elaboration only: what a construct is once it is
in the design. Parsing is [grammar-coverage.md](grammar-coverage.md),
and what the kernel does with a design is not graded here. A design with
an unread construct is not complete (`Design::is_complete`) and is not
run.

## The table

| Section | Clauses | Status | What is not elaborated | Tests |
|---|---|---|---|---|
| Integer, real, string and time literals | IEEE 1364-2005 §2.5, §2.6; IEEE 1800 §5.7, §5.8, §5.9 | done | | `tests/elaboration_coverage.rs::literals`, `tests/elaboration.rs::integer_literals_take_the_size_the_base_and_the_digits_give`, `tests/elaboration.rs::real_string_and_time_literals_take_their_values`, `tests/elaboration.rs::literal_values_and_sizing_survive_a_diagnostic_round_trip` |
| Operators, concatenation, replication, and bit- and part-selects | IEEE 1364-2005 §5.1, §5.2; IEEE 1800 clause 11 | done | | `tests/elaboration_coverage.rs::expressions`, `tests/elaboration.rs::every_statement_of_verilog_2005_lowers_to_a_tree` |
| Expression width, signedness and constant evaluation | IEEE 1364-2005 §5.4; IEEE 1800 clause 11 | partial | Parameters, generate conditions and declaration bounds use the constant evaluator, and a constant function call runs with the parameters of the instance. Most constant system functions, indexed part selects in constant expressions, and general process expression typing remain open. | `tests/elaboration_coverage.rs::typing`, `tests/elaboration.rs::generated_instances_use_their_evaluated_parameters_and_parent_scope`, `tests/elaboration.rs::a_constant_function_runs_with_the_parameters_of_each_instance`, `tests/elaboration.rs::a_constant_function_runs_from_a_defparam_inside_a_block_and_on_an_array`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| System tasks and functions | IEEE 1364-2005 clause 17; IEEE 1800 clause 20, clause 21 | partial | Module scopes and hierarchical references as arguments, for example `$dumpvars(0, top)`, are reported under `names`. | `tests/elaboration_coverage.rs::system_calls`, `tests/elaboration.rs::scope_arguments_to_system_tasks_are_reported_as_unread_names` |
| Net types, strengths and delays | IEEE 1364-2005 clause 3, §7.10; IEEE 1800 clause 6 | partial | `vectored` and `scalared` net modifiers. | `tests/elaboration_coverage.rs::nets`, `tests/elaboration.rs::vectored_and_scalared_net_modifiers_are_reported`, `tests/elaboration.rs::the_data_types_of_ieee_1800_are_read_and_the_rest_is_reported` |
| Variable declarations and initialization | IEEE 1364-2005 clause 3; IEEE 1800 §6.3 | done | | `tests/elaboration_coverage.rs::variables`, `tests/elaboration.rs::the_data_types_of_ieee_1800_are_read_and_the_rest_is_reported`, `tests/elaboration.rs::declaration_initialization_is_distinct_from_an_initial_block` |
| Packed and unpacked array dimensions | IEEE 1364-2005 clause 3; IEEE 1800 §6.7 | done | | `tests/elaboration_coverage.rs::arrays`, `tests/elaboration.rs::every_statement_of_verilog_2005_lowers_to_a_tree`, `tests/elaboration.rs::literal_bounds_keep_their_value_and_dimension_order` |
| Dynamic arrays, queues and associative arrays | IEEE 1800 §6.7 | not started | `[]`, `[$]` and `[*]`. | `tests/elaboration_coverage.rs::dynamic_arrays` |
| Structures, unions, enumerations, typedefs, and the `const`, `rand` and lifetime qualifiers | IEEE 1800 clause 6 | not started | `struct`, `union`, `enum`, `typedef`, a type named by an identifier, `const`, `rand`, `randc`, `static`, `automatic`, `chandle`. | `tests/elaboration_coverage.rs::aggregate_types`, `tests/elaboration.rs::the_data_types_of_ieee_1800_are_read_and_the_rest_is_reported` |
| Implicit nets and `default_nettype` | IEEE 1364-2005 clause 3; IEEE 1800 §6.10 | done | | `tests/elaboration_coverage.rs::implicit_nets`, `tests/elaboration.rs::implicit_nets_are_declared_where_a_connection_or_an_assignment_needs_one`, `tests/elaboration.rs::timescale_and_default_nettype_apply_from_where_they_stand` |
| Modules, instances and the top-level modules | IEEE 1364-2005 §12.1; IEEE 1800 clause 23 | done | | `tests/elaboration_coverage.rs::hierarchy`, `tests/elaboration.rs::the_top_modules_are_the_modules_nothing_instantiates`, `tests/elaboration.rs::an_instance_tree_that_loops_a_module_that_is_missing_or_a_design_without_modules_is_reported` |
| Instance arrays of modules and gates | IEEE 1364-2005 clause 7, §12.1; IEEE 1800 clause 23, clause 28 | partial | One instance is recorded per element. Connecting array ports and gate terminals, and multidimensional instance arrays, are reported as gaps. | `tests/elaboration_coverage.rs::instance_arrays`, `tests/elaboration.rs::gates_check_their_terminals_and_keep_their_delay_and_strength`, `tests/elaboration.rs::generated_instances_use_their_evaluated_parameters_and_parent_scope`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| Port declarations and connections | IEEE 1364-2005 §12.3; IEEE 1800 clause 23 | partial | A concatenated port expression `{a, b}` in a header, a bit or part select in a non-ANSI header port, an explicit non-ANSI alias `.EXT(int)`, the default of an input port, and binding a `ref` port to a selected element of an unpacked array. A whole variable of equivalent type binds by reference. | `tests/elaboration_coverage.rs::ports`, `tests/elaboration.rs::ports_of_a_header_of_names_agree_with_their_declarations`, `tests/elaboration.rs::connections_bind_by_order_by_name_and_implicitly`, `tests/elaboration.rs::a_connection_the_definition_cannot_take_is_reported`, `tests/elaboration.rs::empty_connections_and_multiplication_keep_their_port_slots`, `tests/elaboration.rs::port_kind_uses_direction_and_explicit_kind`, `tests/elaboration.rs::ref_ports_bind_by_order_and_name`, `tests/elaboration.rs::ref_ports_reject_nets_and_non_equivalent_variables`, `tests/elaboration.rs::ref_ports_compare_the_elaborated_types_of_each_instance`, `tests/elaboration.rs::ref_ports_bind_equivalent_event_arrays`, `tests/elaboration.rs::ref_ports_leave_unread_dimensions_unbound`, `tests/elaboration.rs::ref_ports_report_missing_and_selected_actuals` |
| Parameters, localparams, overrides and defparam | IEEE 1364-2005 §12.2; IEEE 1800 §6.7, §6.20, §23.10 | partial | Value, type, unpacked array and `string` parameters, localparams, instance overrides and defparam are evaluated per instance. A parameter of a named or an aggregate type, a keyed, a default or a replicated element of an assignment pattern, an assignment pattern for a packed parameter, local parameters in procedural blocks, and defparam dependencies that would need another elaboration pass remain open. | `tests/elaboration_coverage.rs::parameters`, `tests/elaboration.rs::generated_instances_use_their_evaluated_parameters_and_parent_scope`, `tests/elaboration.rs::type_array_and_string_parameters_are_read_into_the_design`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| Generate constructs and genvars | IEEE 1364-2005 §12.4; IEEE 1800 clause 27 | partial | Generate regions, conditional, case and loop blocks, and genvar indices elaborate into scopes. Real case selectors, multiple genvars in one loop header, and referencing declarations from outside an unnamed block remain open. | `tests/elaboration_coverage.rs::generate`, `tests/elaboration.rs::generated_instances_use_their_evaluated_parameters_and_parent_scope`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| Hierarchical names and references | IEEE 1364-2005 §12.5; IEEE 1800 clause 23 | partial | A reference to a module scope, a hierarchical reference in an expression or a `disable`. The design records the paths of instances and objects. | `tests/elaboration_coverage.rs::names`, `tests/elaboration.rs::scope_arguments_to_system_tasks_are_reported_as_unread_names`, `tests/elaboration.rs::a_design_holds_its_instances_their_objects_and_their_processes` |
| Continuous assignments and net declaration assignments | IEEE 1364-2005 §6.1; IEEE 1800 clause 10 | done | | `tests/elaboration_coverage.rs::continuous_assign`, `tests/elaboration.rs::a_design_holds_its_instances_their_objects_and_their_processes` |
| Blocking and nonblocking assignments, procedural continuous assignments | IEEE 1364-2005 §6.2, §6.3; IEEE 1800 clause 10 | done | | `tests/elaboration_coverage.rs::procedural_assign`, `tests/elaboration.rs::every_statement_of_verilog_2005_lowers_to_a_tree` |
| Operator assignment and increment and decrement | IEEE 1800 clause 10, §11.4.1 | not started | `+=` and the other compound assignments, `++` and `--`. | `tests/elaboration_coverage.rs::sv_assignments`, `tests/elaboration.rs::every_construct_elaboration_does_not_read_is_reported_under_its_section` |
| `initial`, `always`, `always_comb`, `always_ff`, `always_latch` and `final` | IEEE 1364-2005 clause 9; IEEE 1800 §9.2 | done | | `tests/elaboration_coverage.rs::processes`, `tests/elaboration.rs::a_consumer_reads_every_process_through_the_design_alone` |
| The statements of Verilog-2005: `if`, `case`, loops, timing controls, `wait`, `disable`, event triggers, blocks | IEEE 1364-2005 clause 9, clause 11; IEEE 1800 clause 12, clause 15 | done | | `tests/elaboration_coverage.rs::statements`, `tests/elaboration.rs::every_statement_of_verilog_2005_lowers_to_a_tree`, `tests/elaboration.rs::event_operands_repeat_counts_and_nested_selects_remain_distinct` |
| Declarations in named blocks and loop headers | IEEE 1364-2005 §9.8.1; IEEE 1800 §9.8.1 | not started | A block item declaration; a declaration in a `for` header. | `tests/elaboration_coverage.rs::local_declarations` |
| `do`, `foreach`, `break`, `continue`, `return`, `wait_order`, cycle delays, immediate assertions, `randcase`, `randsequence`, clocking block statements | IEEE 1800 clause 12, clause 14, clause 15, clause 16, clause 18 | not started | Every statement of IEEE 1800, with `unique`, `unique0`, `priority`, `iff`, `edge`, `->>` and `disable fork`. | `tests/elaboration_coverage.rs::sv_statements`, `tests/elaboration.rs::every_construct_elaboration_does_not_read_is_reported_under_its_section` |
| Tasks and functions | IEEE 1364-2005 clause 10; IEEE 1800 clause 13 | partial | A function is read where a constant expression calls it. A function no constant expression calls, a task, and a call of either outside a constant expression are reported. | `tests/elaboration_coverage.rs::tasks_functions`, `tests/elaboration.rs::a_constant_function_runs_with_the_parameters_of_each_instance`, `tests/elaboration.rs::a_constant_function_runs_from_a_defparam_inside_a_block_and_on_an_array`, `tests/elaboration.rs::a_function_is_read_where_a_constant_expression_calls_it`, `tests/elaboration.rs::an_invalid_constant_function_call_is_reported_where_it_stands` |
| Gate and switch instantiation | IEEE 1364-2005 clause 7; IEEE 1800 clause 28 | done | | `tests/elaboration_coverage.rs::gates`, `tests/elaboration.rs::gates_check_their_terminals_and_keep_their_delay_and_strength` |
| User-defined primitives | IEEE 1364-2005 clause 8; IEEE 1800 clause 29 | not started | `primitive` with its table, and an instance of one. | `tests/elaboration_coverage.rs::udps` |
| Specify blocks, specparams, paths and timing checks | IEEE 1800 clause 30, clause 31 | not started | `specify`, a specparam declaration outside a specify block, a path and a system timing check. | `tests/elaboration_coverage.rs::specify`, `tests/elaboration.rs::a_specparam_declaration_is_reported_where_it_stands` |
| `timescale`, `timeunit` and `timeprecision` | IEEE 1364-2005 clause 19; IEEE 1800 §3.14.2 | done | | `tests/elaboration_coverage.rs::time_scales`, `tests/elaboration.rs::timescale_and_default_nettype_apply_from_where_they_stand`, `tests/elaboration.rs::timeunit_and_timeprecision_override_the_directive`, `tests/elaboration.rs::combined_time_declarations_and_resetall_restore_the_right_defaults` |
| Packages and imports | IEEE 1800 clause 26 | not started | `package`, `import` and `export`. | `tests/elaboration_coverage.rs::packages` |
| Interfaces and modports | IEEE 1800 clause 25 | partial | An interface definition and its instance scopes are retained. Full interface semantics, modports and interface ports are reported. | `tests/elaboration_coverage.rs::interfaces` |
| Program blocks | IEEE 1800 clause 24 | partial | A program definition and its instance scopes are retained. Program scheduling is reported as a gap. | `tests/elaboration_coverage.rs::programs` |
| Classes | IEEE 1800 clause 8 | not started | `class` and an interface class. | `tests/elaboration_coverage.rs::classes` |
| Checkers | IEEE 1800 clause 17 | not started | `checker`. | `tests/elaboration_coverage.rs::checkers` |
| Assertions, properties and sequences | IEEE 1800 clause 16 | not started | An immediate or a concurrent assertion, `property`, `sequence` and `default disable iff`. | `tests/elaboration_coverage.rs::assertions` |
| Clocking blocks | IEEE 1800 clause 14 | not started | `clocking`, `default clocking` and `global clocking`. | `tests/elaboration_coverage.rs::clocking` |
| Covergroups | IEEE 1800 clause 19 | not started | `covergroup`. | `tests/elaboration_coverage.rs::coverage` |
| Constraint blocks and randomization | IEEE 1800 clause 18 | not started | A constraint block and `dist`. | `tests/elaboration_coverage.rs::constraints` |
| Configurations | IEEE 1364-2005 Annex A.1.5; IEEE 1800 Annex A.1.5 | not started | `config`. | `tests/elaboration_coverage.rs::config` |
| Bind directives | IEEE 1800 clause 23 | not started | `bind`. | `tests/elaboration_coverage.rs::bind` |
| Direct programming interface declarations | IEEE 1800 clause 35 | not started | `import "DPI-C"` and `export "DPI-C"`. | `tests/elaboration_coverage.rs::dpi` |
| Casts, `inside`, `matches`, patterns, streaming concatenation, `new`, tagged unions, postfix and `dist` | IEEE 1800 clause 11, clause 16 | not started | Every expression of IEEE 1800, and `let`. | `tests/elaboration_coverage.rs::sv_expressions`, `tests/elaboration.rs::every_construct_elaboration_does_not_read_is_reported_under_its_section` |
| Text macros left unexpanded | IEEE 1364-2005 §19.3.1 | not started | A text macro in text that was not preprocessed; a macro left unexpanded is an error, not a gap of the elaborator. | `tests/elaboration_coverage.rs::macros`, `tests/elaboration.rs::a_text_macro_left_unexpanded_and_an_attribute_are_read` |
| Attribute instances | IEEE 1364-2005 §5.1; IEEE 1800 §5.12 | partial | An attribute is read and none is honoured or kept; none has a simulation semantic in the standard. Read and dropped: before a description, an item, a statement or a declaration; after a unary operator, a binary operator or the `?` of a conditional; before the arguments of a call, `f (* k *) (b)`, and before an argument, `f((* k *) b)`. Before a bare operand, as in `{(* k *) b, c}`, it is a syntax error, and the operand stays. | `tests/elaboration_coverage.rs::attributes`, `tests/elaboration_coverage.rs::an_attribute_instance_is_read_after_an_operator_and_rejected_before_an_operand`, `tests/elaboration.rs::a_text_macro_left_unexpanded_and_an_attribute_are_read`, `tests/elaboration.rs::an_attribute_instance_after_an_operator_is_dropped_and_its_operand_kept`, `tests/elaboration.rs::an_attribute_instance_after_an_operator_is_dropped_in_a_constant_expression`, `tests/elaboration.rs::an_attribute_instance_before_the_arguments_of_a_call_is_dropped`, `tests/elaboration.rs::an_attribute_instance_before_an_operand_is_a_syntax_error_that_keeps_the_operand`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters`, `tests/elaboration_differential.rs::a_syntax_error_icarus_verilog_makes_and_verilator_does_not_is_made_here_too` |

## Totals

43 rows: 12 done, 12 partial, 19 not started.

## How the table is kept true

- [`tests/elaboration_coverage.rs`](../iapyx/tests/elaboration_coverage.rs)
  reads this table next to the sections the code reports: every row is a
  section with the label and the clauses the code gives it, a status is
  one of the three, the cell of what is not elaborated is empty for a
  done row and no other, every row names a test that exists, and the
  totals agree with the rows.
- A test named for a section elaborates a probe of it. A done row's probe
  yields a complete design without diagnostics. A probe of a gap yields an
  incomplete design and a diagnostic under the expected section.
- A row that becomes done adds its probe to the test and empties its cell
  in the same change; a row that starts to be read moves out of the not
  started rows with what is still left in its cell.
- The rules the rows stand on, with what the references do where they
  disagree, are in
  [elaborated-design.md](elaborated-design.md#the-rules-elaboration-follows).

## Where the references disagree

The differential test checks agreement between both pinned references and
iapyx. Where the references disagree, the test compares the program with
the reference that reads the construct, Icarus Verilog or Verilator, and
the disagreement is recorded here. Elaboration follows the standard and,
where the standard leaves room, Icarus Verilog 13.0.

| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A `ref logic` port connected to a scalar variable, a net, or a two-bit variable | reports reference ports unsupported for all three | accepts the scalar variable and the net, rejects the two-bit variable | binds the scalar variable and rejects the other two | IEEE 1800 §23.3.3 requires a variable of equivalent type |
| A `defparam` overrides a parameter the instantiation also overrides | accepts; the defparam wins | rejects: `Duplicate parameter connection` | accepts; the defparam wins | IEEE 1364-2005 §12.2.1 defines a defparam as setting a parameter and names no error for a parameter the instance also sets |
| A `defparam` written in one module names an instance below another | accepts and applies it | accepts and does not apply it | accepts and applies it | IEEE 1364-2005 §12.2.1: a defparam names its parameter through the hierarchy |
| A `defparam` names an instance inside a loop generate block | accepts and applies it | rejects: `Unsupported: defparam with arrayed instance` | accepts and applies it | IEEE 1364-2005 §12.4.1 and §4.9: the block of an iteration is named, and a hierarchical name may name it |
| An `x` or `z` digit in a case generate arm | accepts; the arm matches by case equality | rejects: `Use of x/? constant in generate case statement` | accepts; the arm matches by case equality | IEEE 1364-2005 §12.4.3: the arms compare with the case equality |
| An implicit generate name collides with a declaration, e.g. `genblk1` | adds leading zeroes, e.g. `genblk01` | rejects: `Variable has same name as generate block` | adds leading zeroes | IEEE 1800 §27.6 specifies adding a zero to the front of the number until the name is unique |
| An unsized based literal wider than 32 bits, `'h1_0000_0000` | evaluates to 4294967296 | evaluates to 0 | evaluates to 4294967296 | IEEE 1800 §5.7.1 sets 32 bits as a minimum |
| A 9-bit parameter overridden with `8'd255 + 8'd1` by an instance or a defparam | keeps the carry, 256 | evaluates to 0 | keeps the carry, 256 | IEEE 1800 §6.20.2 and §11.8 describe typed parameters and expression sizing |
| A generate condition with a one and an unknown bit, `2'b1x` | takes it as false | not measured | takes it as true | IEEE 1364-2005 §5.1.1: a vector with a one bit is true |
| More positional overrides than parameters | accepts; the extra value is ignored | not measured | reports `too many parameter overrides` | IEEE 1364-2005 §12.2.2 gives one value to each parameter by position; an extra one names none |
| A `defparam` names no instance | accepts; the defparam is ignored | not measured | reports `no instance named` | IEEE 1364-2005 §12.2.1: the defparam names a parameter of an instance |
| A parameter declared `bit [3:0]` given `4'bz1x1` | takes it as 5 | keeps the unknown bits, prints `X` | takes it as 5 | IEEE 1800 §6.11.2: a two-state type has no x or z |
| A `byte` cast of `8'b10xz0101` | turns x and z into zero and prints −123 | not measured | prints −123 | IEEE 1800 §6.11.2 and §6.24.1 specify the two-state cast conversion |
| A parameter of an inline packed `enum` type given `8'hff` | converts to the two-bit type, 3 | not measured at 5.054; the unpinned local 5.050 rejects it (`ENUMVALUE`) | reports `a parameter of an inline struct, union or enum type` at the declaration | IEEE 1800 §6.19.3: a value assigned to an enum variable must be of the enum type or an enum member |
| A loop generate step names a localparam the loop body also declares | the step reads the enclosing declaration | the step reads the body's declaration and the loop stops early | the step reads the enclosing declaration | IEEE 1800 §27.4: the loop header is evaluated outside the block it makes |
| A `defparam` names an element of an instance array by a constant index, `u[N].V` | accepts; only that element is set | rejects: `Unsupported: defparam with arrayed instance` | accepts; only that element is set | IEEE 1364-2005 §12.2.1 and §4.9: the index is a constant expression |
| An attribute instance before a bare operand: `{(* k *) b, c}`, `{2{(* k *) b}}` or `r = (* k *) b` | rejects: `syntax error` | accepts | reports a syntax error at the instance and keeps the operand | IEEE 1364-2005 and IEEE 1800, Annex A.8: `expression` admits an `attribute_instance` after a unary operator and after a binary operator (A.8.3), `conditional_expression` after its `?`, and nothing else in an expression does; the operands of a `concatenation` (A.8.1) are expressions |
| An attribute instance before an argument of a call, `f((* k *) b)` | rejects under both `-g2005` and `-g2012` | accepts | reads it and drops it in both modes | iapyx extension: an ordered argument is an `expression` (IEEE 1800 A.8.2, A.8.3), which takes an instance only after an operator; kept as read-and-dropped, as before this row |
| A user task called as a statement with an instance before its arguments, `initial t (* k *) (1);` | rejects under both `-g2005` and `-g2012` | accepts | SystemVerilog: reads it and drops it; Verilog-2005: rejects | IEEE 1800 A.6.9 and A.8.2: `subroutine_call_statement` → `subroutine_call` → `tf_call` takes `{ attribute_instance }` before its arguments; IEEE 1364-2005 A.6.9 has none |
| An unpacked array parameter, and a `string` parameter printed with `%0d` | does not read array parameters: `sorry: unpacked array parameters are not supported yet.`; prints `100` for `"d"` | elaborates the array and prints the string's text | elaborates the array and prints the string's text | IEEE 1800 §6.20.2, §6.7 and §6.16. Icarus Verilog names the construct as one it does not support yet, so Verilator is the reference for it until it does |
| An element of an array parameter read with an index out of range, `p[7]` of `[3:0]` | does not read array parameters | reads `p[3]`, taking the index modulo the size | reads unknown | Verilator's read of an index it does not check; elaboration gives the element its default value, as it does for a select out of range (IEEE 1364-2005 §5.2.1) |
| A cast to `string`, `string'(65)` | rejects: `sorry: This cast operation is not yet supported.` | `A` | `A` | IEEE 1800 §6.24.1: the value is converted to the type cast to (§6.16) |
| An integer given to a `string` parameter, `localparam string s = 8'h41;` | rejects: `cannot be implicitly cast to the target type` | takes its bytes, `A` | takes its bytes | IEEE 1800 §6.16: an integral value assigned to a string is read as its characters, and a string holds no zero byte, leading, embedded or trailing |
| `$bits` of a type parameter that names a real type | rejects: `Invalid data type for $bits()` | 64 | reports an error | IEEE 1800 §20.6.2 restricts the argument to the bit-stream types of §6.24.3, which exclude the real types |
| A defparam that names a type parameter | rejects: `It is not allowed to override type parameters using a defparam statement` | rejects: `Parameter type pin value isn't a type` | reports an error | A defparam gives a value; a type parameter's value is a data type (IEEE 1800 §6.20.3) |
| An expression given to a type parameter, `#(.T(8'd1))` | rejects: `Type parameter T value 8'd1 is not a type` | rejects: `Parameter type pin value isn't a type` | reports an error | IEEE 1800 §6.20.3: the value of a type parameter is a data type |
| A constant function that reads a parameter declared after it | rejects: `Unable to bind wire/reg/memory `BIAS'`: `double' is being used as a constant function, so may only reference local variables`, and `Check for declaration after use` | elaborates it; the body reads the value the instance gives the parameter | elaborates it; the body reads the value the instance gives the parameter | IEEE 1364-2005 §12.2.2 gives a parameter its value by a constant expression and names no order among the parameters of a module; §10.3.5 names none for the parameters a constant function reads, so elaboration reads them as it reads any parameter, and Verilator 5.054 is the reference for it |
| A constant expression calls a function declared inside a named generate block | elaborates the isolated case and reads the returned value | rejects the call with `Constant function may not be declared under generate` | reports the call at its source location | IEEE 1800 §13.4.3 requires a constant function to be declared outside a generate block |
