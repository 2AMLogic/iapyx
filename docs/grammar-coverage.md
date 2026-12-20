# Grammar coverage

Which productions of Annex A the parser reads, section by section, and
how each status is known. The grammar is the one of IEEE 1800-2017, whose
Annex A extends the Annex A of IEEE 1364-2005: a row that Verilog-2005
already had is read for both languages, a row of IEEE 1800 only when the
text is read as SystemVerilog ([`syntax.md`](syntax.md)). The rows follow
the sections of Annex A and name their productions by the grammar's rule
names, which the standard's index lists.

## What a status means

| Status | Meaning |
|---|---|
| done | Every production of the row parses into a node of its own kind, and every test of the conformance suite that covers the row and that a reference parses is required to pass. |
| partial | The common forms of the row parse; the row names what does not. |
| not started | The construct is reported by name as not read yet, and the rest of the file is parsed around it. |

A status is a claim about parsing only. What a construct means, its type
and its value, is the work of elaboration and later stages, and a row
that is done here says nothing about them. The `Tests` column names tests
for the forms exercised in each implemented row. Other alternatives in
the same production need their own evidence.
[`tests/grammar_coverage.rs`](../iapyx-syntax/tests/grammar_coverage.rs)
fails when a named test does not exist, a status is not one of the three,
an alternative of a row with probes disagrees with its probe, or the
totals below disagree with the table.

## The table

