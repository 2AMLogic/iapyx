# Name resolution coverage

Which rules of name resolution `iapyx::names` implements, by the section
of IEEE 1800-2017 that states it, and how each status is known. The module
is the first stage of elaboration: it reads the syntax tree of
`iapyx-syntax` and says what each name refers to
([`architecture.md`](architecture.md)).

## What a status means

| Status | Meaning |
|---|---|
| done | Every rule of the row is implemented, and a test in `iapyx/tests/name_resolution.rs` shows each. |
| partial | The common rules of the row are implemented; the row names what is not. |
| not started | The construct is met and reported by name with its file, line and column, or needs a stage that does not exist yet; the row names what is missing. |

A status is a claim about names only. What a name's type is and what a
constant evaluates to is the work of the type system and of elaboration,
and a row that is done here says nothing about them. The `Tests` column
names the tests for the rules of each row, as `file::function`.
[`iapyx/tests/name_resolution_coverage.rs`](../iapyx/tests/name_resolution_coverage.rs)
fails when a status is not one of the three, a named test does not exist,
a `Read by` cell names no function of the module, a row that is done names
no test or says something is not resolved, a row that is not done says
nothing, or the totals below disagree with the table.

## The table

| Section | Rules | Status | What is not resolved | Read by | Tests |
|---|---|---|---|---|---|
| §23.8 | A simple name is searched a scope at a time: what the scope declares, then its wildcard imports, then the enclosing scope; an explicit import is a symbol of its scope; a name declared twice in a scope is reported | done | | `lookup`, `declare` | `tests/name_resolution.rs::a_name_is_found_in_its_own_scope_before_an_enclosing_one`, `tests/name_resolution.rs::a_name_no_scope_declares_is_reported_with_its_position`, `tests/name_resolution.rs::a_declaration_is_found_whatever_the_file_it_is_declared_in`, `tests/name_resolution.rs::an_escaped_identifier_is_the_identifier_it_escapes`, `tests/name_resolution.rs::a_name_declared_twice_in_a_scope_is_reported`, `tests/name_resolution.rs::a_local_declaration_hides_a_wildcard_import`, `tests/name_resolution.rs::an_import_of_an_inner_scope_hides_a_declaration_of_an_outer_scope`, `tests/name_resolution.rs::an_explicit_import_hides_a_wildcard_import`, `tests/name_resolution.rs::the_same_explicit_import_twice_is_one`, `tests/name_resolution.rs::an_explicit_import_and_a_declaration_of_the_same_name_are_reported` |
| §3.12.1, §23.9 | A compilation-unit declaration retains its source file. An explicit `$unit::name` starts in the unit scope even when a local declaration shadows it. | done |  | `declare_unit`, `lookup` | `tests/name_resolution.rs::a_name_is_found_in_each_enclosing_scope_up_to_the_unit`, `tests/name_resolution.rs::an_import_of_an_inner_scope_hides_a_declaration_of_an_outer_scope`, `tests/name_resolution.rs::unit_qualification_bypasses_a_shadowing_declaration`, `tests/name_resolution.rs::unit_declarations_keep_their_source_file_and_range` |
| §23.8 | A name is visible in its whole scope, before and after its declaration | partial | A name used before the declaration of a net or a variable in the same scope is not reported. Icarus Verilog 13.0 reports it, `Net z is not defined in this context`, for a net declared after its use. | `lookup` | |
| §26.3–§26.6 | Explicit imports bind the original declaration. Distinct declarations with the same imported name conflict. A named export can import a wildcard candidate. Wildcard exports expose actual imports, and an explicit import stays private until exported. See the pinned simulator results below. | partial | The resolver collects declarations before binding uses. It does not diagnose a later declaration conflicting with a wildcard import that an earlier use made visible (§26.3). | `resolve_imports`, `resolve_exports`, `exported` | `tests/name_resolution.rs::an_explicit_import_brings_one_name_into_its_scope_only`, `tests/name_resolution.rs::a_wildcard_import_brings_the_exported_names_in`, `tests/name_resolution.rs::a_name_two_wildcard_imports_export_is_ambiguous`, `tests/name_resolution.rs::the_same_name_through_two_wildcard_imports_is_not_ambiguous`, `tests/name_resolution.rs::an_explicit_import_of_a_name_the_package_does_not_export_is_reported`, `tests/name_resolution.rs::a_qualified_name_is_read_in_the_package`, `tests/name_resolution.rs::a_qualified_name_the_package_does_not_export_is_reported`, `tests/name_resolution.rs::a_name_that_is_not_a_package_is_reported`, `tests/name_resolution.rs::a_package_exports_what_it_declares_and_what_it_exports`, `tests/name_resolution.rs::explicit_imports_retain_the_original_declaration`, `tests/name_resolution.rs::distinct_explicit_imports_collide`, `tests/name_resolution.rs::an_explicit_import_is_private_until_exported`, `tests/name_resolution.rs::a_named_export_imports_its_candidate_and_retains_its_origin` |
| §23.8 | Upward name referencing: the first name of a hierarchical name is searched where it is written, in the scopes that enclose the instance's declaration, then in each enclosing instance; a simple name does not leave its element | done |  | `upward`, `head` | `tests/name_resolution.rs::the_first_name_is_searched_upward_through_the_enclosing_instances`, `tests/name_resolution.rs::a_module_finds_itself_and_its_siblings_under_root`, `tests/name_resolution.rs::a_name_no_enclosing_instance_declares_is_reported_once`, `tests/name_resolution.rs::a_name_of_an_enclosing_module_is_not_reachable_by_its_simple_name`, `tests/name_resolution.rs::a_definition_name_only_reaches_an_enclosing_or_top_instance` |
| §23.8 | Upward name referencing through the generate scopes that enclose the instance's declaration | partial | An element instantiated in more than one place is searched through its first instance only; a name that resolves in one instance and not in another is not reported. | `upward` | `tests/name_resolution.rs::the_first_name_is_searched_upward_through_the_enclosing_instances` |
| §23.6 | `$root` names the top of the instance tree; every element nothing instantiates is a top-level instance under it | done |  | `resolve_path`, `build_instances`, `children_of_root` | `tests/name_resolution.rs::the_first_name_is_searched_upward_through_the_enclosing_instances`, `tests/name_resolution.rs::a_module_finds_itself_and_its_siblings_under_root`, `tests/name_resolution.rs::every_element_nothing_instantiates_is_a_top_level_instance` |
| §23.6, §23.7 | Downward name referencing: each name after the first is searched in the scope the previous name denotes, in a module instance, a generate block or a named block, and nowhere else; `defparam` | done |  | `step_member`, `step_scope`, `indexed` | `tests/name_resolution.rs::a_hierarchical_name_reads_downward_through_an_instance`, `tests/name_resolution.rs::a_downward_name_is_searched_in_the_scope_it_reaches_only`, `tests/name_resolution.rs::an_instance_array_is_indexed_and_a_scalar_instance_is_not`, `tests/name_resolution.rs::a_defparam_names_a_parameter_through_the_hierarchy`, `tests/name_resolution.rs::select_expressions_resolve_in_the_referencing_scope` |
| §27.4, §27.5 | A loop generate label requires an index on descent. Conditional alternatives may share a label, including directly nested conditional branches. Their declarations and local references have distinct scopes. | partial | A reference from outside alternatives with the same label reports that choosing the active branch requires generate elaboration. | `declare_generate`, `declare_generate_item`, `loop_scope` | `tests/name_resolution.rs::a_loop_generate_block_is_named_with_its_index`, `tests/name_resolution.rs::a_generate_block_without_iterations_cannot_be_indexed`, `tests/name_resolution.rs::a_name_inside_a_generate_block_is_reached_through_the_block`, `tests/name_resolution.rs::an_item_of_a_generate_construct_without_a_block_belongs_to_the_enclosing_scope`, `tests/name_resolution.rs::the_genvar_of_a_loop_header_belongs_to_the_loop`, `tests/name_resolution.rs::conditional_alternatives_can_share_a_label`, `tests/name_resolution.rs::descending_through_a_loop_generate_requires_its_index`, `tests/name_resolution.rs::shared_labels_resolve_inside_each_conditional_branch` |
| Clause 27 | An index of a loop generate block or of an instance array out of range, and the expansion of a loop into its iterations | not started | Both need the values of the loop's bounds and of the index, which constant evaluation gives; neither exists yet. | | |
| §3.13, §23.3 | An instantiation names an element; an element that contains itself is reported | done |  | `resolve_targets`, `check_recursion`, `instantiate` | `tests/name_resolution.rs::an_unknown_module_type_is_reported`, `tests/name_resolution.rs::a_recursive_instantiation_is_reported`, `tests/name_resolution.rs::every_element_nothing_instantiates_is_a_top_level_instance`, `tests/name_resolution.rs::a_module_definition_and_its_instance_may_share_a_name`, `tests/name_resolution.rs::a_unit_value_and_a_module_definition_can_share_a_name` |
| §9.3 | Named blocks are scopes and names; the label of a statement is a name; the header of a `for` and a `foreach` declare their variables for the body | done | | `statement_node` | `tests/name_resolution.rs::a_named_block_is_a_scope_and_a_name`, `tests/name_resolution.rs::a_label_of_a_statement_is_a_name_a_disable_uses`, `tests/name_resolution.rs::a_for_loop_header_declares_its_variables_for_its_body` |
| §13 | A task or a function is a scope: its ports and its locals are not visible outside it | done | | `declare_subprogram` | `tests/name_resolution.rs::a_function_declares_its_ports_and_its_locals` |
| §23.2.2.3, §25.3, §25.5 | An interface port declares its interface and its modport, in a header (`bus.slave b`) or in a body (`bus.slave p;`); a member behind a modport is declared in the modport, a subprogram imported in it, a parameter reachable; an unknown modport and an unknown interface are reported | done |  | `declare_port`, `resolve_types`, `step_member` | `tests/name_resolution.rs::an_interface_port_declares_its_interface_and_its_modport`, `tests/name_resolution.rs::a_member_behind_a_modport_is_declared_in_the_modport`, `tests/name_resolution.rs::a_subprogram_behind_a_modport_is_imported_in_the_modport`, `tests/name_resolution.rs::a_parameter_of_an_interface_is_reachable_through_a_modport`, `tests/name_resolution.rs::a_member_of_an_interface_port_without_a_modport_is_declared_in_the_interface`, `tests/name_resolution.rs::an_unknown_modport_is_reported`, `tests/name_resolution.rs::an_unknown_interface_type_is_reported`, `tests/name_resolution.rs::an_interface_port_declared_in_a_body_names_its_interface`, `tests/name_resolution.rs::a_modport_of_an_interface_is_a_name_of_its_scope`, `tests/name_resolution.rs::a_bad_modport_allows_resolution_to_continue`, `tests/name_resolution.rs::ansi_data_ports_inherit_the_direction_and_type`, `tests/name_resolution.rs::continuation_ports_inherit_the_interface_and_modport` |
| §25.8, Clause 27 | An interface instance declared in a module is an instance, an array of them too, and one declared in a generate block is reached through the block and through a module instance's interface port. Whether the expression connected to a port has the port's interface is a check of the type system, not of names | done | | `declare_var`, `resolve_types`, `step_member` | `tests/name_resolution.rs::an_interface_instance_declared_in_a_module_is_an_instance`, `tests/name_resolution.rs::a_type_that_is_not_an_interface_declares_a_variable`, `tests/name_resolution.rs::an_interface_instantiated_in_a_generate_block_is_reached_through_the_block` |
| §25.8 | A generic `interface` port, whose interface is known only through its connection | not started | The connection of a port is not followed; each use reports that the port's interface is known only through its connection. | | `tests/name_resolution.rs::a_generic_interface_port_is_known_through_its_connection_only` |
| §6.19, §7 | A member of a value is read through the type its declaration names: a struct or union member, an enum name as `c.RED` or `color_t::RED`; a member a value does not have is reported; a built-in method call names nothing | partial | The type of an expression is not computed: a member of a value whose type comes from an expression, a parameter's value or a function's return type is not resolved. | `member_of_value`, `step_scope` | `tests/name_resolution.rs::a_member_of_a_value_is_read_through_the_type_its_declaration_names`, `tests/name_resolution.rs::a_member_a_value_does_not_have_is_reported`, `tests/name_resolution.rs::a_call_of_a_builtin_method_is_not_a_name` |
| §8 | A member of a class variable is read in its class and its base classes; `this` and `super`; the base class of an `extends` clause | partial | A method is found only after its declaration in the class body; a parameterized class, a method declared outside its class (`function C::m`), an interface class and a virtual interface's modport members are not resolved. | `class_member`, `class_context`, `resolve_base` | `tests/name_resolution.rs::a_member_of_a_class_variable_is_read_in_its_class`, `tests/name_resolution.rs::a_member_a_class_does_not_have_is_reported_through_its_base_classes`, `tests/name_resolution.rs::this_and_super_are_read_in_the_class_a_name_is_written_in` |
| Clause 23, Clause 31, §19, §17 | A `bind` directive, a configuration, a covergroup and a checker | not started | Each is reported by name at its declaration; the names inside are not resolved. | | `tests/name_resolution.rs::bind_config_covergroup_and_checker_report_what_is_not_resolved_yet`, `tests/name_resolution.rs::a_configuration_is_not_resolved_yet` |
| IEEE 1364-2005 | A file read as Verilog-2005 resolves with the keywords of that language | done | | `resolve` | `tests/name_resolution.rs::verilog_2005_is_read_with_its_own_keywords` |

