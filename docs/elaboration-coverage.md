# Elaboration coverage

Which constructs of elaboration the `iapyx` crate reads, section by section
of IEEE 1364-2005 and IEEE 1800, and how each status is known. Elaboration
turns the syntax tree into the instance tree: one scope per module instance,
per element of an instance array, per gate and per generate block, with every
parameter and localparam evaluated in its scope ([`architecture.md`](architecture.md)).
The conformance suite's elaboration tests, run through iapyx and both pinned
references, are recorded per test and per tool in
[`elaboration-conformance.md`](elaboration-conformance.md); a test iapyx does
not elaborate names there the row of the table that says why.

## What a status means

| Status | Meaning |
|---|---|
| done | Every construct of the row elaborates, and the differential test prints the same scopes and the same parameter values as both pinned references for the programs of the row. |
| partial | The common forms of the row elaborate; the row names what does not. |
| not started | The construct is reported by name with its source location, and the rest of the design elaborates around it. |

A status is a claim about elaboration only. What a net, a process or a port
means at run time is the work of later stages. The `Tests` column names the
tests for each row; `tests/elaboration_coverage.rs` in the `iapyx` crate fails
when a status is not one of the three, the totals below disagree with the
table, or a named test does not exist.

## The table

| Section | Constructs | Status | What is not elaborated | Tests |
|---|---|---|---|---|
| 1364-2005 §12.1, §12.1.3; 1800 §23 | Module definitions; a top-level module: the one named, else every module no other module instantiates; a recursive instantiation reported after 200 levels | done | Nothing of the row. | `tests/elaboration.rs::every_module_nobody_instantiates_is_a_root_and_a_named_top_is_the_only_one`, `tests/elaboration.rs::a_recursive_instantiation_and_an_endless_loop_are_reported_not_followed`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.1.2; 1800 §23.4, §25.2 | `module_instantiation` and `hierarchical_instance`: modules, interfaces and programs as definitions, user-defined primitives and gates as leaves, an array of instances as one scope per element, `u[2]`, in either bound order | done | Port connections, `bind`, checker instantiation and a library binding through `config` (1800 clause 25), a multidimensional instance array (reported, not elaborated) | `tests/elaboration.rs::instance_arrays_and_loop_iterations_are_scopes_named_with_their_index`, `tests/elaboration.rs::a_multidimensional_instance_array_is_reported_not_truncated`, `tests/elaboration.rs::a_design_read_as_verilog_2005_elaborates_the_same_hierarchy`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.2.2; 1800 §6.20.2, §6.20.4, §23.10 | Value parameters and localparams: the header's `#( ... )` and the body's declarations, including comma-separated continuation entries, defaults, overrides by position and by name, a value converted to the declared range or integer or real type, a localparam that may not be overridden, a body parameter that is a localparam when the header lists parameters (1800 §6.20.4), a name declared twice reported, a parameter with no value reported at the instance, a cycle reported once | done | A type parameter (1800 §6.20.3), an unpacked array parameter, a multidimensional packed parameter (reported at the declaration), a parameter of a named (typedef or scoped) type and a parameter of an inline packed `struct`, `union` or `enum` type (each reported at the declaration), a string parameter, `localparam` in a function or a block (1800 §6.20.6, §9.6) | `tests/elaboration.rs::a_parameter_takes_its_default_its_override_or_a_defparam`, `tests/elaboration.rs::a_parameter_is_evaluated_with_the_width_and_sign_of_its_declaration`, `tests/elaboration.rs::declared_signing_two_state_types_and_unsized_literals_set_parameter_values`, `tests/elaboration.rs::a_parameter_of_a_body_is_a_localparam_when_the_header_lists_parameters`, `tests/elaboration.rs::an_empty_named_override_keeps_the_default`, `tests/elaboration.rs::header_parameter_continuations_inherit_type_and_localparam_status`, `tests/elaboration.rs::multidimensional_packed_parameters_report_their_source_location`, `tests/elaboration.rs::a_named_type_a_wide_signed_negative_and_an_unknown_bit_index_are_not_misread`, `tests/elaboration.rs::a_parameter_of_an_inline_packed_type_is_reported_not_read_as_inferred`, `tests/elaboration.rs::an_escaped_simple_identifier_names_the_same_module_and_parameter`, `tests/elaboration.rs::a_name_declared_twice_is_reported_and_not_elaborated_twice`, `tests/elaboration.rs::every_bad_elaboration_is_reported_with_its_file_line_and_column`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.2.1; 1800 §6.20.3 | `defparam`: a target found from the scope the statement stands in, escaped identifiers preserved in the target, a constant index in it evaluated there, upward through the enclosing scopes and then down; a value evaluated in the defparam's own scope; several defparams on one parameter, the last in source order winning; a localparam refused; a target that does not exist reported | partial | A defparam that depends on a parameter another defparam overrides keeps its first-pass value; a defparam inside a generate block whose block the defparams remove is reported, not applied | `tests/elaboration.rs::a_defparam_finds_its_target_through_the_hierarchy`, `tests/elaboration.rs::a_defparam_in_a_discarded_generate_branch_does_not_reach_its_replacement`, `tests/elaboration.rs::a_constant_index_in_a_defparam_target_is_evaluated_where_it_is_written`, `tests/elaboration.rs::escaped_identifiers_and_indices_remain_distinct_in_paths_and_defparams`, `tests/elaboration.rs::every_bad_elaboration_is_reported_with_its_file_line_and_column`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.4.2; 1800 §27.3 | `if` generate: a constant condition, an ambiguous or false condition taking the `else` branch, a construct nested directly in a branch as the same statement | done | Nothing of the row. | `tests/elaboration.rs::a_loop_standing_alone_in_a_conditional_branch_takes_the_implicit_block`, `tests/elaboration.rs::an_unknown_condition_takes_the_else_branch_and_an_unknown_arm_matches_by_case_equality`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.4.1; 1800 §27.4 | Loop generate: a genvar declared in the initialization or before, the condition and the assignment, compound assignment, increment or decrement step evaluated in the iteration's scope, each iteration a scope `blk[3]` carrying its index, a loop with no iteration, a loop that does not end reported after 100 000 iterations | done | Several genvars in one loop header. | `tests/elaboration.rs::instance_arrays_and_loop_iterations_are_scopes_named_with_their_index`, `tests/elaboration.rs::a_recursive_instantiation_and_an_endless_loop_are_reported_not_followed`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.4.3; 1800 §27.3 | Case generate: integral arms compared with case equality, string arms compared with a string selector, the `default` arm, an `x` or `z` digit in an integral arm | partial | Real selectors and comparisons between value types are reported at their source location. | `tests/elaboration.rs::generate_blocks_are_named_as_the_references_name_them`, `tests/elaboration.rs::generate_case_matches_strings_and_nested_probes_see_the_loop_index`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §12.4; 1800 §27.5, §27.6 | Generate blocks and their names: `begin : name`, `genblk<n>` for an unnamed block, numbered per scope in source order with the named constructs counted and restarted inside each block and padded with leading zeroes when the name is already declared; a generate region shares its enclosing scope; duplicate block names are reported across sibling constructs; a parameter declared in a block seen from below it only | done | An unnamed block's declarations seen from the scope that encloses it (a name-resolution rule). | `tests/elaboration.rs::generate_blocks_are_named_as_the_references_name_them`, `tests/elaboration.rs::a_parameter_declared_in_a_generate_block_is_seen_only_below_it`, `tests/elaboration.rs::duplicate_generate_declarations_are_reported_once_per_conflicting_construct`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §4.8, §5.1, §5.4, §5.5; 1800 §11.8 | Constant expressions: literals, the arithmetic, bitwise, logical, reduction, shift, comparison, power, conditional, concatenation and replication operators with the width and signedness of the standard's tables, `x` and `z` propagation, real arithmetic and conversions, a select of a parameter, `min:typ:max`, integral type casts, including `signed'( ... )` and `unsigned'( ... )`, wide unsigned `$clog2`, `$bits` of a parameter | partial | Calls of constant functions (1364-2005 §12.2.3; 1800 §13.4.1), the constant system functions other than `$clog2` and `$bits` (`$size`, `$high`, `$left` and the rest, 1800 clause 20), a size cast `N'( ... )`, an indexed part select `+:` and `-:`, `inside`, `let` names, assignment patterns, streaming concatenation, tagged unions, a time literal, a string in an operator | `tests/elaboration.rs::a_parameter_is_evaluated_with_the_width_and_sign_of_its_declaration`, `tests/elaboration.rs::an_unknown_bit_propagates_through_a_constant_expression`, `tests/elaboration.rs::integral_casts_use_context_and_clog2_uses_the_full_unsigned_vector`, `tests/elaboration.rs::every_bad_elaboration_is_reported_with_its_file_line_and_column`, `tests/elaboration_differential.rs::the_references_and_iapyx_elaborate_the_same_hierarchy_and_the_same_parameters` |
| 1364-2005 §4.9; 1800 §23.6 | Hierarchical names: a path with escaped identifiers and indices looked up in the tree, `top.blk[1].u`, the first segment of a `defparam` target searched upward through the enclosing scopes | partial | A hierarchical name inside a constant expression (`parameter Q = u0.P`), `$root`, a scoped name `pkg::name` (1800 §26.3), upward references from a port | `tests/elaboration.rs::instance_arrays_and_loop_iterations_are_scopes_named_with_their_index`, `tests/elaboration.rs::a_defparam_finds_its_target_through_the_hierarchy` |
| 1364-2005 §13; 1800 clause 25 | `config`, `library`, `liblist`, `use lib.cell` | not started | The whole clause: a configuration is reported at its source location and not read, and a module is found by its name alone. | |
| 1364-2005 clause 14; 1800 clause 31 | `specify` blocks and `specparam` | not started | `specparam` is not evaluated; a specparam declaration outside a specify block and a specify block are each reported at their source location. | |
| 1800 clause 25, clause 17, clause 14 | `bind`, checker instantiation, clocking blocks | not started | Each is a later stage's; a `bind` directive, a clocking block and a checker item in a generate block are reported at their source locations. | |

## Totals

13 rows: 6 done, 4 partial, 3 not started.

## Where the references disagree

The differential test checks agreement between both pinned references and
iapyx. The cases where the references disagree are compared with Icarus
Verilog in the test and recorded here. Elaboration follows the standard and, where the
standard leaves room, Icarus Verilog 13.0.

| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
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

## How the table is kept true

- A row that becomes done names a test of the differential file in the same
  change, and that test prints the same lines as both references for a
  program that uses the row.
- A construct a row lists as not elaborated has a diagnostic with its source
  location, and `every_bad_elaboration_is_reported_with_its_file_line_and_column`
  asserts one of them. `defparam_rhs_errors_survive_the_second_pass` also
  asserts the diagnostic location for a specify block, and
  `bind_clocking_and_config_report_where_they_stand` for a `bind` directive, a
  clocking block and a configuration;
  `a_specparam_declaration_is_reported_where_it_stands` for a specparam
  declaration.