| Section | Productions | Status | What is not read | Read by | Tests |
|---|---|---|---|---|---|
| A.1 | `compilation_unit`, `description`, `timeunits_declaration`, and the items of the compilation-unit scope (`package_item` outside any description) | done | | `description`, `sv_description` | `tests/systemverilog.rs::nettype_bind_let_and_the_compilation_unit`, `tests/systemverilog.rs::a_nettype_declaration_at_the_compilation_unit` |
| A.1.1 | `package_declaration`, `package_item`, `package_import_declaration`, `package_export_declaration` | done | | `package_decl`, `import_decl`, `export_decl` | `tests/systemverilog.rs::packages_interfaces_and_modports`, `tests/systemverilog.rs::a_package_export_names_a_wildcard_or_items` |
| A.1.2 | `interface_declaration`, `interface_item`, `modport_declaration` with its simple, task and clocking ports | done | | `description`, `modport_decl` | `tests/systemverilog.rs::packages_interfaces_and_modports`, `tests/systemverilog.rs::a_modport_port_names_a_clocking_block`, `tests/systemverilog.rs::ref_port_direction_in_module_headers_bodies_and_modports` |
| A.1.2 | `class_declaration`, `class_item`, `class_method`, `class_constructor_prototype`, `method_prototype`, `function_prototype`, `task_prototype`, and an `interface class` (§8, §8.24, §8.26), with the base of its `extends` clause and the interface classes of its `implements` clause named through `$unit ::` (§3.12.1, A.1.9 `package_scope`) | done | | `class_decl`, `class_item`, `method_decl`, `class_type_name` | `tests/systemverilog.rs::classes_and_their_members`, `tests/systemverilog.rs::methods_are_declared_outside_their_class_and_prototyped_inside_it`, `tests/systemverilog.rs::unit_scope_qualifies_a_base_class`, `tests/systemverilog.rs::a_constructor_may_be_declared_outside_its_class`, `tests/systemverilog.rs::a_class_field_may_be_a_virtual_interface`, `tests/systemverilog.rs::an_omitted_end_label_is_not_the_declared_name`, `tests/systemverilog.rs::parameter_kind_is_local_to_each_header_list`, `tests/systemverilog.rs::class_members_keep_visibility_after_other_members`, `tests/systemverilog.rs::class_recovery_counts_significant_tokens`, `tests/systemverilog.rs::classes_accept_explicit_lifetimes` |
| A.1.2, A.2.4 | `constraint_declaration`, `constraint_prototype`, the out-of-block `constraint class_scope :: name`, its class named through `$unit ::` as a package names it, `constraint_block`, `constraint_expression`, `constraint_set` (§18.5) | done | | `constraint_decl`, `constraint_block` | `tests/systemverilog.rs::randomization_and_constraints`, `tests/systemverilog.rs::unit_scope_qualifies_the_class_of_a_method_declared_outside_it` |
| A.1.3 | `module_declaration` with its lifetime, `package_import_declaration`, `module_parameter_port_list`, `list_of_port_declarations`, `ansi_port_declaration`, `interface_port_header` | done | | `description`, `sv_port_or_decl` | `tests/systemverilog.rs::a_module_header_in_systemverilog`, `tests/systemverilog.rs::inherited_ansi_ports_keep_their_declarators`, `tests/systemverilog.rs::parameter_kind_is_local_to_each_header_list` |
| A.1.3 | `module_declaration` without the forms IEEE 1800 adds, `list_of_port_declarations` with the several names of one direction | done | | `description`, `port_or_decl` | `tests/syntax.rs::a_module_header_its_ports_and_parameters_read_through_the_typed_view`, `tests/syntax.rs::ansi_port_declarations_of_verilog_2005_keep_the_names_after_the_first`, `tests/syntax.rs::verilog_2005_port_initializers_follow_the_declaration` |
| A.1.4 | `program_declaration`, read like a module and closed by `endprogram` (§24.3) | done | | `description` | `tests/systemverilog.rs::program_blocks_are_read_like_modules` |
| A.1.4 | `clocking_declaration`: a block, `default clocking`, `global clocking`; `default disable iff` (§16.15); `clocking_item`, `clocking_direction`, `clocking_skew` (§14) | done | | `clocking_decl`, `clocking_item`, `default_disable_decl` | `tests/systemverilog.rs::clocking_blocks_and_their_statements`, `tests/systemverilog.rs::an_omitted_end_label_is_not_the_declared_name`, `tests/systemverilog.rs::a_clocking_block_holds_assertion_item_declarations`, `tests/systemverilog.rs::a_default_clocking_reference_ends_at_its_semicolon`, `tests/systemverilog.rs::default_disable_and_assertion_are_sibling_module_items` |
| A.1.5 | `attribute_instance` in every position a description, an item, a statement or an operand takes one: an operand after a unary operator, a binary operator or the `?` of a conditional, and the argument list of a call. Before a bare operand, as in `{(* k *) b, c}`, it is a syntax error, which Icarus Verilog 13.0 makes and Verilator 5.054 does not | done | | `attributes` | `tests/syntax.rs::items_of_a_module_body_and_their_parts`, `tests/syntax.rs::an_attribute_instance_after_an_operator_is_read_and_dropped`, `tests/syntax.rs::a_call_takes_an_attribute_instance_before_its_argument_list`, `tests/syntax.rs::an_attribute_instance_before_an_operand_is_reported_and_the_operand_kept`, `tests/systemverilog.rs::attributes_follow_the_operators_of_ieee_1800_and_stand_before_the_arguments_of_a_call` |
| A.1.5 | `config_declaration` and its clauses: `design_statement`, `default_clause`, `inst_clause`, `cell_clause`, `liblist_clause`, and `use_clause`, which IEEE 1364-2005 ends after the cell and an optional `: config` and IEEE 1800-2017 gives `named_parameter_assignment { , ... }` before the `: config`, with or without a cell; the local parameter declarations before the design statement and the label of `endconfig`, of IEEE 1800 only | done | | `config_decl`, `config_use_clause`, `config_named_params` | `tests/syntax.rs::a_configuration_use_clause_takes_a_library_and_the_config_suffix`, `tests/syntax.rs::a_configuration_declares_local_parameters_overrides_parameters_and_ends_with_its_name`, `tests/syntax.rs::a_use_clause_of_ieee_1364_takes_no_parameter_list`, `tests/syntax.rs::an_entry_of_a_named_parameter_list_without_its_dot_is_reported` |
| A.2 | `parameter_declaration`, `localparam_declaration`, `param_assignment`, and a `type` parameter | done | | `param_decl`, `sv_param_type_assign` | `tests/systemverilog.rs::a_module_header_in_systemverilog`, `tests/systemverilog.rs::a_scoped_constant_is_a_value_in_a_parameter_default`, `tests/systemverilog.rs::parameter_kind_is_local_to_each_header_list` |
| A.2 | `port_declaration` in a body, `port_direction`, a port's net type, `var` or data type | done | | `sv_port_decl`, `port_data_type` | `tests/systemverilog.rs::a_module_header_in_systemverilog`, `tests/systemverilog.rs::ref_port_direction_in_module_headers_bodies_and_modports` |
| A.2 | `typedef_declaration`, and the forward declarations `typedef name ;`, `typedef enum name ;`, `typedef struct name ;`, `typedef union name ;`, `typedef class name ;`, `typedef interface class name ;` (§6.18, §8.27) | done | | `typedef_decl` | `tests/systemverilog.rs::structs_unions_enums_and_typedefs`, `tests/systemverilog.rs::typedef_declarations_distinguish_forward_declarations_from_definitions`, `tests/systemverilog.rs::classes_and_their_members` |
| A.2 | `genvar_declaration` with an initial value, `event_declaration` | done | | `simple_decl` | `tests/systemverilog.rs::generate_constructs_need_no_generate_keyword` |
| A.2.2.1 | `data_type`: the integer and real types, `string`, `chandle`, `event`, `signing`, `packed_dimension`, and a type named by an identifier with its `::` scope, `$unit ::` included before a declaration, a port, a parameter, a `typedef`, a member, a return type and a block item (§3.12.1, A.1.9 `package_scope`, A.2.1.1 `ps_type_identifier`) | done | | `sv_data_type`, `packed_dimensions`, `scope_name` | `tests/systemverilog.rs::declarations_and_their_types`, `tests/systemverilog.rs::event_is_a_data_type`, `tests/systemverilog.rs::unit_scope_qualifies_a_type` |
| A.2.2.1 | `unpacked_dimension`, `variable_dimension`: fixed, dynamic (`[]`), queue (`[$]`, `[$:n]`) and associative (`[*]`, an index type in brackets); their methods are calls | done | | `unpacked_dimensions` | `tests/systemverilog.rs::declarations_and_their_types` |
| A.2.2.1 | `enum` with its base type, its names, their values and ranges | done | | `enum_decl` | `tests/systemverilog.rs::structs_unions_enums_and_typedefs` |
| A.2.2.1 | `struct` and `union`, packed, signed and tagged, their members | done | | `struct_union`, `struct_member` | `tests/systemverilog.rs::structs_unions_enums_and_typedefs` |
| A.2.2.1 | `type ( expression )` as a data type and as a primary | done | | `type_expr` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::an_empty_named_argument_and_type_expr_as_an_item_type` |
| A.2.2.1 | `class_type` with parameterized scopes and positional or named type arguments, including other specialized classes, a `virtual` class as a type, `virtual_interface` with parameter values and a modport (§8.25, §25.9), and a class named through `$unit ::` (A.1.9 `package_scope`) | done | | `named_type`, `virtual_type`, `class_type_name` | `tests/systemverilog.rs::classes_and_their_members`, `tests/systemverilog.rs::a_class_field_may_be_a_virtual_interface`, `tests/systemverilog.rs::unit_scope_qualifies_a_base_class`, `tests/systemverilog.rs::type_arguments_and_parameterized_scopes`, `tests/systemverilog.rs::parameter_arguments_can_be_specialized_class_types` |
| A.2 | `net_declaration` with a data type, `data_declaration` with `const`, `var`, `static` or `automatic`, a `var` with no data type (`var_data_type`), `nettype_declaration` | done | | `net_decl`, `var_decl`, `sv_data_declaration`, `nettype_decl` | `tests/systemverilog.rs::declarations_and_their_types`, `tests/systemverilog.rs::var_may_stand_without_a_data_type` |
| A.2.2.3, A.2.2.4, A.2.2.5 | strengths, delays (`delay3`, `delay_control`) and ranges (`value_range`) | done | | `drive_strength`, `delay`, `mintypmax` | `tests/syntax.rs::items_of_a_module_body_and_their_parts` |
| A.2.3 | `function_declaration`: its lifetime, `function_data_type_or_implicit`, `void`, `tf_port_item`, `tf_port_list`, and a method declared outside its class whose class is named in the scope of `$unit`, `function int $unit::G::f()` (§8.24, §3.12.1, A.1.4, A.1.9 `class_scope`) | done | | `function_decl`, `sv_tf_port`, `tf_port`, `method_name` | `tests/systemverilog.rs::functions_and_tasks_with_the_new_port_forms`, `tests/systemverilog.rs::a_constructor_may_be_declared_outside_its_class`, `tests/systemverilog.rs::unit_scope_qualifies_the_class_of_a_method_declared_outside_it`, `tests/syntax.rs::task_and_function_ports_of_verilog_2005_take_a_type_keyword` |
| A.2.4 | `task_declaration`: its lifetime and its ports, and a task declared outside its class whose class is named in the scope of `$unit` (§8.24, A.1.4) | done | | `task_decl`, `sv_tf_port`, `tf_port`, `method_name` | `tests/systemverilog.rs::functions_and_tasks_with_the_new_port_forms`, `tests/systemverilog.rs::unit_scope_qualifies_the_class_of_a_method_declared_outside_it`, `tests/syntax.rs::task_and_function_ports_of_verilog_2005_take_a_type_keyword` |
| A.2.7 | `tf_input_declaration`, `tf_output_declaration`, `tf_inout_declaration` (IEEE 1364-2005, kept by IEEE 1800-2017): a direction, then `[ reg ] [ signed ] [ range ]` or a `task_port_type` (integer, real, realtime, time), then one name or several, each after the first continuing the direction and the type | done | | `tf_port`, `tf_items`, `sv_tf_port`, `sv_tf_items` | `tests/syntax.rs::task_and_function_ports_of_verilog_2005_take_a_type_keyword`, `tests/systemverilog.rs::task_and_function_ports_of_ieee_1800_keep_the_verilog_type_keywords` |
| A.2 | `block_item_declaration`: parameters, data declarations, typedefs, imports | done | | `sv_block_items` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800` |
| A.2 | `parameter_value_assignment`: ordered and named overrides, including specialized class types | done | | `param_value_assignment` | `tests/syntax.rs::items_of_a_module_body_and_their_parts`, `tests/systemverilog.rs::parameter_arguments_can_be_specialized_class_types` |
| A.2 | `let_declaration` (§11.12) and a use of what it declares | partial | A declaration parses, and a use parses as a call; nothing binds the two. The suite has one test. | `let_decl` | `tests/conformance.rs::every_systemverilog_test_of_the_covered_directories_parses` |
| A.2.3 | `import "DPI-C"` and `export "DPI-C"` with a C name, `context` and `pure` (§A.2.3 `dpi_import_export`, §35.5) | done | | `dpi_import_decl`, `dpi_export_decl` | `tests/systemverilog.rs::covergroups_and_the_direct_programming_interface` |
| A.2.5 | `expression_or_dist`, `dist_list`, `dist_item` with its `:=` and `:/` weights (§18.5.4) | done | | `dist_from` | `tests/systemverilog.rs::randomization_and_constraints`, `tests/systemverilog.rs::assertions_keep_their_distributions` |
| A.1.5 | `covergroup_declaration`, `coverpoint` with an optional typed label, labeled or unlabeled `cross`, `bins_or_options` in all six alternatives (a bin array with an empty or sized `[ ]`, a `{ range list }` with a `with ( expr )` filter, a `trans_list` of several `( trans_set )`, a set expression, `default`, `default sequence`, each with its trailing `iff ( expr )`), a `with` filter after the `intersect` range list of a cross bin, `coverage_option` (§19) | partial | No test of the suite covers the row. The `@@( ... )` event of IEEE 1800-2009 is not read. | `covergroup_decl`, `coverpoint_decl`, `cross_decl`, `bins_decl` | `tests/systemverilog.rs::covergroups_and_the_direct_programming_interface`, `tests/systemverilog.rs::a_labeled_coverage_cross_keeps_its_coverpoints`, `tests/systemverilog.rs::coverpoints_keep_the_type_separate_from_the_label`, `tests/systemverilog.rs::a_cross_bin_filter_follows_the_intersect_range_list`, `tests/systemverilog.rs::a_coverpoint_bin_reads_its_size_filter_guard_and_transition_list` |
| A.1.5 | `property_declaration`, `sequence_declaration`, `property_port_list` and `sequence_port_list` with attributes and optional `local` directions, `assertion_variable_declaration` (§16.7, §16.15) | done | | `property_decl`, `sequence_decl`, `assertion_ports` | `tests/systemverilog.rs::assertions_properties_and_sequences`, `tests/systemverilog.rs::an_omitted_end_label_is_not_the_declared_name`, `tests/systemverilog.rs::assertion_ports_keep_local_directions_and_declaration_boundaries`, `tests/systemverilog.rs::assertion_locals_read_the_whole_type`, `tests/systemverilog.rs::assertion_port_defaults_use_the_assertion_grammar`, `tests/systemverilog.rs::scoped_values_start_assertion_bodies` |
| A.2.10 | `property_spec`, `property_expr`, `sequence_expr`, `cycle_delay_range`, `sequence_match_item`: repetitions and `first_match` in sequences, a method called on the result of a call as a match item, `if` and `case` in properties, `strong` and `weak` over a sequence, and property operators (§16.9, §16.12) | done | | `property_spec`, `property_iff` | `tests/systemverilog.rs::assertions_properties_and_sequences`, `tests/systemverilog.rs::and_binds_tighter_than_or_in_a_sequence`, `tests/systemverilog.rs::not_is_an_operand_of_the_binary_property_operators`, `tests/systemverilog.rs::a_sequence_repetition_and_a_cycle_delay_are_read_by_the_view`, `tests/systemverilog.rs::deeply_nested_sequence_prefixes_are_reported_not_a_crash`, `tests/systemverilog.rs::property_prefixes_bind_as_operands_on_either_side`, `tests/systemverilog.rs::delayed_assertions_expose_the_operator_and_its_operands`, `tests/systemverilog.rs::sequence_match_items_include_calls_assignments_and_increments`, `tests/systemverilog.rs::property_cases_keep_property_operands`, `tests/systemverilog.rs::sequence_operands_exclude_property_operators`, `tests/systemverilog.rs::implication_antecedents_must_be_sequences`, `tests/systemverilog.rs::strength_operators_take_a_sequence_operand`, `tests/systemverilog.rs::strength_keywords_are_reserved_in_sequences`, `tests/systemverilog.rs::a_member_a_method_call_or_a_select_after_a_call` |
| A.1.5 | `checker_declaration`: `checker name [ ( ports ) ] ; { item } endchecker [: name]`, its port list of `checker_port_item`s, each with its attributes, the `input` or `output` of `checker_port_direction`, a `property_formal_type` (`data_type_or_implicit`, `sequence`, `property` or `untyped`) and a default that is a `property_actual_arg`, an event, a sequence or a property (§A.1.8, §A.2.10) | done | | `checker_decl` | `tests/systemverilog.rs::checkers_are_read_at_the_compilation_unit_and_in_a_module`, `tests/systemverilog.rs::checker_ports_keep_their_directions_types_and_defaults` |
| A.1.8 | `checker_or_generate_item` (§17). Declarations include `data_declaration`, `rand data_declaration`, `function_declaration`, `checker_declaration`, `assertion_item_declaration`, `covergroup_declaration`, `genvar_declaration`, `clocking_declaration`, `default clocking clocking_identifier ;`, `default disable iff expression_or_dist ;` and `;`. The body also takes `initial_construct`, `always_construct`, `final_construct`, `continuous_assign` and `assertion_item`, including `checker_instantiation`. Generate items are `loop_generate_construct`, `conditional_generate_construct`, `generate_region` and `elaboration_system_task`. | done | | `checker_item` | `tests/systemverilog.rs::checker_items_are_read_by_their_kinds`, `tests/systemverilog.rs::checker_processes_instances_assignments_and_empty_items_are_typed`, `tests/systemverilog.rs::checker_generate_constructs_keep_the_checker_item_grammar`, `tests/conformance.rs::every_checker_probe_a_reference_parses_is_parsed` |
| A.3 | `gate_instantiation`, `udp_instantiation`, with strengths and delays | done | | `gate_instantiation` | `tests/syntax.rs::primitives_configurations_and_delays` |
| A.4.1 | `module_instantiation`, `hierarchical_instance`, `list_of_port_connections` with `.*`, `.name` and `.name(expr)` | done | | `instantiation`, `port_connections` | `tests/syntax.rs::items_of_a_module_body_and_their_parts` |
| A.4.2 | `generate_region`, `conditional_generate_construct`, `case_generate_construct`, `loop_generate_construct`, `generate_block`, `genvar_initialization`, in a region or directly in a body | done | | `generate_region`, `generate_if`, `generate_case`, `generate_for` | `tests/systemverilog.rs::generate_constructs_need_no_generate_keyword`, `tests/systemverilog.rs::a_loop_generate_header_takes_one_assignment_in_each_clause`, `tests/systemverilog.rs::a_case_generate_construct_takes_case_not_casez_or_casex` |
| A.5 | `udp_declaration`, its `combinational_body` or `sequential_body`, its table and its entries | done | | `udp_decl`, `udp_table` | `tests/syntax.rs::a_primitive_with_a_list_of_port_names_and_separate_declarations_parses` |
| A.6 | `statement` with its label, `seq_block`, `par_block` closing with `join`, `join_any` or `join_none` | done | | `statement`, `seq_block`, `par_block` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800` |
| A.6 | `blocking_assignment`, `nonblocking_assign`, `operator_assignment`, `inc_or_dec_assignment`, the procedural continuous assignments, `continuous_assign` | done | | `assignment_or_enable`, `inc_dec_stmt`, `cont_assign` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800` |
| A.6 | `if_statement` with `unique`, `unique0` or `priority`, `case_statement` with `inside`, `case ... matches`, the guard `&&&` of a pattern | done | | `if_stmt`, `case_stmt`, `paren_predicate`, `guard_terms`, `opt_pattern_guard` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800`, `tests/systemverilog.rs::a_pattern_guard_keeps_the_match_with_its_guard` |
| A.8.4 | `pattern`: `tagged member [pattern]`, `.name`, `'{ ... }`, `*`, a constant expression, and `matches` | done | | `pattern`, `assign_pattern`, `tagged_pattern`, `opt_pattern_guard` | `tests/conformance.rs::every_systemverilog_test_of_the_covered_directories_parses`, `tests/systemverilog.rs::a_pattern_binds_a_name_or_a_wildcard_under_tagged_and_in_a_case_arm` |
| A.6 | `loop_statement`: `for` with a declaration in its header, `foreach`, `while`, `do ... while`, `repeat`, `forever` | done | | `for_stmt`, `foreach_stmt`, `do_while_stmt` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800` |
| A.6 | `jump_statement`: `return`, `break`, `continue` | done | | `return_stmt`, `keyword_statement` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800` |
| A.6 | `procedural_timing_control`: a delay or a time literal, `event_control` with `posedge`, `negedge`, `edge [01xz]` and `iff`, `wait`, `wait fork`, `disable`, `disable fork`, `event_trigger` with `->` and the nonblocking `->>` (§15.5.1) | done | | `delay_control`, `event_control`, `event_expr`, `wait_order_stmt`, `event_path` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800`, `tests/systemverilog.rs::wait_order_waits_for_its_events_in_order`, `tests/systemverilog.rs::a_null_action_ends_wait_order_before_the_else_of_the_enclosing_if`, `tests/systemverilog.rs::wait_order_events_may_select_instances`, `tests/systemverilog.rs::clocking_blocks_and_their_statements`, `tests/systemverilog.rs::nonblocking_event_triggers_include_their_optional_timing_control` |
| A.6 | The statement `clocking block_identifier ; ... endclocking`, the `cycle_delay` before a statement, and the `cycle_delay` after `<=` in a `clocking_drive` (§A.6.2, §14.13) | done | | `clocking_block_stmt`, `statement_cycle_delay`, `assignment_or_enable` | `tests/systemverilog.rs::clocking_blocks_and_their_statements`, `tests/systemverilog.rs::clocking_drives_keep_the_cycle_delay_and_right_hand_side` |
| A.6.15 | `concurrent_assertion_item`, `immediate_assertion` and its deferred `#0` and `final` forms, `action_block`, `expect_property_statement`, `cover_sequence_statement`, and `restrict property` (§16) | done | | `assertion`, `immediate_assertion`, `concurrent_assertion`, `action_block` | `tests/systemverilog.rs::assertions_properties_and_sequences`, `tests/systemverilog.rs::an_assertion_item_may_carry_a_label` |
| A.6 | `randcase_statement`, `randsequence_statement` and its productions with their weights, `rand join` and procedural items (§18.16, §18.17) | done | | `randcase_stmt`, `randsequence_stmt` | `tests/systemverilog.rs::randomization_and_constraints`, `tests/systemverilog.rs::a_randsequence_keeps_its_parentheses_and_the_braces_of_its_statements`, `tests/systemverilog.rs::a_randsequence_requires_a_first_production`, `tests/systemverilog.rs::a_bare_randsequence_block_leaves_the_next_production_intact` |
| A.6 | A `void` cast as a statement, a system task or function call as a statement | done | | `sv_statement`, `system_task_enable` | `tests/systemverilog.rs::processes_and_statements_of_ieee_1800` |
| A.7 | `specify_block`, `path_declaration`, the pulse-style declarations, `system_timing_check`, `specparam_declaration` | done | | `specify_block`, `path_decl`, `timing_check` | `tests/syntax.rs::primitives_configurations_and_delays`, `tests/systemverilog.rs::a_timing_check_event_takes_a_condition_after_triple_ampersand` |
| A.8.1 | `expression`: every unary, binary and conditional operator of the standard, including the logical implication `->` and equivalence `<->` of §11.4.7, `inside`, `matches`, `min:typ:max` | done | | `expr`, `cond_expr`, `expr_bp`, `keyword_binary` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::the_logical_implication_and_equivalence_operators` |
| A.8.1 | `primary`: literals, time literals, unbased literals, hierarchical names with selects, `pkg::name`, `$root`, calls with named and empty arguments, a `with` clause after a call, and what follows the argument list of a call: a member of its result `make().x`, a method called on it `u.f(1).g()` and a select of it `f()[3:0]`, each a node whose first child is the expression it applies to, chaining to the left | done | | `primary`, `path_from`, `call_args`, `call_suffixes`, `member_suffix` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::an_empty_named_argument_and_type_expr_as_an_item_type`, `tests/systemverilog.rs::a_member_a_method_call_or_a_select_after_a_call`, `tests/conformance.rs::every_probe_of_a_suffix_after_a_call_is_read_as_the_references_part` |
| A.8.1 | `inc_or_dec_expression`, prefix and postfix | done | | `operand` | `tests/systemverilog.rs::expressions_of_ieee_1800` |
| A.8.1 | `assignment_pattern_expression` with its keys: `default`, a type, a member's name, an index, a replication | done | | `assign_pattern` | `tests/systemverilog.rs::expressions_of_ieee_1800` |
| A.8.1 | `streaming_concatenation` with its slice size and its `with [ range ]` | done | | `stream_concat` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::a_bracket_with_clause_belongs_to_the_stream_expression` |
| A.8.1, A.8.3 | `concatenation [ [ range_expression ] ]` and `multiple_concatenation [ [ range_expression ] ]`: one select, a child of the node it follows; a second is a syntax error at its bracket. A braced lvalue, a braced list of port references and the inner list in a replication or repeated assignment pattern take no trailing select | done | | `concat`, `at_concat_select` | `tests/systemverilog.rs::a_concatenation_takes_one_select_and_an_lvalue_none` |
| A.8.1 | A cast, `casting_type '( expression )`, the constant cast `const' ( expression )` included (§6.24) | done | | `cast_from` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::a_const_cast_reads_as_a_cast` |
| A.8.1 | `new` for a dynamic array and for a class, `tagged` union expressions with a bare, a parenthesized or a pattern payload (§11.9), an assignment within parentheses | done | | `new_expr`, `tagged_expr` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::a_tagged_union_expression_takes_a_bare_payload` |
| A.8.1 | `this`, `super` and `local::` as the start of a name, with the class member access, the method call and `super.new` they exist for; `new` with a shallow copy `new handle` (§8.11, §8.15, §8.12) | done | | `path_from`, `new_expr` | `tests/systemverilog.rs::expressions_of_ieee_1800`, `tests/systemverilog.rs::classes_and_their_members` |
| A.8.1 | `randomize ( ) with ( names ) { constraints }` and `std::randomize`, `dist`, and the operators of properties and sequences: `iff`, `implies`, the overlapping and non-overlapping implications and the followed-by forms `#-#` and `#=#`, the `until` family, the prefix operators, `##`, `throughout`, `within`, `intersect`, `and`, `or` (§16.12, §18.7) | done | | `call_with_clause`, `dist_from`, `property_iff` | `tests/systemverilog.rs::randomization_and_constraints`, `tests/systemverilog.rs::assertions_properties_and_sequences`, `tests/systemverilog.rs::and_binds_tighter_than_or_in_a_sequence`, `tests/systemverilog.rs::not_is_an_operand_of_the_binary_property_operators`, `tests/systemverilog.rs::inline_randomization_constraints_accept_multiple_identifiers` |
| A.9 | Identifiers, escaped identifiers, system identifiers, comments, string literals, `time_literal`, `` `begin_keywords `` | done | | `lexer` | `tests/systemverilog.rs::the_tokens_ieee_1800_adds` |

## Totals

63 rows: 61 done, 2 partial, 0 not started.

No construct of the verification half is left unread. A covergroup, a
checker and the direct programming interface are read without a test of the
suite to show them; the checker has probes of its own that the references
read.

## How the table is kept true

- The conformance test (`tests/conformance.rs`) requires every test of the
  suite's directories for the rows above to parse when a reference parses
  it; the directories are its `SV_SCOPE`, and the files it leaves to a
  construct the parser does not read are its `SV_DEFERRED`, each checked to
  still need it. At the pinned revision the suite holds no chapter for
  checkers (§17), functional coverage (§19) or the direct programming
  interface (§35), so those rows rest on their own tests; the checker also
  on the probes of the conformance test, which both references read in
  their SystemVerilog modes, a probe a reference parses being required to
  parse. The record of a run is in the crate's README.
- A row that becomes done adds its test to the table in the same change;
  a row of the verification half that starts to be read moves out of the
  `not started` rows and gains a test.
- A row with probes names each of its alternatives in backticks, read or
  not, and the test parses a probe of every one
  ([below](#alternatives-with-a-probe)).

## Alternatives with a probe

A production often has alternatives, and a row with probes names each
one by its form, in backticks: those the row reads in its `Productions`
cell after the production's name, and those it does not read in its
`What is not read` cell. Nothing else in either cell takes backticks.
For every such row, `tests/grammar_coverage.rs` holds one probe per
alternative and parses it: the row may read an alternative only if its
probe parses without a diagnostic into the node the row is about, and
may list one as not read only if its probe does not. A form without a
probe, an alternative in neither cell and a claim its probe contradicts
each fail the test, whatever reader and test the row names.

The pilot is the A.2 `typedef_declaration` row: the alternatives of a
forward `typedef` (§6.18), by name or by a keyword before the name,
written with `name` standing for the type's identifier. Each probe is
the declaration in a module's body, and a read one must parse into a
single `TYPEDEF_DECL` that is a forward declaration of `t` and covers
the whole probe.

The A.1.8 `checker_or_generate_item` row uses a checker body for each
probe. Each alternative must parse into a single `CHECKER_ITEM` that
covers the whole probe.

A row gains probes with an entry in the test's
`PROBED_ROWS`: the section and the production that find the row, what
the probe of a read alternative must parse into, and each alternative as
the table writes it and as the text of its probe.

## Out of the table

The lexical conventions of clause 5 are the lexer's and are not rows of
Annex A; they are covered by the tokens of `SyntaxKind` and by
`tests/systemverilog.rs`. The compiler directives of clause 22 are the
preprocessor's (`iapyx-preproc`); the parser keeps them as trivia, except
`` `begin_keywords ``, which changes the keywords and so belongs to the
lexer.