## Totals

20 rows: 11 done, 6 partial, 3 not started.

## Package probes against the pinned simulators

Each probe uses a module named `top`. Icarus Verilog ran with
`-g2012 -tnull -s top` and Verilator with `--lint-only --top-module top`.
In the last four probes, package `p` declares parameter `V` and `top` reads
`q::V`. The expected bindings follow §§26.3 and 26.6 of
[IEEE 1800-2017](https://fpga.mit.edu/6205/_static/F23/documentation/1800-2017.pdf).

| Probe | IEEE 1800-2017 | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `top` imports distinct parameters `a::N` and `b::N` | Reject | Reject | Accept |
| `q` imports `p::V` | Reject | Reject | Accept |
| `q` imports and exports `p::V` | Accept | Reject | Accept |
| `q` imports and exports `p::*` and uses `V` in a local parameter | Accept | Reject | Accept |
| `q` imports and exports `p::*` and never uses `V` | Reject | Reject | Accept |

## How the table is kept true

- A rule that becomes done adds its test to the table in the same change;
  a rule that starts to be resolved moves out of the `not started` rows.
- The package probes use both versions in `tools/oracle/pins.toml`.
  Other simulator observations in this table identify the version probed.
- A differential test of name resolution against the references does not
  run in CI yet; the rules rest on the standard and on the probes.
