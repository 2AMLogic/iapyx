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
and a row that is done here says nothing about them. The `Tests` of a
row's block under the table names the tests for its rules, as
`file::function`, a test a line.
[`iapyx/tests/name_resolution_coverage.rs`](../iapyx/tests/name_resolution_coverage.rs)
fails when a status is not one of the three, a named test does not exist,
a `Read by` line names no function of the module, a row that is done names
no test or says something is not resolved, a row that is not done says
nothing, or the totals below disagree with the table.

## The table

The table is the index. What a row says beyond it is in its block under the
table, under a heading that names the row: `Rules`, `What is not resolved`,
`Read by` and `Tests`, a statement or a name a line.

| Section | Status |
|---|---|
| §23.8 | done |
| §3.12.1, §23.9 | done |
| §6.5, §13.7, §23.8.1, §23.3.2 | done |
| §3.12.1 | done |
| §6.6.7 | partial |
| §6.10 | partial |
| §6.18, §8.27 | done |
| §23.7, §6.20.5 | not started |
| §26.3–§26.6 | done |
| §3.13, §23.7.1, §8.23 | done |
| §26.7, §9.7, §15.3, §15.4 | done |
| §23.8 | done |
| §23.8 | done |
| §23.6 | done |
| §23.6, §23.7 | done |
| §27.4–§27.6 | partial |
| §23.3.2, §23.10 | partial |
| §23.6, §27.4 | partial |
| §3.13, §23.3 | partial |
| §23.4, §24.3, §25.3 | partial |
| §9.3 | done |
| §12.6 | partial |
| §13 | done |
| §23.2.2.3, §25.3, §25.5, §25.7 | partial |
| §25.8, Clause 27 | done |
| §25.3.3, §25.5.3 | done |
| §25.3, §23.3.2.1, §23.3.3.5 | partial |
| §25.9, §25.5 | partial |
| §6.19, §6.20, §7 | partial |
| §8, §6.21, §8.7, §8.10, §8.12, §8.18, §8.21, §8.25, §8.25.1 | partial |
| §17.2, §17.3 | partial |
| §23.11 | partial |
| §33.2, §33.2.1, §33.3.1, §33.4.1, §33.4.2, §33.4.3 | partial |
| A.1.2, A.2.3, A.2.4, A.2.10, A.2.11, A.4.2, A.5.1, A.6.11 | partial |
| §19.3–§19.10 | partial |
| §15.5.3, §16.9.11, §16.13.5 | partial |
| §11.12, §16.8, §16.12 | partial |
| IEEE 1364-2005 | partial |

### §23.8

**Rules**

- A simple name is searched a scope at a time: what the scope declares, then its wildcard imports, then the enclosing scope;
- an explicit import is a symbol of its scope;
- a name declared twice in a scope is reported
- An escaped simple identifier such as `\leaf ` names `leaf` (§5.6.1). For other escaped identifiers the resolver keeps the backslash in symbol keys and diagnostics, as elaboration does.

**Read by**

- `lookup`
- `declare`

**Tests**

- `tests/name_resolution.rs::a_name_is_found_in_its_own_scope_before_an_enclosing_one`
- `tests/name_resolution.rs::a_name_no_scope_declares_is_reported_with_its_position`
- `tests/name_resolution.rs::a_declaration_is_found_whatever_the_file_it_is_declared_in`
- `tests/name_resolution.rs::only_escaped_simple_identifiers_lose_the_backslash_in_symbol_keys`
- `tests/name_resolution.rs::a_name_declared_twice_in_a_scope_is_reported`
- `tests/name_resolution.rs::a_local_declaration_hides_a_wildcard_import`
- `tests/name_resolution.rs::an_import_of_an_inner_scope_hides_a_declaration_of_an_outer_scope`
- `tests/name_resolution.rs::an_explicit_import_hides_a_wildcard_import`
- `tests/name_resolution.rs::the_same_explicit_import_twice_is_one`
- `tests/name_resolution.rs::an_explicit_import_and_a_declaration_of_the_same_name_are_reported`

### §3.12.1, §23.9

**Rules**

- A compilation-unit declaration retains its source file.
- An explicit `$unit::name` starts in the unit scope even when a local declaration shadows it.
- `$unit ::` is also the scope of a type, `$unit::T x;`, and of the base of an `extends` clause, `class D extends $unit::G`, each read in the compilation unit as a package's name is read in the package (§3.12.1, §8.13, A.1.9, A.2.1.1).
- A type parameter may be declared in the unit, `parameter type T = C;`, and the names after `::` are read in the class its default names, as they are after a type parameter of a package (A.1.1, A.1.2, §6.20.1).

**Read by**

- `declare_unit`
- `lookup`

**Tests**

- `tests/name_resolution.rs::a_name_is_found_in_each_enclosing_scope_up_to_the_unit`
- `tests/name_resolution.rs::an_import_of_an_inner_scope_hides_a_declaration_of_an_outer_scope`
- `tests/name_resolution.rs::unit_qualification_bypasses_a_shadowing_declaration`
- `tests/name_resolution.rs::unit_declarations_keep_their_source_file_and_range`
- `tests/name_resolution.rs::a_type_and_a_base_class_are_named_through_the_unit`
- `tests/name_resolution.rs::a_type_parameter_of_the_compilation_unit_qualifies_a_path`

### §6.5, §13.7, §23.8.1, §23.3.2

**Rules**

- A net or a variable, a port included, is declared before it is used, in the scope of the use or in one that encloses it.
- A declaration that follows the use is not visible to it: the name binds to the next declaration an enclosing scope or an import makes visible, and when none does, the use is reported at its file, line and column with where the declaration is.
- The name of a non-ANSI port and the expression of an explicit port bind to the declarations of the body wherever those are written (§23.2.2.1);
- the default value of an ANSI port is read as written (§23.2.2.4).
- A task and a function may be referenced before their declaration.
- An instantiated element may be declared after its instantiation.
- A hierarchical name whose first name is declared later is searched in the enclosing instances (§23.8).
- An implicit `.name` connection reads its name only after its declaration, and `.*` as an implicit `.name` connection does the same.
- See the declaration-order probes below.

**Read by**

- `lookup`
- `declared_before`
- `used_before`
- `walk_header`

**Tests**

- `tests/name_resolution.rs::a_net_used_before_its_declaration_is_reported_at_the_use`
- `tests/name_resolution.rs::a_variable_used_before_its_declaration_is_reported_at_the_use`
- `tests/name_resolution.rs::a_port_used_before_its_declaration_is_reported_at_the_use`
- `tests/name_resolution.rs::a_name_is_used_after_its_declaration_only_from_a_nested_scope`
- `tests/name_resolution.rs::a_use_after_the_declaration_resolves`
- `tests/name_resolution.rs::a_declaration_after_the_use_does_not_hide_one_an_enclosing_scope_declares`
- `tests/name_resolution.rs::a_first_name_declared_later_is_searched_in_the_enclosing_instances`
- `tests/name_resolution.rs::a_task_or_a_function_may_be_referenced_before_its_declaration`
- `tests/name_resolution.rs::an_instantiated_element_may_be_declared_after_the_instantiation`
- `tests/name_resolution.rs::an_instance_declared_after_a_hierarchical_name_is_reached`
- `tests/name_resolution.rs::a_hierarchical_name_whose_first_name_is_declared_later_is_reported`
- `tests/name_resolution.rs::the_names_of_a_module_header_bind_to_the_declarations_of_its_body`
- `tests/name_resolution.rs::the_default_value_of_a_port_declaration_is_read_as_written`
- `tests/name_resolution.rs::an_implicit_port_connection_reads_its_signal_after_its_declaration_only`

### §3.12.1

**Rules**

- Other than a task or a function, a reference reaches only a name the compilation unit defined before it, in the file of the reference or in a file before it;
- `$unit::` gives no forward referencing

**Read by**

- `lookup`
- `declared_before`
- `used_before`

**Tests**

- `tests/name_resolution.rs::a_function_of_the_compilation_unit_may_be_declared_after_its_call`
- `tests/name_resolution.rs::a_name_of_the_compilation_unit_is_used_only_after_its_definition`
- `tests/name_resolution.rs::unit_qualification_does_not_reach_a_name_defined_later`
- `tests/name_resolution.rs::a_parameter_and_a_type_of_the_compilation_unit_are_used_only_after_their_definition`
- `tests/name_resolution.rs::a_name_of_the_compilation_unit_is_used_only_after_the_file_that_defines_it`

### §6.6.7

**Rules**

- The name of a user-defined nettype is the type of a net declaration and of a net port (§A.2.1.3, §A.2.2.1): through another name of the nettype (`nettype nt other;`), a package or an import, with a declaration assignment and an unpacked dimension.
- Such a net has the data type of its nettype, so its members are those of that type.
- One delay may follow the name, `nt #5ns n;` or `nt #(1:2:3) n;`; more than one, a named value, a data type or `$` in its place, a packed dimension, and a delay after a name that is no net type are reported.
- A virtual interface type that names a net type is reported (§25.9).
- A non-ANSI port and its net declaration stand in either order.
- A nettype name written where a data type stands (a variable, `var` included, a `typedef`, a net of a built-in net type, a member, a subprogram argument or result, a type given to a type parameter) is reported.
- A nettype name written as a value, or as the operand of an array or bit query (`$bits`), of `type()` or of a cast, is reported, however the nettype is reached.
- The name after `with` is a declared function, through a package or a class scope, a specialized one included; a method of a class is static. Another name for a nettype takes no `with`.
- A component of a virtual interface is not read in the declaration assignment of such a net, or in a continuous assignment to it (§25.9).

**What is not resolved**

- Which data types a nettype may have, and the arguments and result of a resolution function, need the type system (§6.6.7).
- Icarus Verilog 13.0 (`-g2012 -s top`, `syntax error`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module top`, `Unsupported: nettype`) both reject `module top; nettype logic nt; nt n; endmodule`, so these rules rest on the standard alone, with no differential test.

**Read by**

- `declare_nettype`
- `declare_of_nettype`
- `check_nettype_name`
- `resolution_function`

**Tests**

- `tests/name_resolution.rs::a_net_of_a_user_defined_nettype_is_declared_with_its_name`
- `tests/name_resolution.rs::a_member_of_a_net_is_read_from_the_data_type_of_its_nettype`
- `tests/name_resolution.rs::a_nettype_name_is_not_a_data_type`
- `tests/name_resolution.rs::a_nettype_name_is_not_a_value`
- `tests/name_resolution.rs::a_net_of_a_nettype_takes_one_delay_and_no_packed_dimension`
- `tests/name_resolution.rs::the_resolution_function_of_a_nettype_is_a_declared_function`
- `tests/name_resolution.rs::a_component_of_a_virtual_interface_does_not_drive_a_nettype_net`

### §6.10

**Rules**

- An identifier used in the port connections of an instance, in the terminals of a primitive instance or on the left of a continuous assignment, which nothing declares before it in the scope or in an enclosing one, declares an implicit net of that name (IEEE 1800 §6.10; IEEE 1364-2005 §4.5): in a connection by position and by name, to an input, an output or an `inout` port, in a terminal of a gate or of a primitive, and on the left of a continuous assignment, including simple names within concatenations, streams (§11.4.14.3) and bare or typed assignment patterns (§10.9).
- A connection and a terminal declare a net for each simple name their expression uses: an operand, an argument of a function, an element of a concatenation, of a replication, of a stream or of an assignment pattern, the operand of a cast and the index of a select of a value, and for each name of an event or a sequence that a static checker instance connects. A variable a pattern binds (§12.6) is none of them, and neither is an argument a call binds: the iterator of an array method with a `with` clause (§7.12) and the variables `randomize` names (§18.11, §18.12).
- Names in pattern constants (§12.6) and the bounds of a cycle delay or a sequence repetition (§16.9) declare no implicit nets. In `x [*n]` only the operand `x` can declare a net.
- The implicit net is a scalar, so a name that is selected declares none, and neither does a name within a constant: a repeat count, the bounds or the width of a part-select, a size of a cast or of a stream, the index of an instance array, of a loop generate or of an array of interfaces (§23.6, §27.4), and an index on the left of a continuous assignment (§10.3.1). A `with` range of a stream selects too (§11.4.14.4). Icarus Verilog 13.0 and Verilator 5.054 refuse `x[0]`, `y[x:0]` and `{x{1'b1}}` in a connection, and the resolver reports `x`.
- A hierarchical name, a system name, a `.name` connection, a `.*`, a procedural assignment, a procedural continuous assignment, and a checker instance in procedural code (§17.3) declare none.
- The connections of a `bind` directive declare their nets in its target, at the very end of it (§23.11). See that row.
- The net is declared in the scope the identifier is written in, a generate block, a single item of a conditional or of a loop, the body of a loop generate and the body of a checker included, where a hierarchical name reaches it (§23.6); from outside that scope the name declares nothing there, and a block and the module around it each declare their own net of one name.
- The net is declared where its identifier stands, in source order: a use in one of the three positions before another makes the two one net, and a use elsewhere before the position that declares it is a use before its declaration (§6.5). A declaration of the name written later in the same scope does not stand in the way of the report of the earlier use; one written later in an enclosing scope is no previous declaration, so the block declares its own net: `if (1) begin : g assign x = 1; end wire x;` has `g.x` and `x`, and so it has where the later declaration is one that a use otherwise finds before it: a parameter, an enumeration name, an event, a genvar, an instance, a generate block, a named block, a task, a function or a type.
- An interface port connects to an instance of its interface and to no net (§25.3), so a connection in a block names an interface instance that an enclosing scope declares later: `if (1) begin : g leaf u(i); end ibus i();` connects `i`, as Verilator 5.054 reads it.
- The search continues past later enclosing declarations. Given `localparam x = 0;` in `$unit` and `if (1) begin : g leaf u(x); end localparam x = 1;` in `top`, the argument binds to `$unit::x`. A leaf displaying its input prints `0` in Icarus Verilog 13.0 and `1` in Verilator 5.054. When the search finds no previous declaration, a later enclosing name cannot override `default_nettype none` or suppress an error for a later import.
- An explicit import that follows the use in the same scope would bring in a name the net has taken, which is illegal (§26.3): `leaf u(x); import p::x;` declares no net, and the use is reported. One that follows in an enclosing scope is no previous declaration, and the block declares its own net.
- An identifier that a declaration before it names already, in the scope or in an enclosing one, or that an import brings in, names that declaration and declares no net, and a name two wildcard imports export stays ambiguous (§26.3); an implicit net does not hide a module of the same name (§3.13).
- An implicit net keeps the default net type in effect where it is declared (§6.10, §22.8). `Symbol::net_type` records that type and the built-in net type written in a net or port declaration. A compilation unit starts with `wire`, and `resetall` restores it. While `default_nettype none` is in effect, no net is declared and the identifier is reported where it stands.
- The files read together are one compilation unit, so a directive reaches the files after its own, in the order they are given. A comment in the directive is white space, and the directive ends with its net type, so another directive after it on the line is read as well. A missing or unknown operand, or a net type that cannot be a default (`supply0`, `supply1` or `interconnect`), is reported at the directive and leaves the previous default in effect.
- `default_nettype_operands_against_the_references` in `tests/name_resolution_differential.rs` checks §22.8. Icarus Verilog 13.0 and the resolver accept `tri`, `tri0`, `tri1`, `wand`, `triand`, `wor` and `trior` as defaults. Verilator 5.054 supports only `wire` and `none`. Both references refuse `trireg` and `uwire`, which the resolver accepts like the preprocessor. Both refuse `supply0`, an unknown word and a missing operand. For the missing operand Icarus reports the next line's `module`, while Verilator and the resolver report the directive.
- `default_nettype` "can be used only outside of design elements" (§22.8): a module, an interface, a program, a package, a checker, a primitive and a configuration (§3.2). One written inside an element is reported where it stands, with the element that holds it, and changes nothing: the default before it stays in effect in the element, in the elements after it and in the files after its own. A directive whose operand is missing or invalid as well is reported for its operand alone, as the preprocessor reports it.
- The element is its whole declaration, from the attribute instances before its keyword (§A.1.2) to the keyword that closes it and the label after that: a directive in a header, in a generate block, in a subprogram or in a class of the element is inside it, and a checker declared in a module holds its own. A directive before the first token of an element or after its last, on the same line or not, is outside it, and so is one in a class, a function or a task of the compilation unit, none of which is a design element. An element without its closing keyword runs to the token where the parser ends it, so a directive before that token is inside it.
- `resetall` also belongs outside design elements (§22.3, §3.2). The resolver reports a misplaced reset at the directive and names the innermost element. The preceding default, including `none`, continues into later elements and files. A legal reset restores `wire`.
- `resetall_placement_follows_the_standard_where_the_references_differ` in `tests/name_resolution_differential.rs` checks §22.3. Icarus Verilog 13.0 and Verilator 5.054 reject a reset inside a module, primitive, interface or program and apply one between modules. Verilator also rejects it inside a package, configuration or checker. Icarus applies it in a package and in a configuration it skips, and cannot parse the checker. Both apply a reset between a module's attributes and its keyword. Before the closing label Icarus applies the reset and Verilator rejects the colon. The resolver includes both positions in the module (§A.1.2).
- IEEE 1364-2005 §19.2 restricts `default_nettype` to positions outside modules. Verilog-2005 therefore allows it inside a primitive or configuration. For `resetall`, §19.6 also excludes primitive definitions.
- `default_nettype_inside_a_module_follows_the_standard_as_icarus_reads_it`, `default_nettype_inside_the_other_design_elements_follows_the_standard` and `default_nettype_outside_a_design_element_matches_the_references` in `tests/name_resolution_differential.rs` check the placement. Icarus Verilog 13.0 refuses a directive inside a module, an interface or a program, as the resolver does. Verilator 5.054 accepts each and reads it from where it stands: it declares the net that a `none` before the module forbids, and refuses the net that a `none` inside the module or inside an earlier one forbids. All three read a directive outside an element from where it stands.

**What is not resolved**

- Icarus Verilog 13.0 and Verilator 5.054 accept a `default_nettype` inside a package, a primitive and a configuration, which Icarus Verilog 13.0 skips, and after the attribute instances of a module, and read it from where it stands; §22.8 with §3.2 refuses each, and the resolver reports the directive and leaves the default as it was. Icarus Verilog 13.0 reads no checker, and Verilator 5.054 accepts the directive inside one. `default_nettype_inside_the_other_design_elements_follows_the_standard` holds each to its verdict.
- The index of a name that the scopes do not find, before the last name of a hierarchical name in a connection, `.p(a.b[x].c)`, is read as that of an instance array, and declares no net.
- A name other than that of a net or a variable that the scope of the use itself declares later is read there and declares no net: a parameter, an enumeration name or an event, `leaf u(x); localparam x = 1;`, which Icarus Verilog 13.0 and Verilator 5.054 accept; a genvar, which is then reported as one outside its loop (§27.4), as Verilator 5.054 reports it; and an instance, a generate block, a named block, a task, a function or a type, `assign x = 1; leaf x(a);`, which Icarus Verilog 13.0 accepts and Verilator 5.054 refuses, except for the instance of a gate.
- An interface instance that an enclosing scope declares later is read in a connection to a port that is no interface port as well, `if (1) begin : g leaf u(i); end ibus i();` with `input p` for the port, where Icarus Verilog 13.0 declares a net and Verilator 5.054 refuses the connection.
- An `alias` statement declares no implicit net: an undeclared name in one, `alias a = x;`, is reported, where §10.11 declares a net by the rules of a connection. Verilator 5.054 refuses it and Icarus Verilog 13.0 reads no `alias`.
- No reference supports a checker declared in a package or an event that a checker instance connects, so those rest on the standard alone, with no differential test. Icarus Verilog 13.0 stops with a failed assertion on an index that is not declared, `.p(h[x].y)`, which has no differential test either; Verilator 5.054 refuses it.
- A name in the `with` clause of an array method within a connection, `.p(q.sum with (item + x))`, declares no net and is reported.
- Icarus Verilog 13.0 and Verilator 5.054 disagree on where the net stands: Verilator 5.054 declares it in the module, reads it from outside the generate block that writes it and refuses `g.x` and `g[0].x`, where Icarus Verilog 13.0 reads `g.x` and refuses the name from outside the block. `implicit_nets_where_the_references_disagree_follow_the_standard` in `tests/name_resolution_differential.rs` holds each to its verdict, as it does the uses before the declaring position, which Verilator 5.054 accepts, and the index of a select and the operand of a cast in a connection, for which Verilator 5.054 declares a net and Icarus Verilog 13.0 none. It holds a name the module declares after the block too, which Verilator 5.054 reads in the block, and an explicit import after the use in the same scope, which both accept and the resolver reports.
- Icarus Verilog 13.0 and Verilator 5.054 disagree on the files `default_nettype` reaches: Icarus Verilog 13.0 carries it to the files after its own, as the resolver does, and Verilator 5.054 starts each file with `wire`. `default_nettype_none_reaches_the_files_after_it_as_icarus_reads_it` holds each to its verdict.
- [Elaboration](elaboration-coverage.md#implicit-nets-and-default_nettype) and name resolution share the directive parser. Elaboration treats each `SourceFile` as a separate compilation unit and starts each with `wire`.

**Read by**

- `declare_implicit_nets`
- `implicit_net_rules`
- `names_used_in`
- `named_by_scopes`
- `names_interface`
- `assigned_net_names`
- `scalars_streamed`
- `value_selects`
- `arguments_are_bound`
- `lookup_with_net_scope`
- `lookup_at`
- `implicit_net`
- `declared_before`
- `miss`

**Tests**

- `tests/name_resolution.rs::an_undeclared_name_in_an_implicit_net_position_declares_a_net`
- `tests/name_resolution.rs::a_pattern_target_declares_implicit_nets_for_its_members`
- `tests/name_resolution.rs::an_undeclared_name_within_an_expression_of_a_connection_declares_a_net`
- `tests/name_resolution.rs::a_name_in_a_connection_that_no_scalar_net_can_be_declares_none`
- `tests/name_resolution.rs::constants_in_a_connection_declare_no_implicit_net`
- `tests/name_resolution.rs::an_argument_a_call_binds_declares_no_implicit_net`
- `tests/name_resolution.rs::a_hierarchy_index_in_a_connection_declares_no_implicit_net`
- `tests/name_resolution.rs::an_implicit_net_is_declared_in_the_scope_it_is_written_in`
- `tests/name_resolution.rs::an_implicit_net_is_declared_where_its_name_stands`
- `tests/name_resolution.rs::an_import_after_an_implicit_net_position_is_reported_once`
- `tests/name_resolution.rs::an_implicit_net_hides_a_later_declaration_of_an_enclosing_scope`
- `tests/name_resolution.rs::an_interface_instance_declared_later_connects_to_an_instance_of_a_block`
- `tests/name_resolution.rs::an_implicit_net_is_declared_where_nothing_declares_the_name`
- `tests/name_resolution.rs::default_nettype_none_forbids_an_implicit_net`
- `tests/name_resolution.rs::an_implicit_net_keeps_the_default_at_its_declaration`
- `tests/name_resolution.rs::default_nettype_records_each_builtin_default_in_both_languages`
- `tests/name_resolution.rs::default_nettype_carries_the_type_across_files_and_errors`
- `tests/name_resolution.rs::invalid_default_nettypes_do_not_enable_implicit_nets`
- `tests/name_resolution.rs::default_nettype_is_read_past_its_comments`
- `tests/name_resolution.rs::default_nettype_reaches_the_files_after_it`
- `tests/name_resolution.rs::default_nettype_inside_a_nested_module_is_read_as_inside_any_module`
- `tests/name_resolution.rs::resetall_names_the_innermost_open_module_and_preserves_none`
- `tests/name_resolution.rs::default_nettype_inside_a_design_element_is_reported`
- `tests/name_resolution.rs::default_nettype_is_inside_an_element_wherever_the_element_holds_it`
- `tests/name_resolution.rs::default_nettype_inside_a_primitive_label_leaves_none_in_effect`
- `tests/name_resolution.rs::default_nettype_outside_a_design_element_is_in_effect`
- `tests/name_resolution.rs::default_nettype_inside_a_design_element_leaves_the_default_in_effect`
- `tests/name_resolution.rs::default_nettype_with_a_bad_operand_inside_a_design_element_is_reported_once`
- `tests/name_resolution.rs::default_nettype_in_verilog_2005_is_kept_outside_module_definitions`
- `tests/name_resolution.rs::resetall_inside_a_design_element_is_reported_at_the_directive`
- `tests/name_resolution.rs::a_directive_in_an_unterminated_design_element_is_inside_it`
- `tests/name_resolution.rs::only_a_resetall_outside_a_design_element_restores_wire`
- `tests/name_resolution.rs::a_procedural_checker_instance_declares_no_implicit_net`
- `tests/name_resolution.rs::an_implicit_net_is_declared_in_the_body_of_a_checker`
- `tests/name_resolution.rs::no_implicit_net_is_declared_outside_the_three_positions`
- `tests/name_resolution.rs::an_implicit_net_in_verilog_2005_declares_a_net`

### §6.18, §8.27

**Rules**

- A forward typedef, `typedef name;`, `typedef enum name;`, `typedef struct name;`, `typedef union name;`, `typedef class name;` and `typedef interface class name;`, declares its name as an incomplete type.
- A forward declaration is legal in the same scope before or after the definition of the type, and several are legal for one name.
- The definition of the type, a typedef or a class, completes the forward declaration in that scope, and the name is declared from its first forward declaration on, so a reference between a forward class declaration and the class resolves, and a class with a parameter port list is named through one with a parameter assignment (§8.27).
- The name stays one symbol, which is the definition once one completes it: the dimensions and the index type of an array type and the names the definition writes are read from the definition, in its own file when a later file of the compilation unit defines the type (§3.12.1).
- An escaped identifier is the identifier it escapes in a forward declaration and in a definition alike (§5.6.1).
- A forward declaration nothing completes in its scope is reported at the declaration, as one completed only in an enclosing scope is.
- A definition that does not conform to the basic data type a forward declaration names is reported at the later of the two, naming the earlier where it is written, with its file when that is another.
- The definition is read for what it defines: a built-in type is none of the basic data types, a typedef of a named type defines what that type is, through each typedef in turn, and a definition with a dimension defines an array;
- a type parameter and the type of an expression are not known to name resolution and are not reported.
- Each declaration is held to the definition once it is written and, until then, to the first forward declaration that names a basic data type;
- a forward declaration by name alone conforms to any.
- A name a variable declares is no type, so a forward typedef of it is a second declaration.
- A forward type is incomplete before its definition: only a typedef declaration may select a type with `::` through it, so `C::T x;` is reported and `typedef C::T c_t;` is not (§6.18). Selecting a value or calling a method, `C::P` and `C::f()`, is not a selection of a type.
- The same sentence of §6.18 restricts `::` through a type parameter and through an interface based typedef, which is not read: `P::T x;` is accepted.
- See the forward typedef probes below.

**Read by**

- `declare_typedef`
- `declare`
- `completes_forward_typedef`
- `declared_before`
- `defined_as`
- `check_forward_typedefs`
- `incomplete_type_prefix`

**Tests**

- `tests/name_resolution.rs::a_forward_typedef_is_completed_by_the_definition_of_its_type`
- `tests/name_resolution.rs::a_completed_forward_typedef_is_the_definition_of_its_type`
- `tests/name_resolution.rs::an_incomplete_forward_type_is_a_scope_in_a_typedef_declaration_alone`
- `tests/name_resolution.rs::a_forward_typedef_is_completed_by_a_definition_in_a_later_file`
- `tests/name_resolution.rs::a_forward_typedef_of_an_escaped_identifier_is_the_identifier`
- `tests/name_resolution.rs::a_forward_typedef_no_definition_completes_is_reported_at_its_declaration`
- `tests/name_resolution.rs::a_forward_typedef_and_a_definition_of_another_basic_data_type_are_reported`
- `tests/name_resolution.rs::a_definition_conforms_to_the_basic_data_type_a_forward_typedef_names`
- `tests/name_resolution.rs::a_forward_typedef_mismatch_names_the_declaration_that_says_the_other_type`

### §23.7, §6.20.5

**Rules**

- For the other names an element declares, a declaration that follows a name is not yet visible to it;
- a specify parameter declared outside a specify block is declared before it is referenced

**What is not resolved**

- A parameter, a type, an event, a genvar or a specify parameter used before its declaration in an element is not reported.
- Icarus Verilog 13.0 refuses the parameter, the type and the event and accepts the genvar and the specify parameter;
- Verilator 5.054 accepts all of them.
- No clause states the rule for a parameter, a type or an event inside an element.

### §26.3–§26.6

**Rules**

- Explicit imports bind the original declaration.
- Distinct declarations with the same imported name conflict.
- A named export can import a wildcard candidate.
- The exported name keeps that binding if a later declaration conflicts, including when the export precedes the import.
- Wildcard exports expose actual imports, and an explicit import stays private until exported.
- Package names require `::` qualification.
- Only imports that precede the reference are candidates for its binding.
- A unique wildcard binding becomes locally visible at the first reference and remains visible after subsequent wildcard imports.
- A port that binds to an interface in the definitions namespace leaves a same-named wildcard candidate inactive.
- The resolver reports a later declaration of that name or a later explicit import of a different symbol at its source location (§26.3).
- This includes a later module parameter.
- A declaration before the reference hides the import, and a call searches the identifiers of the scope to its end, so that it makes no import visible.
- See the pinned simulator results below.

**Read by**

- `resolve_imports`
- `resolve_exports`
- `exported`
- `resolve_bases_and_wildcards`
- `check_wildcard_conflicts`

**Tests**

- `tests/name_resolution.rs::an_explicit_import_brings_one_name_into_its_scope_only`
- `tests/name_resolution.rs::a_wildcard_import_brings_the_exported_names_in`
- `tests/name_resolution.rs::a_name_two_wildcard_imports_export_is_ambiguous`
- `tests/name_resolution.rs::the_same_name_through_two_wildcard_imports_is_not_ambiguous`
- `tests/name_resolution.rs::an_explicit_import_of_a_name_the_package_does_not_export_is_reported`
- `tests/name_resolution.rs::a_qualified_name_is_read_in_the_package`
- `tests/name_resolution.rs::a_qualified_name_the_package_does_not_export_is_reported`
- `tests/name_resolution.rs::a_name_that_is_not_a_package_is_reported`
- `tests/name_resolution.rs::a_package_exports_what_it_declares_and_what_it_exports`
- `tests/name_resolution.rs::explicit_imports_retain_the_original_declaration`
- `tests/name_resolution.rs::distinct_explicit_imports_collide`
- `tests/name_resolution.rs::an_explicit_import_is_private_until_exported`
- `tests/name_resolution.rs::a_named_export_imports_its_candidate_and_retains_its_origin`
- `tests/name_resolution.rs::dotted_package_paths_cannot_expose_private_imports`
- `tests/name_resolution.rs::a_declaration_after_a_wildcard_import_was_made_visible_is_reported`
- `tests/name_resolution.rs::a_wildcard_import_only_participates_after_its_declaration`
- `tests/name_resolution.rs::a_wildcard_name_stays_visible_after_a_second_wildcard_import`
- `tests/name_resolution.rs::a_later_explicit_import_conflicts_with_an_activated_wildcard`
- `tests/name_resolution.rs::a_later_module_parameter_conflicts_with_a_wildcard_use`
- `tests/name_resolution.rs::an_interface_port_type_does_not_activate_an_unrelated_wildcard_import`
- `tests/name_resolution.rs::an_inherited_member_does_not_activate_a_wildcard_import`
- `tests/name_resolution.rs::an_unrelated_module_does_not_change_the_wildcard_use_of_a_derived_class`
- `tests/name_resolution.rs::a_later_class_declaration_conflicts_with_an_activated_wildcard_class`
- `tests/name_resolution.rs::a_named_export_keeps_its_binding_across_a_later_declaration`

### §3.13, §23.7.1, §8.23

**Rules**

- The package name space is apart from the name spaces the search of a simple name reads, that of the compilation-unit scope included (§3.13).
- A package is found by no simple name, as a value, as a type, as a base class, after `$unit::` or as an actual of a `bind` directive, and the name is reported as a package where it is read;
- the first name of a dotted name is no package either, and is reported as one that is read with `::`.
- A declaration of the compilation unit that shares the name of a package is no redeclaration, and a second package of the name is one.
- The name before `::` is read by the scope rules first: "If the prefix name can be resolved using the normal scope resolution rules, the `::` shall denote the class scope resolution operator.
- Otherwise the `::` shall denote the package scope resolution operator" (§23.7.1).
- A class, a typedef or a type parameter those rules find is what `::` reads;
- a variable, a parameter or another declaration they find is none of the left operands of the class scope resolution operator (§8.23) and is reported at the name, with the package it hides when one has the name;
- a name they do not resolve, one declared after its use included (§6.5), is the package of that name.
- An import and an export name a package by their grammar (A.2.1.3), whatever the scope declares with the name.
- See the pinned simulator results below.

**Read by**

- `declare`
- `package_named`
- `lookup_prefix`
- `scope_link`
- `miss`
- `upward`

**Tests**

- `tests/name_resolution.rs::a_simple_name_does_not_find_a_package`
- `tests/name_resolution.rs::a_bind_reports_a_package_name_as_a_package`
- `tests/name_resolution.rs::a_declaration_of_the_unit_can_share_the_name_of_a_package`
- `tests/name_resolution.rs::a_name_the_scope_rules_resolve_is_not_a_package_before_the_scope_operator`
- `tests/name_resolution.rs::a_package_is_named_before_the_scope_operator_and_in_an_import`

### §26.7, §9.7, §15.3, §15.4

**Rules**

- The built-in package `std` declares the classes `semaphore`, `mailbox` and `process`, whose names every compilation unit reads with no declaration of its own.
- A semaphore has the methods of §15.3 and a mailbox those of §15.4;
- a process has those of §9.7, three of which Annex G leaves out: `srandom`, `get_randstate` and `set_randstate`, and `process::state` with its values.
- A name the class lacks is reported at the name, and so is a name after `std::` that the package does not declare.
- A mailbox with no type argument takes a message of any type (§15.4.9).
- A class of `std` is found where the grammar has a type or a name before `::`, after every scope, every import and, before `::`, every package;
- a declaration of the user with its name is what is read, and `std::` still names the built-in class.
- `std` is not among the packages an ambiguous name is exported by.
- A variable left undeclared, or used before its declaration, is reported though `std` has a class of its name.
- A declaration or an import of the name in the compilation unit that follows a use is illegal once the use has read the name of `std` there (§26.3), and the use is reported.
- A call of `new` for a process and a class that extends `process` are errors (§9.7).
- A `bind` directive does not see what is imported into `$unit` (§23.11), so it reads a class of `std` after `std::` alone.
- A file read as Verilog-2005 has no package `std`.
- `std::randomize` is the scope randomize function, which is read where it is called by the rules of §18.12.
- See the pinned simulator results below.

**Read by**

- `declare_std`
- `std_class`
- `std_type`
- `lookup_type`
- `is_written_as_type`
- `lookup_prefix`

**Tests**

- `tests/name_resolution.rs::the_classes_of_std_are_found_without_a_declaration`
- `tests/name_resolution.rs::the_members_of_the_classes_of_std_are_read_and_no_other_name_is`
- `tests/name_resolution.rs::a_user_declaration_comes_before_the_class_of_std`
- `tests/name_resolution.rs::std_is_not_among_the_packages_of_an_ambiguous_name`
- `tests/name_resolution.rs::a_class_of_the_unit_declared_after_its_use_is_not_read_as_that_of_std`
- `tests/name_resolution.rs::an_undeclared_variable_is_not_taken_for_a_class_of_std`
- `tests/name_resolution.rs::a_verilog_2005_file_has_no_package_std`
- `tests/name_resolution.rs::a_process_is_neither_constructed_nor_extended`
- `tests/name_resolution.rs::a_bind_directive_sees_a_class_of_std_after_its_package_alone`
- `tests/name_resolution.rs::a_method_of_a_class_of_std_is_not_declared_by_the_design`
- `tests/name_resolution.rs::a_design_lists_the_names_of_its_files_and_not_those_of_std`

### §23.8

**Rules**

- Upward name referencing: the first name of a hierarchical name is searched where it is written, in the scopes that enclose the instance's declaration, then in each enclosing instance.
- The search goes on through the enclosing scopes until every name of the path is matched: a scope that has the first name and not the rest of the path does not end it, nor does a net or a variable of the name, nor an index of an instance array that selects no element of the nearest one;
- a path that reaches a structure, a union, a class or a covergroup after its first name takes no further upward step, wherever the path fails after it, in the object or in a scope the object leads to, and a path that no enclosing scope completes is reported where the nearest scope fails;
- a first name found in the scopes of the module itself decides the path.
- A name written in a class body, or in a method of one, is searched the same way: a class is a scope (§23.9) and not a design element (§3.2), so step a) of §23.8 leaves the classes that enclose the name at the design element that declares the outermost one, and the search goes on from each instance of that element.
- A class of a package or of the compilation unit, which no instance encloses, starts from `$root`.
- A generic interface port read in a class body has the interface of its connection in each of those instances (§25.3.3).
- A value found there has the type supplied by that instance (§6.20.3);
- a simple name does not leave its element

**Read by**

- `upward`
- `search_upward`
- `choose`
- `is_object`
- `head`
- `reference_sites`

**Tests**

- `tests/name_resolution.rs::the_first_name_is_searched_upward_through_the_enclosing_instances`
- `tests/name_resolution.rs::a_module_finds_itself_and_its_siblings_under_root`
- `tests/name_resolution.rs::a_name_no_enclosing_instance_declares_is_reported_once`
- `tests/name_resolution.rs::a_name_of_an_enclosing_module_is_not_reachable_by_its_simple_name`
- `tests/name_resolution.rs::a_definition_name_only_reaches_an_enclosing_or_top_instance`
- `tests/name_resolution.rs::an_upward_value_uses_the_type_of_each_enclosing_instance`
- `tests/name_resolution.rs::the_upward_search_goes_on_past_a_scope_that_lacks_the_rest_of_the_path`
- `tests/name_resolution.rs::the_upward_search_goes_on_past_an_instance_array_index_out_of_range`
- `tests/name_resolution.rs::an_upward_task_call_goes_on_to_the_task_of_an_enclosing_instance`
- `tests/name_resolution.rs::an_upward_name_goes_on_past_the_module_it_is_written_in_to_an_instance_of_its_name`
- `tests/name_resolution.rs::a_net_of_the_first_name_that_does_not_complete_the_path_does_not_end_the_upward_search`
- `tests/name_resolution.rs::a_path_that_reaches_a_structure_after_its_first_name_goes_no_further_up`
- `tests/name_resolution.rs::a_path_that_reached_a_class_object_goes_no_further_up_whatever_scope_it_fails_in`
- `tests/name_resolution.rs::a_path_no_enclosing_scope_completes_is_reported_where_the_nearest_scope_fails`
- `tests/name_resolution.rs::a_first_name_of_the_module_itself_decides_the_path`
- `tests/name_resolution.rs::a_hierarchical_name_in_a_class_body_is_searched_from_the_instances_of_the_element_that_declares_the_class`
- `tests/name_resolution.rs::a_class_body_names_its_element_and_its_instance_by_an_upward_name`
- `tests/name_resolution.rs::a_class_no_instance_encloses_keeps_the_root_as_its_only_start`
- `tests/name_resolution.rs::a_generic_interface_port_is_read_in_each_instance_of_the_element_that_declares_the_class`
- `tests/name_resolution.rs::an_upward_name_in_a_class_resolves_wherever_the_class_is_declared`
- `tests/name_resolution.rs::an_instance_enclosing_a_class_is_read_before_the_builtin_object_method`
- `tests/name_resolution.rs::a_simple_name_in_a_class_body_does_not_reach_an_enclosing_instance`

### §23.8

**Rules**

- Upward name referencing through every instance of an element instantiated more than once, including through the generate scopes that enclose each instance's declaration, and from a class body declared in it.
- Each instance resolves the name through the instances that enclose it, so one name may denote a different declaration in each;
- each goes on past a scope of its own that lacks the rest of the path, from a generate block to the module around it and to a top-level instance, on its own;
- a name that resolves in one instance and not in another is reported in each instance that does not find it, and one no instance finds is reported once.
- When those instances give different types to the same declaration, each reader selects the member in its enclosing instance’s type, including a type forwarded through another instantiation (§6.20.3).
- Lookup uses the active generate branches and nonempty loops in each instantiation, and skips references whose enclosing scope has no sites.
- A reference whose first name is an instance found where the name is written is skipped the same way: in a block that is not elaborated, or in an element instantiated only in such blocks, it is in no instance and nothing of its path is checked, a member that does not exist included; in a block that is elaborated it is read in that instance (§27.5).
- An instance array and a declaration repeated by a generate loop each have one static site.
- A class declared in a generate block that is not elaborated is read in no instance, as a name outside a class is: only the selected block of a conditional generate construct is instantiated (§27.5). Verilator 5.054 reads the name, a disagreement recorded with the upward reference probes below.
- See the upward reference probes below.

**Read by**

- `upward`
- `search_upward`
- `follow_each`
- `choose`
- `head`
- `reference_sites`

**Tests**

- `tests/name_resolution.rs::the_first_name_is_searched_upward_through_the_enclosing_instances`
- `tests/name_resolution.rs::an_upward_name_is_searched_through_every_instance_of_its_element`
- `tests/name_resolution.rs::an_upward_name_may_denote_a_different_declaration_in_each_instance`
- `tests/name_resolution.rs::an_upward_name_in_a_class_body_may_denote_a_different_declaration_in_each_instance`
- `tests/name_resolution.rs::an_upward_name_in_a_class_body_one_instance_cannot_find_is_reported_there`
- `tests/name_resolution.rs::an_upward_name_in_a_class_body_no_instance_finds_is_reported_once`
- `tests/name_resolution.rs::a_class_in_a_generate_block_that_is_not_elaborated_reads_no_instance`
- `tests/name_resolution.rs::an_upward_name_that_does_not_resolve_in_one_instance_is_reported_there`
- `tests/name_resolution.rs::an_upward_name_one_instance_cannot_find_is_reported_as_missing_from_that_instance`
- `tests/name_resolution.rs::an_upward_name_missing_from_several_instances_names_each`
- `tests/name_resolution.rs::an_upward_name_is_reported_once_for_each_way_it_fails`
- `tests/name_resolution.rs::an_upward_name_no_instance_finds_is_reported_once`
- `tests/name_resolution.rs::every_instance_of_an_element_is_a_site_wherever_it_is_instantiated`
- `tests/name_resolution.rs::a_lexically_found_first_name_has_no_sites_and_an_array_is_one_site`
- `tests/name_resolution.rs::an_element_instantiated_once_is_searched_through_that_instance`
- `tests/name_resolution.rs::a_generate_case_uses_case_equality_to_choose_lookup_sites`
- `tests/name_resolution.rs::inactive_generated_children_do_not_contribute_lookup_sites`
- `tests/name_resolution.rs::a_parameter_override_selects_the_child_lookup_sites`
- `tests/name_resolution.rs::upward_lookup_uses_only_instances_with_an_active_reference`
- `tests/name_resolution.rs::a_declared_interface_instance_uses_its_active_generate_scopes`
- `tests/name_resolution.rs::an_inactive_reference_and_an_uninstantiated_module_have_no_lookup_sites`
- `tests/name_resolution.rs::an_unnamed_generate_block_identifies_the_failing_instance`
- `tests/name_resolution.rs::an_upward_value_uses_the_type_forwarded_to_the_declaring_instance`
- `tests/name_resolution.rs::each_instance_goes_on_through_its_own_enclosing_instances`
- `tests/name_resolution.rs::the_upward_search_goes_on_from_a_generate_block_and_to_a_top_level_instance`
- `tests/name_resolution.rs::a_name_through_a_local_instance_in_an_inactive_block_is_read_in_no_instance`
- `tests/name_resolution.rs::the_same_name_is_read_in_each_instance_whose_block_is_elaborated`
- `tests/name_resolution.rs::an_element_instantiated_only_in_an_inactive_block_reads_its_names_in_no_instance`
- `tests/name_resolution.rs::a_member_through_an_instance_in_an_inactive_block_is_not_checked`
- `tests/name_resolution.rs::a_select_of_a_name_through_an_instance_in_an_inactive_block_is_read_where_it_is_written`

### §23.6

**Rules**

- `$root` names the top of the instance tree;
- every element nothing instantiates is a top-level instance under it

**Read by**

- `resolve_path`
- `build_instances`
- `children_of_root`

**Tests**

- `tests/name_resolution.rs::the_first_name_is_searched_upward_through_the_enclosing_instances`
- `tests/name_resolution.rs::a_module_finds_itself_and_its_siblings_under_root`
- `tests/name_resolution.rs::every_element_nothing_instantiates_is_a_top_level_instance`

### §23.6, §23.7

**Rules**

- Downward names follow module instances, generate blocks, and named blocks.
- Descending through an instance array requires one single-element index per dimension;
- the index shall select one of the elements (the §23.6, §27.4 row).
- A member of a gate instance or an instance with an unknown module type reports an error at the member.
- `defparam` follows the same hierarchy.
- A name found in an enclosing scope is read downward from the scope it is found in (§23.8 step a);
- an instance, a generate block or an interface port declared beside a class is read in each instance of the module or generate block that declares the class;
- an index of the name is read in the instance that reads it.

**Read by**

- `step_member`
- `step_scope`
- `indexed`
- `downward`

**Tests**

- `tests/name_resolution.rs::a_hierarchical_name_reads_downward_through_an_instance`
- `tests/name_resolution.rs::a_downward_name_is_searched_in_the_scope_it_reaches_only`
- `tests/name_resolution.rs::an_instance_array_is_indexed_and_a_scalar_instance_is_not`
- `tests/name_resolution.rs::a_defparam_names_a_parameter_through_the_hierarchy`
- `tests/name_resolution.rs::select_expressions_resolve_in_the_referencing_scope`
- `tests/name_resolution.rs::instance_arrays_and_interface_port_arrays_require_an_index`
- `tests/name_resolution.rs::a_member_of_a_gate_instance_is_diagnosed_at_the_reference`
- `tests/name_resolution.rs::a_member_of_an_instance_with_an_unknown_type_is_diagnosed`
- `tests/name_resolution.rs::hierarchical_descent_requires_one_single_index_per_dimension`
- `tests/name_resolution.rs::an_instance_beside_a_class_is_read_by_its_name_from_the_class_body`
- `tests/name_resolution.rs::a_downward_name_from_a_class_declared_in_a_generate_block_reaches_the_block`
- `tests/name_resolution.rs::a_downward_name_through_an_instance_beside_a_class_follows_the_port_of_each_instance`
- `tests/name_resolution.rs::an_index_written_in_a_class_body_is_read_in_the_instance_that_reads_the_name`
- `tests/name_resolution.rs::an_upward_index_written_in_a_class_body_is_read_in_the_instance_that_reads_the_name`
- `tests/name_resolution.rs::a_loop_generate_block_indexed_in_a_class_body_is_read_in_the_instance_that_reads_the_name`
- `tests/name_resolution.rs::a_member_an_instance_beside_a_class_does_not_declare_is_reported_at_the_member`
- `tests/name_resolution.rs::a_downward_name_is_read_from_each_scope_of_a_class_body`

### §27.4–§27.6

**Rules**

- A loop generate label requires an index on descent.
- The genvar in the loop header is visible in the header and body, including single-item bodies.
- Each block of a loop generate construct declares an implicit localparam of the name of its loop index, which a hierarchical name reads, `g[1].i`, for a genvar declared in the loop header and for one declared before the loop: from the module, from a block of a nested loop, upward from a child instance and in two loops over one genvar (§27.4).
- A loop generate construct nested in the block of another over the same genvar is reported at its index, as "it is not possible to have two nested loop generate constructs that use the same genvar" (§27.4): the generate blocks and the conditionals between the two loops do not end the nesting, a loop whose header declares a genvar of its own is another genvar, and the rule is read from the source, a loop of no iteration and a branch no condition selects included; elaboration refusing the loop around makes the resolver say as well that its active scopes cannot be determined.
- The references disagree there, and the resolver follows the standard: Icarus Verilog 13.0 accepts each of those programs and Verilator 5.054 refuses the name. See the loop index probes below.
- A block that declares its loop index by name declares it twice, and the declaration of the block is reported in both forms of the loop. Icarus Verilog 13.0 accepts both programs and Verilator 5.054 refuses each for a reason of its own.
- Conditional alternatives may share a label, including directly nested conditional branches.
- Each branch has a distinct scope, including a single unlabelled item in an `if` or `case`.
- "A genvar shall not be referenced anywhere other than in a loop generate scheme" (§27.4): a name that reaches a `genvar` declaration from outside a loop over it is reported, in a procedure, a continuous assignment, a parameter value, a dimension or an event control, simply or through a hierarchical name. In the header and the blocks of a loop the name is the loop's own genvar or localparam. `genvar_references_and_for_loop_names_match_the_references` in `tests/name_resolution_differential.rs` holds the references to it.
- A string-literal condition is true unless every byte is zero, so it selects an arm as a vector condition does (§5.9, §11.4.7, §27.5).
- A block that is not elaborated is in no instance, so a hierarchical name written in it is read in none and nothing of its path is checked; the same holds in an element instantiated only in such blocks (§23.8, §27.5).
- A generate block that declares no name takes an implicit one, `genblk<n>` (§27.6; IEEE 1364-2005 §12.4): it is declared in the scope around the block under that name, and a hierarchical name reaches what it declares through it from that scope, from `$root` and from inside the block, as through a block that names itself; a loop generate block that declares no name is indexed by it, and its index is read as that of a block that names itself (§23.6, §27.4).
- `n` is the number of the generate construct among those directly in the scope around its block, in the order of the source, a construct that names its block taking a number as one that does not; the iterations of one loop and the alternatives of one conditional share it; a loop that is the whole branch of a conditional takes the branch's block and is numbered within it; a conditional that is the whole branch of another is part of it and opens no block (§27.5); and the numbering starts again within a block. A loop whose body is one item is a block as one whose body is `begin` and `end`.
- While the scope around a block declares the name `genblk<n>`, before the block or after it, a zero goes before the number until the scope declares it no longer, `genblk01`, then `genblk001`; a declaration of the block's own scope takes the name of a block nested in it, and one of the scope around takes none.
- The unnamed alternatives of one conditional share its implicit name as alternatives that share a label do: a name written in one of them reads that one, and one written outside them reports that selecting the active block requires elaboration.

**What is not resolved**

- A reference from outside alternatives with the same label, a written label or the implicit name of unnamed alternatives, reports that choosing the active branch requires generate elaboration; the references reach the alternative each instance takes, `genblk1.v` of `if (0) begin wire w; end else begin wire v; end`, and the resolver reports it. Elaboration says which generate scope is active in each instance, and reading that is the next increment.
- A block of an alternative no instance takes is reached by its name as a named one is, `dead.x` of `if (0) begin : dead wire x; end` and `genblk1.x` of `case (0) 1: begin wire x; end endcase`; both references refuse each.
- An implicit net (§6.10) whose name an implicit generate block would take is declared when names are resolved, after the block is numbered: `assign genblk1 = 1;` before `if (1) begin wire w; end` binds `genblk1` to the block, which stays `genblk1`, and the resolver reports nothing of the assignment and refuses `genblk01.w`. Icarus Verilog 13.0 numbers the block after the net, `genblk01`, and Verilator 5.054 refuses the net; see the probes below.
- Verilator 5.054 adds no zero: it refuses a declaration of the name an implicit generate block would take, before the block or after it, where Icarus Verilog 13.0 and the resolver pad the number (§27.6). Verilator 5.054 also gives a conditional that is the whole branch of another a block of its own, `top.genblk1.genblk1` for `if (1) if (1) begin`, where §27.5 and Icarus Verilog 13.0 read `top.genblk1`; and it accepts an index on the block of a conditional, `genblk1[0].x`, which Icarus Verilog 13.0 and the resolver refuse.
- A generate control whose constant expression cannot be evaluated reports its source location.
- A loop index written as the target of an assignment, `initial g[1].i = 0;`, is not reported, in either form of the loop: the resolver judges no target of an assignment, `initial P = 0;` for a parameter included. Icarus Verilog 13.0 and Verilator 5.054 refuse each of the three programs.

**Read by**

- `declare_generate`
- `declare_generate_item`
- `next_generate_number`
- `conditional_generate`
- `generate_block`
- `name_generate_blocks`
- `loop_scope`
- `enclosing_loop`
- `check_genvar_references`

**Tests**

- `tests/name_resolution.rs::a_loop_generate_block_is_named_with_its_index`
- `tests/name_resolution.rs::a_genvar_referenced_outside_a_loop_generate_scheme_is_reported`
- `tests/name_resolution.rs::a_generate_block_without_iterations_cannot_be_indexed`
- `tests/name_resolution.rs::a_name_inside_a_generate_block_is_reached_through_the_block`
- `tests/name_resolution.rs::single_item_conditional_branches_have_distinct_scopes`
- `tests/name_resolution.rs::the_genvar_of_a_loop_header_belongs_to_the_loop`
- `tests/name_resolution.rs::a_loop_generate_block_declares_a_genvar_declared_before_the_loop`
- `tests/name_resolution.rs::nested_loops_over_genvars_declared_before_them_read_each_index_in_its_block`
- `tests/name_resolution.rs::a_child_reads_the_loop_index_of_its_block_upward`
- `tests/name_resolution.rs::two_loops_over_one_genvar_declare_their_own_index`
- `tests/name_resolution.rs::nested_loop_generate_constructs_over_one_genvar_are_reported`
- `tests/name_resolution.rs::a_loop_block_over_a_genvar_declared_before_it_refuses_what_it_does_not_declare`
- `tests/name_resolution.rs::a_block_declaring_its_loop_index_by_name_is_reported_in_both_forms_of_the_loop`
- `tests/name_resolution.rs::conditional_alternatives_can_share_a_label`
- `tests/name_resolution.rs::descending_through_a_loop_generate_requires_its_index`
- `tests/name_resolution.rs::shared_labels_resolve_inside_each_conditional_branch`
- `tests/name_resolution.rs::an_unevaluable_generate_control_reports_its_location`
- `tests/name_resolution.rs::a_string_literal_generate_condition_selects_the_arm_its_vector_value_decides`
- `tests/name_resolution.rs::a_single_item_generate_loop_has_its_own_genvar_and_body_scope`
- `tests/name_resolution.rs::hierarchical_descent_requires_one_single_index_per_dimension`
- `tests/name_resolution.rs::a_name_through_a_local_instance_in_an_inactive_block_is_read_in_no_instance`
- `tests/name_resolution.rs::an_element_instantiated_only_in_an_inactive_block_reads_its_names_in_no_instance`
- `tests/name_resolution.rs::a_member_through_an_instance_in_an_inactive_block_is_not_checked`
- `tests/name_resolution.rs::an_unnamed_generate_block_is_reached_by_its_implicit_name`
- `tests/name_resolution.rs::implicit_generate_names_number_the_constructs_of_their_scope`
- `tests/name_resolution.rs::an_unnamed_loop_generate_block_is_indexed_by_its_implicit_name`
- `tests/name_resolution.rs::an_implicit_generate_name_gives_way_to_a_declared_name`
- `tests/name_resolution.rs::unnamed_alternatives_of_one_conditional_share_an_implicit_name`

### §23.3.2, §23.10

**Rules**

- Named connections bind to the external ports in the header, including renamed ports.
- Their backing expressions resolve in the child.
- When an external port names a single local interface port, both ordered and named connections are checked against that local port.
- A repeated connection is diagnosed at its second name.
- An ordered connection reaches the port at its position in the header (§23.3.2.1), and one past the last position of the header, an expression or a blank, has no port and is reported at the connection;
- an empty slot of the header holds its position.
- Positional and named connections are not mixed in one instantiation;
- the first connection written in the other form is reported.
- `.*` is written at most once in the connections of an instance (§23.3.2.4; Annex A, footnote 29): each one after the first is reported where it is written, and the first binds the ports.
- The connections of an instantiation are matched to the ports of its header once, by `matched`, which name resolution shares with elaboration.
- For each remaining named port, `.*` looks up its external name in the caller, where an input with a default keeps its default if the caller has no name of it (§23.3.2.4).
- Named parameter overrides bind to the declared parameter.
- A named override of a type parameter checks the type name and resolves its dimension expressions in the caller.
- Each non-ANSI port reference must name a port declared in the body (§23.2.2.1), including a selected port and each port in a concatenation or renamed port. Select indices use ordinary lookup. An internal variable or net, including an implicit net (§6.10), leaves the header reference unresolved. A body declaration of an interface port supplies the port without a direction.
- A parameter port list makes body parameters local (§6.20.4).
- A simple name nothing declares that the expression of a port connection uses declares an implicit net in the instantiating scope, by position and by name (§6.10); the name of a `.name` connection or of a `.*` that nothing declares is reported.

**What is not resolved**

- A port left unconnected is not reported, and the compatibility of a connected expression with a data port is not checked;
- the expression connected to an interface port is, by position as by name (the §25.3 rows).
- A `.*` reference is recorded at the `.*` token.
- One probe differs between the references: a repeated named parameter override is accepted by Icarus Verilog 13.0 and rejected by Verilator 5.054.
- The resolver accepts it, and the standard's rule on it is not yet settled here.
- A `.*` that finds no name of a defaulted input takes the default (§23.3.2.4): Icarus Verilog 13.0 accepts the program and Verilator 5.054 rejects the missing name.
- The resolver follows the standard and reports nothing, where it reports a port with no default and a `.name` connection whose name is missing, the default written or not.
- Only a declaration in the port list gives a default: an initializer on a non-ANSI port declaration in the body is not one (A.2.1.2), and the `.*` miss on that port is reported.
- A third that differs, a repeated `.*`, is settled by the standard and recorded with the wildcard connection probes below.

**Read by**

- `index_ports`
- `walk_non_ansi_port`
- `is_port_declaration`
- `check_connections`
- `matched`
- `no_port`
- `module_type_actual`
- `implicit_connection`
- `finalize_ports`

**Tests**

- `tests/name_resolution.rs::a_wildcard_port_connection_binds_each_port_to_the_same_name_in_scope`
- `tests/name_resolution.rs::a_wildcard_leaves_a_defaulted_input_to_its_default_where_the_scope_has_no_name`
- `tests/name_resolution.rs::a_named_port_connection_the_element_does_not_declare_is_reported`
- `tests/name_resolution.rs::a_named_parameter_override_the_element_does_not_declare_is_reported`
- `tests/name_resolution.rs::an_implicit_named_port_connection_reads_the_signal_in_the_instantiating_scope`
- `tests/name_resolution.rs::renamed_ports_expose_the_header_name_and_bind_the_backing_expression`
- `tests/name_resolution.rs::named_connections_bind_formals_and_actuals_in_their_respective_scopes`
- `tests/name_resolution.rs::body_parameter_overrides_depend_on_the_presence_of_a_parameter_port_list`
- `tests/name_resolution.rs::a_repeated_port_connection_is_reported_at_the_second_name_in_each_instance`
- `tests/name_resolution.rs::a_wildcard_port_connection_is_written_at_most_once_in_each_instance`
- `tests/name_resolution.rs::a_header_name_needs_a_port_declaration`
- `tests/name_resolution.rs::a_body_net_cannot_supply_a_non_ansi_port_direction`
- `tests/name_resolution.rs::a_non_ansi_interface_port_is_an_interface_port_not_an_instance`
- `tests/name_resolution.rs::a_value_is_not_a_type_parameter_actual`
- `tests/name_resolution.rs::names_in_type_parameter_dimensions_are_value_references`
- `tests/name_resolution.rs::qualified_type_parameter_actuals_must_name_types`
- `tests/name_resolution.rs::a_non_ansi_typedef_variable_needs_a_port_direction`
- `tests/name_resolution.rs::positional_and_named_port_connections_are_not_mixed_in_one_instantiation`
- `tests/name_resolution.rs::attributed_named_connections_bind_to_the_named_interface_ports`
- `tests/name_resolution.rs::empty_non_ansi_header_ports_keep_their_positions`
- `tests/name_resolution.rs::renamed_interface_ports_check_their_external_connections`
- `tests/name_resolution.rs::an_ordered_connection_with_no_port_at_its_position_is_reported`

### §23.6, §27.4

**Rules**

- An instance select of an instance array, of an array of interface ports or of a loop generate block is a constant expression that shall evaluate to one of the legal index values of the array: each index of an instance array or of an array of interface ports is compared with the dimension it selects, `[size]` counting from zero and `[left:right]` from either bound, the dimensions of a port array being those its declaration writes in each instance that reads the name, whether the port is generic or declares its interface;
- and an index of a loop generate block with the values its genvar assumed, which need not be contiguous and are none when the loop ran no iteration.
- An index that selects nothing is reported at the index, naming the legal values;
- of several indices, the first that selects nothing is reported, and only it.
- An index is read where the hierarchical name is written, so each instance that reads the name is compared on its own, and each iteration of a generate loop the name is written in, which the diagnostic names.
- A reference keeps the target of each instance that resolves it.
- Indices that select a subarray are checked when the subarray supplies an interface port, including through a modport.
- Each dimension with known bounds is checked independently.
- For a loop reached through another instance, the plan gives the legal values from the instance the path reaches.
- An index of a loop generate block names one iteration of it, and what the path reads after it is what that iteration declares: an array the loop repeats with another extent in each iteration is the one the selected iteration declares, wherever the name is written, from outside the loop, from inside another iteration, and through an instance the loop repeats;
- a parameter that the iteration's instantiation overrides gives an array of the instantiated element its extent there.
- See the instance select probes below.

**What is not resolved**

- An index whose constant expression the elaboration plan cannot read is not compared: one that is not constant, which Icarus Verilog 13.0 and Verilator 5.054 refuse, and one naming a parameter of a package or of `$unit`.
- An index of a loop generate block that the plan cannot read selects no iteration, so an array the loop repeats with another extent in each iteration is not compared after it.

**Read by**

- `outside`
- `declared_in`
- `in_iterations`
- `legal_values`
- `plan_scopes_in`
- `follow_each`

**Tests**

- `tests/name_resolution.rs::an_instance_select_out_of_range_is_reported_at_the_index`
- `tests/name_resolution.rs::an_instance_select_is_compared_wherever_the_hierarchy_is_entered`
- `tests/name_resolution.rs::an_instance_select_is_compared_in_each_instance`
- `tests/name_resolution.rs::an_instance_select_inside_a_generate_loop_is_compared_in_each_iteration`
- `tests/name_resolution.rs::an_instance_array_declared_in_a_generate_loop_is_compared_with_its_own_sizes`
- `tests/name_resolution.rs::an_index_of_a_loop_generate_block_out_of_range_is_reported_at_the_index`
- `tests/name_resolution.rs::an_index_of_a_loop_generate_block_is_compared_through_another_instance`
- `tests/name_resolution.rs::an_index_of_a_loop_generate_block_is_compared_in_each_instance_and_iteration`
- `tests/name_resolution.rs::an_index_the_elaboration_plan_cannot_read_is_not_compared`
- `tests/name_resolution.rs::an_index_of_an_array_of_interface_ports_is_compared_with_its_dimension`
- `tests/name_resolution.rs::an_index_of_an_array_of_interface_ports_is_compared_wherever_the_hierarchy_is_entered`
- `tests/name_resolution.rs::an_index_of_an_array_of_interface_ports_is_compared_in_each_instance_and_iteration`
- `tests/name_resolution.rs::an_index_of_an_array_of_interface_ports_the_plan_cannot_read_is_not_compared`
- `tests/name_resolution.rs::an_array_port_actual_checks_the_indices_that_select_a_subarray`
- `tests/name_resolution.rs::an_interface_port_array_reference_keeps_the_target_in_each_valid_instance`
- `tests/name_resolution.rs::an_interface_port_array_checks_known_bounds_in_each_dimension`
- `tests/name_resolution.rs::an_instance_array_in_a_loop_is_compared_in_the_iteration_the_path_selects`
- `tests/name_resolution.rs::a_loop_block_in_a_loop_is_compared_in_the_iteration_the_path_selects`
- `tests/name_resolution.rs::an_interface_port_array_is_compared_in_the_iteration_the_path_selects`

### §3.13, §23.3

**Rules**

- An instantiation names an element.
- Unconditional recursive instantiation is reported at the declaration that closes the cycle, even if the element appears under multiple instances or has no top.

**What is not resolved**

- A cycle through a conditional or loop generate reports that determining recursion requires elaborating the generate construct.

**Read by**

- `resolve_targets`
- `check_recursion`
- `instantiate`

**Tests**

- `tests/name_resolution.rs::an_unknown_module_type_is_reported`
- `tests/name_resolution.rs::a_recursive_instantiation_is_reported`
- `tests/name_resolution.rs::a_recursive_instantiation_reachable_from_a_top_is_reported_once`
- `tests/name_resolution.rs::every_element_nothing_instantiates_is_a_top_level_instance`
- `tests/name_resolution.rs::a_module_definition_and_its_instance_may_share_a_name`
- `tests/name_resolution.rs::a_unit_value_and_a_module_definition_can_share_a_name`
- `tests/name_resolution.rs::generate_dependent_recursion_reports_the_elaboration_limit`

### §23.4, §24.3, §25.3

**Rules**

- A module can declare modules, programs and interfaces. An interface can declare programs and interfaces (§A.1.4, §A.1.6). Each nested name belongs to the enclosing body (§3.13 e). Two bodies can each declare their own `p` alongside a file-level `p` (§3.13 a). A net, instance or other declaration of the same name in the same body is a redeclaration.
- An instantiation selects a nested module, program or interface before a file-level definition of the same name, even before the declaration, from a generate block or from another module of the same body. Its parameters and ports are those of the nested declaration. Outside the enclosing body, the resolver looks for a file-level definition.
- A nested body sees the nets, variables, parameters, types, functions, imports and instances of the enclosing body unless a local name hides them (§23.4). For a path such as `u.flag`, each reader follows `u` from the enclosing instance that declares it. An enclosing interface port uses that instance's connection both when read directly and when passed on to another instance.
- A portless nested module (§23.4) or program (§24.3) has one implicit instance under its own name in each enclosing instance without an explicit instantiation. A use in another nested body or in a generate branch suppresses the implicit instance only where the body or branch is active. In `program p; int v; endprogram`, the parent can read `p.v`. With `p i();` it reads `i.v`. An empty port list and parameter declarations add no ports. Nested modules and programs with ports and all nested interfaces require explicit instantiation.
- The resolver uses the [elaboration plan](elaboration-coverage.md#modules-instances-and-the-top-level-modules) for generate selection inside both implicit and explicit nested module instances. In `if (0) begin : g leaf dead(); end`, neither the block nor its child appears in the active hierarchy.
- A visible nested interface takes precedence over a file-level interface of the same name in an instance, a port header and a virtual interface declaration (§25.3). A `bind` directive can name a nested module or interface as its target scope (§23.11). The reference records the declaration selected for placement.
- Icarus Verilog 13.0 runs a portless nested program and reports an undeclared variable in its body. It rejects `p i();` as an unknown module type, although §24.3 permits the explicit instance. Verilator 5.054 reports all three declarations as unsupported. See `nested_programs_resolve_even_where_icarus_rejects_an_explicit_instance` in `tests/name_resolution_differential.rs`.
- `nested_modules_follow_the_standard_as_icarus_reads_them` in `tests/name_resolution_differential.rs` holds the references to these rules. Icarus Verilog 13.0 builds `top.inner` for a nested module without ports, builds nothing for one with ports, reads a name of the body around it and a hierarchical name through the instance, as the resolver does. It finds no nested module that an instantiation names, `inner i();`, which §23.4 has. Verilator 5.054 reports every nested module as unsupported.

**What is not resolved**

- §23.4 gives the names around a nested module to it "provided the module is declared and instantiated in the same scope". The resolver reads them in every instance of the module, one that a generate block or another nested module of the body writes included, which the clause does not speak of.
- The plan records the instance sites of [nested programs](elaboration-coverage.md#program-blocks) but does not elaborate their bodies. The resolver has no generate selections from inside those programs.
- A `bind` target can select a local declaration, but the type being bound must be a file-level definition (§23.11). For example, `bind target inner b();` reports an unknown module type if only a nested declaration supplies `inner`. The resolver places bound instances in its own tree. Elaboration still reports `bind` directives as unsupported and supplies no plan scopes for those bound instances.

**Read by**

- `declare_nested_element`
- `is_nested`
- `visible_definition`
- `instantiate_implicit_children`
- `declaring_instance`
- `target_scope`

**Tests**

- `tests/name_resolution.rs::a_module_declared_in_a_module_is_a_name_of_that_module`
- `tests/name_resolution.rs::a_nested_program_reads_the_enclosing_body_unless_a_local_name_hides_it`
- `tests/name_resolution.rs::nested_program_instances_follow_the_local_declaration`
- `tests/name_resolution.rs::an_active_instantiation_suppresses_the_implicit_nested_program_in_its_parent`
- `tests/name_resolution.rs::a_nested_module_reads_the_names_around_it_unless_it_hides_them`
- `tests/name_resolution.rs::a_nested_module_reads_instances_of_its_own_enclosing_module`
- `tests/name_resolution.rs::a_nested_module_forwards_the_interface_port_of_its_enclosing_instance`
- `tests/name_resolution.rs::a_bind_target_scope_references_the_nested_declaration_it_selects`
- `tests/name_resolution.rs::deeply_nested_module_and_interface_bodies_resolve_on_the_test_stack`
- `tests/name_resolution.rs::a_nested_module_without_ports_is_instantiated_once_where_it_is_declared`
- `tests/name_resolution.rs::only_an_active_generate_suppresses_the_implicit_nested_instance`
- `tests/name_resolution.rs::an_unused_nested_module_cannot_suppress_an_implicit_sibling`
- `tests/name_resolution.rs::a_nested_module_uses_its_own_active_generate_branches`
- `tests/name_resolution.rs::a_nested_declaration_is_named_wherever_its_body_reaches`
- `tests/name_resolution.rs::default_nettype_inside_a_nested_module_is_read_as_inside_any_module`
- `tests/name_resolution.rs::resetall_names_the_innermost_open_module_and_preserves_none`

### §9.3

**Rules**

- Named blocks are scopes and names;
- the label of a statement is a name, and a statement with a label is read once, in the block the label names (§9.3.5);
- a labelled assertion item opens a scope for the assertion and its actions. A hierarchical name reaches a concurrent assertion's named action block through the assertion label. In an unlabelled item, the action blocks and labels belong to the surrounding scope (§9.3.5, §16.3, §16.14). For a deferred assertion, the resolver reads the arguments of the action's subroutine call (§16.4). Icarus Verilog 13.0 reads no concurrent or deferred assertion item;
- each `randsequence` production code block keeps its labels local, including in an assertion action (§18.17). Separate productions can reuse a label, and a hierarchical name from outside the code block cannot reach it;
- the header of a `for` and a `foreach` declare their variables for the body;
- a `for` that declares no variable opens no scope, and the names of its header and of its statement are resolved where it is written (§12.7.1, §23.9).

**Read by**

- `walk_statements`

**Tests**

- `tests/name_resolution.rs::a_named_block_is_a_scope_and_a_name`
- `tests/name_resolution.rs::a_label_of_a_statement_is_a_name_a_disable_uses`
- `tests/name_resolution.rs::a_name_in_a_labelled_statement_is_reported_once`
- `tests/name_resolution.rs::the_names_in_an_action_block_of_an_assertion_item_are_resolved`
- `tests/name_resolution.rs::a_block_in_an_action_block_of_an_assertion_item_is_a_scope_and_a_name`
- `tests/name_resolution.rs::a_labelled_assertion_item_owns_the_scopes_of_its_actions`
- `tests/name_resolution.rs::randsequence_code_blocks_keep_their_labels_local`
- `tests/name_resolution.rs::a_for_loop_header_declares_its_variables_for_its_body`
- `tests/name_resolution.rs::a_for_loop_header_declares_the_variables_of_each_of_its_declarations`
- `tests/name_resolution.rs::the_names_of_a_for_loop_that_declares_no_variable_are_resolved`

### §12.6

**Rules**

- Each non-default arm of a pattern-matching `case`, `casez` or `casex` has its own scope. The arm's `&&&` guard and statement can use the variables its pattern binds. A nested block can declare its own names.
- In an `if` or conditional expression, each successful `matches` term brings its pattern variables into scope for subsequent `&&&` terms and the true branch. The false branch and the next statement use the enclosing scope.
- Structure and tagged patterns bind variables recursively. A constant expression in a pattern is read where the match is written.
- A pattern variable has the members of the part of the matched value it binds. For a variable or field, each instance uses the type arguments of its receiver and the dimensions left after selection. A match on an associative-array iterator's `index` binds a value of the key type. An element index consumes a dimension and a slice keeps it. Selecting bits of a packed element leaves no fields.
- A pattern variable hides an array method iterator, a crossed coverpoint or a coverpoint bin's `item` of the same name. Other names in the filter keep their enclosing bindings.

**What is not resolved**

- Checking a structure key or a tagged member against the type of the matched value requires type information.
- For other matched expressions, such as calls and casts, member checks are deferred to typing. This also applies when a later pattern binds the same value again.

**Read by**

- `scoped_children`
- `match_pattern`
- `bind_pattern_types`

**Tests**

- `tests/name_resolution.rs::case_matches_bindings_shadow_only_within_their_arm`
- `tests/name_resolution.rs::nested_case_patterns_bind_variables_and_read_constants`
- `tests/name_resolution.rs::matches_predicates_expose_bindings_to_later_terms_and_the_true_branch`
- `tests/name_resolution.rs::matches_bindings_are_absent_before_the_match_and_on_false_paths`
- `tests/name_resolution.rs::pattern_variables_keep_the_members_of_the_matched_value`
- `tests/name_resolution.rs::nested_pattern_variables_take_the_types_of_the_parts_they_match`
- `tests/name_resolution.rs::a_positional_constant_keeps_its_outer_declaration_and_cannot_retype_a_binder`
- `tests/name_resolution.rs::pattern_variables_preserve_slices_and_consume_array_dimensions`
- `tests/name_resolution.rs::pattern_variables_distinguish_packed_slices_from_bit_selects`
- `tests/name_resolution.rs::pattern_variables_in_a_generic_class_use_the_instantiated_type`
- `tests/name_resolution.rs::pattern_variables_keep_the_specialization_of_their_receiver`
- `tests/name_resolution.rs::pattern_members_follow_the_matched_value_in_each_module_instance`
- `tests/name_resolution.rs::a_pattern_in_a_module_local_class_keeps_the_class_type_parameter`
- `tests/name_resolution.rs::pattern_members_follow_different_declarations_in_the_enclosing_instances`
- `tests/name_resolution.rs::pattern_variables_bound_to_iterator_indices_keep_the_key_type`
- `tests/name_resolution.rs::an_iterator_index_pattern_uses_the_specialized_key_type`
- `tests/name_resolution.rs::array_patterns_keep_forwarded_keys_through_typedefs_and_fields`
- `tests/name_resolution.rs::matching_this_in_an_inline_constraint_binds_the_randomized_object`
- `tests/name_resolution.rs::pattern_variables_preserve_builtin_and_unknown_types_across_matches`
- `tests/name_resolution.rs::pattern_scopes_in_cross_filters_preserve_and_shadow_coverpoints`
- `tests/name_resolution.rs::a_pattern_variable_hides_the_candidate_in_a_coverpoint_filter`
- `tests/name_resolution.rs::a_pattern_variable_hides_the_iterator_of_an_array_method`

### §13

**Rules**

- Subprogram locals and ports are lexically scoped.
- Named arguments bind only to formal ports declared in the header or body.
- Hierarchical names can enter a static task or function.
- A hierarchical path to an automatic local reports its lifetime restriction.

**Read by**

- `declare_subprogram`
- `named_arguments`
- `step_member`
- `automatic_subprogram`

**Tests**

- `tests/name_resolution.rs::a_function_declares_its_ports_and_its_locals`
- `tests/name_resolution.rs::static_subprogram_locals_are_reachable_only_through_their_scopes`
- `tests/name_resolution.rs::an_automatic_subprogram_local_cannot_be_reached_hierarchically`
- `tests/name_resolution.rs::a_subprogram_local_can_override_the_default_lifetime`
- `tests/name_resolution.rs::named_subprogram_arguments_exclude_locals`

### §23.2.2.3, §25.3, §25.5, §25.7

**Rules**

- An interface port declares its interface and its modport, in a header (`bus.slave b`) or in a body (`bus.slave p;`);
- a member behind a modport is declared in the modport, a subprogram imported in it, a parameter reachable;
- an unknown modport and an unknown interface are reported.
- Explicit modport aliases have their own declarations, with backing expressions bound in the interface scope.
- An interface type and its port may share a name.
- Modport signal, imported subprogram and clocking names bind to interface declarations.
- A repeated port identifier is diagnosed at its second occurrence.
- See the modport probes below.

**What is not resolved**

- Resolving a subprogram supplied by a connected module and checking its prototype require connection elaboration.

**Read by**

- `declare_port`
- `define_modport`
- `resolve_types`
- `step_member`

**Tests**

- `tests/name_resolution.rs::an_interface_port_declares_its_interface_and_its_modport`
- `tests/name_resolution.rs::a_member_behind_a_modport_is_declared_in_the_modport`
- `tests/name_resolution.rs::a_subprogram_behind_a_modport_is_imported_in_the_modport`
- `tests/name_resolution.rs::a_parameter_of_an_interface_is_reachable_through_a_modport`
- `tests/name_resolution.rs::a_member_of_an_interface_port_without_a_modport_is_declared_in_the_interface`
- `tests/name_resolution.rs::an_unknown_modport_is_reported`
- `tests/name_resolution.rs::an_unknown_interface_type_is_reported`
- `tests/name_resolution.rs::an_interface_port_declared_in_a_body_names_its_interface`
- `tests/name_resolution.rs::a_modport_of_an_interface_is_a_name_of_its_scope`
- `tests/name_resolution.rs::a_bad_modport_allows_resolution_to_continue`
- `tests/name_resolution.rs::ansi_data_ports_inherit_the_direction_and_type`
- `tests/name_resolution.rs::continuation_ports_inherit_the_interface_and_modport`
- `tests/name_resolution.rs::modport_aliases_bind_in_the_modport_and_the_backing_expression_binds_in_the_interface`
- `tests/name_resolution.rs::an_interface_type_and_its_port_can_share_a_name`
- `tests/name_resolution.rs::modport_items_bind_to_the_interface_declarations`
- `tests/name_resolution.rs::modport_diagnoses_duplicate_and_unresolved_items_at_the_name`

### §25.8, Clause 27

**Rules**

- Hierarchical paths reach interface instances through generate blocks and through a module instance’s interface port.
- Unpacked interface instance arrays and interface port arrays require one single-element index per unpacked dimension before member lookup.

**Read by**

- `declare_var`
- `resolve_types`
- `step_member`

**Tests**

- `tests/name_resolution.rs::an_interface_instance_declared_in_a_module_is_an_instance`
- `tests/name_resolution.rs::a_type_that_is_not_an_interface_declares_a_variable`
- `tests/name_resolution.rs::an_interface_instantiated_in_a_generate_block_is_reached_through_the_block`
- `tests/name_resolution.rs::instance_arrays_and_interface_port_arrays_require_an_index`
- `tests/name_resolution.rs::hierarchical_descent_requires_one_single_index_per_dimension`

### §25.3.3, §25.5.3

**Rules**

- A generic `interface` port has, in each instance of the element that declares it, the interface its connection gives it there, named or at the position of the port (§23.3.2.1): an instance of an interface, a modport of one, or an interface port of the instantiating element, which is followed to its own connection in the enclosing instance.
- A member is read in the interface each instance connects, so one name may be declared in some instances and not in others, and one an instance lacks is reported in that instance.
- A modport the port declares, or one the connection names, restricts the members, and an interface without a modport the port declares is reported at the connection.
- An implicit `.name` or `.*` connection is reported at the connection, and a port nothing is connected to, a blank positional connection included, is reported where its member is read, naming the instances.
- A hierarchical actual through a local instance reads its port in each enclosing instance.
- A forwarded typed port carries the modport selected at its connection, including its aliases and member restrictions.
- A connection that names a modport names the one the port declares, and another is reported at the connection, a port forwarded through a port included (§25.5).
- Forwarding a port of the connected interface follows the binding on that interface instance.
- A cycle with no supplying interface is reported once at a connection in the cycle.
- An upward name reaches a generic port of an enclosing instance.
- See the interface port probes below.

**Read by**

- `connection`
- `port_binding`
- `generic_port`
- `classify`
- `follow_each`
- `step_member`

**Tests**

- `tests/name_resolution.rs::a_generic_interface_port_has_the_interface_its_connection_names_in_each_instance`
- `tests/name_resolution.rs::a_member_a_connected_interface_lacks_is_reported_in_that_instance`
- `tests/name_resolution.rs::a_generic_interface_port_passes_its_interface_down_through_ports`
- `tests/name_resolution.rs::a_generic_interface_port_connected_on_to_an_open_port_is_reported_at_its_use`
- `tests/name_resolution.rs::a_modport_a_generic_interface_port_names_is_read_in_the_connected_interface`
- `tests/name_resolution.rs::a_modport_the_connection_names_restricts_a_generic_interface_port`
- `tests/name_resolution.rs::a_generic_interface_port_takes_no_implicit_connection`
- `tests/name_resolution.rs::a_generic_interface_port_no_connection_gives_an_interface_is_reported_at_its_use`
- `tests/name_resolution.rs::an_instance_in_a_generate_block_connects_a_generic_interface_port`
- `tests/name_resolution.rs::an_upward_name_reaches_a_generic_interface_port_of_an_enclosing_instance`
- `tests/name_resolution.rs::a_generic_interface_port_connected_by_position_has_the_interface_at_its_position`
- `tests/name_resolution.rs::the_examples_of_the_standard_connect_a_modport_to_a_generic_port_by_position`
- `tests/name_resolution.rs::a_hierarchical_actual_reports_a_missing_modport_in_its_enclosing_instance`
- `tests/name_resolution.rs::a_forwarded_typed_port_keeps_the_modport_selected_at_its_connection`
- `tests/name_resolution.rs::a_forwarded_interface_member_uses_its_connected_instance`
- `tests/name_resolution.rs::circular_interface_connections_report_once_at_the_actual`
- `tests/name_resolution.rs::a_connection_names_the_modport_the_port_names`

### §25.3, §23.3.2.1, §23.3.3.5

**Rules**

- The expression connected to an interface port, generic or not, by name or at the position of the port, is an instance of an interface, a modport of one, or an interface port of the instantiating element;
- anything else is reported at the expression.
- A port that declares an interface takes that interface only (§23.3.3.4), in each instance of the instantiation.
- A scalar port takes one element of an instance array, selected by one index per dimension.
- An array port can take a whole array or a subarray selected by leading indices, with as many dimensions as the port declares: a single index consumes a dimension and a range select keeps it, by position as by name, for an implicit `.name` connection and for an array port forwarded through a port;
- an actual with another number of dimensions is reported at its last name, naming the instances unless all of them are connected so.
- Each dimension of an array port has the size of the dimension of the actual it corresponds to (§23.3.3.5): the size of a dimension is the value of its constant expression in the instance, a parameter overridden there included, and that of a range select is the size the range selects;
- each iteration of a loop that repeats the instantiation is compared with its own sizes, and one that differs is reported at the last name, naming the instances unless all of them are connected so.
- An array of instances takes one element or subarray of an interface array to each of its instances, or the whole actual to each where it has the dimensions of the port (§23.3.3.5): the leading dimensions it takes are as many as the instance array has and have the sizes of its own, read as an array port's are, and another number or size is reported at the actual, naming what the instance array and the port take.
- A range select on the actual names every element of its dimension from the lowest index to the highest, and each shall be a legal index of that dimension (§23.6): a select that reaches past its dimension is reported at the select, with the legal indices and the offending endpoint.
- This holds for a constant range `[left:right]` and for an indexed range `[base+:width]` or `[base-:width]` (§11.5.1), including when the endpoint exceeds the integer limits of the elaboration plan.
- The width of an indexed range must be positive (§11.5.1).
- A known zero or negative width is reported at the width expression independently of whether its base or the declared dimension can be evaluated.
- These checks run in each instance that reads the name and report the first iteration of a generate loop that fails.
- A range select before a modport is refused, and a loop generate block takes none.
- Each index requires a dimension on the actual.
- The connection can specify a modport of the selected element or array (§25.5).
- Any select written on the modport name is reported at the select.
- A hierarchical reference to an interface shall refer to an interface instance and shall not resolve through an arrayed instance or a generate block: such an actual is reported at the name it resolves through, whichever index selects the element of the array, by position as by name, for a generic port as for one that declares its interface.
- A reference through what is neither is accepted, and one to what is not an interface keeps its own diagnostic.
- A modport of an interface instance array selects a view of the array;
- the reference does not resolve through it.
- Each dimension of an array of interface ports is an unpacked dimension, a constant range or a constant expression (A.2.5): unsized, associative-array and queue dimensions are reported at the bracketed text, so that each dimension has a size to compare.
- A class name, including a package-qualified class name, denotes an associative-array index type (§7.8).
- See the interface port probes below.

**What is not resolved**

- A dimension whose constant expression the elaboration plan cannot read, one naming a parameter of a package or of `$unit`, is not compared, nor is a bound of a range select that the plan cannot read.

**Read by**

- `connection`
- `classify`
- `suits`
- `through`
- `array_at`
- `arrayed`
- `check_interface_connection`
- `different_sizes`
- `check_port_dimensions`
- `range_ends`

**Tests**

- `tests/name_resolution.rs::an_expression_that_is_not_an_interface_cannot_be_connected_to_an_interface_port`
- `tests/name_resolution.rs::a_typed_interface_port_takes_its_own_interface_only`
- `tests/name_resolution.rs::a_generic_port_connected_to_a_typed_port_is_checked_against_its_interface`
- `tests/name_resolution.rs::an_interface_instance_array_is_connected_to_an_interface_port_by_its_index`
- `tests/name_resolution.rs::an_expression_that_is_not_an_interface_cannot_be_connected_by_position`
- `tests/name_resolution.rs::an_attributed_positional_connection_reports_the_invalid_expression`
- `tests/name_resolution.rs::parentheses_preserve_the_interface_actual`
- `tests/name_resolution.rs::a_select_on_a_modport_is_reported_at_the_select`
- `tests/name_resolution.rs::an_interface_array_can_connect_through_its_modport`
- `tests/name_resolution.rs::an_array_port_reports_the_first_excess_index_on_an_interface_actual`
- `tests/name_resolution.rs::an_array_port_can_select_the_modport_of_an_interface_array_row`
- `tests/name_resolution.rs::a_hierarchical_actual_that_resolves_through_an_arrayed_instance_is_refused`
- `tests/name_resolution.rs::a_hierarchical_actual_that_resolves_through_a_generate_block_is_refused`
- `tests/name_resolution.rs::a_hierarchical_actual_through_what_is_neither_is_accepted`
- `tests/name_resolution.rs::what_is_not_an_interface_keeps_its_diagnostic_through_an_arrayed_instance`
- `tests/name_resolution.rs::an_interface_port_array_takes_an_actual_with_as_many_dimensions`
- `tests/name_resolution.rs::the_dimensions_of_an_array_port_are_compared_for_every_connection`
- `tests/name_resolution.rs::each_dimension_of_an_array_port_has_the_size_of_the_actual`
- `tests/name_resolution.rs::the_size_of_an_array_port_dimension_is_compared_in_each_instance`
- `tests/name_resolution.rs::a_dimension_the_elaboration_plan_cannot_read_is_not_compared`
- `tests/name_resolution.rs::an_interface_port_array_declares_the_size_of_each_dimension`
- `tests/name_resolution.rs::an_interface_port_array_rejects_associative_and_queue_dimensions`
- `tests/name_resolution.rs::an_interface_port_dimension_is_classified_by_the_name_it_resolves_to`
- `tests/name_resolution.rs::an_interface_array_is_distributed_over_an_array_of_instances`
- `tests/name_resolution.rs::a_mismatch_between_an_interface_array_and_an_array_of_instances_is_reported`
- `tests/name_resolution.rs::a_range_select_on_an_interface_actual_is_compared_with_its_dimension`
- `tests/name_resolution.rs::a_range_select_on_an_interface_actual_is_compared_in_each_instance_and_iteration`
- `tests/name_resolution.rs::an_indexed_range_on_an_interface_actual_checks_indices_at_integer_limits`
- `tests/name_resolution.rs::an_indexed_range_on_an_interface_actual_requires_a_positive_width`
- `tests/name_resolution.rs::an_indexed_range_on_an_interface_actual_checks_width_without_known_bounds`
- `tests/name_resolution.rs::a_range_select_with_an_unevaluated_operand_still_checks_its_known_endpoint`

### §25.9, §25.5

**Rules**

- A virtual interface is a variable that represents an interface instance, declared `virtual [interface] bus [. m] name`: the declaration makes no instance of the interface, and the components of the interface are reached through it by name, a parameter included, as they are through an instance;
- a name the interface does not declare is reported at the member, naming the interface.
- It is read the same way in a module, in a package, in a class property, as an argument of a subprogram, as the result of a function, through a typedef (§6.18) and as an element of an array.
- The modport its type selects is part of its type, so a member is reached through it as through an interface port that names the modport (§25.5): a net, a variable or a port the modport lists, a task or a function it imports or exports, a clocking block it names, an alias it declares, and any other member of the interface.
- For both a variable and a function result of type `virtual bus.m`, reading a member that `bus` declares outside `m` reports the error at the member and names `m`.
- A modport the interface does not declare is reported at the modport.
- The name a virtual interface type writes shall be an interface's (A.2.2.1): a module, a program, a class, a typedef or a type parameter is reported at the name.
- A virtual interface shall not be used as a port, as an interface item or as a member of a union, which is reported at the declaration;
- a member of a struct is allowed.
- A virtual interface is not connected to an interface port, being a variable (§25.3).
- The components reached through a virtual interface are used in procedural statements alone (§25.9): one read or written in a continuous assignment, a net declaration assignment, a port or gate terminal connection (§23.3.3) and a procedural `assign` or `force` (§10.6) included, or in the sensitivity list of an `always` procedure, the event control written before its statement, is reported at the member.
- Wherever `@*` or `@(*)` introduces a statement, its implicit sensitivity list holds the nets and variables that statement reads (§9.4.2.2). The list excludes wait conditions, explicit event expressions, write-only targets, parameters, methods, the initializers of static variables declared in a block (§6.21) and array, bit or type queries that need only the type of their operand (§20.6, §20.7): among them the left or low bound and the direction of a dynamic array or a queue, and a dimension of its elements, when the dimension is written as a literal. The initializer in a `for` loop header counts (§12.7.1). A task or function reads its `input` and `inout` actuals. Its `output` destinations (§13.5.1) and the targets of `release` and `deassign` (§10.6) are excluded. A read in the body of a wait or in a target index counts. A checker instance can take the component as an actual (§17.3).
- The inferred lists of `always_comb` and `always_latch` hold the nets and variables the procedure reads, without what it also writes, anywhere in it or in a function it calls, by longest static prefix (§9.2.2.2.1, §9.2.2.3, §11.5.3): a component read is reported unless the procedure writes all of what is read. Only an integer literal is read as the value of an index; any other index is taken as possibly selecting the same part, so it reports nothing against a write of a part. An `output` or `inout` actual is written; the body of a task is not read for writes (§9.2.2.2.1). A write counts when its first name is the declaration the read's first name is. The list also holds what a function the procedure calls reads, the functions that one calls in turn included, without what the function declares, its formals included; it is reported at the member in the function, once. The calls followed are those that name a function, simply or after `::`, as for the writes, a method of a class called without parentheses included (§13.5.5). The body of a method declared outside its class is the one followed (§8.24), and a default argument is read only where a call uses it (§13.5.3). Verilator 5.054 accepts a component read in these procedures, which §25.9 prohibits.
- An instance the interface declares is reached through a virtual interface by its definition, as a virtual interface denotes no one instance of it. An element of an instance array it declares is reached the same way once indexed, `vo.sub[0].x`; a missing index, one too many and a range select before a member are reported. Verilator 5.054 reads `vo.sub.x` and refuses `vo.sub[0].x`, `Member 'sub' not found in interface`.

**What is not resolved**

- Whether two virtual interface types are the same, the parameters of the interface included, and so whether one may be assigned to the other, needs the type system (§25.9, §6.22.3).
- A component of a virtual interface is not reported when `always_comb` or `always_latch` reads it only through a function called by a hierarchical name or as a method of an object (§9.2.2.2.1).
- In `always_comb` and `always_latch`, a write by a function called through a hierarchical name, or by a method of an object, is not seen, nor is one a called function makes through a virtual interface argument of its own, so a component written only that way and read in the procedure is reported. So is one read in whole whose every bit is written by selects, or read as a member of a union another member of which is written, both of which need the types.
- An index of an instance array the interface declares is not compared with the bounds of the array when it is reached through a virtual interface: `vo.sub[5].x` of `sub[2]` is read.
- A virtual interface of an interface that contains a hierarchical reference or a port that references another interface is not reported (§25.9), which needs elaboration.

**Read by**

- `declare_virtual_interfaces`
- `virtual_interface_of`
- `virtual_member`
- `value_member`
- `modport_reaches`

**Tests**

- `tests/name_resolution.rs::a_virtual_interface_is_a_variable_with_the_components_of_its_interface`
- `tests/name_resolution.rs::a_modport_a_virtual_interface_selects_is_part_of_its_type`
- `tests/name_resolution.rs::a_modport_the_interface_does_not_declare_is_reported_at_its_name`
- `tests/name_resolution.rs::a_virtual_interface_is_read_through_a_typedef`
- `tests/name_resolution.rs::a_virtual_interface_is_read_as_a_class_property_and_a_subprogram_argument`
- `tests/name_resolution.rs::a_virtual_interface_is_not_a_port_an_interface_item_or_a_union_member`
- `tests/name_resolution.rs::a_virtual_interface_names_an_interface`
- `tests/name_resolution.rs::an_instance_the_interface_declares_is_read_through_a_virtual_interface`
- `tests/name_resolution.rs::a_virtual_interface_is_not_connected_to_an_interface_port`
- `tests/name_resolution.rs::a_component_of_a_virtual_interface_is_not_continuously_assigned_in_a_procedure`
- `tests/name_resolution.rs::a_component_of_a_virtual_interface_is_not_in_an_implicit_sensitivity_list`
- `tests/name_resolution.rs::an_implicit_event_control_checks_only_its_controlled_statement`
- `tests/name_resolution.rs::a_wildcard_event_control_reads_inputs_inouts_and_output_indices`
- `tests/name_resolution.rs::a_wildcard_event_control_uses_the_formal_at_each_call_site`
- `tests/name_resolution.rs::a_wildcard_event_control_excludes_release_and_deassign_destinations`
- `tests/name_resolution.rs::a_wildcard_event_control_reads_what_initializes_a_for_loop`
- `tests/name_resolution.rs::a_wildcard_event_control_sizes_a_query_in_each_instance`
- `tests/name_resolution.rs::a_wildcard_event_control_reads_the_queried_dimension_of_a_queue`
- `tests/name_resolution.rs::a_component_of_a_virtual_interface_is_not_in_an_inferred_sensitivity_list`
- `tests/name_resolution.rs::what_an_always_comb_or_always_latch_writes_is_not_in_its_sensitivity_list`
- `tests/name_resolution.rs::what_a_called_function_writes_is_not_in_the_inferred_sensitivity_list`
- `tests/name_resolution.rs::what_a_called_function_reads_is_in_the_inferred_sensitivity_list`

### §6.19, §6.20, §7

**Rules**

- Struct and union members follow declared types through nested aggregates, including inline types, package-qualified types and typedef aliases.
- Type parameters bind in type positions.
- Nets, subprogram arguments and explicitly typed parameters retain their declared aggregate members.
- A ranged enum name declares one literal for each numeric suffix (§6.19.2). `A[2]` declares `A0` and `A1`. An inclusive range such as `B[4:2]` declares `B4`, `B3` and `B2` in that order. A package that declares the enum exposes each literal for import.
- The bounds must be known, nonnegative integral numbers (A.2.2.1). A zero count is reported at the range. A duplicate name is reported at the conflicting declaration.
- Enum literals are declared in the scope of the enum type declaration, so selecting a literal through a value of an enum type declared outside a class produces a diagnostic at the literal.
- The diagnostic suggests a visible bare literal, identifies its declaring scope when qualification is needed, or reports that the enum lacks the literal (§6.19).
- A class lets an instance of it qualify the names of an enum the class declares (§8.5).
- A typedef names a type and no object (§6.18), so a member is not read through `.` after the name of a type, of a struct, of a union or of an enum, at `$unit`, through an import, in a method of a class, after a chain of typedefs or after a scope qualifier that names the type;
- a value of the type reads its members.
- The resolver recognizes the built-in methods of a string and of an enum value by the names the typing layer reads them by, and diagnoses unrecognized array methods.
- A built-in method is recognized by its name alone only on a receiver whose members are not all known; on a value whose members lack it, a class object, a class whose base classes lack it too, a struct, a union, an enum value, a covergroup, a coverpoint or a virtual interface, it is reported at the method as a member the value does not have is. `strlen` and `puts` are methods of no built-in type (§6.16) that a class can declare, so a call of either is reported on a value known to be of a built-in type, whose keyword its declaration, a typedef or a local type parameter writes.
- All six enum methods resolve on an enum value with or without parentheses, even when a literal has the same name (§6.19.5).
- A member, a method or a select may follow the argument list of a call (A.8.1), and the result of a function has the type its header declares (§13.4.1): `make().x`, `u.f(1).g()` and `make().x.y` read the member in that type as the member of a value is read, each member of a chain in the type of the one before it.
- A member the type lacks is reported naming what the call returns;
- a task and a function declared `void` return no value, which a member after the call is reported against;
- a member that is `local` or `protected` follows §8.18;
- a named argument of a method called on a result names its formal (§13.5.2.1);
- and a result whose type a type parameter of a generic class enclosing the function gives is read in each specialization the design uses (§8.25).
- A module function’s result uses the type arguments of the instance in which the function is called (§6.20.3, §13.4.1).
- A parenthesized expression is the expression it encloses, so a member after it is read where the same member after that expression is: after `(v)`, `((v))`, `(arr[0])` or `(u1.v)` in the type of the name, and after `(make())` in the type the call returns.
- Enclosing a dotted name, a result member or a selected result in parentheses preserves its specialization and selects, as in `(b.value).x`, `(make().p).x` and `(rows()[0]).x`.
- The dotted receiver uses the type parameter bindings of the module instance where it is declared, including through a hierarchical path.
- A plain dotted name is read in each instance of the module that reads it the same way (§6.20.3): a member the name reaches through a value whose type a type parameter of the module gives, `b.value.x` where `b` is `Box#(T)` in `leaf #(type T)`, is read in the type the instantiation gives the parameter in that instance, in a function of the module as in an initial block, so a member the type lacks is reported in the instances whose type lacks it alone, as for a parenthesized or called receiver;
- a hierarchical name names the instance within the parentheses that quote the name, a chain of members after them.
- A method of a class declared in the module reads `this.v.x` and `super.v.x` with the type arguments of its enclosing module instance.
- Verilator names the same instance: it passes the read where the instantiation gives a typedef of a struct, and where the type parameter stays a reference it reports the read unsupported, `Unsupported: Member call on object`, so the standard alone decides that the member is read.
- A type name in parentheses still names no object.
- A member after a cast is read in the type the cast names (§6.24), `s_t'(y).a` and `(s_t'(y)).n.b`, as the member of a value of that type is.
- The constant cast gives the operand its own type (§6.24.2), so a member after it, `const'(v).a`, is read as one after the operand in parentheses is: after a name, a call or another cast, and a chain in it, `const'(make().p).x`, as the chain in parentheses is.
- The parentheses and the constant casts around a chain change only its spelling, in either order and any number, `(const'(make().p)).x`, `const'((make().p)).x` and `(const'(const'(make().p))).x`, which a diagnostic quotes as written.
- A class name and a type parameter also supply the cast type.
- A built-in type, `int'(y)`, and a literal or named size, `32'(y)` or `N'(y)`, have no member a name reads, which is reported at the member naming the cast and its type.
- A signing cast, `signed'(y)` and `unsigned'(y)`, gives the value of its operand the signedness written and keeps its size, and the clause says no more of the result than its size and its signedness (§6.24.1), so it is read as a cast to a vector of `$bits(y)` bits: a member after it, `signed'(y).a` and `(unsigned'(y)).a`, is reported as one after a size is, naming the cast and the bits of its operand.
- Verilator 5.054 gives the result that shape: for `V` an array of two 4-bit packed structs it reports `$dimensions(signed'(V))` 1, `$size` 8 and `$left` 7, where it reports the array 2, 2 and 3.
- Neither reference reads a member after the cast, Icarus Verilog 13.0 refusing the form at syntax and Verilator 5.054 at parsing, and Icarus Verilog 13.0 misreads the array itself, `$size` 8 and `$dimensions` 0, so it does not say.
- `$signed(y)` and `$unsigned(y)` return a one-dimensional packed array with the bits of `y` (§11.7). The resolver rejects member names on that result, including string and array method names, when the call supplies one positional value expression. A named argument (including one preceded by attributes), an explicit type reference or a name that declares a type, such as a type parameter or a typedef, supplies no vector for member lookup.
- Verilator 5.054 refuses the form at parsing as it refuses the cast, and Icarus Verilog 13.0 at syntax.
- Properties and methods of a returned module-local class keep those type arguments through a chain of selections, including when a class type parameter carries the returned type.
- Each method call uses its receiver’s type arguments, and a parameterless method in a call-result chain reads the members of its return type with or without parentheses (A.8.1).
- While an unpacked dimension remains, lookup recognizes array methods and reports a missing member at any other name.
- An element index consumes one dimension, including dimensions supplied through typedefs and specialized type parameters.
- A field of a packed array of structs also requires an index for each outer packed dimension;
- a further bit-select has no fields.
- Local member access compares packed and unpacked dimensions of the class type arguments, including the declared key types of associative arrays (§7, §8.18, §8.25).
- Parameterless array methods, array methods written with a `with` clause, and the default covergroup sampling method are recognized with or without parentheses (A.8.2, §19.7).
- On an array variable whose element type has members, a class or a packed struct, the unpacked dimensions the declaration or a typedef writes are read before a member of an element: a parameterless array method resolves with or without parentheses on a queue, a dynamic array, an associative array and a fixed array, the array answers it before an element member named like it, and a name that is neither is reported at the member.
- See the array method probes below.
- In a locator predicate on a call result, the optional iterator identifier or the default `item` names the current element, and its dotted members are read in the element type (§7.12).
- Each nested array predicate binds its own iterator to its receiver’s element type.
- The iterator shadows wildcard import candidates in its predicate (§26.3).
- Its `index` selects fields in a named or inline associative key type (§7.12.4).
- Parentheses preserve the iterator element and associative key types, including their selects and specializations, as in `(item).x`, `(item.index).x`, `(item.index()).x` and `(item).index.x`.
- A locator on an array cast reads the index in the associative key type of the cast array.
- Returned class objects expose `get_randstate`, `set_randstate`, `randomize`, `rand_mode` and `constraint_mode`.
- A class object exposes `srandom` as well, which is built into every object and takes the seed it is given (§18.13.3).
- Random properties and named constraints expose their respective mode methods (§18.8, §18.9).
- Where a class has an object, the methods built into every object are read after `this`, after `super` and by name, on the object of the class, as the rules of §8 below say.
- A predicate can refer to a package or class through `::` even when the iterator has the same name.
- A string method that takes no argument is recognized with or without parentheses, and one that takes an argument only when it is called (§6.16).
- An enum written as a return type declares its literals in the scope enclosing the function (§6.19).
- An upward call checks the member in every instance that resolves the callee (§23.8).
- Selections through `option` and `type_option` follow the coverage level (§19.7).
- A range select written after every unpacked and packed dimension of a receiver is indexed selects bits of its element and leaves a vector, which has no member (§11.5.1): a member or a method read after it is reported at the member, naming the receiver as written and the type it takes bits of, for a variable, an element of an array, a member, the result of a call, an iterator and a name read through an instance, and once for a value whose type a type parameter of a generic class gives.
- The selects of a name in parentheses keep their effect, as do those of members in a chain starting with a parenthesized expression or a cast.
- A range select of a packed dimension selects a subarray and keeps the dimension, so an index after it selects an element of it;
- a range select that no member follows is read.
- A hierarchical name that enters an instance of a module, an interface or a program having a type parameter reads a member of a value of the instance in the type the instantiation gives the parameter (§6.20.3, §23.3.2.1, §23.6): by position as by name, through a typedef and through an import, through a type parameter of the element that instantiates it, an element of an instance array, an instance a loop generate block repeats, a generate block of the instance and from `$root`;
- a generic interface port reads the member in the interface instance its connection gives it in that instance (§25.3.3).
- A named type given to a type parameter with packed dimensions after it, `leaf #(.T(s_t [1:0]))` and `leaf #(.T(C::TD [1:0]))`, keeps them (§6.20.3, §7.4.1), for an element and for a class: a member is read in an element of the value once each dimension is indexed, `u.v[0].a`, and reported before that, as where the value is declared with the type in place.
- A class declared in the element captures the parameters of the element and is read with the arguments of the instance, the results of its methods included.
- Each instance is read with the arguments of its own instantiation, so a member the type lacks is reported in the instances whose type lacks it and read in the others.
- What a loop index gives a value parameter in each iteration is not kept, as the static instance stands for every iteration and that denotes no one thing there (§27.4).
- A member read in the body of an element with a type parameter, in a function, a task or a procedure of the body and in a method of a class declared in the element, is read in each instantiation of the element with the arguments its own instantiation gives (§6.20.3, §23.3.2.1), in a module, an interface, a program, an instance array, an instance a loop generate block repeats and the top of the design;
- a member the type lacks is reported once for each type the parameter is given, naming the type, and a read that resolves in one instantiation resolves to that member.
- A dotted path continues from the selected member using the type of that member in the enclosing instance.

**What is not resolved**

- An enum range that declares more than 65,536 names is reported at the range, the same limit that typing enforces.
- Expression-derived types other than the type a function's header declares for the result of a call, the type of a name and the type a cast names are not computed: a member of a parenthesized operator expression, `(v + w).a`, of a modport alias expression, of the result of a call that names no function of the design, and of a result of an interface type.
- For a receiver with no known member scope, type analysis must decide which built-ins apply. This includes values of built-in types, values whose type comes from a type parameter and has no known members, and results of calls that name no function of the design. For example, `s.first()` and `s.srandom(1)` on a string and `x.len()` on an `int` resolve by name. So do `x.strlen()` and `x.puts("x")` on a value whose type is not known: one written `type(v)` (§6.23), a type parameter that can be given another type, an unresolved name, an untyped formal argument of a `let`, a property, a sequence or a checker, an index variable of a `foreach`, and a net, an event, a genvar or a parameter written with no type keyword.
- Lookup does not follow a class base that is a type parameter (§8.25), and an `extends` clause that names a type parameter of a scope around the class, or no class, is reported there. A call of a built-in method name on a class with a base bound to no class, itself or through an ancestor, adds no diagnostic. On `class D #(type T = A) extends T`, the resolver accepts calls such as `d.len()` even when `A` lacks the method. The call fallback also preserves `d.strlen()` and `d.puts("x")`, which can name user-defined methods of the base. Bare reads such as `d.len` and `d.size` still require a declared member.

**Read by**

- `member_of_value`
- `member_after_type`
- `resolve_type_members`
- `inline_members`
- `result_member`
- `returned_member`
- `return_type`
- `parenthesized_receiver`
- `named_receiver`
- `cast_receiver`
- `constant_cast_receiver`
- `enclosed_chain`
- `cast_member`
- `bits_selected`
- `follow`

**Tests**

- `tests/name_resolution.rs::a_member_of_a_value_is_read_through_the_type_its_declaration_names`
- `tests/name_resolution.rs::a_member_is_not_read_after_the_name_of_a_type`
- `tests/name_resolution.rs::a_value_of_an_enum_type_declared_outside_a_class_has_no_member`
- `tests/name_resolution.rs::enum_methods_with_and_without_parentheses_resolve_to_builtins`
- `tests/name_resolution.rs::enum_diagnostics_only_suggest_visible_literals`
- `tests/name_resolution.rs::a_member_a_value_does_not_have_is_reported`
- `tests/name_resolution.rs::a_call_of_a_builtin_method_is_not_a_name`
- `tests/name_resolution.rs::builtin_methods_are_reported_on_a_value_whose_members_lack_them`
- `tests/name_resolution.rs::builtin_methods_a_receiver_does_have_still_resolve`
- `tests/name_resolution.rs::strlen_and_puts_calls_resolve_on_a_value_whose_type_is_not_known`
- `tests/name_resolution.rs::strlen_and_puts_calls_are_reported_on_a_string_however_it_is_declared`
- `tests/name_resolution.rs::a_base_bound_to_no_class_adds_no_error_for_a_builtin_method_call`
- `tests/name_resolution.rs::qualified_types_and_alias_chains_keep_the_original_members`
- `tests/name_resolution.rs::nested_aggregate_members_keep_their_declared_types`
- `tests/name_resolution.rs::package_enum_literals_are_importable_with_their_declaration_identity`
- `tests/name_resolution.rs::an_unknown_array_method_is_diagnosed_at_the_member`
- `tests/name_resolution.rs::enum_ranges_declare_each_literal_in_the_enclosing_scope`
- `tests/name_resolution.rs::enum_range_errors_point_to_the_bound_or_conflicting_declaration`
- `tests/name_resolution.rs::nets_arguments_and_parameters_keep_their_declared_aggregate_type`
- `tests/name_resolution.rs::type_parameters_are_types_and_can_be_overridden_by_name`
- `tests/name_resolution.rs::a_member_of_the_result_of_a_call_is_read_in_the_type_it_returns`
- `tests/name_resolution.rs::a_member_the_result_of_a_call_does_not_have_is_reported_at_the_name`
- `tests/name_resolution.rs::a_member_of_the_result_of_a_task_or_of_a_void_function_is_reported`
- `tests/name_resolution.rs::a_member_of_the_result_follows_the_access_rules_of_its_class`
- `tests/name_resolution.rs::a_named_argument_of_a_method_called_on_a_result_names_its_formal`
- `tests/name_resolution.rs::a_member_of_a_result_whose_type_a_type_parameter_gives_is_read_in_each_specialization`
- `tests/name_resolution.rs::the_coverage_members_of_a_result_of_a_covergroup_type_are_read`
- `tests/name_resolution.rs::a_member_after_a_call_of_no_function_is_not_read`
- `tests/name_resolution.rs::a_long_chain_of_members_after_a_call_is_read_to_its_end_on_a_small_stack`
- `tests/name_resolution.rs::call_result_uses_the_receivers_type_arguments`
- `tests/name_resolution.rs::call_result_uses_the_module_instances_type_argument`
- `tests/name_resolution.rs::call_result_reports_only_the_module_instance_missing_the_field`
- `tests/name_resolution.rs::call_result_chain_uses_the_enclosing_module_instances_type_argument`
- `tests/name_resolution.rs::call_result_chain_continues_in_each_used_specialization`
- `tests/name_resolution.rs::call_result_of_a_chained_method_uses_its_return_type`
- `tests/name_resolution.rs::call_result_visibility_compares_the_returned_specialization`
- `tests/name_resolution.rs::call_result_coverage_options_check_names_and_levels`
- `tests/name_resolution.rs::call_result_of_a_parameterized_static_call_keeps_the_callee`
- `tests/name_resolution.rs::call_result_keeps_each_upward_callees_members`
- `tests/name_resolution.rs::call_result_parameterless_methods_use_their_return_type`
- `tests/name_resolution.rs::call_result_string_methods_resolve_to_builtins`
- `tests/name_resolution.rs::call_result_parameterless_builtin_methods_may_omit_parentheses`
- `tests/name_resolution.rs::array_methods_without_parentheses_resolve_on_variables_of_aggregate_arrays`
- `tests/name_resolution.rs::array_methods_of_a_variable_take_precedence_over_element_members`
- `tests/name_resolution.rs::call_result_array_methods_keep_unpacked_dimensions_of_aggregate_elements`
- `tests/name_resolution.rs::call_result_array_fields_require_a_fully_indexed_element`
- `tests/name_resolution.rs::call_result_packed_array_fields_require_an_element_index`
- `tests/name_resolution.rs::call_result_packed_struct_bit_select_has_no_fields`
- `tests/name_resolution.rs::call_result_local_access_compares_array_type_arguments`
- `tests/name_resolution.rs::call_result_local_access_compares_packed_type_arguments`
- `tests/name_resolution.rs::call_result_local_access_compares_associative_key_types`
- `tests/name_resolution.rs::call_result_locator_predicate_binds_its_iterator`
- `tests/name_resolution.rs::call_result_locator_predicate_reads_the_iterator_index`
- `tests/name_resolution.rs::call_result_locator_iterator_shadows_wildcard_candidates`
- `tests/name_resolution.rs::call_result_locator_index_members_use_the_associative_key`
- `tests/name_resolution.rs::call_result_locator_index_uses_the_specialized_key`
- `tests/name_resolution.rs::call_result_class_random_state_methods_resolve_to_builtins`
- `tests/name_resolution.rs::nested_array_predicates_bind_each_receivers_element`
- `tests/name_resolution.rs::inline_associative_index_fields_bind_to_their_declaration`
- `tests/name_resolution.rs::returned_class_randomization_methods_check_the_receiver`
- `tests/name_resolution.rs::call_result_locator_predicate_distinguishes_scopes_from_the_iterator`
- `tests/name_resolution.rs::call_result_locator_predicate_resolves_element_members`
- `tests/name_resolution.rs::call_result_locator_predicate_uses_each_element_specialization`
- `tests/name_resolution.rs::call_result_array_of_enums_exposes_enum_methods_only_on_an_element`
- `tests/name_resolution.rs::call_result_queue_methods_take_precedence_over_element_members`
- `tests/name_resolution.rs::generic_call_result_array_shape_survives_specialization`
- `tests/name_resolution.rs::call_result_associative_num_filter_and_covergroup_sample_are_implicit_calls`
- `tests/name_resolution.rs::call_result_typedef_names_no_object`
- `tests/name_resolution.rs::inline_enum_return_literals_belong_to_the_enclosing_scope`
- `tests/name_resolution.rs::a_member_after_parentheses_is_read_in_the_type_of_what_they_enclose`
- `tests/name_resolution.rs::a_member_the_value_in_parentheses_does_not_have_is_reported_at_the_name`
- `tests/name_resolution.rs::a_member_after_a_cast_is_read_in_the_type_the_cast_names`
- `tests/name_resolution.rs::a_member_the_type_of_a_cast_does_not_have_is_reported_at_the_name`
- `tests/name_resolution.rs::a_member_after_a_signing_cast_is_reported_as_a_member_of_a_vector`
- `tests/name_resolution.rs::a_member_after_a_signing_function_is_reported_as_a_member_of_a_vector`
- `tests/name_resolution.rs::a_malformed_signing_function_call_supplies_no_vector_for_member_lookup`
- `tests/name_resolution.rs::a_member_after_an_expression_whose_type_is_not_computed_is_not_read`
- `tests/name_resolution.rs::a_member_after_a_constant_cast_is_read_in_the_type_of_its_operand`
- `tests/name_resolution.rs::a_member_the_operand_of_a_constant_cast_does_not_have_is_reported_at_the_name`
- `tests/name_resolution.rs::a_member_after_a_constant_cast_of_a_chain_in_parentheses_is_read`
- `tests/name_resolution.rs::a_member_a_chain_in_parentheses_within_a_constant_cast_lacks_is_reported_at_the_name`
- `tests/name_resolution.rs::a_member_after_parentheses_names_what_the_name_in_them_denotes`
- `tests/name_resolution.rs::parentheses_preserve_the_specialization_of_a_dotted_name`
- `tests/name_resolution.rs::parentheses_preserve_module_instance_bindings_of_a_dotted_name`
- `tests/name_resolution.rs::parentheses_preserve_iterator_key_types_of_index_calls_and_cast_arrays`
- `tests/name_resolution.rs::casts_preserve_specialized_iterator_key_types`
- `tests/name_resolution.rs::parentheses_preserve_array_iterator_element_and_key_types`
- `tests/name_resolution.rs::parentheses_preserve_array_iterator_selects`
- `tests/name_resolution.rs::parenthesized_array_iterators_keep_class_specializations`
- `tests/name_resolution.rs::a_parenthesized_type_name_still_names_no_object`
- `tests/name_resolution.rs::parentheses_continue_a_member_or_select_of_a_call_result`
- `tests/name_resolution.rs::a_cast_to_a_type_parameter_uses_the_selected_specialization`
- `tests/name_resolution.rs::a_member_after_a_range_select_of_a_value_is_reported_at_the_member`
- `tests/name_resolution.rs::the_type_a_range_select_takes_bits_of_is_named_in_the_diagnostic`
- `tests/name_resolution.rs::a_member_after_a_range_select_of_the_result_of_a_call_is_reported`
- `tests/name_resolution.rs::a_range_select_alone_is_read_and_a_range_of_a_packed_dimension_keeps_it`
- `tests/name_resolution.rs::a_member_after_a_range_select_is_reported_through_each_instance`
- `tests/name_resolution.rs::a_member_after_a_range_select_is_reported_once_in_a_generic_class`
- `tests/name_resolution.rs::a_member_after_a_range_select_of_an_iterator_is_reported`
- `tests/name_resolution.rs::range_selects_preserve_their_effect_after_parentheses_or_a_cast`
- `tests/name_resolution.rs::a_member_of_a_value_of_an_instance_is_read_in_the_type_the_instantiation_gives`
- `tests/name_resolution.rs::each_instance_is_read_with_the_type_arguments_of_its_own_instantiation`
- `tests/name_resolution.rs::a_type_parameter_is_read_through_the_instance_that_forwards_it`
- `tests/name_resolution.rs::a_member_the_type_the_instance_gives_lacks_is_reported_at_the_member`
- `tests/name_resolution.rs::an_aggregate_written_in_place_at_the_instantiation_is_read_through_the_instance`
- `tests/name_resolution.rs::a_type_parameter_given_packed_dimensions_keeps_them_through_the_instance`
- `tests/name_resolution.rs::a_type_parameter_given_packed_dimensions_keeps_them_in_the_body_and_in_a_class`
- `tests/name_resolution.rs::an_instance_array_and_the_generate_blocks_of_an_instance_are_read_the_same_way`
- `tests/name_resolution.rs::an_interface_and_a_program_are_read_through_their_instances_the_same_way`
- `tests/name_resolution.rs::an_interface_port_is_read_in_the_interface_its_connection_gives_it_in_that_instance`
- `tests/name_resolution.rs::a_member_is_read_through_an_instance_from_the_instances_that_enclose_the_name`
- `tests/name_resolution.rs::a_dotted_name_is_read_in_each_module_instance_as_its_parenthesized_spelling_is`
- `tests/name_resolution.rs::class_qualified_fields_use_the_enclosing_module_instance`
- `tests/name_resolution.rs::a_member_read_in_the_body_of_an_element_with_a_type_parameter_is_read_in_each_instantiation`
- `tests/name_resolution.rs::a_member_read_in_the_body_is_reported_in_the_instantiations_whose_type_lacks_it`

### §8, §6.21, §8.7, §8.10, §8.12, §8.18, §8.21, §8.25, §8.25.1

**Rules**

- A member of a class variable is read in its class and its base classes;
- `this` and `super`;
- the base class of an `extends` clause.
- Unqualified names in methods search base-class members before enclosing lexical scopes (§8.15), including when an earlier wildcard import supplies the base class.
- A method is found before its declaration in the class body, as a task or a function may be, by a call, through `this` and in a default argument (§13.7, §23.8.1).
- A nested class is a member of the outer class: it is declared in the scope of the outer class by its simple name and is named through it outside, `C::D`, as a type, as a base class and in a declaration outside the class (§8.23).
- A nested class has no handle to an instance of its outer class, so a bare name of a non-static property of the outer class, read in the nested class, is reported at the name;
- a static property by name and a property through a handle are not (§8.23).
- The class-item qualifier `static` can precede `function`, `task` or a property declaration (§8.9, §8.10).
- It can also follow `const` in a constant property (A.1.9).
- In `function static`, `task static` and `var static`, the keyword specifies a lifetime (§6.21), so a bare reference to the instance member is reported.
- A method of a class declared with that lifetime, `function static` or `task static`, is reported at the lifetime (§6.21).
- A method declared outside its class, `function C::m`, gives its body to the `extern` prototype `m` of `C` (§8.24): the names of the body are read in the class, then in the scopes that enclose it.
- The declaration shall follow the class, be in the scope of the class, be of the kind of the prototype and match its argument names and directions.
- A method of a nested class is defined in the scope that declares the nested class, `function int D::m` inside `C` after `endclass` of `D`;
- `function int C::D::m` after both classes is outside that scope and is reported at the declaration.
- The class is named where the declaration is (§26.2, A.1.4, A.2.2.2): through the class that declares it, `function int C::D::m()` in `C` after `endclass` of `D`, and through its package, `function int pk::G::f()` in `pk`;
- in another scope than the package it is reported at the declaration, naming the class.
- A class the compilation unit declares is named through `$unit`, `function int $unit::G::f()` in the compilation unit (§3.12.1, A.1.9), as through a package: in another scope than the compilation unit, through `$unit` alone and through a name the unit does not declare as a class, the declaration is reported there.
- Each name before the last is a class declared in the class before it, and the last names the prototype.
- The type before the name of the method is read in the scope of the declaration, so a type the class declares is written in the scope of the class, `function C::T C::f()`;
- the arguments and the body are read in the class (§8.24, A.1.4, A.2.2.2).
- Escaped and simple spellings of the same argument name match (§5.6.1).
- A repeated default must be syntactically identical and its corresponding names must resolve to the same declarations.
- A constraint declared outside its class, `constraint C::k { ... }`, gives its block to the prototype of `C`, `extern constraint k;` or `constraint k;` (§18.5.1): the names of the block are read in the class, then in the scopes that enclose it, as those of a constraint written in the class are, and the block declares no name in the scope it is written in.
- The declaration follows the class, is in the scope of the class and names it as a method declared outside its class does: by its bare name, parameterized or not, in the class that declares a nested class, through its package and through `$unit`.
- One that breaks these rules, one for a constraint the class does not declare, one for a constraint with its block in the class or a pure one (§18.5.2) and a second one for a prototype are each reported once, at the qualified name, and the names of the block are then not read.
- `static` is written on both the prototype and the external block, explicit or implicit form alike, or on neither (§18.5.11): a block that differs is reported in the same way.
- A second definition or a mismatch is reported at the external declaration.
- An `extern` prototype that no declaration outside the class completes is reported once, at its name: a method (§8.24) and a constraint (§18.5.1), whether or not anything uses the class.
- The implicit form of a constraint, `constraint k;`, is then an empty constraint and is accepted (§18.5.1).
- A refused declaration that names the class and the member of a prototype stands for it, so one mistake has one report; one that names another member or another class, a derived one included, leaves the prototype with its own.
- A parameterized class is specialized by a parameter assignment as a module is (§8.25): the assignment names the parameters of the class, by name or at the position among overridable header parameters (skipping local parameters), so a name the class does not declare, a local parameter, an assignment past the last parameter and a value given to a type parameter are reported.
- The unadorned name of a class denotes its default specialization, which a class lacks when a parameter of its header has no default value and no assignment gives it one, including an empty named override.
- A missing required parameter is reported at the type, including a nested type argument or an explicitly specialized scope prefix.
- A member of a value whose declared type is a type parameter is read in the specialization that gives the parameter its type, by name, by position, through a typedef, through a specialization of another parameterized class and through the default type of the parameter.
- Qualified type arguments and defaults retain their class, dependent defaults use the specialization, and an explicit built-in or inline type replaces a class default.
- A member that type lacks is reported at the member.
- A member read in the generic class itself through a value whose declared type is its type parameter, or a typedef of one, and a `new` initializing such a property or assigned to it by name, are read in each specialization of the class the design uses (§8.7, §8.25): a specialization whose type lacks the member, hides it (§8.18) or cannot be constructed from there is reported at the member or at the `new`, naming what the parameter is given there, and a class no specialization of which is used is not read.
- Specializations named by function return types, nested class type arguments, concrete base clauses, selected module type arguments, and type queries such as `$typename(Box#(T))` and `$bits(Box#(T))` are checked too.
- The names after such a member in a dotted path are read after it in each specialization, `item.inner.x` after the held `item.inner`, and a member read through a handle whose type is a specialization written with a type parameter of the class is held with the handle's path, `Box #(T) b; b.item.x` (§8.25): in each specialization of the class the design uses, one a base class of the class the path is written in supplies included, a method called through the path with its named arguments, a member after the call (§13.5.2.1, §13.4.1), a `new` assigned through the path (§8.7) and the iterator of a locator called through it (§7.12.1) are read as well;
- a member the type lacks is reported once, without naming the specialization, and the path stays one reference, to what its last name denotes in the first specialization that resolves.
- A path whose first name is a type parameter, `T::new` and `T::P`, is read in each specialization of the generic class it is written in that the design uses, and in each instantiation of a module, from the class the parameter is given there (§8.25, §8.25.1, §6.20.3), as the path is read from a class named by its name: `T::new` constructs an object of that class (§8.8), which shall not be abstract (§8.21, §8.26.5) and whose constructor is called under §8.18;
- a class parameter, a static member, a nested class and a member inherited from a base are reached, a member that is not static is reported (§8.10), so is one the class lacks and one declared `local` (§8.18), and the named arguments of a call are checked against the method each specialization selects;
- a report is made once for each class the specializations give, a type that is no class is reported at the parameter, and a class no specialization of which is used is not read.
- A type parameter of a package, or of the compilation unit (A.1.1, A.1.2), is read from its default type: neither is instantiated, so nothing gives the parameter another type (§6.20.1), and the path is read once where the scope it is written in has no instantiation or specialization of its own.
- A typedef of such a parameter is another name of the type the specialization gives it (§6.18), so a path held at the parameter is held at the parameter the typedef names: `TD::P` and `TD::new` for `typedef T TD;`, through a typedef of the typedef, are read as the first name of the path is when it is the parameter itself, in each specialization or instantiation and from the default of a parameter of a package or of the unit, and a type that is no scope is reported at the typedef, naming the parameter and the type given there.
- A typedef with a dimension of its own names an array, whose element is no scope for `::`.
- A typedef of an array of a class is no scope either, nor is a typedef of that typedef: `Via` in `C::Via::TD` for `typedef Box#(B) Via[2];`, a fixed-size array, a queue, a dynamic array or an associative array, is reported at the typedef as an array type, the class scope resolution operator taking a class type (§8.23).
- It is reported wherever the path is written, as the type of a declaration, as the type an override gives a type parameter or in an expression, and whether the typedef is the first name of the path or is read after a package, a class or a type parameter;
- a value declared with such a path has no member of the class of an element.
- The members read after the value a called method returns, `T::make().x`, are read in the class it returns.
- A type parameter reached after another scope qualifier is read the same way: `Box#(V)::T` is the type the specialization written gives it, whichever specialization the design uses, through a package, a typedef of a specialization, a class derived from the one that declares the parameter and the class that declares a nested class, and `Box::T` written in `Box` names the current specialization, so the names after it are read in each specialization the design uses, as a type written through it is;
- a type that is no scope is reported at the parameter naming the type, and the unadorned name outside the class keeps its one report at the class name.
- A typedef of the parameter is reached after `::` the same way: `Box#(C)::TD::P` in the class the specialization written gives, `Box::TD::P` written in `Box` in each specialization used, and the typedef a class derived from the one that declares the parameter inherits, or a class nested in it reads, in the specialization the `extends` clause supplies.
- A type named through a type parameter and given to a type parameter of an instantiation, `.U(T::TD)` in `m #(type T)`, is read in each instantiation of the element that writes it: it is the type `TD` names in the class that instantiation gives `T` (§6.20.3), by name as by position, through a typedef, a nested class and a type parameter that is itself given through one, so a member of a value of that type is read in the instance of the instantiated element with the arguments its own instantiation gives;
- a value so named is reported as not a type, once for each distinct report, and is no target of the override in the instantiations that refuse it.
- When the override ends at a nested class, as in `.U(T::Inner#(A))`, the child receives that class specialized with the argument from its enclosing instance (§6.20.3, §8.25.1).
- An empty `T::Inner#()` selects the class defaults.
- A struct, a union or an enum an argument of the path writes in place declares its members where it is written (§7.2, §6.19), and what declaring them reports, a name declared twice, is reported once at the declaration, as when the class is named without the type parameter.
- An intermediate typedef in `T::Via::TD` or class type parameter in `T::Y::TD` supplies its class specialization, including the default (§8.25.1).
- Verilator 5.054 rejects these dependent overrides at the type pin and accepts the direct spelling `C::Via::TD`.
- An alias there of an array of a specialization, by a dimension of the typedef, of a typedef it names or of the type its class type parameter is given, is reported at the alias as an array type, which is not a scope (§8.23), and the override gives the child no type;
- Verilator 5.054 refuses a typedef that declares the dimension at the alias too, and the others at the type pin.
- A nested class the path names may write a parameter assignment, `.U(T::Inner#(X)::TD)`: the type is the one `TD` names in that specialization of the class (§8.25.1), each argument given to the parameter it names, or the one at its position, in the class that instantiation selects, and read where the override is written against what the instantiation gives the type parameters there, so two specializations give two instances their own types, an argument that forwards a type parameter of the instantiating element gives what each instance of it gives that parameter, and the empty `Inner#()` gives the defaults;
- what the assignment gives wrongly is reported once, as where it is written on the name of the class.
- A name the instantiation of a `bind` directive reads through a type parameter of its target is read in the instances the directive names alone (§23.11): what another instance of the target gives the parameter is not read and is no site of the name.
- One directive whose name denotes instances of several definitions reads such a name in each of them, against the type parameter that definition declares and the class its own instances give it, whichever is declared first: the reference in the scope of each definition has what the name is there, and what two of them report alike is reported once.
- A derived class reads an inherited type parameter in the specialization supplied by its `extends` clause, including when the property itself is inherited.
- A member reference records the first resolved declaration among used specializations, and named arguments are checked against every distinct resolved method.
- Protected access compares specializations with their omitted defaults supplied.
- A module instance forwarding a class type supplies the class and its specialization from the elaborated caller.
- Any type can be supplied as a type parameter, an aggregate written in place included (§8.25): a struct or a union given to one, by name, by position, as the default, through a typedef or through a scope qualifier, declares its members in a scope of its own, as one written in a declaration does (§7.2, §7.3), and a member of a value of that type is read in it, through a field of a named type too.
- The names inside it are read where it is written, and a member it does not declare is reported at the member.
- The names of an enum given to one are declared in the scope the enum is written in (§6.19), and a value of that type has no member, as a value of a built-in type has none.
- What declaring its members reports, a field or an enum name declared twice, is reported once, where it is declared, whichever reading of the type is the first: for `typedef C#(struct packed {int z; int z;}) B` that is the `extends` or the `implements` clause of a class naming `B`, read before the type of the typedef, and the second `z` is reported as it is when no class extends `B`, however many do.
- A nested class uses the specialization of its outer class through a property, a typedef, or consecutive scope qualifiers (§8.23, §8.25.1), and as the base of an `extends` clause, `extends C#(D)::Inner` (§8.23, §8.25.1).
- A typedef of a class type is another name of that class (§6.18), so a base named through one is the class it names (§8.26): by its simple name, through a chain of typedefs, as a nested class, through its package or an import, and through the specialization of a class the typedef is declared in, `extends Outer#(D)::B`.
- A typedef of a specialization, `typedef C#(D) B`, gives the derived class that specialization: a member of a value whose type is `T` is read in `D`, and one only the default declares is reported.
- A typedef of `C#(U)` declared in a parameterized class is read in the specialization of that class, so a nested class extending it inherits the one its outer class is given.
- The base is bound before the types of the derived class are read, so a type the base declares is one the derived class declares with, and a typedef the base declares names a base class in its turn.
- A typedef of a type that is no class is reported at the `extends` clause.
- A typedef of an array of a class type names no class either (§6.18, §7.4): a fixed-size array, a queue, a dynamic array or an associative array of class handles, declared by the typedef the clause names or by a typedef on the way from it to the class, is reported at the `extends` or the `implements` clause, by the simple name of the typedef and through a class, a package or a specialization, and the clause gives the class no base (§8.13, §8.26.2, A.1.2).
- A base named by a type parameter of the header of the class that writes the clause, `class D #(type T = Via) extends T;`, is read in each specialization of the class the design uses (§8.25, §8.13): one that gives the parameter a type that is no class is reported at the name of the parameter in the clause, an array of class handles, fixed-size, a queue, a dynamic array or an associative array (§6.18, §7.4), a built-in type and a typedef of one included;
- the type is read where the class is used, as the default of the parameter or the assignment at a use, through a generic class that forwards its own parameter, by the clause of a derived class, through a package, as a type argument and in each instance of a module, and what two uses give is each said once;
- If a used specialization gives `T` an interface class, even through a typedef, a package or a forwarded parameter, a class or virtual class that declares `extends T` is reported at `T` (§8.26.2).
- A use that gives an ordinary class is accepted, and a class with no used specialization is not read.
- Outside the class and the declarations of its methods outside it, the unadorned name of a parameterized class is not a prefix of `::`: `C#()::p` and `C#(3)::p` are (§8.25.1).
- That holds wherever the name is written outside the class, by a first name, after a package, after `$unit` or after the class that declares it as a nested class, `Outer::Inner::q`;
- a typedef of the class names its default specialization.
- After the name of a class, `::` reaches a class parameter, a typedef, a nested class and a static property, function or task (§8.7, §8.10).
- The name of a class names no object, so a member is not read through `.` after it, a property that is static or a method called included, after a package and after the class that declares it as a nested class (§8.7);
- an object, `this`, `super` and `::` read the members.
- A scoped constructor creates its object (§8.8).
- A class that declares no constructor has an implicit one (§8.7), which `C::new()` names and `super.new()` names in the base class of the constructor it is written in, a parameterized base included, before a constructor a further ancestor declares;
- a constructor the base declares is what `super.new()` resolves to, and another member the base lacks after `super` is reported.
- A `super.new()` call is the first statement executed in a constructor (§8.15), after its declarations: a call a statement precedes is reported at the call, in the body of the constructor as in a block of it, in a constructor declared in its class and in one whose body is declared outside it, and within a first statement that is neither the call nor a sequential block;
- the call after the declarations is read, and so is the call first in a sequential block that is the first statement, which holds the first statement executed.
- The same clause scopes the call to the constructor: a method that is not a constructor has no first statement of a constructor for the call to be, so every call in one is reported at the call, with an argument list and without one, first in the method as after a statement, within a block and under a condition, in a function as in a task, in the class and in a body declared outside it.
- Both references refuse a call a statement precedes in such a method, and both accept the call first in one, as Icarus Verilog 13.0 accepts a call under a condition in it, so the resolver follows the standard there.
- A qualified instance member needs an implicit object of the declaring class or a derived class.
- A nested class supplies its own object (§8.23).
- The methods built into every object, `randomize()`, `srandom()` (§18.13.3), `get_randstate()`, `set_randstate()`, `rand_mode()` (§18.8) and `constraint_mode()` (§18.9), are read in a method of a class that is not static as they are on a handle: after `this` (§8.11), in parentheses or not, after `super` and by name, where they are methods of the object of the class, in a derived class, in a nested class, in a method declared outside the class and with an inline constraint (§18.7).
- They are read the same way wherever else a class has an object: in the initializer of a property that is not static, which runs while the object is constructed (§8.7), in a constraint and in a covergroup of the class (§8.11), and in the arguments the header gives the base class, which the constructor passes on (§8.17): `this` and `super` are read in those arguments, before a member the class or its base declares as before one of these methods.
- `randomize` and `get_randstate` take no argument (§18.6.1, §18.13.4), so by name too they are called without parentheses (§13.5.5), as a statement, as a value and with a member of the result after them, `get_randstate.len()`;
- a name that is assigned, triggered, disabled, iterated over by a `foreach` or written as the key of an assignment pattern is no call and is reported as declared nowhere.
- A constraint, an inline one included, does not call `rand_mode` or `constraint_mode` on the object, as a function in a constraint does not change the constraints (§18.5.12): both are reported at the name.
- By name, a top-level instance of the name is read before the built-in method (§23.8), and one without the rest of the path, as in `get_randstate.len()`, is reported at the first name it lacks, as both references do.
- The `foreach` of a constraint declares its loop variables for its body, one for each dimension it names (§18.5.8.1), in a constraint block and in an inline constraint, as the statement does: they hide a property of the class of the same name, are not visible after the loop, and one written twice is reported as declared twice, once, also where a wildcard import has the names read a second time.
- Each argument of the `randomize` built into every object names a variable of the object, so it is read in the class of the object and not where the call is written (§18.11): a property the class inherits included, through a handle, an element of an array of handles, a member, an interface instance, the result of a function and a handle in parentheses; a property of the class is bound before a variable of the caller and an argument of the method of the same name, and in a generic class each specialization the design uses reads them in the class its type parameter gives.
- A name the class declares no variable as, a member that is not a variable and an argument that is no name are reported once, at the argument; a property that is `local` or `protected` is reported as hidden (§8.18); `null` names none, and a member after `this` is read where it is written.
- The scope randomize function (§18.12) is read where it is called, after `std::` and, outside a class, without it (§26.7): a name it lists is read as any other is, `null` and an expression are reported (Syntax 18-11), and so is a list of variables after `with`; a declaration of the user named `randomize` comes first, and a package `std` of the user is what `std::` reads.
- A method the class or its base declares under the name is the one that is read, after `this`, after `super` and by name;
- after `::` the name is reported as one the class does not declare, and a name no class encloses is reported as declared nowhere.
- The names of an inline constraint of `randomize()`, `obj.randomize() with { ... }`, are searched in the class of the object being randomized first, then where the call is written (§18.7): on a handle, on an element of an array, in parentheses, after a call, as a statement, on a handle that is a member, after `this`, after `super` and by name in a method of a class that is not static;
- a property a base class declares, an enum literal, a method and a member read through a property are read in the class, each as it is after `this`, and an array method inside the constraint finds its own iterator (§7.12).
- With an identifier list, `with (a, b) { ... }`, only a name of the list is searched in the class; the list does not apply to `this`, and a name of the list that is no member of the class is reported in the list (§18.7.1).
- `this` and `super` in an inline constraint name the object being randomized and its base class, not the object of the scope the call is written in: a member the class of the object lacks is reported after `this` and after `super`, and never read where the call is written.
- `local::` is allowed in an inline constraint only (Annex A, footnote 43): it skips the class and searches where the call is written, in an enclosing scope, through a wildcard import and as `local::this`, and is reported anywhere else.
- A member the class hides is reported when the constraint is written outside the class (§8.18), and read without a report in one the class writes on its own object.
- An object whose type a type parameter gives has the names of its constraint read in each specialization the design uses (§8.25): in the class of the object where the specialization has the member, and where the call is written where it has not.
- Verilator 5.054 refuses the call on a complex expression, `super` on a handle, `local::this` and `local::` in a call on the object of its own class, which the standard allows; the resolver follows the standard.
- `rand_mode` and `constraint_mode` are not called in an inline constraint on a handle either, by name, after `this` or on a handle, as a function in a constraint does not change the constraints (§18.5.12).
- A specialized qualifier must agree with the receiver’s value and type parameters (§8.25).
- The return type before the name of a method declared outside its parameterized class is exempt too, as in `function C::T C::f()` and `function C::D C::g()`.
- An interface class shall be declared before it is implemented or extended, and neither a class nor an interface class takes a forward typedef of one: the name in the clause is reported, wherever the clause is written (§8.26.4).
- A class extends a class other than itself, and one that does not derive from it (§8.13): a class whose `extends` clause names itself is reported at the name in the clause, and a set of classes that extend one another around a cycle is reported once, at the name in the clause of the class of the set that is declared first, naming a shortest cycle through that class and then each other class of the set as being in the same cycle;
- a class that extends into the set without being in it is not reported.
- A set is reported once however many simple cycles it closes, a number that grows factorially with its classes, so the reports of a design are bounded by its classes and never by its cycles.
- Cycle detection follows every resolved base in an interface class’s `extends` list (§8.26).
- The bases of a cycle stay bound, and each walk of the base classes stops at a repeat by its own guard.
- A member declared `local` is read in the class that declares it alone, and one declared `protected` there and in a class derived from it (§8.18): after `::`, through a handle, after `this` or `super` and by name, a constructor included, `C::new()` and `super.new()` too.
- `new` and `new(...)` without a class name construct an object of the class its context names, the variable whose declaration it initializes or the value it is assigned to, through a handle's member and an element of an array (§8.7), and its call of a constructor declared there follows the same rule: a `local` one is called in its class alone and a `protected` one also in a class derived from it, a constructor declared outside its class included.
- IEEE 1800-2017 Annex A requires expressions for return values and call arguments.
- The parser reports a bare class `new` at its token in either position, including in a named argument.
- A typed constructor call, `C::new(...)`, `T::new(...)` or `super.new(...)`, is no `primary` and no `method_call_root` (A.2.4, A.8.2, A.8.4), so the parser reports a member, a method or a select written after it at the `.` or the `[`.
- A `new[...]` that allocates an array and a `new handle` that makes a shallow copy of an object (§8.12) call no constructor.
- A concrete class must implement each pure virtual function or task from its abstract bases (§8.21). An override can inherit the `virtual` qualifier (§8.20). A pure prototype in the concrete class is reported at the method name, and an inherited prototype at the concrete class name. An interface implementation diagnostic for the same prototype covers both rules.
- Verilator 5.054 accepts a virtual method override or an interface class implementation that differs from §8.20 in these ways, and Icarus Verilog 13.0 reads no class, so the standard decides: see `virtual_method_overrides_follow_the_standard_where_verilator_differs` in `tests/name_resolution_differential.rs`.
- A method that overrides a virtual method is a function where that is a function and a task where it is a task, has as many arguments, names them the same, gives them the same directions, `const ref` apart from `ref`, and gives a default to the same ones; the defaults themselves may differ (§8.20). A method that overrides an override inherits the rule, and a `local` method, a constructor and a method that is not virtual are not held to it. The method an interface class is implemented by, one a base class provides included, and a method that overrides a prototype in an interface class that extends it, are held to the prototype (§8.26). The report is at the method, and for an inherited implementation at the `implements` clause.
- The built-in argument and return types of a method shall match those of the method it overrides or implements (§8.20) and those of the `extern` prototype that a declaration outside the class completes (§8.24). Under §6.22.1, `reg` matches `logic`, `realtime` matches `real`, and `int` matches `bit signed [31:0]`. Verilator 5.054 checks the types outside the class, rejects the last pair there and accepts overrides with mismatching types. See `built_in_method_types_are_matched_as_the_standard_matches_types` in `tests/name_resolution_differential.rs`.
- Fixed dimensions match by their evaluated bounds and direction. The unpacked size `[3+1]` matches `[0:3]` (§7.4.2). Associative dimensions match when both use `[*]` or their index types match (§6.22.1, §7.8). A queue bound does not affect the match (§7.10).
- A typedef can name the argument or return type, the index of an associative array, or the whole array (§6.18, §7.8). Each alias is read where it was declared, including its packed ranges and unpacked dimensions. Two aliases of the same enum or packed struct match, while two separate declarations with identical fields do not (§6.22.1). The diagnostic shows both the written and resolved types, including dimensions added to an alias (§8.20, §8.24, §8.26).
- A type or bound in a method header can name a declaration through `$unit::`, a package or a nonparameterized class, including an alias of the class and an inherited member (§3.12.1, §6.18, §8.15, §26.6). Only the first name of a qualified path is subject to lexical shadowing. A formal named `T` cannot hide `T` in `p::T`, and an import in the body cannot hide a name in the preceding header (§6.5, §23.7.1, §26.3). See `typedef_indexes_in_method_prototypes` and `independent_lookups_in_method_headers` in `tests/name_resolution_differential.rs`.
- A bound that names a constant is read where its header is written, each name as it is declared there (§6.5, §26.3): a local parameter, and a parameter of a package or of the compilation unit, which nothing overrides (§6.20.4). The arguments of both headers of a method declared outside its class are read in the class, and the type before its name where the declaration is written (§8.24). A virtual method and the method it overrides or implements are each read in the class that declares them, a constant the class inherits included (§8.15, §8.20). The report of a type with such a bound gives what was read after what is written, `int[W]` (read as `int[0:3]`). See `named_bounds_in_method_prototypes` in `tests/name_resolution_differential.rs`.
- An object of a `virtual` class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21);
- an object of an interface class shall not be constructed (§8.26.5).
- A `new` or `new(...)` without a class name and a typed constructor call `C::new`, which constructs an object of the class its scope names (§8.8), are each reported at `new` where they construct one, wherever the class is named, by its name, through a typedef, a package, a nested class and a parameter assignment, and wherever the `new` is written;
- in a generic class the class a specialization gives a type parameter is read in each specialization the design uses, and the access to the constructor of an abstract class is not read.
- An abstract handle holds a derived object.
- A name is read in the class it is written in, a class nested in that one included, and in the body of a method of it declared outside the class.
- A `localparam` of a class is a parameter, not a `local` member, so `C::L` is read anywhere.
- A static method has no object of its class (§8.10), so a property or a method of the class that is not static is reported at the name when a static method reads or calls it by name, after `::`, after `this` or `super`, in a block of its body and in a method declared outside the class;
- the methods built into every object are methods of an object, so a static method reports them too, by name and after `this` or `super`, and so do the initializer of a static property, which is part of no object (§8.9), and a constant expression in the body of a class, such as a dimension or the value of a parameter;
- a static member, a local, an argument, a member of a handle and a constructor after `::` are not.
- The initializer of a static property is part of no object (§8.9), so a property or a method of the class that is not static is reported there too, by name and after `this`, `super` or `::`.
- Verilator 5.054 refuses such a method and accepts such a property, `static int y = x + 1;`, which the resolver refuses as there is no object to read it from.
- A name is reported once, by the first rule it breaks: a nested class without an object of its outer class (§8.23), then a static method without an object (§8.10), then access.
- A class handle of an instance of an element with a type parameter is the specialization that the instance gives its declared type (§8.25): its members and its methods are read there through a hierarchical name, a named argument of a method called on it names its formal, a member that is `local` is reported as read outside the class (§8.18), and a `new` assigning the handle, or a value whose type the type parameter gives, through the instance constructs the class that instance gives and calls its constructor under the same rule (§8.7, §8.18).
- A `new` in the body of an element with a type parameter, initializing or assigning a value whose type the parameter gives, constructs the class of each instantiation and calls its constructor under the same rule: one that is `local` in the class an instantiation gives is reported at the `new`, and the default decides where an instantiation gives nothing.
- An interface class contains only type declarations, pure virtual methods, parameter declarations and the empty item (§8.26, Syntax 8-3);
- a property, an event included (§6.17), a method that is not pure virtual, a constraint block, a covergroup, a nested class, a package import and any other item the parser reads, a net or a process, are reported at the item.
- A method of an interface class is `pure virtual method_prototype ;`: `pure` without `virtual`, a constructor, a qualifier beside the two and the two in the other order are reported at the name.
- An interface class is not nested within another class.
- It extends interface classes only and implements none;
- a class or a virtual class extends at most one other class, never an interface class, and implements interface classes only;
- a type parameter is neither extended by an interface class nor implemented (§8.26.2, §8.26.4).
- An interface class inherits the member types, pure virtual methods and parameters of every interface class it extends: through later bases at any level and unqualified in its body (§8.26, §8.26.3).
- Each pure virtual method of an interface class has a virtual method implementation in a class that is not virtual and implements it, one declared in the class or inherited from a base class: an inherited method that is not virtual provides none, the keyword `virtual` is used unless the virtual method is inherited, and a method stays virtual in the classes that override it (§8.20, §8.26).
- A virtual class that implements an interface class defines or inherits a pure virtual method prototype or a virtual method implementation of each of its methods, and a subclass implicitly implements the interface classes its base classes implement (§8.26, §8.26.7).
- Each interface class a class implements requires each of its methods, the ones it inherits from the interface classes it extends included, once;
- one method implements the method of that name of every interface class.
- The report is at the interface class in the `implements` clause, and a class that implements one through a base class is reported at its own name unless a base class is reported for the same method.
- A parameter or a type name an interface class inherits from two different interface classes, or from two specializations of one, is reported at the interface class unless it declares a parameter or a type of the name (§8.26.6.2, §8.26.6.3).
- A name a type and a method share is reported alike; methods of one name alone are not, one method implementing them all (§8.26.6.1).
- Two specializations are told apart where the resolver knows two actuals unequal: two built-in types, two constants, two typedefs of unequal types, two classes or two specializations of one, two declarations of a struct or an enum, and two types whose dimensions differ (§6.18, §8.25.1); one type written in different ways is one specialization.
- A collision that arises in one specialization of a generic interface class alone is reported at that class once, wherever the design names a specialization that has it: a class that extends it, a handle, a typedef, a class type named inside `type(...)` (§6.23), a typed constructor call, a class whose `implements` clause names it, in each specialization of that class the design uses, and an instantiation of the module the interface class is declared in, with its type and value parameters forwarded through every base (§6.20.3). The report names neither the specialization nor the instantiation.

**What is not resolved**

- Method type comparison still leaves out type parameters, class handles, inline aggregates and enums, types qualified by a generic class, typedefs that depend on those types or on elaboration, and ports whose type is completed in the body. Dimension comparisons cover constant expressions of literals, local parameters and the parameters of a package or of the compilation unit, including the length of `$sformatf("%0d", 12)`. A bound is not compared when it reads a parameter that an instantiation or a specialization may override or a constant initialized from one, an enumeration name, a name qualified by a generic class, a name the method itself declares, a name whose search passes a class with a base that is not read before it finds the name, as a specialization can give a type parameter in the `extends` clause a class that declares it (§8.15, §8.25), the hierarchical name `%m` writes, a `min:typ:max` expression, whose value the delay selection of a run gives, or the declaring time scale, as a time literal and a `%t` conversion do. A `parameter` declared in a class body or generate block is local (§6.20.4), but the resolver still treats it as overridable here. Verilator 5.054 reports a definition outside the class whose bound differs from the default of an overridable parameter the prototype names.
- Neither reference reads a method declared outside its class named through `$unit`, so that form has no agreeing reference and the standard decides.
- A method built into every object is not read after the name of the class, `C::randomize()` written in a method of `C`, which Verilator 5.054 accepts and Icarus Verilog 13.0 refuses at syntax;
- whether the standard reads it is not checked.
- The other names of an inline constraint on a handle, `q.randomize() with { x > 0; }` for a property `x` of the class of `q`, are still read where the call is written; only its loop variables are.
- A `foreach` whose header writes a bracket per dimension, `foreach (v[j][k])`, declares the name in the last bracket alone, as the statement does; the name in the bracket of the array is reported.
- §8.11 lists neither the initializer of a property nor the arguments the header gives the base class among the places for `this`, and the resolver reads it in both, as the object exists by then (§8.7) and its constructor passes the arguments on (§8.17).
- In the initializer, both references accept `int y = this.x;`, and Verilator 5.054 accepts `int y = this.randomize();`.
- In the arguments, both references accept `extends B(this.x)` and `extends B(super.bx)`, and Verilator 5.054 accepts `extends B(this.get_randstate())` and stops on an internal fault at `extends B(this.randomize())`, which is no refusal of `this`.
- Icarus Verilog 13.0 has none of the methods built into every object, so it refuses `randomize()` and `get_randstate()` in both places.
- Verilator 5.054 faults on `extends C#(D)::Inner` (`Extended class is unresolved`), so that form has no differential probe and the standard decides.
- A member read through a value whose declared type is a type parameter of the enclosing generic class, and a `new` constructing the class such a parameter gives, are read in each specialization of the class the design uses;
- what is still read in the default specialization: the own type parameters of a generic class nested in a generic one when no specialization of the nested one is used, and a read in nested generic classes, which is read from the innermost that has a used specialization.
- Verilator 5.054 passes a member that is `local` or `protected` read through a value whose type a type parameter gives;
- the resolver refuses it (§8.18), see the class probes below.
- A class parameter with an access qualifier, `class C #(local int p)`, is not parsed.
- A name written in a class nested in the class that declares the member is read there, and a class nested in a derived class reads a `protected` member of the base, where Verilator 5.054 refuses both;
- see the class probes below.
- Receiver specialization checks read class types and scope qualifiers inside and outside generic class bodies, and follow the specialization a generic class or a module instance forwards to `C#(Q)` through the parameters of each elaborated caller.
- Specializations reached only through the unresolved chained member reads described above remain open.
- Recursive class references that produce an unbounded sequence of specializations (`C#(P+1) h;` in `C #(int P)`, with a scoped read of a hidden member in the class) are checked up to 256 distinct revisits of a class from a starting use. Where each revisit names a larger type (`C#(Wrap#(X)) next` in `C #(type X)`), they are checked until the type arguments grow past 64 types.
- Past that limit, the resolver reports incomplete member-access or inherited-name checks at the recursive class declaration when the remaining specializations can affect those checks. Inherited-name checks follow the particular receiver with the changing arguments left open. A fixed diamond or an independently specialized handle adds no cutoff diagnostic.
- A base named by a class header type parameter (`extends T`) resolves to the parameter.
- Member lookup, cycle detection and the check for inherited pure virtual methods do not follow that base through individual specializations.
- A typedef of a type parameter (`extends B` for `typedef T B`) is still reported as no class.
- A parameter assignment written on a typedef base, `extends B#(D)`, is not read, as one written on a typedef in a declaration is not.
- A cycle of base classes is reached only where the base is bound: a class of the compilation unit cannot extend a class declared after it, which is reported as used before its declaration, and a forward declaration `typedef class B;` that `class B` follows is reported as a declaration made twice, so a cycle written through a forward reference is not reached as one.
- A specialization of a generic interface class that no handle, typedef, constructor call, base, `implements` clause or instantiation names is read for what every specialization inherits alone; a collision that arises in it alone is not reported.
- An actual the resolver cannot read tells no specializations apart: a packed dimension written in the size form, `int [2]`, which the plan does not evaluate, and a value that is not constant. Nor does a type parameter of the generic class or of the element it is declared in, which no specialization of its own gives, so that collision is not reported.
- Whether one method can implement the prototypes of one name of several interface classes, which compares their arguments and return values (§8.26.6.1), is not read.
- The resolver does not check whether an overriding method that returns a class handle returns an allowed derived type (§8.20). A method that leaves an argument unnamed, as a prototype may (A.2.7), and the method it is compared with have their argument lists left uncompared.
- Verilator 5.054 reads a `new` and a typed constructor call that construct an abstract class written in the abstract class itself and in a class derived from it, which the resolver refuses;
- see the abstract class probes below.
- A type parameter that declares no default is reported at its use in the compilation unit, in a package and in the body of a module;
- Icarus Verilog 13.0 and Verilator 5.054 refuse the declaration instead, `parameter declared outside parameter port list must have a default value` and `Parameter type without default value is never given value`, and the resolver reads no such rule.
- A type written through a type parameter, `T::TD d;`, is read in each specialization and resolves to the first, while the type of the declaration in each is the typing's.
- Types and parameters inherited through `implements` are unavailable to unqualified lookup (§8.26.3).
- Cycles through `implements` clauses are not reported.
- A cycle of two classes has no differential probe: Verilator 5.054 refuses it at each of its clauses, and the resolver reports it once.
- A type named through a type parameter is still reported as not supported where it is given to a class parameter assignment or used as a type parameter default, which no instantiation gives, and where a name of the path is a typedef that writes a parameter assignment, `T::Alias#(X)::TD` with `typedef Inner Alias;`.
- A name an argument of a parameter assignment writes in a path held at a type parameter, `A` in `T::Inner#(A)::TD`, is read by the walk and again where the path is read, so it is two references and a problem with it is reported twice.
- Verilator 5.054 refuses a path through a type parameter that writes a parameter assignment in an override, which the resolver reads;
- see the probes of the form below.

**Read by**

- `class_member`
- `class_named`
- `class_context`
- `resolve_base`
- `scope_member`
- `scope_declared`
- `constraint_loop`
- `object_randomize_arguments`
- `scope_randomize_arguments`
- `implicit_new`
- `object_method`
- `is_value_read`
- `nodes_around`
- `object_of_class`
- `own_object_method`
- `called_object_method`
- `constraint_block`
- `constraint_list`
- `walk_inline_constraint`
- `constraint_object`
- `own_object`
- `check_constraint_list`
- `inline_constraints_at`
- `resolve_in_constraint`
- `resolve_outside_constraint`
- `read_in_object`
- `object_class`
- `base_receivers`
- `super_new_call`
- `super_new_calls_in`
- `late_super_new_calls`
- `check_super_new_placement`
- `invalid_scope_prefix`
- `check_scope_member`
- `member_after_type`
- `is_constructor`
- `static_method`
- `method_of_class`
- `check_static_method_member`
- `check_member_access`
- `check_new`
- `hidden_constructor_of`
- `abstract_class_denoted`
- `is_abstract`
- `constructed_abstract`
- `member_of_value`
- `member_in`
- `build_class`
- `class_named_outside`
- `resolve_out_of_block`
- `resolve_external_constraint`
- `refuse_outside`
- `check_extern_prototypes`
- `walk_constraint_block`
- `check_outer_instance_property`
- `has_static_qualifier`
- `check_method_lifetimes`
- `class_assignment`
- `class_type_reference`
- `type_defaults`
- `inline_type`
- `type_bindings`
- `denoted`
- `base_named`
- `typedef_reference`
- `typedef_base`
- `check_base_cycles`
- `extending_sets`
- `shortest_cycle`
- `report_base_cycle`
- `held_through_handle`
- `held_for_class`
- `hold_path_tail`
- `scope_link`
- `parameter_path_is_held`
- `parameter_named_by`
- `hold_parameter_path`
- `follow`
- `check_interface_class_item`
- `class_member`
- `inherited_class_member`
- `check_type_value`
- `check_implementations`
- `unimplemented_pure_methods`
- `held_assignments`
- `assigned_parameter`
- `is_array_typedef`

**Tests**

- `tests/name_resolution.rs::a_member_of_a_class_variable_is_read_in_its_class`
- `tests/name_resolution.rs::a_member_a_class_does_not_have_is_reported_through_its_base_classes`
- `tests/name_resolution.rs::this_and_super_are_read_in_the_class_a_name_is_written_in`
- `tests/name_resolution.rs::lexical_class_lookup_checks_base_classes_before_enclosing_scopes`
- `tests/name_resolution.rs::a_base_selected_by_an_earlier_import_hides_the_enclosing_wildcard`
- `tests/name_resolution.rs::a_class_method_is_found_before_its_declaration_in_the_class_body`
- `tests/name_resolution.rs::a_nested_class_is_a_member_of_its_outer_class`
- `tests/name_resolution.rs::a_method_declared_outside_its_class_is_read_in_the_class`
- `tests/name_resolution.rs::a_method_declared_outside_a_nested_class_is_read_in_the_nested_class`
- `tests/name_resolution.rs::a_method_of_a_nested_class_is_not_declared_outside_the_class_that_declares_it`
- `tests/name_resolution.rs::a_method_declared_outside_its_class_is_named_through_its_package`
- `tests/name_resolution.rs::a_method_declared_outside_its_class_is_named_through_the_unit`
- `tests/name_resolution.rs::a_nested_class_does_not_read_an_instance_property_of_its_outer_class_by_name`
- `tests/name_resolution.rs::a_method_declared_outside_a_nested_class_is_checked_against_its_prototype`
- `tests/name_resolution.rs::a_type_of_the_class_is_written_in_its_scope_in_a_declaration_outside_the_class`
- `tests/name_resolution.rs::a_method_declared_outside_its_class_is_checked_against_its_prototype`
- `tests/name_resolution.rs::a_constraint_declared_outside_its_class_is_read_in_the_class`
- `tests/name_resolution.rs::a_constraint_declared_outside_its_class_reads_every_name_the_class_does`
- `tests/name_resolution.rs::a_constraint_declared_outside_its_class_is_in_the_scope_of_the_class`
- `tests/name_resolution.rs::a_constraint_declared_outside_its_class_declares_no_name_in_its_scope`
- `tests/name_resolution.rs::a_constraint_declared_outside_its_class_makes_a_wildcard_name_visible`
- `tests/name_resolution.rs::a_constraint_declared_outside_its_class_is_checked_against_its_prototype`
- `tests/name_resolution.rs::a_constraint_is_static_in_both_of_its_declarations_or_in_neither`
- `tests/name_resolution.rs::an_extern_prototype_nothing_completes_is_reported_at_its_name`
- `tests/name_resolution.rs::a_prototype_that_promises_nothing_outside_its_class_is_accepted`
- `tests/name_resolution.rs::a_prototype_whose_declaration_outside_the_class_is_refused_is_reported_once`
- `tests/name_resolution.rs::an_external_method_resolves_locals_and_reports_errors_in_its_definition_file`
- `tests/name_resolution.rs::the_class_lists_blocks_declared_in_its_external_methods`
- `tests/name_resolution.rs::external_methods_match_argument_directions_and_written_defaults`
- `tests/name_resolution.rs::external_methods_match_plain_and_escaped_formal_names`
- `tests/name_resolution.rs::repeated_external_method_defaults_resolve_to_the_same_declarations`
- `tests/name_resolution.rs::a_static_lifetime_does_not_make_a_member_of_an_outer_class_static`
- `tests/name_resolution.rs::a_method_of_a_class_cannot_have_a_static_lifetime`
- `tests/name_resolution.rs::a_member_of_a_value_whose_type_is_a_type_parameter_is_read_in_the_specialization`
- `tests/name_resolution.rs::a_member_the_specialization_does_not_declare_is_reported_at_the_member`
- `tests/name_resolution.rs::a_class_parameter_assignment_names_the_parameters_of_the_class`
- `tests/name_resolution.rs::a_class_with_no_default_specialization_is_not_a_type_by_its_name_alone`
- `tests/name_resolution.rs::a_parameterized_class_is_not_named_by_its_bare_name_before_the_scope_operator_outside_it`
- `tests/name_resolution.rs::a_parameterized_class_names_its_types_in_external_method_return_types`
- `tests/name_resolution.rs::class_type_arguments_preserve_qualified_types_and_explicit_builtin_overrides`
- `tests/name_resolution.rs::dependent_class_type_defaults_use_the_specialization`
- `tests/name_resolution.rs::ordered_class_arguments_skip_local_parameters`
- `tests/name_resolution.rs::class_specializations_require_parameters_in_nested_types_and_scope_prefixes`
- `tests/name_resolution.rs::nested_class_members_use_the_enclosing_specialization`
- `tests/name_resolution.rs::an_extends_clause_reads_a_nested_base_in_the_specialization_its_qualifier_writes`
- `tests/name_resolution.rs::a_class_extends_a_typedef_of_a_class_type`
- `tests/name_resolution.rs::a_class_extends_a_typedef_of_a_specialization`
- `tests/name_resolution.rs::a_nested_class_extends_a_typedef_in_the_specialization_of_its_outer_class`
- `tests/name_resolution.rs::a_typedef_of_a_type_that_is_not_a_class_cannot_be_extended`
- `tests/name_resolution.rs::a_typedef_of_an_array_of_a_class_cannot_be_extended_or_implemented`
- `tests/name_resolution.rs::a_typedef_of_an_array_names_no_base_wherever_its_dimension_is_declared`
- `tests/name_resolution.rs::a_bare_parameterized_class_is_not_a_prefix_of_the_scope_operator_after_a_qualifier`
- `tests/name_resolution.rs::a_member_that_is_not_static_is_not_reached_after_the_scope_operator_outside_the_class`
- `tests/name_resolution.rs::a_member_is_not_read_after_the_name_of_a_class`
- `tests/name_resolution.rs::scoped_constructor_creates_its_receiver`
- `tests/name_resolution.rs::super_new_names_the_implicit_constructor_of_a_base_that_declares_none`
- `tests/name_resolution.rs::super_new_resolves_to_the_constructor_the_base_declares`
- `tests/name_resolution.rs::a_member_the_base_lacks_is_reported_after_super`
- `tests/name_resolution.rs::a_super_new_after_a_statement_is_reported_at_the_call`
- `tests/name_resolution.rs::a_super_new_after_the_declarations_of_a_constructor_is_read`
- `tests/name_resolution.rs::a_super_new_after_a_statement_in_a_constructor_outside_its_class_is_reported`
- `tests/name_resolution.rs::a_super_new_in_a_method_that_is_not_a_constructor_is_reported_at_the_call`
- `tests/name_resolution.rs::a_super_new_in_a_method_outside_its_class_that_is_not_a_constructor_is_reported`
- `tests/name_resolution.rs::a_super_new_in_a_method_is_reported_and_one_in_the_constructor_is_not`
- `tests/name_resolution.rs::scoped_outer_method_needs_an_outer_object`
- `tests/name_resolution.rs::scoped_instance_method_requires_the_receivers_specialization`
- `tests/name_resolution.rs::a_class_that_extends_itself_is_reported_at_the_name_in_the_clause`
- `tests/name_resolution.rs::a_cycle_of_extends_clauses_is_reported_once_naming_its_classes`
- `tests/name_resolution.rs::a_chain_of_base_classes_that_is_no_cycle_is_not_reported`
- `tests/name_resolution.rs::every_walk_of_the_base_classes_terminates_on_a_cycle`
- `tests/name_resolution.rs::an_interface_class_checks_every_extends_target_for_cycles`
- `tests/name_resolution.rs::a_base_named_by_a_class_header_type_parameter_depends_on_the_specialization`
- `tests/name_resolution.rs::a_base_named_by_a_class_header_type_parameter_is_reported_where_given_no_class`
- `tests/name_resolution.rs::a_header_type_parameter_given_an_interface_class_cannot_be_extended`
- `tests/name_resolution.rs::a_base_named_by_a_class_header_type_parameter_is_read_where_the_specialization_is_used`
- `tests/name_resolution.rs::a_value_parameter_in_the_class_header_cannot_name_a_base_class`
- `tests/name_resolution.rs::a_diamond_of_specialized_interface_bases_is_legal`
- `tests/name_resolution.rs::overlapping_interface_extends_cycles_are_reported_once`
- `tests/name_resolution.rs::a_cluster_of_classes_that_extend_each_other_is_reported_once`
- `tests/name_resolution.rs::each_set_of_classes_that_extend_one_another_is_reported_once`
- `tests/name_resolution.rs::an_extends_cycle_qualifies_classes_with_the_same_name`
- `tests/name_resolution.rs::a_local_member_is_read_in_its_class_alone_and_a_protected_member_also_in_a_derived_class`
- `tests/name_resolution.rs::a_constructor_declared_local_or_protected_is_called_only_where_its_class_reads_it`
- `tests/name_resolution.rs::a_new_in_a_generic_class_is_read_in_each_specialization_the_design_uses`
- `tests/name_resolution.rs::a_member_read_through_a_type_parameter_is_read_in_each_specialization_the_design_uses`
- `tests/name_resolution.rs::dependent_class_uses_are_checked_for_every_concrete_type_use`
- `tests/name_resolution.rs::type_queries_select_class_specializations`
- `tests/name_resolution.rs::inherited_type_parameters_follow_the_used_derived_specialization`
- `tests/name_resolution.rs::named_arguments_of_dependent_members_use_the_selected_method`
- `tests/name_resolution.rs::dependent_protected_access_compares_omitted_and_explicit_defaults`
- `tests/name_resolution.rs::dependent_class_uses_read_class_types_forwarded_by_module_instances`
- `tests/name_resolution.rs::a_static_method_does_not_read_a_member_that_is_not_static_by_name`
- `tests/name_resolution.rs::hidden_members_require_the_declaring_specialization`
- `tests/name_resolution.rs::hidden_members_use_the_specialization_forwarded_by_each_caller`
- `tests/name_resolution.rs::module_type_parameters_forward_the_elaborated_type`
- `tests/name_resolution.rs::escaped_module_parameters_forward_the_instance_overrides`
- `tests/name_resolution.rs::recursive_specializations_report_the_member_access_limit`
- `tests/name_resolution.rs::unrelated_interface_names_do_not_require_recursive_member_checks`
- `tests/name_resolution.rs::recursive_interface_checks_follow_the_arguments_that_can_change`
- `tests/name_resolution.rs::a_recursive_caller_reports_a_limit_for_interface_names_that_depend_on_it`
- `tests/name_resolution.rs::a_member_of_a_value_whose_type_parameter_is_given_an_aggregate_in_place_is_read`
- `tests/name_resolution.rs::a_member_an_aggregate_given_to_a_type_parameter_does_not_declare_is_reported_at_the_member`
- `tests/name_resolution.rs::the_names_inside_an_aggregate_given_to_a_type_parameter_are_read_where_it_is_written`
- `tests/name_resolution.rs::a_value_of_a_built_in_or_an_enum_type_given_to_a_type_parameter_has_no_member`
- `tests/name_resolution.rs::a_member_of_a_value_of_a_type_parameter_is_read_in_the_aggregate_that_is_its_default`
- `tests/name_resolution.rs::an_aggregate_given_to_a_type_parameter_declares_its_members_once`
- `tests/name_resolution.rs::an_aggregate_a_base_typedef_gives_a_type_parameter_reports_its_declarations_once`
- `tests/name_resolution.rs::an_aggregate_given_to_a_type_parameter_of_a_module_is_read_once`
- `tests/name_resolution.rs::a_member_read_through_a_class_handle_of_an_instance_is_read_in_the_specialization_of_that_instance`
- `tests/name_resolution.rs::a_class_declared_in_the_element_is_read_through_its_instance`
- `tests/name_resolution.rs::a_class_given_to_a_type_parameter_is_read_through_the_instance`
- `tests/name_resolution.rs::a_new_checks_the_field_declaration_selected_in_each_instance`
- `tests/name_resolution.rs::a_member_through_a_generate_iteration_reads_the_type_that_iteration_gives`
- `tests/name_resolution.rs::a_new_in_the_body_of_an_element_with_a_type_parameter_constructs_the_class_of_each_instantiation`
- `tests/name_resolution.rs::a_member_read_through_a_member_a_type_parameter_gives_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_member_read_through_a_handle_written_with_a_type_parameter_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_call_through_a_held_member_of_a_dotted_path_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_new_assigned_through_a_held_member_of_a_dotted_path_constructs_the_class_of_each_specialization`
- `tests/name_resolution.rs::a_locator_predicate_through_a_held_member_of_a_dotted_path_is_read_in_each_specialization`
- `tests/name_resolution.rs::an_interface_class_contains_only_pure_virtual_methods_types_and_parameters`
- `tests/name_resolution.rs::an_interface_class_is_not_nested_within_another_class`
- `tests/name_resolution.rs::an_interface_class_extends_interface_classes_and_a_class_implements_them`
- `tests/name_resolution.rs::an_interface_class_inherits_what_every_interface_class_it_extends_declares`
- `tests/name_resolution.rs::an_interface_class_inherits_through_later_bases_at_each_level`
- `tests/name_resolution.rs::an_object_of_a_virtual_class_or_of_an_interface_class_is_not_constructed`
- `tests/name_resolution.rs::a_new_in_a_generic_class_constructs_an_abstract_class_in_each_specialization_that_gives_one`
- `tests/name_resolution.rs::a_typed_constructor_call_through_a_type_parameter_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_member_is_reached_after_a_type_parameter_in_each_specialization`
- `tests/name_resolution.rs::a_type_parameter_of_a_module_qualifies_the_names_after_it_in_each_instance`
- `tests/name_resolution.rs::a_type_parameter_is_reached_after_a_specialization_of_its_class`
- `tests/name_resolution.rs::a_type_parameter_reached_after_the_receiver_class_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_type_parameter_is_reached_after_a_scope_naming_a_package_a_typedef_or_a_derived_class`
- `tests/name_resolution.rs::a_type_reached_after_a_class_name_may_be_no_scope`
- `tests/name_resolution.rs::a_type_parameter_is_not_reached_after_the_unadorned_name_outside_the_class`
- `tests/name_resolution.rs::forwarded_scope_arguments_are_read_in_the_enclosing_specialization`
- `tests/name_resolution.rs::a_qualified_type_parameter_default_follows_forwarded_arguments`
- `tests/name_resolution.rs::a_qualified_type_parameter_uses_the_written_specialization_inside_its_class`
- `tests/name_resolution.rs::a_qualified_inherited_type_parameter_follows_forwarded_arguments`
- `tests/name_resolution.rs::invalid_bare_class_prefix_stops_before_looking_up_its_type_parameter`
- `tests/name_resolution.rs::defaulted_non_scope_type_is_reported_at_its_parameter`
- `tests/name_resolution.rs::a_type_parameter_of_the_compilation_unit_qualifies_a_path`
- `tests/name_resolution.rs::a_type_parameter_of_the_compilation_unit_qualifies_a_path_in_each_scope_it_is_written_in`
- `tests/name_resolution.rs::a_type_parameter_that_names_no_type_qualifies_no_path`
- `tests/name_resolution.rs::a_typed_constructor_call_through_a_typedef_of_a_type_parameter_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_member_is_reached_after_a_typedef_of_a_type_parameter_in_each_specialization`
- `tests/name_resolution.rs::a_typedef_of_a_type_parameter_is_reached_after_a_class_name`
- `tests/name_resolution.rs::a_typedef_of_a_type_parameter_of_an_element_a_package_or_the_unit_qualifies_a_path`
- `tests/name_resolution.rs::a_type_read_through_a_type_parameter_is_given_to_an_instance_in_each_instantiation`
- `tests/name_resolution.rs::a_dependent_type_override_uses_the_specialization_named_by_an_alias`
- `tests/name_resolution.rs::a_dependent_type_override_uses_the_default_specialization_named_by_a_typedef`
- `tests/name_resolution.rs::a_dependent_type_override_requires_a_specialization_on_a_bare_class_qualifier`
- `tests/name_resolution.rs::a_dependent_type_override_needs_a_specialization_only_before_the_scope_operator`
- `tests/name_resolution.rs::a_dependent_type_override_refuses_an_array_alias_before_the_scope_operator`
- `tests/name_resolution.rs::a_type_read_through_a_type_parameter_is_given_to_a_bound_instance`
- `tests/name_resolution.rs::a_type_read_through_a_type_parameter_is_read_in_the_instances_a_bind_names`
- `tests/name_resolution.rs::a_name_held_at_a_type_parameter_is_read_in_the_instances_a_bind_names`
- `tests/name_resolution.rs::a_type_read_through_a_type_parameter_is_read_in_each_definition_a_bind_reaches`
- `tests/name_resolution.rs::a_name_held_at_a_type_parameter_is_read_in_each_definition_a_bind_reaches`
- `tests/name_resolution.rs::a_value_named_through_a_type_parameter_is_no_target_of_the_override`
- `tests/name_resolution.rs::an_override_read_through_a_type_parameter_names_what_each_instantiation_selects`
- `tests/name_resolution.rs::a_class_named_through_a_type_parameter_is_given_to_an_instance_in_each_instantiation`
- `tests/name_resolution.rs::a_type_read_through_a_specialized_class_of_a_type_parameter_is_given_to_an_instance`
- `tests/name_resolution.rs::a_dependent_class_override_binds_the_final_class_in_each_instance`
- `tests/name_resolution.rs::a_dependent_class_override_checks_the_final_class_arguments`
- `tests/name_resolution.rs::a_dependent_class_override_reports_what_an_inline_argument_declares_once`
- `tests/name_resolution.rs::an_override_through_a_specialized_class_of_a_type_parameter_names_a_type`
- `tests/name_resolution.rs::a_type_read_through_a_specialized_class_of_a_type_parameter_is_given_to_a_bound_instance`
- `tests/name_resolution.rs::a_parameter_assignment_in_a_held_override_is_checked_against_its_class`
- `tests/name_resolution.rs::a_type_named_through_a_type_parameter_given_through_one_is_read_in_each_instantiation`
- `tests/name_resolution.rs::a_value_read_through_a_type_parameter_is_not_a_type_actual`
- `tests/name_resolution.rs::a_type_read_through_a_type_parameter_is_reported_where_no_instantiation_gives_it`
- `tests/name_resolution.rs::an_interface_class_is_declared_before_it_is_implemented_or_extended`
- `tests/name_resolution.rs::a_class_that_implements_an_interface_class_implements_its_pure_virtual_methods`
- `tests/name_resolution.rs::concrete_classes_must_implement_pure_virtual_methods`
- `tests/name_resolution.rs::pure_virtual_methods_are_reported_once_alongside_interface_requirements`
- `tests/name_resolution.rs::a_parameter_inherited_from_two_interface_classes_is_overridden`
- `tests/name_resolution.rs::an_interface_class_reached_twice_is_inherited_once`
- `tests/name_resolution.rs::different_specializations_of_an_interface_class_collide`
- `tests/name_resolution.rs::specializations_are_told_apart_through_a_typedef_a_class_and_a_dimensioned_type`
- `tests/name_resolution.rs::a_collision_that_arises_in_one_specialization_of_a_generic_interface_class_is_reported_at_that_class`
- `tests/name_resolution.rs::a_type_parameter_of_the_element_an_interface_class_is_declared_in_tells_nothing_apart`
- `tests/name_resolution.rs::a_collision_in_a_specialization_of_an_interface_class_is_read_where_the_design_uses_it`
- `tests/name_resolution.rs::a_specialization_an_implements_clause_names_is_read_in_each_specialization_of_its_class`
- `tests/name_resolution.rs::instance_value_parameters_reach_every_path_to_an_interface_base`
- `tests/name_resolution.rs::a_type_reference_discovers_its_class_operand_in_the_use_site_scope`
- `tests/name_resolution.rs::every_implements_entry_selects_its_own_specialization`
- `tests/name_resolution.rs::additional_bases_of_an_interface_keep_each_specialization`
- `tests/name_resolution.rs::an_implemented_interface_discovers_specializations_in_its_actuals_and_body`
- `tests/name_resolution.rs::implemented_interfaces_use_the_inherited_and_enclosing_class_arguments`
- `tests/name_resolution.rs::a_virtual_class_that_implements_an_interface_class_defines_or_inherits_what_each_method_needs`
- `tests/name_resolution.rs::a_subclass_implements_the_interface_classes_its_base_classes_implement`
- `tests/name_resolution.rs::every_interface_class_a_class_implements_requires_each_of_its_methods_once`
- `tests/name_resolution.rs::a_typedef_of_an_array_of_a_class_is_no_scope`
- `tests/name_resolution.rs::a_typedef_of_an_array_is_no_scope_whatever_its_elements_and_its_qualifier`
- `tests/name_resolution.rs::builtin_object_methods_resolve_in_a_method_of_the_class`
- `tests/name_resolution.rs::a_static_method_does_not_call_a_builtin_object_method_without_an_object`
- `tests/name_resolution.rs::a_builtin_object_method_is_not_read_without_an_object`
- `tests/name_resolution.rs::builtin_object_methods_resolve_where_a_class_has_an_object`
- `tests/name_resolution.rs::a_static_initializer_and_a_constant_of_a_class_have_no_object`
- `tests/name_resolution.rs::a_constraint_does_not_call_rand_mode_or_constraint_mode`
- `tests/name_resolution.rs::builtin_object_methods_are_called_by_name_without_parentheses`
- `tests/name_resolution.rs::a_method_declared_under_the_name_of_a_builtin_object_method_resolves_to_it`
- `tests/name_resolution.rs::a_foreach_in_a_constraint_declares_its_loop_variables`
- `tests/name_resolution.rs::the_arguments_of_randomize_name_variables_of_the_object`
- `tests/name_resolution.rs::the_scope_randomize_function_is_read_where_it_is_called`
- `tests/name_resolution.rs::an_inline_constraint_searches_the_class_of_the_object_being_randomized`
- `tests/name_resolution.rs::a_name_the_class_and_the_caller_declare_binds_to_the_member_and_local_to_the_caller`
- `tests/name_resolution.rs::an_identifier_list_limits_the_names_searched_in_the_class`
- `tests/name_resolution.rs::local_is_allowed_in_an_inline_constraint_only_and_skips_the_class`
- `tests/name_resolution.rs::this_and_super_in_an_inline_constraint_name_the_object_being_randomized`
- `tests/name_resolution.rs::super_in_an_inline_constraint_of_a_class_with_no_base_is_reported_once`
- `tests/name_resolution.rs::a_member_hidden_in_the_class_is_reported_from_an_inline_constraint_outside_it`
- `tests/name_resolution.rs::an_inline_constraint_through_a_type_parameter_is_read_in_each_specialization`
- `tests/name_resolution.rs::a_mode_method_is_not_called_in_an_inline_constraint_on_a_handle`
- `tests/name_resolution.rs::a_virtual_method_override_matches_the_method_it_overrides`
- `tests/name_resolution.rs::a_built_in_argument_type_matches_the_prototype`
- `tests/name_resolution.rs::a_port_with_no_type_takes_the_type_the_header_gives_it`
- `tests/name_resolution.rs::a_built_in_return_type_matches_the_prototype`
- `tests/name_resolution.rs::a_bound_that_names_a_constant_is_compared_with_the_prototype`
- `tests/name_resolution.rs::each_header_reads_a_named_bound_in_its_own_scope`
- `tests/name_resolution.rs::an_override_reads_a_named_bound_in_the_class_that_declares_it`
- `tests/name_resolution.rs::a_failed_method_bound_does_not_hide_another_mismatch`
- `tests/name_resolution.rs::a_typedef_in_a_method_index_is_read_where_it_is_declared`
- `tests/name_resolution.rs::a_method_index_follows_a_long_alias_chain_and_stops_at_a_cycle`
- `tests/name_resolution.rs::method_types_can_name_the_class_or_compilation_unit`
- `tests/name_resolution.rs::method_headers_observe_lexical_shadowing_at_the_use`
- `tests/name_resolution.rs::method_headers_follow_aliases_of_class_qualifiers`
- `tests/name_resolution.rs::a_queue_typedef_in_a_method_ignores_its_bound`
- `tests/name_resolution.rs::a_typedef_can_supply_the_array_type_of_a_method`
- `tests/name_resolution.rs::an_override_compares_the_index_types_its_typedefs_name`
- `tests/name_resolution.rs::a_bound_name_resolution_cannot_read_is_not_compared`
- `tests/name_resolution.rs::only_a_virtual_method_is_held_to_its_overrides`
- `tests/name_resolution.rs::an_override_inherits_virtual_dispatch_through_each_base`
- `tests/name_resolution.rs::an_implementation_of_an_interface_class_matches_its_prototype`

### §17.2, §17.3

**Rules**

- A checker is a scope: its formal arguments and what its body declares are its names, and a name used in it is resolved in the checker, then in the scope the checker is declared in, a module, an interface, a program, a checker, a package, a generate block or `$unit` included.
- Under §17.2 an omitted direction inherits from the preceding formal and defaults to `input` for the first formal.
- An input formal of a checker is not modified by it (§17.2): an assignment whose target is the formal, a select or a member of it is reported, in the checker, in a function it declares and in a checker nested in it. The same rule applies when a resolved task, function, method or constructor copies back to an `output` or `inout` actual (§13.5.1). These rules apply to each destination in a nested assignment pattern (§10.9). An input used to index another destination is a read.
- A mutable `ref` formal requires writable storage (§13.5.2). Passing a checker input to it is reported at the actual argument. A `const ref` formal can read the input.
- A call that omits the actual of an `output`, `inout` or `ref` formal writes its default (§13.5.3). A checker input the default names is reported at the default, once for all the calls. A default no call uses, and the default of an `input` or `const ref` formal, write nothing.
- A system call's signature identifies its destinations. These include a dynamic cast (§6.24.2), a legacy random seed, driver counts, queue results, programmable logic array outputs (Clause 20), file and string I/O, a memory load and a value plusarg (§21.3–§21.6). Each destination that names a checker input is reported, including later fields of `$sscanf` and `$fscanf`.
- A child checker's output drives the connected destination (§17.3). Positional, named, implicit and wildcard connections report a write to an enclosing checker input at the actual name, or at `.*` for a wildcard. An explicitly open port overrides the wildcard.
- If both direction and type are omitted, the first formal is `input untyped` and later formals inherit the preceding type (§16.8, §16.12).
- A formal that writes no type, the direction alone included, is untyped, and a formal after a typed one has its type (§16.8): a member of an untyped formal is not read in the checker, since it has the type of the actual at each instance, and a member of a typed one is read in the type or reported.
- The default of a formal is read in the checker.
- A sequence, a property, a `let` or a function declared in a checker is a scope its body is read in.
- A checker instantiation names a checker where the instance is written, simply or through a package, and connects its formals as a module's ports are connected (§23.3.2): by position, by name, by an implicit `.name` and by `.*`;
- a formal the checker does not declare, an ordered connection past the last formal, positional and named connections in one instantiation and a formal connected twice are reported.
- Checker instantiations read explicit and wildcard imports at the checker name (§17.3, §26.3). The first reference that selects a wildcard import makes that checker locally visible. The checker's formals then determine which names a `.*` connection reads.
- A checker in the compilation unit must be visible at the instantiation, including across files and through `$unit::` (§3.12.1). A bound checker name is read at the directive and its actuals in the target (§23.11).
- An upward name written in a checker declared in a module is searched from each instance of that module.
- A module, an interface or a program is not instantiated in a checker, and a hierarchical name does not reach into a checker, through an instance of one or through the checker itself (§23.6).
- A checker is instantiated in procedural code too (§17.3): a statement that writes two names before its connections is the instantiation of a checker, one instance, with event and property expressions for actuals. `$unit::` may name the checker (§3.12.1), and a checker visible at the statement comes before a module of its name. The instance is declared in the block it is written in, with a name or without, the label of its statement naming one (§9.3.5). A module, an interface, a program or a primitive named there, and a name that is no checker, are reported.
- A checker is instantiated in procedural code only in an initial or an always procedure, not in a task, a function or a final procedure, not in a fork-join block of any kind, and not in a procedure of a checker (§16.14, §17.3).
- A checker instantiation in an assertion item's action reports an error at the checker name because the item is outside a procedure (§17.3).
- `tests/name_resolution.rs::a_checker_is_instantiated_in_procedural_code`
- `tests/name_resolution.rs::a_procedural_checker_instance_is_declared_in_the_block_it_is_written_in`
- `tests/name_resolution.rs::a_checker_visible_at_a_statement_comes_before_a_definition_of_its_name`
- `tests/name_resolution.rs::a_procedural_checker_is_named_through_the_compilation_unit`
- `tests/name_resolution.rs::a_checker_is_instantiated_only_in_an_initial_or_an_always_procedure`
- `tests/name_resolution.rs::an_assertion_item_action_does_not_declare_a_procedural_checker_instance`
- `tests/name_resolution.rs::a_procedural_instantiation_of_what_is_no_checker_is_reported`
- `tests/name_resolution.rs::a_checker_is_not_instantiated_in_a_fork_or_in_a_procedure_of_a_checker`
- See the checker probes below.

**What is not resolved**

- A checker instantiated in procedural code is resolved and not elaborated; elaboration reports it at the statement.
- Forward references to checker declarations outside the compilation unit remain unchecked when no wildcard import competes for the name.
- A checker instance is not in the static instance tree, so a generate construct of a checker has no instance to search a hierarchical name from.
- A member of an untyped formal is not read against the actual of its instance (§11.12, §16.8).
- Type checking still needs to enforce the type requirement for an explicitly directed formal and the legal types of formals.
- A name in a default is bound in the subroutine's scope, so a formal or local of the subroutine hides a checker input of the same name, where §13.5.3 evaluates the default in the scope that declares the subroutine. A user-defined system task or function has no argument directions available to the resolver.

**Read by**

- `build_checker`
- `checker_named`
- `check_connections`
- `resolve_targets`
- `step_member`
- `untyped_formal`

**Tests**

- `tests/name_resolution.rs::a_checker_is_a_scope_for_its_formals_and_what_its_body_declares`
- `tests/name_resolution.rs::a_name_used_in_a_checker_is_resolved_in_the_scope_the_checker_is_declared_in`
- `tests/name_resolution.rs::a_name_no_scope_declares_is_reported_where_it_is_used_in_a_checker`
- `tests/name_resolution.rs::a_checker_formal_takes_the_direction_written_or_that_of_the_formal_before_it`
- `tests/name_resolution.rs::a_write_of_an_input_formal_of_a_checker_is_reported`
- `tests/name_resolution.rs::indirect_writes_to_checker_inputs_are_reported_at_the_destination`
- `tests/name_resolution.rs::a_checker_input_can_bind_a_const_reference`
- `tests/name_resolution.rs::a_system_call_reports_the_checker_input_at_each_written_argument`
- `tests/name_resolution.rs::a_default_argument_writes_the_checker_input_it_names_when_a_call_omits_it`
- `tests/name_resolution.rs::a_wildcard_reports_each_checker_input_driven_by_a_child_output`
- `tests/name_resolution.rs::a_checker_call_checks_the_direction_of_each_upward_callee`
- `tests/name_resolution.rs::a_checker_formal_with_no_type_of_its_own_has_the_type_of_the_formal_before_it`
- `tests/name_resolution.rs::a_member_of_an_untyped_formal_of_a_checker_is_not_reported`
- `tests/name_resolution.rs::a_bare_formal_after_a_typed_one_in_a_property_a_sequence_or_a_checker_takes_its_type`
- `tests/name_resolution.rs::the_default_of_a_checker_formal_is_read_in_the_checker`
- `tests/name_resolution.rs::what_a_checker_declares_in_its_items_is_resolved`
- `tests/name_resolution.rs::a_checker_instance_connects_its_formals_as_a_module_instance_does`
- `tests/name_resolution.rs::a_checker_connection_to_a_formal_the_checker_does_not_declare_is_reported`
- `tests/name_resolution.rs::an_ordered_checker_connection_past_the_last_formal_is_reported`
- `tests/name_resolution.rs::positional_and_named_checker_connections_are_not_mixed`
- `tests/name_resolution.rs::a_checker_formal_connected_more_than_once_is_reported`
- `tests/name_resolution.rs::a_wildcard_or_implicit_connection_binds_a_checker_instance_in_the_instantiating_scope`
- `tests/name_resolution.rs::a_checker_is_named_through_its_package`
- `tests/name_resolution.rs::checker_instances_read_imports_at_the_instantiation`
- `tests/name_resolution.rs::a_package_can_reexport_a_checker_used_by_a_nested_instance`
- `tests/name_resolution.rs::a_checker_instantiation_makes_its_wildcard_import_visible`
- `tests/name_resolution.rs::a_checker_in_the_compilation_unit_is_visible_in_source_order`
- `tests/name_resolution.rs::a_bind_reads_the_checker_at_the_directive_and_the_actuals_in_its_target`
- `tests/name_resolution.rs::a_checker_may_be_declared_in_a_module_a_package_or_a_checker`
- `tests/name_resolution.rs::a_hierarchical_name_does_not_reach_into_a_checker`
- `tests/name_resolution.rs::a_module_is_not_instantiated_in_a_checker`
- `tests/name_resolution.rs::an_upward_name_in_a_checker_is_searched_from_the_scope_it_is_declared_in`
- `tests/name_resolution.rs::a_checker_instantiation_naming_no_checker_is_reported`
- `tests/name_resolution.rs::a_sequence_a_property_and_a_let_are_scopes_their_bodies_are_read_in`

### §23.11

**Rules**

- A `bind` directive can be specified in a module, an interface or the compilation-unit scope, a generate block included, and binds where an instance reads it: one in a generate block that is not elaborated binds nothing.
- The first form, `bind scope instantiation ;`, names a target scope, which shall be a module or an interface (Syntax 23-9), and its instantiation is inserted into every instance of that element, as if present at the very end of its scope: each instance of the instantiation is declared in the target scope and is in the static instance tree under every instance of the target, and an instance name that clashes with another name in the module name space of the target is reported at the instance name.
- A simple name that a scope enclosing the directive declares as an instance is the second form, `bind instance instantiation ;`, and so is a hierarchical name, `$root` included: it names instances, each read as a hierarchical name written at the directive is, in each instance of the element that holds it (§23.6–§23.8);
- where a module or interface name is found by that search as an instance as well, binding occurs only to that instance, and an unindexed instance array names the whole array.
- The first form with a list, `bind scope : instance, ... instantiation ;`, binds only into the instances it lists, each of which shall be an instance of the target scope.
- A bind target instance shall be an instance of a module or an interface.
- The actual ports and parameters refer to declarations and imports of the target scope. A declaration in the scope where the directive is written does not supply an actual.
- A hierarchical name is read from each target instance. A directive that lists instances reads the name only in those instances.
- Every declaration in the target body precedes the bound instantiation, wherever the directive is written.
- A wildcard import of the target is visible without the directive making it locally visible.
- The directive cannot see declarations of `$unit`. A reference to one is reported at the name.
- A name of the connections that nothing declares in the target is an implicit net there (§6.10), since the instance is as if present at the very end of the target scope: `bind cpu sub s(q);` declares `cpu.q`, whatever the scope of the directive calls `q`. The same uses declare a net as in any connection, and a name that `$unit` declares is reported and declares none.
- The net is in each instance the directive binds into and in no other, where a hierarchical name that looks for it is refused. Its type is the default in effect where the directive writes the name (§22.8), and `default_nettype none` there forbids it.
- A name the target itself writes does not refer to that net: it is used before its declaration (§6.5), wherever the directive is written. A bound instance of the name of such a net clashes with it.
- The target search precedes these nets. A net introduced by a connection cannot hide an upward instance from a directive in the target. A directive with no target instances reads no actuals.
- Connections declare nets in source order in each target instance. A later net leaves an earlier connection under `default_nettype none` unresolved, and an earlier `.x` or `.*` that needs the net is a use before declaration (§6.5).
- A select in a connection is classified in each target instance. In `d.data[i].f`, the index can declare a net where `data` is a value, even in a bound child, and must be constant where `data` is an instance array (§23.6). The path is the one the reference takes, so the upward search passes over a scope that lacks the rest of the name (§23.8).
- A connection that names an interface instance declares no net (§25.3), whichever directive places the instance first.
- The name before `::` is looked up in each target instance. A net or an instance a directive places in one instance hides no package in another, and a net hides none from a connection before it (§23.7.1).
- A path held at a type parameter of the target, `T::P[i]`, is read in the instances the directive names. Its index selects a value and can declare a net.
- `randomize` alone is the built-in function unless the scopes around it declare one (§18.12). A function of an enclosing instance does not make its arguments nets.
- A name that two wildcard imports of the target supply is ambiguous (§26.3) and is not searched upward, even where another instance has a bound instance of the name.
- A name read upward keeps the instance each reader reaches, where a directive declares the name in only some of the readers (§23.8).
- A package is none of them: the package name space is apart from that of the compilation-unit scope (§3.13), so the directive names a package before `::` and reads a value, a type or a port connection through it (§26.3).
- What the directive gives the parameters of the instance it binds is read before the names of the design are, so a hierarchical name reads a variable of that instance with the type the directive gives its type parameter wherever the name is written, before the directive as after it (§23.6).
- The connections are checked as those of any instantiation (§23.3.2, §23.10), and a checker is bound as a checker is instantiated (§17.3), its instance not in the static instance tree.
- A target that is an interface, a scope or an instance, is bound an interface or a checker only.
- A directive shall not bind an instantiation underneath the scope of another bind instantiation: a target scope that is an element instantiated inside one a directive binds, and a target instance that is one a directive binds or is underneath one, are reported.
- A directive written inside an element a directive binds into one instance is read in that instance, and the instance it binds is in no other instance of its element: a hierarchical name that looks for it there is refused at the name.
- New instances read their directives as they enter the tree.
- Repeated targets of a directive receive one child per declaration.
- Separate directives can introduce the same name in disjoint targets, including checker instances.
- The instances a directive places keep the tree in preorder.
- See the bind probes below.

**What is not resolved**

- A generate construct of an instance a directive declares is not in the elaboration plan, so its scopes have no instance to search a hierarchical name from.
- The static tree represents an instance array or a repeated generate declaration by one node.
- An indexed bind target, including an index on an enclosing path segment, reports the unsupported selection and places no child for that target.
- Names in its selectors are resolved at the directive.
- A user-defined type that overrides a type parameter is read in the target only, not also in the scope of the directive.
- Verilator 5.054 accepts an undeclared name in the connections of a directive, and refuses it under `default_nettype none`, as the resolver does. It reads `c.q` where the target has one instance and refuses it where the target has two. It accepts a read of `q` in the target itself and a shorthand connection before the net. It refuses an undeclared index of a value in a bound child or in an enclosing instance. `bind_disagreements_with_verilator_follow_the_standard` in `tests/name_resolution_differential.rs` holds it to those verdicts.

**Read by**

- `classify_binds`
- `target_scope`
- `place_bound_instances`
- `instances_bound_into`
- `instances_named`
- `instances_to_bind`
- `declare_bound_instances`
- `declare_bound_nets`
- `bound_net`
- `bound_actual`
- `named_in_instance`
- `prefix_head`
- `read_name`
- `check_nested_binds`
- `check_bind_parameters`
- `resolve_bind`
- `check_connections`
- `scope_link`

**Tests**

- `tests/name_resolution.rs::a_bind_names_a_target_scope_and_its_instance_is_in_every_instance_of_it`
- `tests/name_resolution.rs::the_names_of_a_bind_are_read_from_the_viewpoint_of_its_target`
- `tests/name_resolution.rs::a_declaration_of_the_compilation_unit_is_not_seen_by_a_bind`
- `tests/name_resolution.rs::a_name_read_through_a_package_is_seen_by_a_bind`
- `tests/name_resolution.rs::a_bound_instance_is_read_before_and_after_its_bind`
- `tests/name_resolution.rs::a_bind_reads_the_parameters_and_the_imports_of_its_target`
- `tests/name_resolution.rs::a_hierarchical_name_of_a_bind_is_read_from_the_target`
- `tests/name_resolution.rs::a_bind_target_scope_is_a_module_or_an_interface`
- `tests/name_resolution.rs::an_interface_is_bound_an_interface_or_a_checker`
- `tests/name_resolution.rs::a_bind_instantiation_clashes_with_a_name_of_its_target`
- `tests/name_resolution.rs::a_bind_is_in_a_module_an_interface_or_the_compilation_unit`
- `tests/name_resolution.rs::a_bind_does_not_bind_underneath_another_bind_instantiation`
- `tests/name_resolution.rs::the_connections_of_a_bind_are_checked_as_any_instantiation`
- `tests/name_resolution.rs::a_checker_is_bound_into_every_instance_of_its_target`
- `tests/name_resolution.rs::a_name_of_a_bound_element_is_read_through_the_instance_it_is_bound_in`
- `tests/name_resolution.rs::a_bind_names_the_instances_of_its_target_scope_that_it_lists`
- `tests/name_resolution.rs::an_instance_a_bind_lists_is_an_instance_of_its_target_scope`
- `tests/name_resolution.rs::the_second_form_of_bind_binds_into_the_instance_its_name_resolves_to`
- `tests/name_resolution.rs::a_name_that_is_both_an_instance_and_a_module_names_the_instance`
- `tests/name_resolution.rs::a_target_instance_is_read_as_a_hierarchical_name_written_at_the_directive`
- `tests/name_resolution.rs::a_bind_target_instance_is_an_instance_of_a_module_or_an_interface`
- `tests/name_resolution.rs::the_names_of_a_bind_that_names_target_instances_are_read_in_those_instances`
- `tests/name_resolution.rs::a_bind_that_no_instance_reads_binds_nothing`
- `tests/name_resolution.rs::a_directive_in_an_element_bound_into_one_instance_is_read_in_that_instance`
- `tests/name_resolution.rs::an_instance_bound_into_one_instance_is_in_no_other`
- `tests/name_resolution.rs::the_instances_a_bind_places_are_in_the_order_of_the_tree`
- `tests/name_resolution.rs::a_bind_processes_readers_created_by_later_directives`
- `tests/name_resolution.rs::disjoint_bind_targets_can_declare_the_same_name`
- `tests/name_resolution.rs::repeated_bind_targets_place_each_child_once`
- `tests/name_resolution.rs::an_indexed_bind_target_reports_the_select_without_placing_a_child`
- `tests/name_resolution.rs::a_bound_checker_name_is_visible_only_in_its_targets`
- `tests/name_resolution.rs::a_bind_target_is_not_hidden_by_a_bound_net`
- `tests/name_resolution.rs::a_bind_index_is_classified_on_the_path_the_connection_reads`
- `tests/name_resolution.rs::the_arguments_of_an_upward_call_in_a_bind_declare_nets`
- `tests/name_resolution.rs::a_bind_connects_an_interface_that_a_later_bind_places`
- `tests/name_resolution.rs::a_bind_into_one_instance_keeps_the_upward_reads_of_each`
- `tests/name_resolution.rs::an_implicit_net_of_a_bind_hides_a_package_in_its_own_instance_alone`
- `tests/name_resolution.rs::an_indexed_name_held_at_a_type_parameter_is_read_in_the_instances_a_bind_names`
- `tests/name_resolution.rs::a_randomize_function_of_a_parent_leaves_a_bind_the_builtin_one`
- `tests/name_resolution.rs::a_bound_name_of_one_instance_leaves_an_import_ambiguous_in_another`
- `tests/name_resolution.rs::a_bind_instance_index_declares_no_net_in_either_order`
- `tests/name_resolution.rs::a_bind_value_index_in_a_bound_child_declares_a_net`
- `tests/name_resolution.rs::a_bind_index_can_select_a_value_in_only_one_target`
- `tests/name_resolution.rs::a_bind_connection_forbidden_by_default_nettype_stays_unresolved`
- `tests/name_resolution.rs::a_bind_shorthand_cannot_read_a_later_net`
- `tests/name_resolution.rs::a_bind_to_a_scope_with_no_instances_reads_no_actuals`
- `tests/name_resolution.rs::the_connections_of_a_bind_declare_implicit_nets_in_its_target`
- `tests/name_resolution.rs::an_implicit_net_of_a_bind_is_in_the_instances_it_binds_into`
- `tests/name_resolution.rs::an_implicit_net_of_a_bind_leaves_the_connections_of_another_instance_undeclared`
- `tests/name_resolution.rs::a_shorthand_connection_of_a_bind_keeps_what_each_instance_connects`
- `tests/name_resolution.rs::a_shorthand_connection_of_a_bind_reads_the_interface_of_each_instance`
- `tests/name_resolution.rs::the_order_of_binds_into_different_instances_does_not_matter`
- `tests/name_resolution.rs::an_implicit_net_in_a_pattern_branch_of_a_bind_is_read_in_its_target`
- `tests/name_resolution.rs::an_implicit_net_of_a_bind_is_declared_after_the_names_of_its_target`
- `tests/name_resolution.rs::default_nettype_applies_to_the_connections_of_a_bind_where_they_are_written`
- `tests/name_resolution.rs::a_wildcard_import_of_its_target_leaves_a_bind_no_implicit_net`

### §33.2, §33.2.1, §33.3.1, §33.4.1, §33.4.2, §33.4.3

**Rules**

- A configuration is a design element of the compilation unit and may share its name with a module: a module of the same name does not hide it (§33.2, §33.2.1).
- iapyx reads no library map file, so every cell of a compilation is in the library `work`, the library that contains the configuration (§33.3.1, §33.4.1.1): a cell named without a library and one named with `work` are read among the cells of the compilation, and a library another name names, in a cell reference or in a liblist, is reported at the name.
- The design statement is one and only one and comes before every rule;
- a cell it names is a module, an interface or a program of the compilation, never a configuration, a package, a primitive, a class or a checker (§33.4.1.1).
- The default clause takes a liblist only, and there is one default clause per expansion clause (§33.4.1.2).
- An instance clause starts at a cell the design statement names, and each name after it is an instance declared in the element to which the preceding instance is bound;
- a net, a generate block or a gate in the middle of the path, and `*`, are reported at the name (§33.4.1.3, A.1.5).
- A cell clause selects instances of a module, a primitive, an interface or a program, never a configuration, a package or a class, and one with a library name takes no liblist (§33.4.1.4).
- A use clause names a module, a primitive, an interface, a program or a configuration, and with `:config` a configuration (§33.4.1.6).
- An instance clause shall not name an instance within a hierarchy another configuration specifies, whether an instance clause or a cell clause binds it (§33.4.2).
- A clause that names nothing is reported at its keyword, and `*` names no library and no cell.
- A configuration declares local parameters before its design statement, in the scope of the configuration alone, where the names of their types and of their values are read (§33.4.3, A.1.5).
- A local parameter of a configuration is assigned a literal value, a signed one included, and a nonliteral initializer is reported at its value (§33.4.3).
- Each named parameter assignment of a use clause, `.name(value)`, names a parameter of the cell the clause binds to, or, when the clause names no cell, `use .W(4)`, of the instance or of the cell its clause selects, a local parameter being one that cannot be overridden.
- A type parameter takes a type (§6.20.3), and `.T()` gives it its declared default.
- A name in a value is a local parameter of the configuration when the configuration declares it, and is otherwise resolved starting in the scope the selected instance is in, its parent, so that a declaration of the compilation unit the configuration also sees does not hide the parent's.
- A cell clause overrides the instances of its cell (§33.4.1.4) that remain selected after more specific instance rules are applied.
- If no instance remains selected, iapyx checks the override value in the configuration's scope, including the type supplied to a type parameter.
- The search follows the effective binding of each ancestor.
- For unchanged bindings and parameter assignments it uses generate activity below each configured top with its default parameters.
- An instance in an inactive conditional or case branch, or a loop that runs no iterations, selects no parent.
- When that hierarchy cannot determine whether a generate branch contains a selected instance, for example below a changed binding or parameter assignment, iapyx reports the unknown generate activity at the override value.
- The value is resolved starting in each selected instance's declaring scope, including a generate block.
- A simple design parameter identifier, including one in a bit-select or part-select, shall denote a parameter in every such scope.
- The index of an enclosing generate loop denotes its implicit local parameter there (§27.4).
- Genuine undeclared names are reported at the name with the missing parent scopes;
- other lookup failures retain their cause, source location and parent context.
- A hierarchical identifier of a design parameter is the whole value, is resolved starting there too (so `sib.SIZE` and `top.WIDTH` both resolve), names a parameter and not another declaration, does not resolve through an arrayed instance or a generate block, and carries an index that is a literal or a local parameter of the configuration;
- one inside an expression is reported (§33.4.3).
- A hierarchical identifier that passes through an instance below a top-level cell of the design statement is read in the definition the configuration gives that occurrence, by an instance clause or by a cell clause, in each instance of a parent scope it is read in: a binding that gives the instance the parameter resolves, and one that takes it away is reported at the missing name, naming the definition the instance is bound to.
- An instance rule takes precedence over a cell rule at the occurrence its path names, including when it keeps the declared definition;
- an instance of the same name under a parent the path does not name keeps its declared definition, and so does one below a top-level cell the design statement does not name.
- A call in a value is of a built-in constant system function, and one of a function the design declares is reported at its name (§33.4.3).
- `use .W(4):config;`, which names no cell, binds the cell the clause selects to the configuration of that name (§33.4.1.6, A.1.5).
- The label of `endconfig` is the name of the configuration it closes (A.1.5).
- See the configuration probes below.

**What is not resolved**

- A configuration binds nothing: elaboration neither takes the top-level cells from a design statement (§33.4.1.1, §33.5.4) nor applies a liblist or a use clause to an instance, and reports each configuration as not elaborated.
- A parameter override of a use clause with `:config` has its value read and its name not compared, as no clause of the standard says what it names.
- A hierarchical identifier in an override that passes through an instance bound to another configuration is reported at the name as unsupported: the hierarchy that configuration specifies is not read (§33.4.2).
- IEEE 1364-2005 gives a use clause no parameter override (§13.3.1.6, A.1.5): `use leaf(W = 4)` is a syntax error as Verilog-2005.
- Neither pinned reference reads a parameter override of a use clause, so neither is an oracle for the value of a cell clause's when the cell is instantiated in several elements: Icarus Verilog 13.0 and Verilator 5.054 refuse the program at syntax, and the rule rests on §33.4.3 and its rule test.
- A cell reference or a liblist naming a library other than `work` is refused, as iapyx reads no library map file (§33.3.1).

**Read by**

- `resolve_configs`
- `config_cell`
- `config_use`
- `config_overrides`
- `config_value`
- `config_path`
- `config_path_in`
- `config_entered`
- `config_name`
- `implicit_config`
- `cell_selection`
- `config_instances`
- `config_liblist`

**Tests**

- `tests/name_resolution.rs::a_configuration_names_the_cells_of_its_design_statement`
- `tests/name_resolution.rs::a_configuration_shall_have_one_design_statement_before_its_rules`
- `tests/name_resolution.rs::a_design_statement_names_top_level_cells_that_are_not_configurations`
- `tests/name_resolution.rs::a_cell_of_a_configuration_is_named_in_the_library_work_only`
- `tests/name_resolution.rs::a_default_clause_takes_one_liblist_only`
- `tests/name_resolution.rs::a_cell_clause_with_a_library_name_shall_not_have_a_liblist`
- `tests/name_resolution.rs::a_use_clause_binds_to_a_module_a_primitive_an_interface_a_program_or_a_configuration`
- `tests/name_resolution.rs::a_cell_clause_selects_instances_of_a_module_a_primitive_an_interface_or_a_program`
- `tests/name_resolution.rs::an_instance_clause_starts_at_a_cell_of_the_design_statement`
- `tests/name_resolution.rs::each_name_of_an_instance_path_is_an_instance_declared_in_the_element_before`
- `tests/name_resolution.rs::an_instance_clause_does_not_reach_into_a_hierarchy_another_configuration_specifies`
- `tests/name_resolution.rs::a_configuration_shares_its_name_with_a_module_and_not_with_another_configuration`
- `tests/name_resolution.rs::a_clause_of_a_configuration_that_names_nothing_is_reported`
- `tests/name_resolution.rs::an_asterisk_names_no_cell_of_a_configuration`
- `tests/name_resolution.rs::a_configuration_names_the_cells_declared_in_every_file_of_the_compilation`
- `tests/name_resolution.rs::a_configuration_declares_its_local_parameters_in_itself`
- `tests/name_resolution.rs::a_use_clause_of_a_configuration_overrides_parameters_of_the_cell_it_names`
- `tests/name_resolution.rs::an_override_reads_the_names_the_configuration_does_not_declare_in_the_parent_of_the_instance`
- `tests/name_resolution.rs::a_cell_clause_override_is_resolved_starting_in_the_parent_scope_of_each_instance`
- `tests/name_resolution.rs::a_cell_override_reads_the_declaring_scope_of_each_selected_instance`
- `tests/name_resolution.rs::a_fully_superseded_cell_clause_reads_its_override_in_the_configuration_scope`
- `tests/name_resolution.rs::a_cell_override_checks_the_kind_and_lookup_failure_in_each_parent`
- `tests/name_resolution.rs::a_cell_override_follows_the_binding_of_each_ancestor`
- `tests/name_resolution.rs::a_cell_override_checks_parameter_names_inside_selects`
- `tests/name_resolution.rs::a_cell_override_recognizes_only_the_enclosing_generate_loop_index_as_a_parameter`
- `tests/name_resolution.rs::a_cell_override_reads_only_the_parents_of_instances_that_are_elaborated`
- `tests/name_resolution.rs::a_cell_override_reports_unknown_generate_activity_after_rebinding`
- `tests/name_resolution.rs::a_configured_top_uses_its_default_parameters_for_generate_activity`
- `tests/name_resolution.rs::a_hierarchical_override_uses_the_effective_instance_binding`
- `tests/name_resolution.rs::a_top_qualified_override_value_is_read_through_the_bound_definition`
- `tests/name_resolution.rs::an_instance_rule_binds_only_the_occurrence_its_path_names`
- `tests/name_resolution.rs::an_upward_name_in_a_cell_override_is_read_through_the_configured_bindings`
- `tests/name_resolution.rs::a_hierarchical_override_value_is_read_through_the_definition_the_configuration_binds`
- `tests/name_resolution.rs::a_hierarchical_identifier_in_an_override_names_a_design_parameter`
- `tests/name_resolution.rs::only_a_built_in_constant_system_function_is_called_in_an_override`
- `tests/name_resolution.rs::an_override_only_use_clause_takes_the_configuration_suffix_of_the_cell_it_selects`
- `tests/name_resolution.rs::the_label_of_endconfig_names_the_configuration`

### A.1.2, A.2.3, A.2.4, A.2.10, A.2.11, A.4.2, A.5.1, A.6.11

**Rules**

- The label after the keyword that closes a declaration is the name of what the construct declares: `endmodule : m`, `endinterface`, `endprogram`, `endpackage`, `endclass` and `endchecker` (A.1.2), `endfunction : f` and `endtask : t` (A.2.3, A.2.4), and the `end` of a generate block, of a conditional, a case, a loop, a region and one nested in another (A.4.2).
- A label of another name is reported at the label and names nothing, whatever else the design declares of that name; an escaped name is compared without its backslash.
- A label that names the declaration is a reference to it: the element, the subprogram, the block, and the alternatives of a conditional share one symbol (§27.5).
- `endgroup : cg` (A.2.11), of an embedded covergroup too, `endsequence : s` and `endproperty : p` (A.2.10) and `endclocking : ck` (A.6.11) are compared in the same way.
- Inside a clocking block, sequence and property end labels refer to declarations in the block's own scope (A.6.11).
- A signal of a clocking block, and a sequence, property or `let` it declares, is read as `cb.name` (§14.2, §14.3), through an interface port or a virtual interface too.
- The name in `default clocking name;` is that of a clocking block, declared before or after it (§14.11).
- The label of a method whose body a declaration outside the class gives names the method (§8.24).
- The label of `endprimitive` names the primitive (A.5.1). The label of `endconfig` names the configuration (A.1.5), and the parser compares the label of a named procedural block (A.6.3).
- A generate block and a clocking block written without a name have none for a label to repeat: the parser reports `if (1) begin end : other` and `default clocking @(posedge c); endclocking : other` at the label, as it does the label of an unnamed procedural block. The label introduces no name.
- Icarus Verilog 13.0 and Verilator 5.054 refuse a label after an unnamed generate block. Verilator 5.054 accepts one after an unnamed default or global clocking block, which Icarus Verilog 13.0 reports as a syntax error.
- Icarus Verilog 13.0 and Verilator 5.054 refuse a label of another name after `endmodule`, `endprogram`, `endpackage`, `endclass`, `endfunction` and `endtask` and after the `end` of a generate block; Verilator 5.054 reads no label after `endinterface`, and Icarus Verilog 13.0 reads no checker and no method declared outside its class. Verilator 5.054 refuses a label of another name after `endgroup`, `endsequence` and `endproperty` and accepts one after `endclocking`; Icarus Verilog 13.0 reports a syntax error on all four constructs. See the end label probes below.

**What is not resolved**

- A member of a clocking signal, a field of the struct it samples, is reported: the resolver does not give a clocking signal the type of the signal it names.

**Read by**

- `check_end_labels`
- `closed_label`
- `out_of_block_label`

**Tests**

- `tests/name_resolution.rs::an_end_label_names_the_declaration_it_closes`
- `tests/name_resolution.rs::the_end_label_of_a_verification_construct_names_the_declaration_it_closes`
- `tests/name_resolution.rs::assertion_end_labels_in_a_clocking_block_name_its_local_declarations`
- `tests/name_resolution.rs::an_unnamed_clocking_block_does_not_declare_its_end_label`
- `tests/name_resolution.rs::a_clocking_signal_is_a_member_of_its_block`
- `tests/name_resolution.rs::a_default_clocking_selection_names_a_clocking_block`

### §19.3–§19.10

**Rules**

- A covergroup is a scope, in a package, a module, a program, an interface, a checker, a class or `$unit`: its formal arguments, those of `with function sample` included, are its names, in one lexical scope, so a name in both lists is declared twice;
- a formal is an input, by default, or a `ref`, and an `output` or an `inout` is reported at the direction.
- The clocking event, the expressions of the coverpoints, their guards and their bins, the values of the options and the crosses are read in the covergroup, then in the scope the covergroup is declared in.
- A covergroup declared in a class is embedded and declares an instance variable (§19.4).
- A coverpoint is named by its label or by the single variable its expression is;
- one of another expression has no name the language uses;
- a data type is written with a label;
- a coverpoint or a cross declared twice in a covergroup is reported at the second.
- The bins of a coverpoint are declared in a scope of their own, which no expression reads in.
- An identifier refers to a coverpoint in the list of a cross, after a covergroup variable in a hierarchical name and after `::` through a covergroup type, and nowhere else (§19.5, §19.6, §8.23).
- A cross lists the coverpoints of its own covergroup or the variables visible in it, and a variable crossed gets a coverpoint named after it;
- anything else is reported at the item.
- `binsof` names a coverpoint the cross lists, or a bin of one.
- The selection of a bin that is a name is the coverpoint, or the cross, the bin is declared in, and `item` in the `with` filter of a coverpoint's bin is the candidate value (§19.5.1.1, §19.6.1.2).
- `option` and `type_option` are built-in structures with the members of §19.10, at the levels of Tables 19-2 and 19-4: an option that is none, one written at a level it does not belong to and one specified twice for one item are reported, and its value is read where it is written (§19.7).
- A variable of a covergroup type is instantiated by `new`;
- it has the coverage items of the covergroup and not its formal arguments, which no hierarchical name reaches (§19.3), and the methods of Table 19-5.
- See the covergroup probes below.

**What is not resolved**

- A function declared in a cross body, and the types `CrossValType` and `CrossQueueType` the cross declares, are not parsed (§19.6.1.3).
- A name in a bins expression that is neither a constant nor a non-ref argument of the covergroup, a `type_option` whose value is not a constant expression and a formal of the sample method used outside a coverpoint or a guard are not reported: each needs the type system (§19.5, §19.7.1, §19.8.1).
- A transition set whose item is a list of ranges, `([7:9],10=>11,12)`, and a select expression with `intersect` inside parentheses are not parsed (§19.5.2, §19.6.1).

**Read by**

- `build_covergroup`
- `declare_coverpoint`
- `declare_cross`
- `resolve_coverpoint`
- `resolve_cross`
- `coverage_option`
- `binsof`
- `member_of_value`

**Tests**

- `tests/name_resolution.rs::a_covergroup_is_a_scope_for_its_formals_and_what_it_covers`
- `tests/name_resolution.rs::a_name_used_in_a_covergroup_is_resolved_in_the_scope_the_covergroup_is_declared_in`
- `tests/name_resolution.rs::a_name_no_scope_declares_is_reported_where_it_is_used_in_a_covergroup`
- `tests/name_resolution.rs::a_covergroup_may_be_declared_in_a_package_an_interface_a_program_a_checker_or_the_unit`
- `tests/name_resolution.rs::a_formal_argument_of_a_covergroup_is_an_input_or_a_ref`
- `tests/name_resolution.rs::the_formals_of_the_sample_method_belong_to_the_covergroup`
- `tests/name_resolution.rs::a_coverpoint_is_named_by_its_label_or_by_the_variable_it_covers`
- `tests/name_resolution.rs::a_coverpoint_or_a_cross_declared_twice_in_a_covergroup_is_reported_at_the_second`
- `tests/name_resolution.rs::a_coverpoint_with_a_data_type_is_named_by_its_label`
- `tests/name_resolution.rs::a_coverpoint_name_is_read_in_a_cross_in_a_hierarchical_name_and_after_scope_resolution_only`
- `tests/name_resolution.rs::a_cross_lists_the_coverpoints_of_its_covergroup_and_variables`
- `tests/name_resolution.rs::a_cross_item_that_is_no_coverpoint_and_no_variable_is_reported`
- `tests/name_resolution.rs::binsof_names_a_coverpoint_the_cross_lists_or_a_bin_of_one`
- `tests/name_resolution.rs::the_selection_of_a_bin_names_its_own_coverpoint_or_cross_only`
- `tests/name_resolution.rs::item_in_the_filter_of_a_coverpoint_bin_is_the_candidate_value`
- `tests/name_resolution.rs::a_coverage_option_is_read_at_its_level_specified_once_and_with_its_value`
- `tests/name_resolution.rs::an_embedded_covergroup_declares_an_instance_variable_that_reads_the_class`
- `tests/name_resolution.rs::a_covergroup_variable_has_the_methods_of_a_covergroup`
- `tests/name_resolution.rs::a_formal_argument_of_a_covergroup_is_not_reached_by_a_hierarchical_name`
- `tests/name_resolution.rs::the_bins_of_a_coverpoint_are_declared_in_its_own_scope`
- `tests/name_resolution.rs::the_covergroup_of_the_standard_crosses_coverpoints_and_selects_bins`
- `tests/name_resolution.rs::the_covergroup_of_the_standard_with_arguments_and_implicit_coverpoints`

### §15.5.3, §16.9.11, §16.13.5

**Rules**

- A named event has the built-in method `triggered`, with or without parentheses (§15.5.3): an event declaration, an element of an array of events, and a variable, an argument, a struct member or a class property whose type is `event`, directly or through typedefs.
- An instance of a named sequence, and a formal argument of type `sequence`, have the methods `triggered` and `matched` (§16.9.11, §16.13.5).
- The state they read is one bit: a member after it is reported.
- A whole array or subarray of events has no `triggered`, and an event has no `matched`.
- The state a method reads is not a variable, so it is reported as the target of an assignment: blocking, nonblocking, compound, `++` and `--`, continuous, `force` and `release`, alone or in a concatenation or assignment pattern (§15.5.3, §16.13.6, A.8.5). Icarus Verilog 13.0 refuses such an assignment to an event's `triggered`, and Verilator 5.054 accepts it, so the standard decides (`an_assignment_to_a_triggered_state_is_refused_as_icarus_refuses_it`).
- An `event` declared in a class is a property of the class, under the rules of one that is not static (§8.10) and of `local` and `protected` (§8.18).

**What is not resolved**

- `matched` is not restricted to sequence expressions (§16.13.5);
- the state connected to an `output` argument or port, where the callee writes it, is not reported;
- neither reference reads a method of a sequence: Verilator 5.054 refuses `s.triggered` (`Can't find definition`) and reports `s(a).triggered` as unsupported, so the standard decides (`the_triggered_state_of_events_and_sequences_matches_verilator`).

**Read by**

- `trigger_state`
- `is_event`
- `is_sequence_formal`
- `check_state_write`
- `assigned_names`

**Tests**

- `tests/name_resolution.rs::the_triggered_state_of_an_event_or_a_sequence_is_read`
- `tests/name_resolution.rs::what_has_no_triggered_state_is_reported`
- `tests/name_resolution.rs::an_assignment_to_a_triggered_state_is_reported`

### §11.12, §16.8, §16.12

**Rules**

- The formal arguments of a `let`, a property and a sequence are the names of a scope its body is read in.
- A type written in the port list of a property or a sequence applies to each formal after it up to the next type, an attributed one included: `property p(T a, b)` gives `b` the type `T`, so a member of `b` is read in the type and one `T` lacks is reported; after a built-in type, `T a, bit c, b`, the formal is of that type and a member is reported (§16.8).
- A formal that writes no type before its name, with none written before it in the list, is untyped; so is one declared `untyped`, which is what the keyword is for after a typed formal (§16.8, §16.8.1). It has the type of the actual at each use, so a member of it, a call included, is not read in the declaration and nothing is reported (§11.12, §16.8). A formal that writes a type keeps its members.
- The port list of a `let` is read by its own rule (§A.2.11): a formal writes a data type or `untyped`, and no direction, which is reported once.
- The references: Verilator 5.054 accepts `let f(a)` and `let f(untyped a)` reading a member of the formal, answers `Unsupported: let typed ports` to a typed formal, and reads the member of an untyped formal against the actual of each use. Icarus Verilog 13.0 reads no `let`: `sorry: let declarations (f) are not currently supported.` A property, a sequence and a checker with formals it refuses at syntax. Verilator 5.054 answers `Untyped property port following a typed port` to `property p(T a, b)`, and reads every formal of a sequence and of a checker that writes no type as `logic`, refusing a member of it; so the assertion forms have no reference to compare with, and the standard decides.

**What is not resolved**

- A member of an untyped formal is not read against the actual of each use: `let f(a) = a.nope;` with a struct actual, which Verilator 5.054 refuses with `Member 'nope' not found in structure`, resolves with no diagnostic.

**Read by**

- `declare_subprogram`
- `member_of_value`
- `untyped_formal`

**Tests**

- `tests/name_resolution.rs::a_sequence_a_property_and_a_let_are_scopes_their_bodies_are_read_in`
- `tests/name_resolution.rs::a_member_of_an_untyped_formal_of_a_let_a_property_or_a_sequence_is_not_reported`
- `tests/name_resolution.rs::a_bare_formal_after_a_typed_one_in_a_property_a_sequence_or_a_checker_takes_its_type`
- `tests/name_resolution.rs::a_member_of_a_formal_that_has_a_type_is_still_reported`

### IEEE 1364-2005

**Rules**

- Verilog-2005 input uses Verilog-2005 keywords.
- A non-ANSI output direction declaration and a separate net or variable declaration bind to the same port.
- An undeclared identifier in a port connection, in a primitive terminal or on the left of a continuous assignment declares an implicit net of the current default type. The initial default is `wire`, and `default_nettype none` forbids an implicit net (IEEE 1364-2005 §4.5, clause 19). The §6.10 row details the shared lookup rules and their limits.
- `default_nettype` "can be used only outside of module definitions" (IEEE 1364-2005 §19.2): one inside a module is reported where it stands and changes nothing, and one inside a primitive or a configuration, which the clause does not name, is read from where it stands. The §6.10 row has the rule of IEEE 1800 and where the references differ.
- IEEE 1364-2005 §19.6 excludes `resetall` from module and primitive definitions. The resolver reports the directive there and preserves the previous default net type. A reset inside a configuration restores `wire`. With Verilog-2005 input, Icarus Verilog 13.0 agrees on all three, skipping the configuration itself. Verilator 5.054 rejects the reset in all three.

**What is not resolved**

- The shared lookup limits of §6.10 also apply to Verilog-2005. For example, in `leaf u(x); localparam x = 1;` the resolver uses the later parameter in the same scope and declares no implicit net.

**Read by**

- `resolve`
- `declare_port`
- `declare_implicit_nets`

**Tests**

- `tests/name_resolution.rs::verilog_2005_is_read_with_its_own_keywords`
- `tests/name_resolution.rs::a_non_ansi_output_can_have_a_separate_net_or_variable_declaration`
- `tests/name_resolution.rs::an_implicit_net_in_verilog_2005_declares_a_net`
- `tests/name_resolution.rs::default_nettype_records_each_builtin_default_in_both_languages`
- `tests/name_resolution.rs::default_nettype_in_verilog_2005_is_kept_outside_module_definitions`
- `tests/name_resolution.rs::resetall_in_verilog_2005_is_kept_outside_modules_and_primitives`

## Totals

38 rows: 16 done, 21 partial, 1 not started.

## Pattern variable probes against the pinned simulators

`tests/name_resolution_differential.rs::pattern_variable_scopes_follow_section_12_6`
checks seven programs. Icarus Verilog 13.0 reports a syntax error in each.
Verilator 5.054 and the resolver give the following results. IEEE 1800-2017
§12.6.1–§12.6.3 supply the scope rules where the references stop at the syntax.

| Probe | Verilator 5.054 | iapyx name resolution |
|---|---|---|
| A function returns the variable bound by a guarded case arm | Syntax error at `&&&` | The guard and return read the arm's variable. |
| A keyed structure pattern binds `.v` in a case arm | Unsupported case matches | The statement reads `v`. |
| An `if` matches a tagged member with payload pattern `.v` | Unsupported tagged pattern | The true branch reads `v`. |
| An `if` with a `&&&` guard uses `v` in both branches | Unsupported `&&&` expression | Only the use in the false branch is undeclared. |
| A conditional expression uses `v` in its true operand | Unsupported `matches` operator | The true operand reads `v`. |
| `bound_members` reads `p.field` in a case guard and return | Syntax error at `&&&` | Both reads reach the field of the matched struct. |
| `hidden_iterator` binds `.x` inside an array method's `with` filter | Unsupported syntax | The guard and true operand read the pattern variable. The false operand reads the iterator. |

## Package probes against the pinned simulators

Each probe uses a module named `top`. Icarus Verilog ran with
`-g2012 -tnull -s top` and Verilator with `--lint-only --top-module top`.
In the four probes involving package `q`, package `p` declares parameter
`V` and `top` reads `q::V`. The expected bindings follow §§26.3 and 26.6 of
[IEEE 1800-2017](https://fpga.mit.edu/6205/_static/F23/documentation/1800-2017.pdf).

| Probe | IEEE 1800-2017 | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `top` imports distinct parameters `a::N` and `b::N` | Reject | Reject | Accept |
| `q` imports `p::V` | Reject | Reject | Accept |
| `q` imports and exports `p::V` | Accept | Reject | Accept |
| `q` imports and exports `p::*` and uses `V` in a local parameter | Accept | Reject | Accept |
| `q` imports and exports `p::*` and never uses `V` | Reject | Reject | Accept |
| `m` imports `p::*`, reads `v`, then declares `int v;` | "If a wildcard imported symbol is made locally visible in a scope, any later locally visible declaration of the same name in that scope shall be illegal" (§26.3). | Reject, `has already been imported into this scope from package 'p'` | Accept |
| The same with `int v;` before the reference | The declaration hides the wildcard import (§26.3). | Accept | Accept |
| `m` imports `p::*`, calls `v();`, then declares `task v` | A call searches the locally visible identifiers to the end of the scope, so no import is made visible (§26.3). | Accept | Accept |

The last three probes instantiate `m` as `top.u` and run Verilator with
`--timing -Wno-fatal`. Verilator 5.054 accepts all three, including the
later declaration that §26.3 prohibits. The resolver agrees with Icarus
Verilog 13.0 on all three. The name resolution differential suite checks
both simulators' verdicts.

Both simulators accept a module that reads a compilation-unit variable before
importing a wildcard and then declares a local variable of the same name.
With `import p::*; localparam int R = V; localparam int V = 2;` and a
parameter `p::V`, Icarus reports that `V` has already been imported.
Verilator accepts the declaration. The resolver binds the first `V` to
`p::V` and diagnoses the later declaration (§26.3).

With `import a::*; localparam W = V; import b::*; localparam X = V;`, both
references bind to `a::V` in the resolver. Icarus accepts the program and
prints `1 1`. When the second import is `import b::V;`, Icarus and the
resolver diagnose the import. Verilator accepts both forms with
`--lint-only --timing -Wno-fatal`.

When `C first;` selects `a::C` before a second wildcard import, a later
`class D extends C` inherits `a::C::x`. A method reading that member
leaves the enclosing wildcard candidate `a::x` unused (§8.15, §26.3).
Verilator 5.054 accepts the enclosing module's subsequent declaration of
`x`. Icarus 13.0 reports an import conflict there.

For `import a::*; export a::V; parameter V=2;`, Icarus 13.0 reports the
conflict at the parameter. Verilator 5.054 accepts the program. With
the export before the import, Icarus reports an error at the export and
Verilator still accepts. The resolver permits either import/export order
(§26.6), reports the later parameter (§26.3), and binds a consumer's
qualified reference to the exported symbol.

## Package name space probes against the pinned simulators

Each probe follows the line `package p; parameter int N = 3; endpackage`
and has a module named `top`, which the probe is written in unless it says
otherwise. Verilator 5.054 ran with
`--lint-only --timing -Wno-fatal --top-module top` and Icarus Verilog 13.0
with `-g2012 -tnull -s top`. Icarus Verilog reads `int x = p::N;` where
nothing else is named `p`, and answers `syntax error` to every other probe
of this section, so it is a reference for that one alone.

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `int x = p;`, and `x = p; $display(p);` in a procedural block | The package name space is apart from the name spaces a simple name is searched in (§3.13): each name is reported as a package. | Reject, `Can't find definition of variable: 'p'` |
| `p v;` | A package is no type either (§3.13). | Reject, `Can't find typedef/interface: 'p'` |
| `int x = $unit::p::N;` | A package is none of the declarations of `$unit` (§3.13). | Reject, `Package/class for ':: reference' not found: 'p'` |
| `bind m child #(.W(p)) u();` in the compilation unit | The actual is reported as a package, and not as a declaration of `$unit` the directive does not see (§3.13, §23.11). | Reject, `Expecting expression to be constant, but variable isn't const: 'p'` |
| `int x = p.N;` | The names of a package are read with `::` (§26.3). | Reject, `Can't find definition of scope/variable: 'p'` |
| `int p;` in the compilation unit, then `int x = p;` | A declaration of the compilation unit is in another name space than the package (§3.13): it is no redeclaration, and `p` is the variable. | Accept |
| `class p; static int M = 7; endclass` in the compilation unit, or in `top`, then `int x = p::M;` | The scope rules resolve `p` to the class, which `::` then reads (§23.7.1, §8.23). | Accept |
| `int p; int x = p; import p::*; int y = N;` | An import names a package by its grammar (A.2.1.3), whatever the scope declares with the name. | Accept |
| `int x = p::N; int p;` | A declaration that follows the name is not visible to it (§6.5), so the scope rules do not resolve the name and it is the package (§23.7.1). | Accept |
| `module p; endmodule`, then `int x = p::N;` | The definitions name space is apart from the package name space (§3.13). | Accept |
| `int x = p::N;` | The scope rules do not resolve `p`, so `::` is the package scope resolution operator (§23.7.1, §26.3). | Accept, as Icarus Verilog 13.0 does |

Verilator 5.054 disagrees on these, and the resolver follows the standard:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `int p; int x = p::N;` | "If the prefix name can be resolved using the normal scope resolution rules, the `::` shall denote the class scope resolution operator. Otherwise the `::` shall denote the package scope resolution operator" (§23.7.1). The scope rules resolve `p` to the variable, which is none of the left operands of the class scope resolution operator, "a class type name, package name (see 26.2), covergroup type name, coverpoint name, cross name (see 19.5, 19.6), typedef name, or type parameter name" (§8.23): the name before `::` is reported, with the package it hides. | Accept |
| `parameter int p = 5; int x = p::N;` | The same rule, for the parameter. | Accept |
| `int p;` in the compilation unit, then `int x = p::N;` | The same rule: the search of a name ends at the compilation unit, "the compilation unit scope being the final scope searched" (§26.3), which declares the variable. | Accept |

The name resolution differential suite holds each reference to these
verdicts, in `package_names_agree_with_verilator` and
`package_names_hidden_before_the_scope_operator_follow_the_standard`.

## Built-in package probes against the pinned simulators

Each probe has a module named `top`. Verilator 5.054 ran with
`--lint-only --timing -Wno-fatal --top-module top`. Icarus Verilog 13.0
has none of the classes of `std` and answers `syntax error` to a
declaration of one and to `import std::*;`, so it is no reference here. The
clauses are those of IEEE 1800-2017.

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule | Verilator 5.054 |
|---|---|---|
| `process p; mailbox #(int) m; semaphore s;`, the same types after `std::` and after `$unit::`, `process::self()`, `import std::*;` and `import std::process;` | `std` is imported by wildcard into every compilation unit, and `std::` names it (§26.7). | Accept |
| Every method of the three classes, and `process::state` with its five values | The prototypes of §15.3, §15.4 and §9.7. | Accept |
| `class S extends semaphore;` and `class M extends std::mailbox #(int);` | The two classes can be base classes (§15.2). | Accept |
| A class of `std` as a type argument, as the type of a cast, as an index type and as the operand of `$bits` | Each is a type (A.2.2.1). | Accept |
| `package p; import std::*; export std::*; process a; endpackage`, then `import p::*; process b;` | `std` is imported and exported as any package is (§26.6). | Accept |
| `class mailbox;` in the compilation unit, or `class process;` in a package that `top` imports by wildcard, with the class of `std` after `std::` | The names of `std` are available "unless they are redefined by user code" (§26.7). | Accept |
| `mailbox #(int) m; int mailbox;` | The variable is declared after the type is read (§26.3). | Accept |
| `s.peek(1)` of a semaphore, `m.size()` of a mailbox, `p.stop()` and `process::stop()` of a process | The class has no such method. | Reject, at the name |
| `std::nosuch(a)` and `std::nosuch a;` | The package declares no such name. | Reject, at the name |
| `x = process;` with no variable `process` | A class is no value. | Reject, `Data type used where a non-data type is expected: 'process'` |
| `mailbox m;`, then `class mailbox;` later in the compilation unit | A class of the compilation unit is declared before its use (§3.12.1). | Reject, `Reference to 'mailbox' before declaration` |
| `function int mailbox::nosuch(int k);` | The method of a class is declared in the scope of the class (§8.24). | Reject, `extern not found that declares 'nosuch'` |

Verilator 5.054 disagrees on these, and the resolver follows the standard:

| Probe | Resolver rule | Verilator 5.054 |
|---|---|---|
| `mailbox m;`, and `import std::mailbox;` | "The default mailbox is typeless" (§15.4.9), so the type argument can be left out. | Reject, `Class parameter type without default value is never given value` |
| `import p::*;` in the compilation unit, where `p` exports a class `mailbox`, then `mailbox m;` | Accept: the class of `p` is read. §26.7 imports `std` by wildcard into the compilation unit, and §26.3 makes a name that two wildcard imports of a scope supply illegal, but §26.7 also has the names of `std` available "unless they are redefined by user code", and §15.2 says that the classes "can be redefined by user code in any other scope". The standard does not say which holds; the resolver takes the second. | Reject: it reads the class of `std` |
| `import p::semaphore;` in the compilation unit, then `semaphore s;` | An import by name is searched before any wildcard import (§26.3): the class of `p` is read. | Reject: it reads the class of `std` |
| `import p::*; import q::*;` in the compilation unit, where both export `mailbox`, then `mailbox m;` | The name is ambiguous between `p` and `q` (§26.3). | Reject: it reads the class of `std` |
| `mailbox m;`, then `class mailbox;` later in the module | A class of a module can be declared after its use, as one with another name can. | Reject, `Reference to 'mailbox' before declaration` |
| `package process; int k; endpackage`, then `process::k` | The package is a declaration of the user, which comes before the class of `std` (§26.7). | Reject, `Can't find definition of scope/variable/func: 'k'` |
| `package std;` | Accept, and `std::` reads that package. "Users cannot insert additional declarations into the built-in package" (§26.7), which a package of its own does not do. | Reject, `Redeclaring the 'std' package is not allowed` |
| `interface mailbox;`, then `module sub(mailbox m);` | The interface is what the port names (§25.3). | Reject: it reads the class of `std` |
| `mailbox #(int) m; import p::mailbox;` in the compilation unit | "If a wildcard imported symbol is made locally visible in a scope, any later locally visible declaration of the same name in that scope shall be illegal" (§26.3). The use is reported. | Accept |
| `process = 1; int process;` | A variable is declared before it is used (§6.5). | Accept |
| `int process; process p;`, and `process::self()` after it | The scope declares `process` as a variable, which the search finds first (§26.3, §23.7.1). | Accept |
| `process p = new;` | "Users cannot create objects of type process" (§9.7). | Accept |
| `class C extends process;` | "The process class cannot be extended" (§9.7). | Accept |
| `bind m sub #(.T(process)) s();` | "Declarations present or imported into $unit are not visible in the bind statement" (§23.11). `std::process` is read. | Accept |

The name resolution differential suite holds each to these verdicts, in
`std_classes_agree_with_verilator` and
`std_class_disagreements_with_verilator_follow_the_standard`.

## Modport and aggregate probes

These probes used Icarus Verilog 13.0 and Verilator 5.054. The Verilator
binary came from the PyPI wheel for release commit `bbb60a4`. Each
modport was declared in an interface instantiated by
`top`. Icarus ran with `-g2012 -tnull -s top` and Verilator with
`--lint-only -Wno-fatal --top-module top`.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `modport m(input a, output a)` with a declared signal `a` | A port identifier appears once per modport (§25.5.4). | Reject | Reject |
| `modport m(input missing)` | A simple port identifier refers to an item declared by the interface (§25.5). | Accept | Reject |
| `modport m(import missing)` with no corresponding task, function or export | A bare import names an interface subprogram (§25.7). | Construct unsupported | Reject |
| `modport m(clocking missing)` | The identifier names an interface clocking block (§25.5.5). | Construct unsupported | Reject |
| Read `R.flag` from a local parameter declared with a packed struct type | Member lookup follows the parameter's declared type (§6.20.2, §7.2). | Reject | Accept |

## Array method probes against the pinned simulators

These probes used Icarus Verilog 13.0 (`-g2012 -s top`) and Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), the versions in
`tools/oracle/pins.toml`. A parameterless array method may omit its
argument list (IEEE 1800-2017 A.8.2), and the array answers it before a
member of its element (§7.9, §7.10, §7.12). For class elements the
automated differential test compares the resolver with Verilator. The
Icarus results for classes come from manual probes. For packed structs
the test runs both simulators on each spelling separately.

| Probe | Verilator 5.054 | Icarus 13.0 | Resolver |
|---|---|---|---|
| `C q[$]; q.size` and `q.size()`, `C` a class | Accept | Reject, `Queue of type ... is not yet supported` | Accept |
| `C d[]; d.size`, `C a[int]; a.num`, each with and without parentheses | Accept | Reject, `Dynamic array of type ... is not yet supported`; `Type names are not valid expressions here` for the associative array | Accept |
| `C f[2]; f.reverse;` and `f.reverse();`, as statements (§7.12.2: the method returns `void`) | Accept | Reject, `Can't find task reverse in class C`: it reads the method as the element class's | Accept |
| `Item q[$]` with `local int size` in `Item` | Accepts `q.size` and `q.size()`. Rejects `q[0].size` as local (§8.18) | Reject, unsupported queue element type | Same as Verilator |
| `S q[$]; q.size` and `S d[]; d.size`, `S` a packed struct | Accept | Reject, `Queue of type ... is not yet supported` and `Dynamic array of type ... is not yet supported` | Accept |
| `S a[int]; a.num` | Accept | Reject, `Type names are not valid expressions here`: it reads no associative array whose index type is written as a type | Accept |
| `S f[2]; f.sum` and `f.sum()` in an expression | Accept | `f.sum` gives `Member sum is not a member of struct type`. `f.sum()` gives `Object top.f has no method "sum(...)"` | Accept |
| `S f[2]; f.reverse;` and `f.reverse();` as statements | Accept | Both report `Enable of unknown task` for `f.reverse` | Accept |
| `int f[2]; r = f.sum;` and `r = f.sum();` | Accept | Reject, `Variable f does not have a field named: sum` and `Object top.f has no method "sum(...)"` | Accept |
| `int q[$]; q.size` and `int d[]; d.size`, each with and without parentheses | Accept | Accept | Accept |
| `C q[$]; q.sizee` and `q.sizee()` | Reject, `Unsupported/unknown built-in queue method 'sizee'` | Reject, unsupported queue element type | Reject at `sizee` |
| `C f[2]; f.summ` and `f.summ()` | Reject, `Unknown built-in array method 'summ'` | `f.summ` gives `Class C has no property summ`. `f.summ()` gives `summ is not a method of class C` | Reject at `summ` |
| `S f[2]; f.summ` and `f.summ()` | Reject, `Unknown built-in array method 'summ'` | `f.summ` gives `Member summ is not a member of struct type`. `f.summ()` gives `Object top.f has no method "summ(...)"` | Reject at `summ` |

On a fixed array of packed structs, Icarus treats a bare reduction as a
field read, a parenthesized reduction as a method call, and either spelling
of the ordering statement as a task call. On a fixed array of classes,
Icarus looked for `reverse` in the element class. A manual control with
`$size(f)` on the same declaration compiled and printed `2` under `vvp`. IEEE 1800 A.8.2 permits
both spellings, and §7.12 gives these methods to the array. Verilator and
the resolver accept the valid calls and reject the misspellings.

## Built-in method probes against the pinned simulators

These probes used Icarus Verilog 13.0 (`-g2012 -s top`) and Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), the versions in
`tools/oracle/pins.toml`. A method built into a string (IEEE 1800-2017
§6.16) or into an enum value (§6.19.5) is a member of neither a class nor
an aggregate, and a string has no `strlen` or `puts` method.
`iapyx/tests/name_resolution_differential.rs` runs one program of each
refused probe among `REJECTED`, with both references, the accepted ones
in `builtin_methods_a_receiver_does_have_match_the_references`, and the
calls a class makes on its own object in
`builtin_methods_a_class_calls_on_its_own_object_match_the_references` and
`builtin_methods_in_the_body_of_a_class_match_the_references`. The
properties read in the arguments a class header gives its base class are
among `ACCEPTED`, with both references. The inline constraints of
`randomize()` have a table of their own, below.

| Probe | Verilator 5.054 | Icarus 13.0 | Resolver |
|---|---|---|---|
| `class C; int x; endclass`, `c.compare(c)`, `c.next()` and `c.size()` on a `C` object | Reject, `Class method 'compare' not found in class 'C'`, and the same for `next` and `size` | Reject, `compare is not a method of class C.`, and the same for `next` and `size` | Reject at the method |
| `class C extends B`, neither declaring `compare`, `c.compare(c)` | Reject, `Class method 'compare' not found in class 'C'` | Reject, `compare is not a method of class C.` | Reject at `compare` |
| `s_t v;`, `s_t` a packed struct, `v.compare("x")` and `v.len()` | Reject, `Unsupported: Member call on object`, as for `v.bogus()` | Reject, `Object top.v has no method "compare(...)"`, and the same for `len` | Reject at the method |
| `color_t c;`, `color_t` an enum, `c.len()` | Reject, `Unknown built-in enum method 'len'` | Reject, `Unknown enumeration method c.len.len().` | Reject at `len` |
| `string s; s.strlen()` and `s.puts("x")` | Reject, `Unknown built-in string method 'strlen'`, and the same for `puts` | Reject, `Method strlen is not a string method.` for the first, and `Enable of unknown task` for `s.puts` | Reject at the method |
| `C c = new; c.srandom(1)` | Accept | Reject, `Can't find task srandom in class C` | Accept: every class has `srandom()` (§18.13.3), which Icarus Verilog 13.0 does not read |
| `class C; rand int x; string s; function void f();` calling `randomize()`, `srandom(1)`, `get_randstate()`, `set_randstate(s)` and `rand_mode(0)` after `this` | Accept | Reject, `Can't find task randomize in class C` | Accept: the methods are built into the object of the class, which Icarus Verilog 13.0 does not read |
| The same five calls by name in the method | Accept | Reject, `Enable of unknown task ``randomize''` | Accept, as `this.randomize()` is |
| The same five calls after `super` in a class derived from `B` | Accept | Reject, `Can't find task randomize in class B` | Accept |
| `this.constraint_mode(0)`, `constraint_mode(0)` and `super.constraint_mode(0)`, the class declaring a constraint | Accept | Reject, `sorry: Constraint declarations not supported` | Accept |
| `this.randomize() with { x > 3; }` and `randomize() with { x > 3; }` | Accept | Reject, `syntax error` | Accept |
| The calls after `this` and by name in a nested class, in a method declared outside its class, and after `(this)` | Accept | Reject, `Invalid class item` for the nested class and `syntax error` for the others | Accept |
| In a static method, `randomize()` by name and `this.srandom(1)` | Reject, `Cannot call non-static member function 'randomize' without object` | Reject, `Enable of unknown task ``randomize''` and `Can't find task srandom in class C` | Reject: a static method has no object (§8.10) |
| `int y = this.randomize();` in the body of the class, and the same by name and after `super` | Accept | Reject, `randomize is not a method of class C`, and by name ``No function named `randomize'`` | Accept: the object exists while its properties are initialized (§8.7) |
| `static int y = this.randomize();`, the same by name and after `super`, and the same in a nested class | Reject, `Cannot call non-static member function 'randomize' without object` | Reject, ``No function named `this.randomize'``, and `syntax error` for the nested class | Reject at `randomize`: a static property is part of no object (§8.9) |
| `static string y = this.get_randstate();` | Accept | Reject, ``No function named `this.get_randstate'`` | Reject at `get_randstate`: it reads the state of an object (§18.13.4), and there is none (§8.9, §8.11) |
| `int a[this.randomize()];`, and the same by name and after `super` | Reject, `Cannot call non-static member function 'randomize' without object` | Reject, ``No function named `this.randomize'`` | Reject at `randomize`: §8.11 allows `this` in no constant expression |
| `constraint k { x > this.randomize(); }`, and the same by name and after `super` | Accept | Reject, `sorry: Constraint declarations not supported` | Accept (§8.11, §18.5.12) |
| `constraint k { this.rand_mode(0) > 0; }`, the same with `constraint_mode`, and both by name and after `super` | Reject, `'rand_mode()' with arguments cannot be called as a function`, then an internal fault | Reject, `sorry: Constraint declarations not supported` | Reject at the method: a constraint does not change the constraints (§18.5.12) |
| `randomize() with { x > this.rand_mode(0); }`, and the same by name and after `super` | Reject, `'rand_mode()' with arguments cannot be called as a function` | Reject, `syntax error` | Reject at `rand_mode` (§18.5.12) |
| `covergroup g; coverpoint this.randomize(); endgroup` in the class, and the same by name and after `super` | Accept, and after `super` reject, `'super' used on non-extended class` | Reject, `syntax error` | Accept: §8.11 allows `this` in a covergroup of a class, and `super` names the same object (§8.15) |
| `class C extends B(randomize());` | Accept | Reject, ``No function named `randomize'`` | Accept: the constructor passes the arguments on (§8.17) |
| `class C extends B(this.x);`, `x` a property of `C`, and `class C extends B(super.bx);`, `bx` a property of `B` | Accept | Accept | Accept: §8.11 does not list the arguments among the places for `this`, and both references read it there |
| `class C extends B(this.randomize());`, and the same after `super` | Internal fault, `Internal Error`, which is no refusal | Reject, `randomize is not a method of class C`, and after `super` the same of class `B` | Accept, as `extends B(randomize())` is |
| `class C extends B(this.get_randstate());`, the constructor of `B` taking a string, and the same after `super` | Accept | Reject, `get_randstate is not a method of class C`, and after `super` the same of class `B` | Accept, as `extends B(this.x)` is |
| `randomize;` and `void'(randomize);` in a method, and the same after `this` and `super` | Accept | Reject, `Enable of unknown task` | Accept (§13.5.5) |
| `s = get_randstate;`, `x = randomize;`, `if (!randomize) x = 1;` and `x = get_randstate.len();` in a method, and the same after `this` and `super` | Reject, `Can't find definition of variable: 'get_randstate'`, and `Can't find definition of scope/variable` for the last | Reject, ``Unable to bind wire/reg/memory `get_randstate'`` by name and `Class C has no property get_randstate.` after `this` | Accept: the parentheses of a class method that takes no argument are optional (§13.5.5) |
| `x = h.randomize;`, `s = h.get_randstate;` and `x = h.get_randstate.len();` on a handle | Accept the first, reject the others, `Member 'get_randstate' not found in class 'C'` | Reject, `sorry: Nested member path not yet supported for class properties.`, and `sorry: Method name nesting is not supported yet.` for the last | Accept (§13.5.5) |
| `x = srandom;` in a method, and the same after `this` and `super` | Reject, `Can't find definition of variable: 'srandom'` | Reject, ``Unable to bind wire/reg/memory `srandom'`` | Reject at `srandom`: it takes an argument (§18.13.3) |
| `t = get_randstate;` in a static method, and `s = get_randstate;` outside a class | Reject, `Can't find definition of variable: 'get_randstate'` | Reject, ``Unable to bind wire/reg/memory `get_randstate'`` | Reject at `get_randstate`: neither has an object (§8.10) |
| `this.bogus()` | Reject, `Can't find definition of task/function: 'bogus'` | Reject, `Can't find task bogus in class C` | Reject at `bogus` |
| `C::srandom(1)` outside the class | Reject, `Calling implicit class method 'srandom' without being under class` | Reject, `syntax error` | Reject at `srandom` |
| `srandom(1)` and `rand_mode(0)` outside a class | Reject, `Calling implicit class method 'srandom' without being under class`, and the same for `rand_mode` | Reject, `Enable of unknown task ``srandom''`, and the same for `rand_mode` | Reject at each name |
| `class D #(type T = A) extends T`, `d.compare(a)` | Accept | Syntax error: it reads no parameterized class | Accept: lookup does not follow the base (§8.25), so the members of the object are not all known |
| `module top #(parameter type T = C); class D extends T; endclass`, `d.len()`, `C` declaring `len` | Accept | Accept | Reject at `extends T`, by the gap above; the call adds no diagnostic |
| `C v; type(v) x;`, `x.strlen()` and `x.puts("x")`, `C` declaring both, and the same through `typedef type(v) T` and `localparam type T = type(v)` | Accept | Syntax error at `type(v)` | Accept: the type `type(v)` writes is not computed (§6.23) |
| `localparam type T = string; T s;`, `s.strlen()` and `s.puts("x")` | Reject, `Unknown built-in string method 'strlen'`, and the same for `puts` | Reject, `Method strlen is not a string method.` for the first, and `Enable of unknown task` for `s.puts` | Reject at the method |
| The class `D #(type T = A) extends T`, `d.len()`, `A` declaring no `len` | Reject, `Class method 'len' not found in class 'D#(class A)'` | Syntax error | Accept, by the gap above |

## Inline constraint probes against the pinned simulators

These probes used Icarus Verilog 13.0 (`-g2012 -s top`) and Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), the versions in
`tools/oracle/pins.toml`. Icarus Verilog 13.0 refuses `randomize() with` at
syntax, so Verilator 5.054 is the one reference for every probe.
`iapyx/tests/name_resolution_differential.rs` runs each program in
`inline_constraints_match_verilator_or_the_standard`, holding the resolver
to the last column. `q` is a handle of the class `D`, which declares the
property `d`; `lim` is a variable of the module the call is written in.

| Probe | Verilator 5.054 | Icarus 13.0 | Resolver |
|---|---|---|---|
| `q.randomize() with { d > lim; }`, `with { this.d > lim; }` and `with (d) { d > lim; }` | Accept | Reject, `syntax error` | Accept: `d` is the property of `D` and `lim` the variable of the module (§18.7, §18.7.1) |
| The same on `arr[0].randomize()`, on `(q).randomize()` and as a statement | Accept | Reject, `syntax error` | Accept |
| The same on `make().randomize()` | Reject, `Unsupported: 'randomize() with' on complex expressions` | Reject, `syntax error` | Accept: the result of the call is the object randomized (§13.4.1, §18.7) |
| A property a base class declares, an enum literal, a method called with its argument and `h.e` through a property `h` | Accept | Reject, `syntax error` | Accept: each is read in the class as it is after `this` |
| `req.randomize() with { addr > lim; }`, `req` inherited from `seq #(txn)` and of the type of its parameter | Accept | Reject, `syntax error` | Accept |
| `u.randomize() with { z > lim; }` in a generic class, `u` of the type of a parameter | Accept | Reject, `syntax error` | Accept, in each specialization the design uses (§8.25) |
| `with { d > local::lim; }`, `lim` in an enclosing scope of the call or supplied by a wildcard import | Accept | Reject, `syntax error` | Accept: `local::` searches the scope of the call (§18.7) |
| `with { d > local::d; }`, the caller not declaring `d` | Reject, `Can't find definition of scope/variable/func: 'd'` | Reject, `syntax error` | Reject at `local::d` alone |
| `with { 1 > this.lim; }` in a method of a class that declares `lim`, `D` not declaring it | Reject, `Can't find definition of variable/method: 'lim'` | Reject, `syntax error` | Reject: `this` is the object of `D` |
| `with (both) { d > lim; }` and `with () { d > lim; }` | Reject, `Can't find definition of variable: 'd'` | Reject, `syntax error` | Reject at `d`: a name outside the list is not searched in the class (§18.7.1) |
| `with (both) { this.d > lim; }` | Accept | Reject, `syntax error` | Accept: the list does not apply to `this` |
| `with (nosuch) { this.d > lim; }` | Reject, `Identifier 'nosuch' in 'with (...)' identifier list is not a member of the randomize() target class` | Reject, `syntax error` | Reject in the list |
| A property `local` or `protected` in `D`, the call written outside `D` | Reject, `'d' is hidden as 'local'`, and the same for `protected` | Reject, `syntax error` | Reject: the member is hidden where the name is written (§8.18) |
| `r = local::x;` outside an inline constraint | Reject, `Illegal 'local::' outside 'randomize() with'` | Reject, `syntax error` | Reject: `local::` is allowed in an inline constraint only (Annex A, footnote 43) |
| `rand_mode(0)`, `this.rand_mode(0)` and `q.rand_mode(0)` in the constraint of `q` | Reject, `Calling implicit class method 'rand_mode' without being under class` by name and after `this`, and `'rand_mode()' with arguments cannot be called as a function` on the handle | Reject, `syntax error` | Reject: a function in a constraint does not change the constraints (§18.5.12) |
| `with { super.b > 1; }` on a handle, `D` extending a class that declares `b` | Reject, `'super' used outside class` | Reject, `syntax error` | Accept: `super` names the base class of the object randomized (§18.7, §8.15) |
| `with { d > local::this.lim; }` in a method of a class that declares `lim` | Reject, `syntax error` at `this` | Reject, `syntax error` | Accept: `local::this` is the object of the scope of the call (§18.7) |
| `randomize() with { x > local::x; }` in a method whose argument is `x` | Reject, `Illegal 'local::' outside 'randomize() with'` | Reject, `syntax error` | Accept: the object randomized is the object of the class, and `local::x` its argument (§18.7) |

## Upward reference probes against the pinned simulators

Each probe has the one top `top`, which instantiates `child` under two or
three parents, and reads `l.q` in `child`. Icarus Verilog 13.0 ran with
`-g2012 -s top` and Verilator 5.054 with
`--lint-only --timing -Wno-fatal --top-module top`;
`iapyx/tests/name_resolution_differential.rs` runs the same programs.
Icarus Verilog reports the instance a name fails in, `Unable to bind
l.q in top.b.c`; the resolver's diagnostic names the same instances and
reports a name every instance fails to find once.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| Each parent instantiates `leaf l()`, one parent `leaf2 l()` | Each instance resolves the name through its own enclosing instances, so one name may denote a different declaration in each (§23.8). | Accept | Accept |
| `leaf` reads `x.a` in its parent `mid #(s_t) good()`, where `T x` has a packed struct type with field `a` | Accept. The upward search finds `x` in `top.good`, whose type argument supplies the field (§6.20.3, §23.8). | Reject, cannot bind `x.a` in `top.good.l` | Reject, cannot find `x` |
| One parent declares `wire l` | The name resolves in one instance and not in another; the others do not make it legal. | Reject | Reject |
| One parent declares nothing | A name found by some instances and not others is reported in those that do not find it. | Reject | Reject |
| A localparam disables one block and gives a loop zero iterations. The only live block contains both `leaf l()` and `child c()`. | Accept. Only the live child searches for `l.q` (§23.8, §27.4–§27.5). | Accept | Reject, cannot find `l` |
| A child occurs only in an inactive branch | Accept. The upward reference has no instance in which to bind (§23.8, §27.5). | Accept | Accept |
| A generate case matches `4'shf` to `4'hf`, selecting a child with no enclosing `l` | Reject. Case equality selects the arm with the missing name (§27.5, §23.8). | Reject | Reject |
| No parent declares `l` | The name is not declared in any enclosing instance. | Reject | Reject |

The search of the first name goes on through the enclosing scopes until
every name of the path is matched (§23.8 b), c)). Each probe below has the
one top `top`; `user` reads the path under `mid`, or under one of two
parents, the parent has an `s` without what the path reads after it, and a
scope around has one with it. Both references stop at the first scope that
has the name. Icarus Verilog 13.0 and Verilator 5.054 ran as above, and
`iapyx/tests/name_resolution_differential.rs` runs the programs.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `mid` instantiates `none s()`, `user` reads `s.x`, `top` instantiates `leaf s()` | Accept. The search goes on past the `s` of `mid` to the `s` of `top`, until all name components are matched. | Reject, cannot bind `s.x` in `top.m.u` | Reject, cannot find `x` in `s.x` |
| `mid` instantiates `leaf s [0:1] ()`, `user` reads `s[3].x`, `top` instantiates `leaf s [0:3] ()` | Accept. An index that selects no element of the nearest array does not end the search. | Accept | Accept |
| `mid` instantiates `none s()`, `user` calls `s.t` | Accept, by the same rule. | Accept | Reject, cannot find `t` in `s.t` |
| `mid` declares `wire s`, `user` reads `s.x`, `top` instantiates `leaf s()` | Accept. A net or a variable that has the first name and does not complete the path does not end the search. | Accept | Reject, cannot find `s` |
| `mid` instantiates `leafa s()`, whose struct `q` has no `b`; `top` instantiates `leafb s()`, whose `q` has one; `user` reads `s.q.b` | Reject. The path reached a structure after its first name: no further upwards step is taken. | Reject, `b` is not a member of the struct `q` | Reject, member `b` not found in the structure |
| `user` itself instantiates `none s()` and reads `s.x`, `top` instantiates `leaf s()` | Reject. The first name is found in the scopes of the module itself, which decide the path. | Reject | Reject |
| `user` is in the generate block `g` of `mid`, which instantiates `none s()`; `top` instantiates `leaf s()` | Accept. The search goes on from the generate block to the module around it, then to `top`. | Reject, cannot bind `s.x` in `top.m.g.u` | Reject |
| No enclosing instance declares `s`, and `s` is a top-level module | Accept. The search goes on to the top-level instance. | Reject | Reject |
| `user` is under `p1`, which instantiates `leaf s()`, and under `p2`, which instantiates `none s()`; `top` instantiates `leaf s()` | Accept. Each instance searches through its own enclosing instances: the first reads its own `s.x`, the second goes on to the one of `top`. | Reject, cannot bind `s.x` in `top.b.u` | Reject |

A path that no enclosing scope completes is reported where the nearest
scope fails, as before: `s.x` past an instance without `x` and a `top`
without `s` reports `x` in `s`.

A path that reaches a class object after its first name takes no further
upward step wherever the path fails after it (§23.8 b)). In each probe
below `mid` instantiates `near s()`, whose `h` is a class handle whose
virtual interface `a` has a `member` without `P`; `top` instantiates `far
s()`, whose `h`, `a` and `member` are instances that reach the `P` of
`leaf`; and `user` reads `s.h.a.<member>.P`. Icarus Verilog 13.0 reads no
virtual interface property of a class, so each program is a syntax error to
it and it gives no verdict. Verilator 5.054 ran as above, and
`iapyx/tests/name_resolution_differential.rs` runs the programs.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `member` is the modport `mp` of the interface | Reject. The path reached a class object after its first name: no further upwards step is taken, though the path fails in the modport and not in the object. | No verdict, syntax error | Reject, member `P` not found in interface `bus` |
| `member` is the function `fn` of the interface | Reject, by the same rule. | No verdict, syntax error | Refused for another reason, a member of the result of a call; no verdict on the rule |
| `member` is the generate block `gb` of the interface | Reject, by the same rule. | No verdict, syntax error | Internal error; no verdict |
| `mid` has no `s` | Accept. The nearest `s` is the one of `top`, which reads the whole path. | No verdict, syntax error | Accept |

A reference written `$root.top.l.q` (§23.6) is a syntax error to Icarus
Verilog 13.0 and is accepted by Verilator 5.054. Icarus Verilog does not read
the `$root` prefix in that position, so this is not a disagreement about the
rule, and the resolver follows the standard.

The upward references a class body reads were run the same way on
2026-12-23. A class is a scope (§23.9) and not a design element (§3.2), so
step a) of §23.8 leaves the classes that enclose the name at the design
element that declares the outermost one, and steps b) and c) go on from each
instance of that element. Each program below declares the class in `mid`,
which `top` instantiates as `m`, unless the probe says otherwise, and reads
the name in a method of the class.
`an_upward_name_in_a_class_body_one_instance_cannot_find_names_it_as_icarus_does`
holds Icarus Verilog to the instance it names;
`an_upward_name_in_a_class_body_agrees_with_verilator` holds Verilator to
the programs Icarus Verilog 13.0 gives no verdict on, and
`a_class_in_a_generate_block_that_is_not_elaborated_follows_the_standard`
to the disagreement; the other programs are among those both references
accept and those both refuse.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `foo.y`, `top` declaring `leaf foo()` with `int y = 5` | Accept. The name is searched from `top.m`, the instance of the element that declares the class (§23.8, §23.9, §3.2). | Accept, prints `y=5` | Accept |
| `mid.q + m.q`, `mid` declaring `int q = 3` | Accept. The name of the element and the name of the instance are both found by the upward search (§23.8). | Accept, prints `q=6` | Accept |
| `top` instantiates `mid` under two parents, one with `leaf foo()`, the other with `leaf7 foo()`, whose `y` is 7 | Accept. Each instance of the element that declares the class resolves the name through its own enclosing instances (§23.8). | Accept, prints `5 7` | Accept |
| The same two parents, the second without `foo` | Reject. The parent that does not find the name is the instance reported (§23.8). | Reject, `Unable to bind foo.y in top.b.m.C.f` | Reject, cannot find `foo` |
| No instance encloses a `foo` | Reject, once. | Reject, `Unable to bind foo.y in top.m.C.f` | Reject |
| The class in a package, or in the compilation unit, reads `foo.y` | Reject. No instance encloses the class, so the search starts from `$root` and finds no `foo` there (§23.8). | Reject | Reject |
| The class in the compilation unit reads `top.foo.y` | Accept. A top-level instance is found from `$root` (§23.8). | Accept, prints `5` | Accept |
| `foo.t`, `foo` a task of `leaf` | Accept. The first name of the path is searched as that of every hierarchical name is (§23.8). | Accept | Accept |
| The class declared in an interface `mid` | Accept. An interface is a design element, and one that is instantiated (§3.2). | Accept, prints `5` | Accept |
| `mid` instantiated in a live generate block of `top` | Accept. The name is read in each instance of the element that declares the class, wherever it is instantiated (§27.5). | Accept, prints `5` | Accept |
| `get_randstate.len()`, `top` instantiating `leaf get_randstate()` whose `len` returns 3 | Accept. A declaration of the name is read before the method built into every object (§18.13.3). | Accept, prints `3` | Accept |
| The same, `leaf` declaring no `len` | Reject at `len`: the instance is read, and it has no such member. | Reject, `No function named get_randstate.len` | Reject, cannot find `len` |
| A simple name `z`, `top` declaring `int z` | Reject. A simple name does not reach an enclosing instance (§23.9). | Reject | Reject |
| A nested class; a method declared outside its class; a parameterized class; a constraint; a class declared in a live generate block of an element `top` instantiates | Accept. Where the class is declared changes nothing beyond the classes the search leaves (§23.8, §23.9). | No verdict: a syntax error, an unsupported construct, or an assertion failure on a class in a generate block | Accept |
| A class declared in a generate block that is not elaborated reads `nosuch.y` | Accept. Only the selected block is instantiated (§27.5), so no instance reads the name. | No verdict: an assertion failure | Reject, cannot find `nosuch`; the resolver follows the standard |
| `ib.x` in a class of `mid(interface ib)`, `top` passing `bus b()` | Accept. The port has the interface of its connection in each instance of the element that declares the class (§25.3.3). | No verdict: a syntax error at the port | Accept |
| The same, and `mid m2(n)` passing an interface without `x` | Reject at `x`, in `top.m2` alone. | No verdict: a syntax error at the port | Reject, `In instance 'top.m2'` |

## Names read through an instance in a block that is not elaborated, against the pinned simulators

A conditional generate construct selects at most one generate block of a
set of alternatives by a constant expression and instantiates it (IEEE
1800-2017 §27.5), and a loop generate construct instantiates a block for
each iteration (§27.4). A hierarchical name is read in an instance (§23.8),
and a block that is not instantiated is in none: the resolver reads nothing
of the path written there. The row "A child occurs only in an inactive
branch" above records it for a first name an upward search finds, and the
same holds for an instance the lexical scopes find. The path is not read
at all, so a member that does not exist is not reported either; checking it
against the declaration of the instantiated module would make a lexical
first name stricter than an upward one.

Each probe below has the one top `top`; `leaf` declares `int y`, and `foo`
is an instance of it. Icarus Verilog 13.0 ran with `-g2012 -s top`. Verilator
ran with `--lint-only --timing -Wno-fatal --top-module top` as Verilator
5.054 for the first four programs when the gap was filed, and as the
unpinned local 5.050 in place of the pinned release for every program on
2026-12-23. `iapyx/tests/name_resolution_differential.rs` has the first
seven programs in `ACCEPTED`, the rule tests of
`iapyx/tests/name_resolution.rs` hold the eighth, and
`a_member_through_an_instance_in_an_inactive_block_follows_icarus` holds each
reference to its own verdict on the four programs of the last three rows.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator |
|---|---|---|---|
| `foo` in `top`, the read `foo.y` in `if (0) begin : g` | Accept. The read is in no instance; nothing of its path is checked (§23.8, §27.5). | Accept | Accept |
| `foo` and the read both in the block | Accept, by the same rule. | Accept | Accept |
| `for (genvar i = 0; i < 0; i++) begin : g`: a loop of no iteration | Accept, by the same rule (§27.4, §27.5). | Accept | Accept |
| `if (P) begin : g` in `mid #(int P = 0)`, instantiated with its default | Accept, by the same rule. | Accept | Accept |
| `child`, which reads `foo.y`, instantiated only in a block that is not elaborated | Accept. The element is in no instance. | Accept | Accept |
| An array of instances, `foo[0].y` | Accept, by the same rule. | Accept | Accept |
| An instance of an interface, `b.y` | Accept, by the same rule. | Accept | Accept |
| `mid #(1)` and `mid #(0)` both instantiated | The read is in `top.a` alone, the one instance whose block is elaborated. | Accept | Accept |
| `foo.nosuch` in the block, `foo` in the block or in `top` | Accept. Nothing of the path is checked, as for an upward first name (§23.8, §27.5). | Accept | Reject, `Can't find definition of 'nosuch' in dotted variable/method` |
| `foo.nosuch` in `mid`, which `top` instantiates in the block | Accept, by the same rule: an upward first name in no instance. | Accept | Reject, `Can't find definition of 'nosuch' in dotted variable/method` |
| `foo.nosuch` in an `if (1)` block | Reject. The read is in `top.g`, which has no such member. | Reject, ``Unable to bind wire/reg/memory `foo.nosuch' in `top.g'`` | Reject, `Can't find definition of 'nosuch' in dotted variable/method` |

The member of a named block is read where the block is declared, in an
elaborated block or not: `h.nosuch` in a block that is not elaborated is
reported as it is in one that is, and `iapyx/tests/name_resolution.rs::a_member_through_an_instance_in_an_inactive_block_is_not_checked`
holds both.

## Generate condition probes against the pinned simulators

A string literal is an unsigned vector of eight bits a character (IEEE
1800-2017 §5.9), and a condition is true when the vector is nonzero
(§11.4.7, §27.5). Icarus Verilog 13.0 ran with `-g2012 -s top` and Verilator
5.054 with `-Wno-fatal --top-module top`: `--lint-only --timing` for the
first probe, whose exit status is what the differential test reads, and a
build run to completion (`vvp`, `--binary --timing`) for the other probes.
`iapyx/tests/name_resolution_differential.rs` runs the first program.
`iapyx/tests/elaboration_differential.rs` compares the hexadecimal escape
probe's selected scopes and parameter values.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `if ("abc") begin : g wire y; end`, then `assign w = g.y` | The block `g` is the active branch; `g.y` is its `y` (§27.5, §23.7). | Accept | Accept, `WIDTHTRUNC`: `If's CONST '24'h616263' generates 24 bits` |
| `if ("") begin : then ... end else begin : otherwise ... end` | An empty string is a zero vector, so `otherwise` is the active branch (§27.5). | `else top.otherwise` | `else top.otherwise` |
| `("abc") ? 3 : 4` and `("") ? 3 : 4` as local parameters | The condition selects as a vector condition does (§11.4.7). | `3`, `4` | `3`, `4` |
| `"\x00"` and `"\x00A"` as generate and conditional operator tests | Decode at most two hexadecimal digits per escape (§5.9.2). The zero byte selects false. The zero byte followed by `A` selects true (§11.4.7, §27.5). | `top.zero`, `top.mixed`, parameters `0`, `1` | `top.zero`, `top.mixed`, parameters `0`, `1` |

## Loop index probes against the pinned simulators

"Within the generate block of a loop generate construct, there is an
implicit localparam declaration" of the name of the loop index variable, and
"It can be referenced with a hierarchical name" (IEEE 1800-2017 §27.4). Each
probe has the one top `top` and ran with Icarus Verilog 13.0 (`-g2012 -s
top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module
top`). The first five probes are the ones the references disagree on, and
the resolver follows the standard. `iapyx/tests/name_resolution_differential.rs`
runs every program: the first five in
`a_loop_index_read_through_a_hierarchical_name_matches_icarus_and_the_standard`,
the next three and the three nested loops both references refuse among the
programs both references refuse, the loops of no iteration in
`a_nested_loop_over_one_genvar_in_a_loop_of_no_iteration_is_refused_as_verilator_refuses_it`,
the accepted loops among the programs both references accept, and the last
two in `a_block_declaring_its_loop_index_by_name_is_reported_where_the_references_disagree`.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `genvar i; for (i = 0; i < 2; i = i + 1) begin : g reg q; end`, then `g[1].i` | Accept. The implicit localparam "can be referenced with a hierarchical name" (§27.4). | Accept | Reject, `Can't find definition of 'i' in dotted variable/method` |
| `for (genvar i = 0; i < 2; i = i + 1) begin : g reg q; end`, then `g[1].i` | Accept (§27.4). | Accept | Reject, `Genvar 'i' used outside generate for loop` |
| The first loop around a second one over `genvar j`, `for (j = 0; j < 2; j = j + 1) begin : h reg q; end`, then `g[1].h[0].j` and `g[1].i` | Accept (§27.4). | Accept | Reject, `Can't find definition` of `j` and of `i` |
| `g[1].i` read in a child instance of the block | Accept. The first name is searched upward through the enclosing instances (§23.8). | Accept | Reject, `Can't find definition of 'i' in dotted variable/method` |
| Two loops over one `genvar i`, over 0 and 1 and over 2 and 3, then `g[0].i` and `k[3].i` | Accept (§27.4). | Accept | Reject, `Can't find definition of 'i' in dotted variable/method` |
| The nested loops above, then `g[1].h[0].i` | Reject. The inner block declares `j` alone. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'i' in dotted variable/method` |
| The first loop, then `g[1].nope` | Reject. The block declares nothing of that name. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'nope' in dotted variable/method` |
| The first loop, then `g[5].i` | Reject. The index selects no block (§23.6, §27.4). | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'i' in dotted variable/method` |
| The first loop around a second one over the same `genvar i`, `for (i = 0; i < 2; i = i + 1) begin : h reg q; end` | Reject at the index of the nested loop. "It is not possible to have two nested loop generate constructs that use the same genvar": the index is an implicit localparam inside the block of the loop around (§27.4). | Reject at the nested loop, ``generate "loop" variable 'i' is not a genvar in this scope.``, once per iteration of the loop around | Reject at the loop around, `Unsupported: Can't unroll generate for; genvar assigned *inside* loop`, then `For loop doesn't have genvar index, or is malformed` |
| The same, with `if (1) begin : c` between the two loops, and the same without the block `g` around the nested loop | Reject. A conditional between the two loops and a single item of the loop around do not end the nesting (§27.4). | Reject, the same message | Reject, the same two messages |
| The first loop running no iteration, `i < 0`, and the loop around declaring its genvar, `for (genvar i = 0; i < 0; i = i + 1) begin : g` | Reject. The nesting is a property of the source (§27.4). | Accept: the loop around runs no iteration | Reject, the same two messages |
| The nested loop declaring a genvar of its own, `for (genvar i = 0; i < 2; i = i + 1) begin : h reg q; end`, in a loop over `genvar i` and in `for (genvar i = 0; ...) begin : g`; two loops side by side over `genvar i`; two nested loops over `genvar i, j` | Accept. A loop whose header declares a genvar of its own uses another one, and two loops that are not nested do not share one (§27.4). | Accept | Accept |
| The first loop, its block declaring `reg i;` | Reject. The block declares `i` twice: its implicit localparam and the `reg`. | Accept | Reject, `Non-genvar used in generate for: 'i'`, then `Unrolling generate loop took too long` |
| The second loop, its block declaring `reg i;` | Reject, the same. | Accept | Reject, `Duplicate declaration of signal: 'i'`, then `Verilator internal fault` |

Verilator 5.054 refuses the last two probes by rules of its own, neither
being the standard's. In the last it reports the duplicate and then ends in
an internal fault, with exit status 139 on Linux x86-64. In the one before
it reads the `i` of the loop header as the `reg` of the block. Icarus
Verilog 13.0 accepts both.

Of the nested loops over one genvar, the resolver reports each at its index
and, as elaboration refuses the loop around, that the active generate scopes
of that loop cannot be determined. Measured on 2026-12-23 with the pinned
releases.

The resolver judges no target of an assignment, so it accepts a loop index
written as one, `initial g[1].i = 0;`, in either form of the loop, as it
accepts `initial P = 0;` for a parameter. Icarus Verilog 13.0 and Verilator
5.054 refuse the three programs. It also accepts a genvar referenced outside
a loop generate scheme, `genvar i; initial $display(i);`, which §27.4
forbids, and both references refuse it. The differential test runs none of
these four programs.

## Implicit generate name probes against the pinned simulators

A generate block that declares no name takes an implicit one,
`genblk<n>`, and while the scope around it declares that name a zero goes
before the number until the name is free (IEEE 1800-2017 §27.6; IEEE
1364-2005 §12.4). Each probe has the one top `top` and ran with Icarus
Verilog 13.0 (`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing
-Wno-fatal --top-module top`), on 2027-01-02. The numbering is the one both
references read,
which [elaboration](elaboration-coverage.md) reads as well: the number is
that of the construct among the generate constructs directly in the scope
around its block, a construct that names its block included, the
alternatives of one conditional and the iterations of one loop sharing it,
and the numbering starting again within a block.
`iapyx/tests/name_resolution_differential.rs` runs every program: the ones
both references accept among the programs both references accept, the ones
both refuse among the programs both references refuse, and the rest in
`implicit_generate_names_where_the_references_disagree_follow_the_standard`.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `if (1) begin wire x; end`, then `genblk1.x` and `top.genblk1.x` | Accept. The block is declared under its implicit name in the scope around it (§27.6). | Accept | Accept |
| `if (1) begin : named wire a; end if (1) begin wire b; end`, then `genblk2.b` | Accept. A construct that names its block takes a number (§27.6). | Accept | Accept |
| The same, then `genblk1.b` | Reject. No block is `genblk1`. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of scope/variable: 'genblk1'` |
| `for (genvar i = 0; i < 2; i = i + 1) begin wire x; end`, then `genblk1[0].x` and `genblk1[1].x`; the same loop whose body is one item, `wire x = 1;` | Accept. A loop without a name is indexed by its implicit name (§27.4, §27.6). | Accept | Accept |
| The same loop, then `genblk1[2].x` | Reject at the index. It selects no block (§23.6, §27.4). | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'x' in dotted signal` |
| The same loop, then `genblk1.x` | Reject. A loop generate block takes an index. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'x' in dotted signal` |
| Eight constructs in `top`: a named block; an unnamed one; an unnamed loop; a `case` with a named arm and an unnamed default; an unnamed block around an unnamed one; `if (1) for (...) begin : h`; `if (1) if (1) begin wire i; end`; a loop whose body is `if (1) begin : l`, then `genblk2.b`, `genblk3[1].c`, `genblk4.e`, `genblk5.f`, `genblk5.genblk1.g`, `genblk6.genblk1[1].h`, `genblk8[1].genblk1.l` and `named.a` | Accept. The numbers follow the constructs; the numbering starts again within a block; a loop that is a branch of a conditional is numbered in the branch's block (§27.5, §27.6). | Accept | Accept |
| The same, then `genblk7.i` | Accept. A conditional that is the whole branch of another is part of it and opens no block (§27.5). | Accept | Reject, `Can't find definition of 'i' in dotted variable/method: 'genblk7.i'` |
| `if (1) begin wire x; end`, then `genblk1.nope` | Reject. The block declares nothing of that name. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'nope'` |
| `if (1) begin wire x; end`, then `genblk01.x` | Reject. Nothing takes `genblk1`, so no zero is added. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of scope/variable: 'genblk01'` |
| `localparam genblk1 = 1, genblk01 = 1; wire genblk2;` after two unnamed blocks, then `genblk001.x` and `genblk02.y`; the same with `wire genblk1, genblk01;` before the block; `if (1) begin wire genblk1; if (1) begin wire x; end end`, then `genblk1.genblk01.x` | Accept. A zero goes before the number while the scope declares the name, a declaration after the block taking it as one before it does (§27.6). | Accept | Reject, `Unsupported in C: Generate block has the same name as local parameter: 'genblk1'`, `... as variable: 'genblk1'` |
| `if (0) begin : then wire x; end else begin wire y; end`, then `genblk1.y`; `if (0) begin wire w; end else if (1) begin wire v; end`, then `genblk1.v` | The first accepts: one alternative named and one not, the unnamed one alone takes the name. The second reports that selecting the active generate block `genblk1` requires elaboration: the unnamed alternatives share it, as alternatives that share a label do (§27.5, §27.6). | Accept | Accept |
| `if (0) begin wire w; end else begin wire v; end`, then `genblk1.v`; the same, then `genblk1.w` | The first reports that selecting the active block requires elaboration, as above. The second reports the same; the alternative taken declares no `w`. | Accept; reject `genblk1.w`, `Unable to bind wire/reg/memory` | Accept; reject `genblk1.w`, `Can't find definition of 'w'` |
| `if (1) begin wire x; end`, then `genblk1[0].x` | Reject. A block of a conditional is no loop generate block and takes no index (§27.4). | Reject, `Unable to bind wire/reg/memory` | Accept |
| `if (1) begin wire w; end assign genblk1 = 1;`, then `genblk01.w` | Reject `genblk01`. The block is numbered before names are resolved, so `genblk1` stays the block and the implicit net binds to it (§6.10); see what the row says is not resolved. | Accept | Reject, `Found definition of 'genblk1' as a GENBLOCK but expected a variable` |
| `case (0) 1: begin wire x; end endcase`, then `genblk1.x` | Accept. A block no instance takes is reached as a named one is; see what the row says is not resolved. | Reject, `Unable to bind wire/reg/memory` | Reject, `Can't find definition of 'genblk1'` |
| An interface `bus` with `if (1) begin logic x; end`, instantiated as `b`; a `generate` region in `top` with one unnamed block, then `b.genblk1.x` and `genblk1.y` | Accept. An interface and a `generate` region name their blocks as a module does. | Accept | Accept |

Where the references disagree with each other, on the zero before the
number, and where Verilator 5.054 disagrees with the standard, on a
conditional that is the whole branch of another and on an index over the
block of a conditional, the resolver reads as Icarus Verilog 13.0 and the
standard do. It reports two programs both references accept, the unnamed
alternatives of one conditional read from outside them, and accepts two
both refuse, an implicit net under the name of a block and a block of an
alternative no instance takes; the row says why.

## Declaration-order probes against the pinned simulators

Each probe has the one top `top` and was run with Icarus Verilog 13.0
(`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`). The standard says a net or a variable is declared before
it is used (§6.5), a declaration the use precedes is not visible to it
(§23.7), and only a task or a function may be defined after its reference in
the compilation unit (§3.12.1). Icarus Verilog follows those clauses for a
simple name, and accepts the `$unit::` form, a `.*` connection and the
default value of a port. Verilator 5.054 reads a name as visible in its
whole scope and accepts every use before a declaration. The resolver follows
the standard: it reports each use before a declaration, as Icarus Verilog
does for a simple name and Verilator does not.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `assign z = 1;` written before `wire z;` | A net is declared before it is used (§6.5). | Reject | Accept |
| `initial v = 1;` written before `int v;` | A variable is declared before it is used (§6.5). | Reject | Accept |
| A block uses `x`; the module declares `int x;` after the block | The rule holds from a scope nested in the one that declares (§6.5). | Reject | Accept |
| A unit-level task reads `b`; `bit b;` follows it | The compilation unit is searched up to the reference (§3.12.1). | Reject | Accept |
| The same through `$unit::b` | `$unit::` adds no forward referencing (§3.12.1). | Accept | Accept |
| A module reads `b` of `$unit` declared in a later file | The portion of the unit defined before the reference, files in order (§3.12.1). | Reject | Accept |
| A module uses `x`, then declares `int x;`; `$unit` declared `x` before the module | The later declaration is not visible; the name binds to the earlier one (§23.7). | Accept, the `$unit` value | Accept |
| A function or a task is called before its declaration | Forward references to a task or a function resolve (§13.7, §23.8.1). | Accept | Accept |
| `assign z = u.q;` written before `leaf u();` | The first name of a hierarchical name is searched in the enclosing instances (§23.8). | Accept | Accept |
| A module is instantiated before its declaration | The module name may be declared later (§23.3.2). | Accept | Accept |
| `.x` written before `wire x;` in the instantiating module | The name is declared before an implicit `.name` connection (§23.3.2.3). | Reject | Accept |
| `.*` written before `wire x;` in the instantiating module | `.*` is an implicit `.name` connection for each port (§23.3.2.4). | Accept | Accept |
| An input port's default value reads `v`; `int v;` is in the body | The default value is evaluated in the scope of the module (§23.2.2.4), where data is declared before use (§6.5). | Accept | Accept |
| A class property's initializer reads a property declared after it | A property is a variable, declared before it is used (§6.5). | Accept | Accept |
| `wire [W-1:0] w;` written before `parameter W = 8;` in a module | Not resolved by the resolver; no clause states the order of a parameter in an element. | Reject | Accept |

`iapyx/tests/name_resolution_differential.rs` runs the programs both
references accept, and holds Icarus Verilog to its refusal of the first
probe, the second and the unit-level task.

## Interface port probes against the pinned simulators

Icarus Verilog 13.0 reads no interface port: `module leaf(bus_a p)` and
`module leaf(interface ib)` are a syntax error to it, in the ANSI and in the
non-ANSI form, so it is no oracle for these probes, and refuses each of them.
Verilator 5.054 is the reference; it is the pinned release archive, built by
`tools/oracle/oracle`, and ran with
`--lint-only --timing -Wno-fatal --top-module top`. Each probe has the one
top `top`, and `iapyx/tests/name_resolution_differential.rs` runs each
program through name resolution, Icarus Verilog and Verilator.

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| Two instances of `leaf(interface ib)`, one wired to `bus_a` and one to `bus_b` | The port has the interface its connection names in each instance (§25.3.3). | Accept |
| `.ib(a.m)` | A modport of an interface instance gives the port its interface and restricts its members (§25.5.3). | Accept |
| `leaf u(.ib(ib))` in `mid(interface ib)`, which `top` wires to `bus_a` | An interface port of the instantiating element gives the port the interface that port has in the enclosing instance (§25.3, §25.3.3). | Accept |
| `leaf(bus_a p, bus_a q)` wired to an instance, to a modport of it, and to an interface port of the instantiating module | Each gives a port that declares an interface its interface (§25.3). | Accept |
| `.ib(arr[1])` | An element of an instance array is connected by its index. | Accept |
| `interface ib[2]` wired to `arr[2]()` | An array of interface ports takes an instance array. | Accept |
| An instance in a generate block wired to an interface declared beside it | The port has the interface of that connection in that instance (§25.3.3). | Accept |
| `leaf u(.*, .ib(b))` | The generic port is connected by name; the other ports may be implicit (§25.3.3). | Accept |
| `ib.y` read in `leaf`, wired to an interface without `y` and to one with it | A member is read in the interface each instance connects, and one an instance lacks is reported in that instance (§25.3.3). | Reject |
| `ib.y` read through `interface.m ib`, wired to an interface whose modport `m` lacks `y` | A modport the port names restricts the members (§25.5). | Reject |
| `interface.m ib` wired to an interface without modport `m` | The connected interface declares the modport the port names. | Reject |
| `.ib(w)` with `wire w` | The expression connected to an interface port is an instance of an interface, a modport of one or an interface port (§25.3). | Reject |
| `leaf(bus_a p)` wired to an instance of `bus_b`, or to `wire w` | A port that declares an interface takes that interface only (§25.3). | Reject |
| `.ib(h[0].a)` and `leaf u(h[0].a)`, with `holder h[2]()` | A hierarchical reference shall not resolve through an arrayed instance, whichever index selects its element (§25.3). | Reject, `Expected an interface but '' is not an interface` |
| `.ib(h.a)`, with `holder h[2]()` | The same, without an index. | Reject, `Expected an interface but 'a' is not an interface` |
| `leaf u(h.b)`, with primitive gate `b` inside `holder h[2]()` | A gate cannot supply an interface, even when the receiving port is unused (§25.3). | Reject at `b`. |
| `leaf u(outer.h.inner.a)`, with an interface instance in a generate block inside interface array `h` | The resolver reports the first generate block, `outer` (§25.3). | Reject at `a`. |
| `.ib(g.a)`, `g` a conditional generate block | A hierarchical reference shall not resolve through a generate block (§25.3). | Reject, `Expected an interface but 'a' is not an interface` |
| `.ib(blk[0].a)`, `blk` a loop generate block | The same, for a loop generate block (§25.3). | Reject, `Expected an interface but '' is not an interface` |
| `.q(ib)` to `leaf(bus_a q)` in `mid(interface ib)`, `mid` wired to `bus_a` and to `bus_b` | Each instance of the instantiation is checked against the interface the port declares. | Reject |
| `.ib(arr)` | An instance array is not connected without an index. | Reject |
| `.ib()`, or nothing, connected and `ib.x` read; a top `top(interface ib)` reading `ib.x` | Nothing is connected to the port; that is reported where the member is read (§25.3.3). | Reject |
| `leaf u(a)` | An ordered connection reaches the port at its position in the header (§23.3.2.1), so the generic port has the interface of `a` (§25.3.3). | Accept |
| `leaf u((a))`, `leaf u((a.m))`, or `leaf u(.ib((a)))` | Parentheses preserve the interface instance or modport denoted by the actual expression (§25.3). | Accept |
| `leaf u(a.m)` | A modport at the position of the port gives it its interface and restricts its members (§25.5.3). | Accept |
| `leaf u(a, c)` and `leaf u(c, a)`, for `leaf(interface ib, input logic c)` and `leaf(input logic c, interface ib)` | The position counts every port of the header, the data ports included (§23.3.2.1). | Accept |
| `leaf u(ib)` in `mid(interface ib)`, with `mid m(a)` | An interface port of the instantiating element at the position is followed to its own connection (§25.3). | Accept |
| `leaf u(arr[1])`, and `interface ib[2]` wired to `arr` | An element of an instance array and a whole one are connected as they are by name. | Accept |
| `leaf u(a[0].m)` with `bus a[2]()` | The index selects an interface instance and the connection selects its modport (§25.3, §25.5). | Accept |
| `leaf u(a.m)` and `leaf u(.p(a.m))` with `bus a[2]()` and `interface p[2]` | The whole array connects to the array port with the view specified by `m` (§25.3, §25.5). | Accept |
| `leaf u(a[0].m)` and `leaf u(.p(a[0].m))` with `bus a[2][2]()` and `interface p[2]` | The index selects one row. The modport supplies the view of each element in that row. | Accept |
| `leaf u(a[0])` with scalar `a`, and `.p(a[0][0])` with `bus a[2]()` | Each select requires a dimension on the interface instance, including when the port is an array. | Reject |
| `a.m[0]`, `.p(a.m[3:0])`, and `a[0].m[0]` | A select on the modport name is invalid for scalar and array formals (§25.5). | Reject |
| An instance in a generate block wired by position to an interface declared beside it | The port has the interface of that connection in that instance (§25.3.3). | Accept |
| Two instances of `leaf(interface ib)`, `leaf u(a)` and `leaf v(b)`, wired to `bus_a` and to `bus_b` | Each instance has the interface at its position there (§25.3.3). | Accept |
| `module leaf(p, c)` with `bus_a p;` in its body, `leaf u(a, c)` | A non-ANSI header lists its ports in order too (§23.2.2.1). | Accept |
| The example of §25.5.3, `memMod mem(sb_intf.slave)` and `cpuMod cpu(sb_intf.master)` | A modport is connected to a generic interface port by position, and its members are read through it. | Accept |
| `leaf u(, c)`; `leaf u(a)` and `leaf v()` with `ib.x` read | A blank connection leaves the port unconnected (§23.3.2.1), and an interface port cannot be left unconnected (§23.3.3.4); that is reported where the member is read. | Reject |
| `leaf(bus_a p)` wired by position to an instance of `bus_b` | A port that declares an interface takes that interface only (§23.3.3.4). | Reject |
| `leaf u(w)` with `wire w`; `leaf u(o)` with an instance of a module; `leaf u({a})` | The expression at the position is what a named connection's is: an interface instance, a modport or an interface port (§25.3). | Reject |
| `interface.m ib` wired by position to an interface without modport `m` | The connected interface declares the modport the port names. | Reject |
| `ib.y` read in `leaf`, `leaf u(a)` and `leaf v(b)` wired to an interface without `y` and to one with it | A member is read in the interface each instance connects, and one an instance lacks is reported in that instance (§25.3.3). | Reject |
| `leaf u(u.p)` for `leaf(interface p)` | The cycle supplies no interface for the generic port (§25.3.3). | Reject |
| `leaf u(c, .ib(a))` | Positional and named connections are not mixed in one instantiation (§23.3.2). | Reject |
| `leaf u(a, c, c)` | An ordered connection past the last port of the header has no port to connect to (§23.3.2.1). | Reject, `Pin not found` |
| `leaf u[4](a)` and `leaf u[4](.p(a))`, with `bus a[4]()` | An array of instances takes one element of an interface array to each of its instances (§23.3.3.5, §25.3). | Accept |
| `leaf u[2][2](a)` and `leaf u[2][2](.p(a[0:1][0:1]))`, with `bus a[2][2]()` | The same over two dimensions; a slice keeps its dimension. | Accept |
| `leaf u[2](a)` with `bus a()`; `leaf u[2](.p(a[0]))` and `leaf u[2](.p(a[0:1]))`, with `bus a[2]()`; `leaf u[2](.p(a[0]))`, with `bus a[2][2]()` | An actual with the dimensions of the port goes to every instance: a scalar interface, an element, a slice or a subarray (§23.3.3.5). | Accept |
| `leaf u[2](a)` and `leaf u[2](.p(a))`, with `leaf(bus p[2])` and `bus a[2][2]()` | An array of interface ports takes one subarray to each instance (§23.3.3.5). | Accept |
| `leaf u[4](a.m)`, with `leaf(bus.m p)` and `bus a[4]()` | The modport is the view of each element the instances take (§25.5). | Accept |
| `leaf u[2](q)` in `mid(bus q[2])`, which `top` wires to `bus a[2]()`; `leaf u[2](.p, .c(c))`, with `bus p[2]()` | An interface port array forwarded through a port, and an implicit `.name` connection, distribute as a local interface array does (§25.3, §23.3.2.3). | Accept |
| `leaf u[2](a)` with `bus a[2][2]()`; `leaf u[2][2](a)` with `bus a[2]()`; `leaf u[2](a)` with `leaf(bus p[2])` and `bus a[2][2][2]()`; `leaf u[2][2](.p(a))` with `leaf(bus p[2][2])` and `bus a[2][2][2]()`; `leaf u[2][2](.p(a))` with `bus a[4]()` | The instance array takes as many leading dimensions as it has, and the port the rest (§23.3.3.5). | Reject, `Port connection 'p' as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions` |
| `leaf u[3](a)` with `bus a[4]()`; `leaf u[4](a)` with `bus a[2]()`; `leaf u[3](a.m)` with `bus a[4]()`; `leaf u[2](.p(a))` with `leaf(bus p[2])` and `bus a[4][2]()` | The leading dimensions of the actual match the instance array in size (§23.3.3.5). | Reject, the same message |
| `leaf u[N](a)` with `parameter N = 3` and `bus a[4]()`; `leaf u[3](a)` with `parameter M = 4` and `bus a[M]()` | The size is the value of the dimension expression in the instance, a parameter's. | Reject, the same message |
| `leaf u[2](.p(a[0][1]))`, with `bus a[2]()` | Each index needs a dimension of the actual. | Reject, `Illegal bit or array select` |

On these Verilator differs from IEEE 1800-2017, and the resolver follows the
standard:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `leaf u(.ib)` | "An implicit port cannot be used to reference a generic interface. A named port shall be used" (§25.3.3). | Accept |
| `leaf u(.*)` | The same (§25.3.3). | Accept |
| `assign z = ib.x` in a module under `mid(interface ib)` | An upward name reaches a generic port of an enclosing instance, and has there the interface of its connection (§23.8, §25.3.3). | Reject, cannot find `ib` |
| `.ib(top.a)` | The actual of an interface port connection may be a hierarchical reference to an interface instance (§25.3). | Reject, `Expected an interface but 'a' is not an interface` |
| `leaf u(a.m)` with `ib.y` read, `y` outside the modport; the same as `leaf u(.ib(a.m))` | A modport the connection names restricts the members the port reaches (§25.5.3). | Accept |
| `leaf u(p.m)` inside `mid(interface p)`, with `q.x` read in `leaf(interface q)` | The connected interface in each instance of `mid` supplies `m` (§25.3.3), and `q` reaches the members of that modport (§25.5.3). | Reject at `p.m`, `Expected an interface`, even when the only instance supplies a modport exposing `x`. |
| `leaf u(p.pp)` with `p` connected to an interface that declares port `pp` | The actual denotes the interface connected to `pp` on that instance (§25.3, §25.3.3). | Rejects the actual with `Expected an interface`. |
| `leaf(.external(p))` with `bus p;` and a positional `bus` actual | The external slot connects to the local interface port (§23.2.2.1, §23.3.2.1, §25.3). | Reports `Unsupported: complex ports` at the header. |
| `leaf u(h.p.m)` through a local `holder h(p)` | Lookup uses the interface connected to `h.p` in each enclosing instance (§25.3.3). A missing `m` is reported at that name for the affected instance. | Rejects the hierarchical actual even when the only instance supplies `m`. |
| `mid child(a.m)` with `mid(bus p)` forwarding `p` to `leaf(interface q)` | The child sees the members of `m`, including an exported alias such as `q.sense` (§25.3, §25.5.3, §25.5.4). | Reports an internal fault on the alias probe. |
| `.p(h[0].a)`, `h[0].a` and `.p(h.a)`, with `holder h[2]()` | A hierarchical reference shall not resolve through an arrayed instance, whichever index selects its element, for a port that declares its interface as for a generic one (§25.3). | Accept `.p(h[0].a)` and `h[0].a`; `.p(h.a)` is refused, `Can't find definition of 'h'` |
| `.p(g.a)`, `g` a conditional generate block | A hierarchical reference shall not resolve through a generate block (§25.3). | Accept |
| `outer.h.p`, with interface port `p` of interface instance array `h` | The resolver reports the first generate block, `outer` (§25.3). | Internal fault in Verilator 5.054. The resolver test checks the diagnostic location. |
| `leaf u[4](.p(h[0].a))`, with `holder h[2]()` | An array of instances does not let the actual resolve through an arrayed instance (§25.3), no more than a single instance does. | Accept |

A connection by position is read as one by name. The examples of §25.5.3
and §25.5.4 connect a modport to a generic interface port that way, and the
first table above holds the programs Verilator 5.054 elaborates and refuses.
Three things keep a program out of that table. Two instances of one module
whose generic port is connected, by name as by position, to interfaces of
one type, as in `leaf u(a); leaf v(b)` with `bus_a a(); bus_a b();`, make
Verilator 5.054 report `Internal Error: Not every generic interface implicit
param is used`; so the probes that instantiate an element twice connect it
to interfaces of distinct types. The resolver reports nothing of those two
instances, connected by name or by position. The modport expressions with
part selects of §25.5.4, `.P(r[3:0])`, are `Unsupported` to Verilator 5.054.
A modport of a hierarchically referenced interface, `h.a.m` with `holder h()`,
`h[0].a.m` with `holder h[2]()` and `g.a.m` with `g` a generate block, makes
Verilator 5.054 report `Internal Error: Can't locate varref scope`; the
resolver reads the first (§25.3, §25.5) and refuses the other two (§25.3).

## Array port probes against the pinned simulators

An array of interface ports takes an actual with as many dimensions as it
declares (§25.3). Each probe connects `interface p[2]` or `interface p[2][2]`
to an instance array, has the one top `top`, and ran with Icarus Verilog
13.0 (`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`); `iapyx/tests/name_resolution_differential.rs` runs each
program through name resolution and both references. Icarus Verilog reads
no interface port, so Verilator is the reference. It counts the dimensions
of the actual as the resolver does, and refuses each of these:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `.p(a)` and `a`, with `interface p[2]` and `bus a[2][2]()` | The actual has two dimensions and the port one (§25.3). | Reject, `mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2` |
| `.p(a[0])`, with `bus a[2][2][2]()` | A leading index leaves a subarray of two dimensions. | Reject, `size 2x2` |
| `.p(a[0:1])` and `.p(a.m)`, with `bus a[2][2]()` | A range select keeps its dimension, and a modport selects a view of the whole array (§25.5). | Reject, `size 2x2` |
| `.p(a)`, with `interface p[2][2]` and `bus a[2]()` | The actual has one dimension and the port two. | Reject, `mismatch between port which is an interface array of size 2x2, and expression which is an interface array of size 2` |
| `.p(a[0][1])`, with `bus a[2][2][2]()` | Two leading indices leave a subarray of one dimension. | Reject, `size 2` |
| `.p(a[0])`, with `interface p[2]` and `bus a[2]()` | An element of the array is not an array. | Reject, `mismatch between port which is an array, and expression which is not an array` |
| `.p`, with `bus p[2][2]()` and `leaf(bus p[2])` | An implicit `.name` connection is read as `.p(p)` (§23.3.2.3). | Reject, `size 2x2` |
| `leaf u(.p(q))` in `mid(bus q[2][2])` | An array port forwarded through a port keeps its dimensions. | Reject, `size 2x2` |
| `interface p[]` wired to `bus a[2]()` | Each dimension of an array of interface ports is an unpacked dimension, a constant range or a constant expression (A.2.5), with a size to compare (§23.3.3.5); the unsized dimension is reported at the dimension. | Reject, `Interface port 'p' is not an interface VAR` |

It accepts each of these, as the resolver does:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `.p(a[0:1])`, with `interface p[2][2]` and `bus a[2][2]()` | A range select keeps its dimension. | Accept |
| `.p(a[0:1][0])` and `.p(a[1][0:1])`, with `interface p[2]` and `bus a[2][2]()` | A single index consumes a dimension, wherever it is written. | Accept |
| `.p(a[0+:2])`, with `interface p[2]` and `bus a[4]()` | An indexed part-select is a range. | Accept |
| `.p`, with `bus p[2]()` and `leaf(bus p[2])` | An implicit `.name` connection with as many dimensions as the port. | Accept |
| `leaf u(.p(q))` in `mid(bus q[2])` | A typed array port forwarded through a typed array port. | Accept |

A connection that names a modport names the one the port declares (§25.5):
`.p(a.n)` for `bus.m p` is reported at `n`, for a port forwarded through a
port as for a generic one, and `.p(a.m)` and `.p(a)` are read through `m`.
Verilator 5.054 accepts a direct connection to `a.n`, by name or by
position on the typed port and by name on a generic `interface.m p`.
It rejects `.p(q)` forwarded from `bus.n q` to `bus.m p` with
`Port connection 'p' expected 'm' interface modport on pin connection but got 'n' modport.`
The differential suite checks the direct named connection to the typed
port and the forwarded connection. The resolver rejects both under §25.5.

Verilator 5.054 compares the size of each dimension as well, and the
resolver does (§23.3.3.5): each dimension of the port has the size of the
dimension of the actual it corresponds to. The resolver reads the size as
the value of the dimension expression in the instance, which the
elaboration plan gives, a range select giving the size the range selects;
`the_size_of_an_array_port_dimension_is_compared_in_each_instance` is its
rule test. Verilator refuses each of these at the connection, naming the
two sizes, `mismatch between port which is an interface array of size 2,
and expression which is an interface array of size 3`:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `.p(a)` and `a`, with `interface p[2]` and `bus a[3]()` | Each dimension of the port has the size of the dimension of the actual it corresponds to (§23.3.3.5). | Reject, `size 2` and `size 3` |
| `.p(a.m)`, and `.p` with `bus p[3]()` | The array a modport selects a view of, and an implicit `.name` connection, are compared as a whole array is. | Reject, `size 2` and `size 3` |
| `.p(a[0:1])`, with `interface p[4]` and `bus a[2]()` | A range select keeps its dimension, of the size the range selects. | Reject, `size 4` and `size 2` |
| `.p(a[1+:2])`, with `interface p[3]` and `bus a[4]()` | An indexed part-select is a range of its width (§11.5.1). | Reject, `size 3` and `size 2` |
| `.p(a[0])`, with `interface p[3]` and `bus a[2][2]()` | A subarray keeps the dimension its index does not select. | Reject, `size 3` and `size 2` |
| `.p(a)`, with `interface p[2][3]` and `bus a[2][2]()` | Each dimension is compared with its own. | Reject, `size 2x3` and `size 2x2` |
| `leaf u(.p(a))` with `interface p[N]` and `parameter N = 2`, wired to `bus a[3]()`; and with `interface p[2]` and `localparam N = 3` in `top` | The size is the value of the dimension expression in the instance, on the side of the port as on that of the actual. | Reject, `size 2` and `size 3` |
| `leaf u(.p(a))` in `mid` with `parameter N = 2` and `bus a[N]()`, with `mid m1()` and `mid #(.N(3)) m2()` | A parameter overridden in one instance gives the actual another size there; the resolver names that instance. | Reject, in instance `top.m2` |
| `leaf u(.p(q))` in `mid(bus q[3])`; `outer o(.p(a))` with `interface outer(bus p[2])`; `leaf u(.p(h.a))` with `bus a[3]()` in `holder h()` | An array forwarded through a port, a port of an interface and a hierarchical actual are compared where they are connected (§25.3, §23.3.3.5). | Reject, `size 2` and `size 3` |

It accepts these, as the resolver does:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `leaf #(.N(3)) u(.p(a))` with `interface p[N]` and `bus a[3]()` | The override gives the port the size of the actual. | Accept |
| `.p(a[1+:3])`, with `interface p[3]` and `bus a[4]()` | An indexed part-select of the size of the port's dimension. | Accept |
| `bus p[1:0]` wired to `bus a[2]()` | A dimension written as a range has its size; the bounds may differ. | Accept |
| `leaf #(.N(i)) u(.p(a))` with `bus a[i]()` in a loop over `i` | Each iteration is compared with its own sizes, which agree in every one. | Accept |

Two probes stay out of those tables. A range past the dimension of the
actual, `.p(a[0:2])` with `bus a[2]()` and `interface p[3]`, whose sizes
agree, 3 and 3, is refused by both Verilator 5.054 and the resolver, and is
in the range select probes below. A loop whose actual takes the index of the
iteration, `leaf #(.N(2)) u(.p(a))` with `bus a[i]()` for `i` from 1 to 3,
makes Verilator 5.054 report each iteration that differs, the first and the
third; the resolver has one site for the instantiation and reports it once,
with the first iteration that differs. An interface written as a typed
declarator, `bus a[3];`, Verilator 5.054 reads as a port of the module and
refuses with `Interface port declaration 'a' doesn't have corresponding
port`, so the resolver's rule test covers that form alone.

Verilator 5.054 reads no array of generic interface ports forwarded through
a port, so those programs are no differential probe either. In
`mid(interface q[2])`, `leaf u(.p(q))` and `leaf u(q[0])` are refused with
`Generic interfaces can only connect to an interface and 'q' is of type
'BRACKETARRAYDTYPE'`, `leaf u(q.m)` with `Expected an interface but 'm' is
not an interface`, and `mid(bus q[2])` forwarding to `leaf(interface p[2])`
is an internal fault. The resolver reads the first two, which
`interface_port_disagreements_with_verilator_follow_the_standard` holds to
its verdict. Icarus Verilog 13.0 reads a non-ANSI interface port declared
in the body as an instance, `Port p (1) of module leaf is not declared
within module` for `module leaf(p, c); bus p[2]; input c; endmodule`, and
refuses a multi-dimensional one with `Multi-dimensional arrays of instances
are not yet supported`; the resolver compares the dimensions of a non-ANSI
array port as those of an ANSI one, in its rule tests.

## Range select probes against the pinned simulators

A range select on the actual of an interface port, `[left:right]`,
`[base+:width]` or `[base-:width]`, names every element of a dimension of
the array from the lowest index it writes to the highest, and keeps the
dimension (§25.3, §23.3.3.5). "Names in a hierarchical path name that refer
to instance arrays or loop generate blocks may be followed immediately by a
constant expression in square brackets ... The expression shall evaluate to
one of the legal index values of the array" (§23.6): an index the range
names that is none selects no instance of the interface, and the expression
connected to an interface port shall be instances of one. The lowest and the
highest index of the range are compared with the dimension, as an index is,
in each instance that reads the name and in each iteration of a generate
loop, and the first that is no legal index is reported at the range select:
`` index 5 of the range select `[5:2]` of instance array `a` is out of
range: its elements are indexed from 0 to 3 (a[5:2]) ``. Each probe has the
one top `top` and ran with Icarus Verilog 13.0 (`-g2012 -s top`) and
Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module top`);
`iapyx/tests/name_resolution_differential.rs` runs each program through name
resolution and both references. Icarus Verilog 13.0 reads no interface port,
so Verilator 5.054 is the reference. It refuses each of these as the
resolver does:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `leaf u(.p(a[5:2]))` and `leaf u(a[5:2])`, with `leaf(bus p[4])` and `bus a[4]()` | A bound of the range past the dimension, by name as by position. | Reject, `Slice selection index '[5:2]' outside data type's '[0:3]'` |
| The same with `leaf(interface p[4])` | The same at a generic port. | Reject, the same message |
| The same with `bus a[4:1]()` | A dimension written as a range counts from either bound. | Reject, `[5:2]` outside `[4:1]` |
| `.p(a[0:4])`, with `leaf(bus p[5])` and `bus a[4]()` | One index past the last. | Reject, `[0:4]` outside `[0:3]` |
| `.p(a[5:6])`, with `leaf(bus p[2])` | Both bounds past the dimension: the lower is reported. | Reject, `[5:6]` outside `[0:3]` |
| `.p(a[6+:4])` and `.p(a[2-:4])`, with `leaf(bus p[4])` and `bus a[8]()` | An indexed range names the index its width reaches. | Reject, `[6:9]` and `[-1:2]` outside `[0:7]` |
| `.p(a[4+:4])`, with `bus a[4:1]()` | The same on a dimension written as a range. | Reject, `[7:4]` outside `[4:1]` |
| `.p(a[1][5:2])`, with `leaf(bus p[2][4])` and `bus a[2][4]()` | The range selects the second dimension. | Reject, `[5:2]` outside `[0:3]` |
| `.p(a[cfg::B +: 0])` and `.p(a[cfg::B -: 0])`, with `leaf(bus p[1])`, `bus a[cfg::N]()`, `cfg::N = 4` and `cfg::B = 1` | A known zero width is invalid even when the base and dimension cannot be evaluated (§11.5.1). | Reject, interface array size mismatch |
| The same indexed selects with width `-1` | A known negative width is invalid for the same reason. | Reject, `Width of :+ or :- is < 0` |
| `leaf u[4](.p(a[5:2]))`, with `leaf(bus p)` and `bus a[4]()` | An array of instances takes the range to each of them. | Reject |
| `leaf u(.p(q[5:2]))` in `mid(bus q[4])`, which `top` wires to `bus a[4]()` | An array port forwarded through a port; the array reported is the interface port array `q`. | Reject |
| `leaf u(.p(a[0:2]))` in `mid` with `parameter N = 4`, `top` instantiating `mid #(.N(2)) m2()` too, with `leaf(bus p[3])` | The extent is read in each instance that reads the name; the instance is named, `in the instance `top.m2``. | Reject, `[0:2]` outside `[0:1]` |
| `leaf #(.W(i+1)) u(.p(a[0:i+1]))` with `bus a[i*2]()` in a loop over `i` from 1 to 3 | Each iteration is compared with the extent it declares; the first that fails is named, `in the generate block `top.g[1]``. | Reject, `[0:2]` outside `[0:1]` |

It accepts each of these, as the resolver does: `.p(a[3:6])` with
`leaf(bus p[4])` and `bus a[8]()`; `.p(a[4:1])` with `bus a[4:1]()`; `.p(a[4+:4])`
and `.q(a[3-:4])` with `bus a[8]()`; `leaf u(a[3-:4])` by position;
`.p(a[1][0:3])` with `leaf(bus p[4])` and `bus a[2][4]()`; and a loop whose
range and port both take the index of the iteration, `leaf #(.W(i+1)) u(.p(a[0:i]))`
with `bus a[i*2]()`. With the package-sized array above, both indexed
select directions with width 1 are accepted.

On one thing Verilator 5.054 differs from the resolver, and no clause of the
standard decides it: it refuses a range whose order runs against the
dimension of the array unless the range covers the whole array. `.p(a[6:3])`
and `a[6:3]` with `bus a[8]()`, and `.p(a[2:3])` with `bus a[4:1]()`, are
`Slice selection '[6:3]' has reversed range order versus data type's
'[0:7]'` and `'[2:3]'` versus `'[4:1]'` to it; `.p(a[3:0])` with `bus a[4]()`
it accepts. No clause of IEEE 1800-2017 states an order for a range select:
each index of `[6:3]` is a legal index of `[0:7]` (§23.6), so the resolver
reads the elements the range names and compares the size it selects with
the port's dimension (§23.3.3.5).
`a_range_select_reversed_against_the_dimension_is_read_where_verilator_refuses_it`
holds each to its own verdict.

Three forms have rule tests only. Verilator 5.054 refuses any range select
written before a dot at parsing, `Range ':', '+:' etc are not allowed in
the instance part of a dotted reference`, so `.p(a[5:2].m)` is no probe; the
resolver refuses a range select before a modport, as it does before any
name of the hierarchy. A hierarchical actual with a range, `.p(s.a[5:2])`,
Verilator 5.054 refuses within the extent too, `Interface port 'ib' is not
connected to interface/modport pin expression`, as it refuses a hierarchical
actual with an index. A bound whose value the elaboration plan cannot read,
`.p(a[pk::N:0])` with a parameter of a package and `.p(a[0:r])` with a
variable, is not compared, as a dimension of the actual is not. A range
select on a loop generate block, `g[0:2]`, names no array and is reported
as a name of what is not an interface, and a range on a scalar instance,
`a[0:1]` with `bus a()`, keeps `a` is not an array and cannot be indexed`.

## Instance array probes against the pinned simulators

An array of instances takes one element or subarray of an interface array to
each of its instances, or the whole actual to each where it has the
dimensions of the port (§23.3.3.5). The rows of the interface port tables
that name an array of instances are its probes, and
`iapyx/tests/name_resolution_differential.rs` holds Verilator 5.054 to
their verdicts. Those rows ran on the conda-forge build of the Verilator
5.054 release, which reports `rev conda-forge build`.

The resolver compares the sizes as it does for an array port, through the
elaboration plan, which reads an instance array written as a size, `[3]`,
as the range §7.4.2 makes it, `[0:2]`. Every dimension of a
multidimensional array of instances is compared, so `leaf u[2][3](a)`
with `bus a[2][4]()` is an error. A generic interface port at an
array of instances, `leaf u[4](a)` with `leaf(interface p)`, is an internal
fault of Verilator 5.054, `Not every generic interface implicit param is
used`, as two instances of one generic port are, so the resolver's reading
of it rests on its rule tests.

## Ordered connection probes against the pinned simulators

The port expressions listed for an instance "shall be in the same order as
the ports listed in the module declaration" (§23.3.2.1), so an ordered
connection past the last position of the header has no port to connect to.
Each probe has the one top `top` and was run with Icarus Verilog 13.0
(`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`); `iapyx/tests/name_resolution_differential.rs` runs each
program through name resolution and both references. Icarus Verilog reports
the list once and Verilator each connection past the ports; the resolver
reports each connection, at its expression or where a blank one is, as
Verilator does.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `leaf u(x, y, x)` for `leaf(input logic a, input logic b)` | A connection past the last port of the header has no port (§23.3.2.1). | Reject, `Wrong number of ports. Expecting at most 2, got 3.` | Reject, `Pin not found: '__pinNumber3'` |
| `leaf u(x, y, )` for the same | A blank connection past the ports has no port either. | Reject, `Wrong number of ports. Expecting at most 2, got 3.` | Reject, `Pin not found: '__pinNumber3'` |
| `leaf u(x)` for `module leaf; endmodule` | An element that declares no port takes no ordered connection; `leaf u()` and `leaf u( )` connect none. | Reject, `Wrong number of ports. Expecting at most 0, got 1.` | Reject, `Pin not found: '__pinNumber1'` |
| `leaf u(x)` for `leaf(input logic a, input logic b)` | The other port is left unconnected (§23.3.2.1). | Accept | Accept, `PINMISSING` |
| `leaf u(x, y)` for `module leaf(, p); input p; endmodule` | An empty slot of a non-ANSI header holds its position, so the second connection is not past the ports. | Accept | Accept, `NULLPORT` on the header |
| `leaf u(x, y, z)` for the same | The third connection is past them. | Reject, `Wrong number of ports. Expecting at most 2, got 3.` | Reject, `Pin not found: '__pinNumber3'` |
| `leaf u(a, c, c)` for `leaf(interface ib, input logic c)` | An interface port is a position too. | Syntax error, as to every interface port | Reject, `Pin not found: '__pinNumber3'` |

## Wildcard connection probes against the pinned simulators

A list of port connections writes `.*` at most once. IEEE 1800-2017 says so
twice: §23.3.2.4 has "The .* token can only appear at most once in the port
list", and footnote 29 of Annex A, "The .* token shall appear at most once
in a list of port connections", stands on `list_of_port_connections`
(A.4.1.1), the list of a module, an interface and a program instance
(A.4.1.2, A.4.1.3) and of the instantiation of a `bind` (A.1.4), and on
`list_of_checker_port_connections` (A.4.1.4). The references disagree:
Verilator 5.054 refuses each `.*` after the first, where it is written, with
`Duplicate .* in an instance (IEEE 1800-2023 23.3.2)`, and Icarus Verilog
13.0 accepts the list in each form it reads. The standard is with Verilator,
so the resolver reports each `.*` after the first at the position Verilator
does, and the first binds the ports as it does alone.

Each probe has the one top `top`, the scope of its instance declares
`logic a, b`, and it was run on 2026-12-22 with Icarus Verilog 13.0
(`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`);
`iapyx/tests/name_resolution_differential.rs` runs each program through
name resolution and both references, in
`a_repeated_wildcard_connection_follows_the_standard_and_verilator_where_icarus_accepts_it`.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `leaf u(.*)` for `leaf(input logic a, input logic b)` | One `.*` binds each port to the same name in the instantiating scope (§23.3.2.4). | Accept | Accept |
| `leaf u(.*, .*)` | The second `.*` is one more than the list may write (Annex A, footnote 29; §23.3.2.4). | Accept | Reject, `Duplicate .* in an instance` |
| `leaf u(.*, .a(a), .*)` | A named connection between them changes nothing: the `.*` after it is the second of the list. | Accept | Reject, `Duplicate .* in an instance` |
| `leaf u(.*, .*, .*)` | Each `.*` after the first is reported, the second and the third. | Accept | Reject, `Duplicate .* in an instance` at each |
| `bus u(.*, .*)` for `interface bus(input logic a, input logic b)` | An interface instance writes the same list (A.4.1.2). | Accept | Reject, `Duplicate .* in an instance` |
| `prog u(.*, .*)` for `program prog(input logic a, input logic b)` | A program instance writes it too (A.4.1.3). | Accept | Reject, `Duplicate .* in an instance` |
| `chk u(.*, .*)` for `checker chk(logic a, logic b)` | The footnote stands on the list of a checker instance as well (A.4.1.4). | Syntax error, as to every checker | Reject, `Duplicate .* in an instance` |
| `bind target leaf u(.*, .*);` for a `target` that declares `logic a, b` | The instantiation of a `bind` is one of those above (A.1.4). | Syntax error, as to every `bind` | Reject, `Duplicate .* in an instance` |

## Instance select probes against the pinned simulators

"Names in a hierarchical path name that refer to instance arrays or loop
generate blocks may be followed immediately by a constant expression in
square brackets ... The expression shall evaluate to one of the legal index
values of the array" (§23.6); "the index values in this array are the values
assumed by the genvar during elaboration", which "can be a sparse array",
and the array "is considered to be declared even if the loop generate scheme
resulted in no instances of the generate block" (§27.4). Each probe has the
one top `top` and was run with Icarus Verilog 13.0 (`-g2012 -s top`) and
Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module top`);
`iapyx/tests/name_resolution_differential.rs` runs each program through name
resolution and both references. Both refuse an index that selects no element
and accept each index that selects one. Icarus Verilog reports the name it
cannot bind where the reference reads it, `Unable to bind wire/reg/memory
`u['sd2].z' in `top'`, once for each instance and each iteration that fails;
Verilator 5.054 reports the index, `Can't find definition of 'u[2]'`, and
for a loop generate block the member it leads to, `Can't find definition of
'x' in dotted signal: 'b__BRA__5__KET__.x'`. The resolver reports the index
with the legal values, once in each instance and, within a generate loop,
for the first iteration that fails.

An index of a loop generate block names one iteration of it, and the path
reads what that iteration declares (§23.6, §27.4): a loop that repeats an
array with another extent in each iteration gives the path the array of the
selected iteration. Both references refuse an index past that array,
wherever the name is written, and accept each index within it.

They refuse each of these:

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `child u[1:0](); wire y = u[2].z;` | The index selects no element of the array (§23.6). | Reject | Reject, `Can't find definition of 'u[2]'` |
| `child c[0:2](); parameter I = 3;` then `c[I].z` and `c[-1].z` | The index is a constant expression, and a negative index is no element. | Reject | Reject, `Can't find definition of 'c[3]'` and `'c[-1]'` |
| `wire y = u[N].z;` in `mid #(parameter N)`, with `mid #(.N(1)) m1(); mid #(.N(2)) m2();` | Each instance that reads the name is compared on its own; the resolver names `top.m2`. | Reject, in `top.m2` | Reject |
| `for (i = 0; i < 2; i++) begin : b`, then `b[5].x` | The index is not a value the genvar assumed (§23.6, §27.4). | Reject | Reject, `Can't find definition of 'x' in dotted signal: 'b__BRA__5__KET__.x'` |
| `m.b[I].x` with `I = 5` in `top` and `b` in `m` looping over 0 and 1 | The index is evaluated in `top` and compared with the values assumed in `m` (§23.6, §27.4). | Reject | Reject |
| `for (i = 1; i < 6; i = i + 2) begin : s`, then `s[2].x` | The values the genvar assumed are 1, 3 and 5. | Reject | Reject |
| `for (i = 0; i < 0; i++) begin : n`, then `n[0].x` | The block is declared though the loop ran no iteration, and no index is legal (§27.4). | Reject | Reject |
| `wire w = u[i+2].z;` inside `for (i = 0; i < 2; i++) begin : g`, with `u[1:0]()` | Each iteration gives the index its own value; the first that selects nothing is `top.g[0]`. | Reject, in `top.g[0]` and `top.g[1]` | Reject, `u[2]` and `u[3]` |
| `g[1].u[1].z`, written outside `for (i = 1; i < 3; i++) begin : g child u[i-1:0](); end` | An index of a loop generate block names one iteration of it, and the array after it is the one that iteration declares (§23.6, §27.4). | Reject, `Unable to bind` in `top` | Reject, `Can't find definition of 'u[1]'` |
| `top.g[1].u[1].z`, written inside the same loop | The path selects the iteration from inside the loop too; the array is not that of the iteration the name is written in. | Reject, `Unable to bind` in `top.g[1]` and in `top.g[2]` | Reject, `Can't find definition of 'u[1]'` |
| `g[0].h[1].x`, with `for (j = 0; j < i + 1; j++) begin : h wire x; end` inside `g` | A loop within a loop: the inner one is read in the iteration of the outer one the path selects. | Reject, `Unable to bind` in `top` | Reject, `Can't find definition of 'x' in dotted signal: 'g__BRA__0__KET__.h__BRA__1__KET__.x'` |
| `m.g[1].u[1].z`, with the loop in `mid #(parameter N = 2)` and `mid #(.N(3)) m()` | The path reaches the loop through another instance, whose parameters give the loop its iterations. | Reject | Reject, `Can't find definition of 'u[1]'` |

They accept each of these, as the resolver does:

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `u[1].z` and `u[I].z` with `child u[1:0]()` and `parameter I = 1` | The index is a constant expression that selects an element (§23.6). | Accept | Accept |
| `c[0].z` and `c[2].z` with `child c[0:2]()` | A range counts from either bound. | Accept | Accept |
| `g[0].z` with `child g[2]()` | A size counts from zero. | Accept | Accept |
| `top.c[2].z` in `sub s()` under `top` | The index is compared wherever the hierarchy is entered from. | Accept | Accept |
| `s[1].x` and `s[5].x` with the loop over 1, 3, 5; `d[1].x` and `d[2].x` with a loop counting down | The index values are those the genvar assumed (§27.4). | Accept | Accept |
| `m.b[I].x` with `I = 1` in `top` and `b` in `m` looping over 0 and 1 | The index selects an iteration in the instance reached by the path (§23.6, §27.4). | Accept | Accept |
| `u[i].z` inside the loop over `i` | Each iteration gives the index its own value (§27.4). | Accept | Accept |
| `g[2].u[1].z` and `g[1].u[0].z` with the loop above, which declares `u[1:0]` in one iteration and `u[0:0]` in the other | Each index selects an element of the array the selected iteration declares (§23.6, §27.4). | Accept | Accept |
| `top.g[2].u[1].z`, written inside the loop | The array is that of the iteration the path selects, whichever iteration the name is written in. | Accept | Accept |
| `g[2].m.u[1].z`, with `holder #(.N(i)) m()` in the loop and `child u[N-1:0]()` in `holder` | A parameter that the iteration's instantiation overrides gives the array its extent in that iteration. | Accept | Accept |
| `m.g[3].u[2].z` with the loop above in `mid #(.N(3))` | The instance the path reaches gives the loop its iterations and the array its extent. | Accept | Accept |

Four programs stay out of those tables. An index that is not a constant
expression, `u[r].z` with `int r`, is refused by both, Icarus Verilog with
`Scope index expression is not constant: r` and Verilator 5.054 with
`Expecting expression to be constant, but variable isn't const: 'r'`; the
plan gives `r` no value, so the resolver does not compare the index. A
`defparam` through an arrayed instance, `defparam u[2].P = 3;` with
`u[1:0]()`, is a warning to Icarus Verilog 13.0, `warning: Scope of u[2].P
not found.`, and `Unsupported: defparam with arrayed instance` to Verilator
5.054; the resolver reports the index, as §23.6 requires. A multidimensional
instance array, `child u[1:0][2:0]()` with `u[1][3].z`, is `sorry:
Multi-dimensional arrays of instances are not yet supported` to Icarus
Verilog 13.0 and refused by Verilator 5.054, `Can't find definition of
'u[1][3]'`; the resolver's rule test covers it. An instance array named
alone where a value is expected, `$display(u[1])`, is `Found definition of
'u' as a CELL but expected a variable` to Verilator 5.054 and accepted by
Icarus Verilog 13.0; whether an instance is a value is the type system's.

For an interface array as the actual of an interface port, Icarus Verilog
13.0 reads no interface port and Verilator 5.054 is the reference. It
refuses `.ib(arr[2])` and `arr[2]` by position for `bus_a arr[2]()` with
`Selection index out of range of interface array: 2 outside 1:0 (IEEE
1800-2023 23.6)`, and accepts `.ib(a[1])` and `.ib(arr[1])`; the resolver
agrees, which `interface_ports_agree_with_verilator` holds it to. A range select on such an actual is compared
with the dimension it selects too; see the range select probes above.

An index of an array of interface ports is an instance select of the same
rule: its legal index values are those of the dimension the port declares,
in each instance that reads the name, whether the port is generic or
declares its interface. Verilator 5.054 compares it too, and the same test
holds the resolver to its verdicts. It refuses `p[2].x` in
`leaf(interface p[2])`, `p[3].x` in `leaf(interface p[0:2])`, each index of
`p[2][0].x` and `p[1][3].x` in `leaf(interface p[2][3])`, the same index
through an instance, `u.p[2].x` in `top`, an element named as the actual of
a port, `leaf u(.b(q[2]))` in `mid(interface q[2])`, and one instance of a
port array whose size is a parameter overridden to 2 in `top.m1` and to 3
in `top.m2`; each with `Selection index out of range of interface array`,
`2 outside 1:0` or `3 outside 2:0`, citing `IEEE 1800-2023 23.6`. For a
port that declares its interface it refuses `p[2].x` in `leaf(bus p[2])`
with `Can't find definition of 'p[2]'`, as it refuses an index of an
instance array. It accepts `p[0].x` and `p[1].x`. Inside a generate loop it
reports each iteration whose index selects nothing; the resolver reports the
first. Three programs are no probe for it: two instances of one element,
with the same parameters, whose array of generic ports is connected to
interfaces of one type make it report `Internal Error: Not every generic
interface implicit param is used`; an interface port array with an unsized
dimension, `interface p[]`, it refuses to read, `Interface port 'p' is not
an interface VAR`, which the resolver reports too (A.2.5), and
`interface_ports_agree_with_verilator` holds it to; and an upward reference to
the port array of an enclosing instance it does not read, `Can't find
definition of scope/variable: 'q'`.

An index of a loop generate block names one iteration of it, and an array
of interface ports after it is what that iteration declares (§23.6, §27.4).
With `module leaf #(parameter W = 1) (interface p[W]);` and
`for (genvar i = 1; i <= 2; i++) begin : g leaf #(.W(i)) m(.p(a[i-1:0])); end`,
one `m` has `p[1]` and the other `p[2]`. Verilator 5.054 refuses
`g[1].m.p[1].x` with `Selection index out of range of interface array: 1
outside 0:0 (IEEE 1800-2023 23.6)` and accepts `g[2].m.p[1].x`; the
resolver agrees, which `interface_ports_agree_with_verilator` holds it to.

Both the resolver and Verilator 5.054 accept forwarding `q[1]` or
`q[1].mp` from `bus q[2][3]` to a three-element interface port. Both
report index 2 as out of bounds in those forms. For the hierarchical
actual `m.q[i]`, Verilator reports an array-rank mismatch at both indices.
The rule test checks that the resolver accepts `m.q[1]` and diagnoses
`m.q[2]` at its index. Both tools diagnose an out-of-bounds index on the
known dimension of `p[2][pk::N]` and `p[pk::N][2]`.

The resolver and Verilator 5.054 accept ANSI and non-ANSI `bus.m p`
ports when a wildcard import offers a same-named package variable. The
port names the interface, so a later local declaration of `bus` is legal.

## Randomize probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`). Icarus Verilog 13.0
has no constraint declaration and no `randomize`, and refuses `std::randomize`
at syntax, so it is no reference here. The clauses are those of IEEE
1800-2017. Before, the resolver declared no loop variable of the `foreach`
of a constraint, read the arguments of `randomize` where the call is
written, and reported `std` and `randomize` as declared nowhere.

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `constraint k { foreach (v[j]) v[j] > j; }`, with `int j;` a property the loop variable hides, `constraint D::k { foreach (v[j]) v[j] == j; }` declared outside the class, and in an inline constraint, in a method and in an initializer | The `foreach` of a constraint declares its loop variables for its body (§18.5.8.1). | Accept |
| `foreach (v[j]) v[j] == 0; w == j;` | The loop variable is not visible after the loop. | Refuse, `Can't find definition of variable: 'w'` and `'j'` |
| `foreach (v[j,j])`, with and without `import p::*;` | A loop variable written twice is reported as declared twice, once. | Refuse, `Duplicate declaration of variable: 'j'` |
| `q.randomize(d)` for a property `d`, several arguments, as a statement and in an expression, `(q).randomize(d)`, `randomize(b)` for an inherited property, `q.randomize(null)` and `randomize(this.d)` | Each argument names a variable of the object (§18.11); `null` names none. | Accept |
| `Box #(...) b;` with `T u;` and `u.randomize(z)` in `Box`, for a property `z` of the class given to `T` | Each specialization reads the arguments in the class its type parameter gives (§8.25). | Accept |
| `q.randomize(d)` with `int d;` in the caller | The argument binds to the property of the class, not to the variable of the caller. | Accept |
| `q.randomize(lim)`, `lim` the caller's alone; `q.randomize(m)`, `m` a method | A name the class declares no variable as is reported at the argument. | Refuse, `'randomize()' argument must be a variable contained in 'q'` |
| `q.randomize(v[0])`, `q.randomize(d + 1)`, `q.randomize(.d(lim))`, and the first two by name in a method of the class | An argument that is no name is reported at the argument. | Refuse, the same diagnostic |
| `q.randomize(d)` for `d` declared `local`, and for `d` declared `protected` | The property is reported as hidden (§8.18). | Refuse, `'d' is hidden as 'local' within this context` and as `protected` |
| `std::randomize(a)`, `randomize(a)`, `randomize(a) with { a > 1; }` and `std::randomize(s.f, v[1])` | The scope randomize function reads its arguments where it is called (§18.12); a struct member and an element are read and no rule is added. | Accept |
| `std::randomize(a, nope)` and `randomize(nope)` | A name the scope does not declare is reported once. | Refuse, `Can't find definition of variable: 'nope'` |
| `std::nosuch(a)` | A name the package does not export is reported once, at the name. | Refuse, `Can't find definition of task/function: 'nosuch'` |
| `std::randomize(a + 1)` and `std::randomize(null)` | The arguments are variables (Syntax 18-11). | Refuse, `Non-variable arguments for 'std::randomize()'` and `'std::randomize()' does not accept 'null' as arguments` |

Verilator disagrees on these, and the resolver follows the standard:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `randomize(d)` in a method of `D` that has an argument `d` | The argument binds to the property of the object (§18.11), not to the argument of the method. | Refuse, `'randomize()' argument must be a variable contained in 'D'` |
| `q.randomize(h.e)`, a property of another object | The argument names no variable of the object. | Accept |
| `q[0].randomize(d)`, `h.q.randomize(d)`, `b.q.randomize(d)` through an interface instance, `s.req.randomize(addr)` where `req` is inherited from `seq #(txn)` | The arguments name variables of the object, whatever names the receiver. | Internal error, `Expected simple randomize target` |
| `q.make().randomize(d)` | As above, for the result of a function. | Refuse, `Unsupported: Inline random variable control with 'randomize()' called on complex expressions` |
| `q.randomize(P)`, `P` a `localparam` of the class | A constant is no variable. | Accept |
| `std::randomize(a) with (a) { a > 1; }` | The scope randomize function takes no list of variables after `with` (§18.12, Syntax 18-11). | Accept |
| `function int randomize(int x);` in the module and `randomize(a)` | A declaration of the user named `randomize` comes first (§26.7). | Internal error, `Classless rand-thing should have failed in V3LinkDot` |

`randomize_names_agree_with_verilator` holds Verilator 5.054 and the
resolver to the verdicts of the first thirteen rows, and
`randomize_disagreements_with_verilator_follow_the_standard` holds each to
its own verdict on the next seven.

## Class probes against the pinned simulators

The resolver and Verilator 5.054 agree on three probes for methods defined
outside their class (§8.24). Verilator runs with
`--lint-only --timing -Wno-fatal --top-module top`.

| Probe | Verilator 5.054 |
|---|---|
| `class C; extern function int m(int i); endclass` with `function int C::m(int i); return i * 2; endfunction` | Accept, with an `IMPLICITSTATIC` warning for the local variable in the testbench |
| `function int C::none()` with an extern prototype for `m` | Reject, `extern not found that declares 'none'` and `Definition not found for extern prototype 'm'` |
| A second body `function int C::m()` for a method already defined in the class | Reject, `Duplicate declaration of function: 'm'`, `extern not found that declares 'm'` and `Duplicate declaration of member name: 'm'` |

Icarus Verilog 13.0 reports `sorry: External methods are not yet supported`
for the two probes with an extern prototype and a syntax error for the
second body. `out_of_block_methods_agree_with_verilator` checks the
resolver's and Verilator's verdicts and the main rejection diagnostics.

They agree on a prototype with no body outside its class, which the same test
holds each to. §8.24 says that `extern` puts the body outside the class and
does not call a missing one an error in so many words.

| Probe | Verilator 5.054 |
|---|---|
| `class D; extern function int m(); endclass`, a task and a constructor, and the function with `static`, `virtual`, `protected` or `local` | Reject, `Definition not found for extern prototype 'm'` |
| The same class unused, nested, parameterized, or in a package, a module or an interface | Reject, the same |
| `class E extends D` with its own `function int m()`, and `function int E::m()` where `E` declares no `m` | Reject, the same for the `m` of `D` |
| Two prototypes in one class | Reject, one for each |
| `task D::m()` for the prototype of a function | Reject, `In prototype for 'm', return data type does not match`, and nothing for the prototype |
| `pure virtual function int m();` in a virtual class | Accept |
| `extern function int m();` in an interface class | Reject, the same and `Interface class functions must be pure virtual`; the resolver reports the second alone (§8.26) |

Verilator 5.054 also accepts definitions that change an input to an output,
change a default from `1` to `2`, or add a default absent from the prototype.
The resolver diagnoses each mismatch under §8.24. Both accept a definition
that omits a prototype default. Icarus reports unsupported external methods
on all four programs.

The test `array_dimensions_in_external_method_prototypes` checks seven
external definitions against both references. Verilator 5.054 agrees with
the resolver on different packed or unpacked bounds, identical string indexes, a string
index paired with an integer index, and a wildcard paired with an integer
index. It reports a prototype mismatch for `[3+1]` paired with `[0:3]` and
for associative indexes `[int]` and `[bit signed [31:0]]`. The resolver
accepts both pairs under §6.22.1, §7.4.2 and §8.24. Icarus Verilog 13.0
rejects the wildcard syntax and reports unsupported external methods on
the other six programs.

The test `typedef_indexes_in_method_prototypes` compares twelve programs.
Verilator 5.054 agrees on an alias paired with its underlying type, two
aliases of the same enum, a change of index type, a fixed dimension in
place of an associative one, and indexes inside named argument and return
types (§6.18, §7.8, §8.24). It also agrees on types and bounds qualified
by a class or `$unit` (§3.12.1, §8.15). It rejects an alias of `int` paired
with `bit signed [31:0]`, which match under §6.22.1, and accepts a virtual
override in which `T` changes from `int` to `string`, which violates §8.20.
Icarus Verilog 13.0 rejects the class-qualified dimensions at syntax,
reports unsupported external methods on the other external definitions
and treats the override's index types as invalid size expressions.

In the six programs of `independent_lookups_in_method_headers`, Verilator
5.054 and the resolver report the same mismatches (§8.24). These include
a second argument after a long chain of local parameters, a package member
that shares a formal's name, an index and a return type qualified by
`$unit` before a body import, and an index qualified by a class alias.
Both also compare the element type of a queue named by a typedef even
when a parameter sets its bound (§7.10). Icarus Verilog 13.0 rejects the
class alias in the index at syntax and reports unsupported external
methods on the other five programs.

The test `named_bounds_in_method_prototypes` checks twelve programs whose
bounds name a constant (§6.20.4). Verilator 5.054 agrees with the resolver
on a local parameter paired with itself, with its value and with another
value, on a packed range, on a parameter of a package or of the compilation
unit, and on an argument bound that the class and the module each declare,
which both headers read in the class (§8.24). It accepts two definitions
the resolver reports: a return type `logic [W-1:0]` written before `C::f`
where the module and the class each declare a `W`, which §8.24 reads in the
scope of the declaration, and an argument `int a[W]` where a wildcard
import between the class and the definition gives the definition another
`W` (§26.3). It reports `int a[5]` for the prototype `int a[N]`, `N` a
parameter of the module with the default 4, which the resolver does not
compare. It accepts an override whose bound differs from the one it
inherits, which the resolver reports under §8.20. Icarus Verilog 13.0
reports unsupported external methods on the ten external programs and
unsupported unpacked subroutine ports on the two overrides.

Verilator 5.054 and the resolver accept equivalent escaped and plain formal
names. With the same default `V` written in a prototype and its definition,
Verilator accepts a later module variable that changes the definition's
binding from the compilation-unit parameter. The resolver reports the
mismatch under §8.24. Icarus Verilog 13.0 reports unsupported external
methods for that probe.

Verilator 5.054 and the resolver agree on a method of a nested class
defined in the scope that declares the class (§8.23, §8.24) and on a type
written in the scope of the class in the header of a definition.
`out_of_block_methods_agree_with_verilator` holds both to these verdicts.

| Probe | Verilator 5.054 |
|---|---|
| `class C; static int q = 1; class D; int r = 2; extern function int m(); endclass` with `function int D::m(); return q + r; endfunction endclass` | Accept |
| The same class and body inside the module that declares the class | Accept |
| `static int q` of the outer class read by name in a method of the nested class | Accept |
| `int q` of the outer class read through a handle, `outer.q`, in a method of the nested class | Accept |
| `function int C::E::m()` where `C` declares no class `E` | Reject, `Package/class for 'External definition :: reference' not found: 'E'` |
| `function int D::m()` where `D` declares no method `m` | Reject, `extern not found that declares 'm'` |
| A second body `function int D::m()` for a method with its body in `D` | Reject, `Duplicate declaration of function: 'm'` |
| `function int C::D::m()` in another module than the one that declares `C` | Reject, `Package/class for 'External definition :: reference' not found: 'C'` |
| `function int C::D::m()` before the class | Reject, `Package/class for 'External definition :: reference' not found: 'C'` |
| `class C; typedef int T; extern function T f(int i); endclass` with `function C::T C::f(int i)` | Accept |
| `function int C::f(C::T x)` for a prototype `f(T x)` | Accept |
| `function C::T C::f()` where `C` declares no `T` | Reject, `Can't find typedef/interface: 'T'` |

Verilator 5.054 and the resolver disagree in four places, where the resolver
follows IEEE 1800-2017 and `nested_class_disagreements_with_verilator_follow_the_standard`
records each:

| Probe | Verilator 5.054 | Resolver and clause |
|---|---|---|
| `function int C::D::m()` after both classes, and the same inside the module that declares them | Accept | Reject at the definition: the definition of `D::m` is in the scope that declares `D`, and these are outside it (§8.24). |
| `int q` of the outer class read by name, `return q;`, in a method of the nested class | Accept under `--lint-only`; building it with `--binary` fails on the access to a non-static member | Reject at the name: the nested class has no handle to an instance of the outer class (§8.23). |
| `function T C::g(int i)` with `typedef int T;` in `C` | Accept | Reject at `T`: the type before the name is read in the scope of the declaration, so it is `C::T` (§8.24). |
| `function T D::m()` with `typedef int T;` in the nested class `D` | Accept | Reject at `T`, as above (§8.24). |

Verilator 5.054 and the resolver agree on a nested class named through the
class that declares it, `function int C::D::m()` in `C` after `endclass` of
`D` (§8.23, §8.24), and on a class named through its package (§26.2, A.1.4,
A.2.2.2) where the declaration is in another scope than the package or breaks
a rule the simple name breaks as well. `out_of_block_methods_agree_with_verilator`
holds both to these verdicts.

| Probe | Verilator 5.054 |
|---|---|
| `class C; static int q = 1; class D; int r = 2; extern function int m(); endclass` with `function int C::D::m(); return q + r; endfunction endclass` | Accept |
| `function int pk::G::f(int i)` at the compilation unit, for a class `G` the package `pk` declares | Reject, `Extern declaration's scope is not a defined class` |
| `function int pk::G::none()` in `pk`, with no prototype of `none` | Reject, `Extern declaration's scope is not a defined class` and `Definition not found for extern prototype 'f'` |
| A second body `function int pk::G::f()` after `function int G::f()` in `pk` | Reject, `Extern declaration's scope is not a defined class` |
| `function int pk::Nope::f()` in `pk`, which declares no class `Nope` | Reject, `Extern declaration's scope is not a defined class` and `Package/class for ':: reference' not found: 'Nope'` |
| `function int pk::G::f()` in `pk`, before the class `G` | Reject, `Extern declaration's scope is not a defined class` |
| `function int pk::f()` in `pk`, a package and no class | Reject, `Extern declaration's scope is not a defined class` |

Verilator 5.054 reads no package name in a declaration outside the class: it
refuses `function int pk::G::f()` written in the package `pk`, where §8.24
puts it, as it refuses every other such declaration. The resolver reads the
declaration there, and `a_method_named_through_its_package_follows_the_standard`
holds each to its own verdict. For a nested class named through its package
inside the class that declares it, `function int pk::Outer::Inner::m()` in
`Outer`, Verilator 5.054 reports an internal fault, so that form is in
`name_resolution.rs` alone.

The resolver reads the type of an argument in the class, as it reads the
names of the body, and so does Verilator 5.054. For a type of a nested class
written in its scope, `function C::D::T C::D::m();` with `typedef int T;` in
`D`, Verilator 5.054 reports an internal fault, so that form is no
differential probe; the resolver reads it, which
`a_type_of_the_class_is_written_in_its_scope_in_a_declaration_outside_the_class`
covers with `D::U D::m()` alone.

Icarus Verilog 13.0 reads none of these programs: a nested class is
`Invalid class item` and a syntax error to it, and an external method is
unsupported.

Verilator 5.054 and the resolver agree on a constraint whose block is
written outside its class (§18.5.1), and `external_constraints_agree_with_verilator`
holds each to these verdicts. `D` is `class D; rand int d; extern constraint k; endclass`
and the block `constraint D::k { d > 3; }` unless the probe says otherwise.
Icarus Verilog 13.0 refuses the prototype at syntax.

| Probe | Verilator 5.054 |
|---|---|
| The block after the class, and the same with `int d;` in the compilation unit, which the block does not read | Accept |
| An inherited property, a `local` property, an enum literal and a method of the class, `h.e` through a property `h`, and `this.d > super.b` | Accept |
| The implicit prototype, `constraint k;` | Accept |
| `solve ... before`, `->`, `if`/`else`, `inside` and `soft` in the block | Accept |
| `class D #(int N = 4)` with `constraint D::k { d > N; }` | Accept |
| `parameter P = 3;` between the class and `constraint D::k { d > P; }` | Accept |
| The class and the block in a package, and in a module | Accept |
| Two classes that each complete a constraint `k`, and `int k;` in the scope of the block | Accept |
| `q.k.constraint_mode(0)` | Accept |
| `constraint D::k { d > nosuch; }` | Reject, `Can't find definition of variable: 'nosuch'` |
| `D` declares no constraint `k` | Reject, `extern not found that declares 'k'` |
| `D` is a variable, and the block before the class | Reject, `Package/class for 'External definition :: reference' not found: 'D'` |
| A second block for the prototype, `constraint k { d > 1; }` in the class, and `pure constraint k;` | Reject, `Duplicate declaration of constraint: 'k'` |
| No block for `extern constraint k;` or `extern static constraint k;`, in a class used or not, nested, parameterized, or in a package, a module or an interface | Reject, `Definition not found for extern prototype 'k'` |
| No block for `D::k`, beside `constraint k { d > 1; }` in a derived class `E`, `constraint E::k { d > 3; }` or `constraint D::n { d > 3; }` | Reject, the same |
| Two prototypes with no block | Reject, one for each |
| `extern constraint k;` in an interface class | Reject, the same; the resolver reports the constraint in an interface class (§8.26) |
| No block for `constraint k;`, `static constraint k;` or `pure constraint k;` | Accept |
| `static` on both the prototype, explicit or implicit, and the block | Accept |

They disagree in five places, where the resolver follows IEEE 1800-2017 and
`external_constraint_disagreements_with_verilator_follow_the_standard`
records each:

| Probe | Verilator 5.054 | Resolver and clause |
|---|---|---|
| The class in the compilation unit and the block in a module | Accept | Reject at the block: it is in the scope of the class (§18.5.1), as the body of a method is (§8.24). |
| `constraint D::k { d > 3; }` in the class `C` that declares the nested class `D` | Reject, `syntax error, unexpected IDENTIFIER-::` | Accept: `C` is the scope that declares `D` (§8.23, §18.5.1). |
| `constraint pk::D::k { d > 3; }` in the package `pk` | Reject, `Unsupported: extern constraint definition with class-in-class` | Accept: the class is named through its package (§26.2), as in `function int pk::D::m()`. |
| `constraint $unit::D::k { d > 3; }` in the compilation unit | Reject, the same | Accept: the class is named through `$unit` (§3.12.1). |
| `static` on the prototype alone, `extern static constraint k;` or `static constraint k;`, and on the block alone, `static constraint D::k { d > 3; }` | Accept | Reject at the block: `static` is written on both or on neither (§18.5.11). |

Verilator 5.054 and the resolver agree on a parameterized class (§8.25),
and `parameterized_classes_agree_with_verilator` holds each to these
verdicts. Icarus Verilog 13.0 reads no class.

| Probe | Verilator 5.054 |
|---|---|
| `class C #(type T = int, int W = 1)` with `T x;`, `C #(.T(D)) a;` read as `a.x.m` for `int m;` in `D` | Accept |
| `C #(D, 2) a;`, the type at the position of the parameter | Accept |
| `C #(B #(3)) a;`, a specialization of another parameterized class, read as `a.x.q` | Accept |
| `typedef C #(D) CD_t; CD_t a;` | Accept |
| `class F #(type V = D)` with `V z;`, `F f;` read as `f.z.m` | Accept |
| `C #(.T(E)) a;` where `E` declares no `m` | Reject, `Member 'm' not found in class 'E'` |
| `class N #(int p, int r = 1)` with `N a;` | Reject, `Class parameter without default value is never given value (IEEE 1800-2023 6.20.1): 'p'` |
| `C #(.X(1)) a;` | Reject, `Parameter not found: 'X'` |
| `class K #(localparam int q = 1, type T = int)` with `K #(.q(2)) a;` | Reject, `Instance attempts to override 'q' as a parameter, but it is a local parameter` |
| `C #(.T(1)) a;` | Reject, `Parameter type pin value isn't a type: Param 'T' of 'C'`, then an internal fault |
| `C #(3) a;` | Reject, `Parameter type pin value isn't a type`, then an internal fault |
| Qualified class `pk::D` as a type override or default, read through a member | Accept |
| Explicit `int` overriding a class default, followed by a read of a class member | Reject |
| `H #(E) a;` for `H #(type T = D, type U = T)`, read through `U` | Accept a member of `E`; reject one declared only by `D` |
| `K #(D) a;` with a leading local parameter and one overridable type parameter | Accept; a second ordered argument is rejected |
| `C #(N) a;`, `N#(.p()) a;`, `N#()::p` for required `p` | Reject, required parameter has no value |
| `B#(.BAD(2))::K` | Reject, parameter not found |
| `C #(N#(2)) a;`, `N#(.p(2)) a;`, `N#(2)::p` | Accept |
| A nested class property read as `v.i.x` or `C#(D)::Inner::s` | Accept `m` from `D`, reject `n` from the outer class’s default type |

Verilator 5.054 and the resolver agree on an aggregate written in place
where a type parameter is given its type (§8.25, §7.2), and
`aggregates_given_to_type_parameters_agree_with_verilator` holds each to
these verdicts. Icarus Verilog 13.0 reads no class.

| Probe | Verilator 5.054 |
|---|---|
| `class C #(type T = int)` with `T x;`, `C #(.T(struct packed {int a; bit [7:0] b;})) s;` read as `s.x.a` and `s.x.b`; the aggregate at the position of the parameter; `typedef struct packed {int a;} S; C #(S) t;` | Accept |
| `class F #(type V = struct packed {int a; bit [7:0] b;})` with `V z;` and a method reading `z.a`, `F f;` read as `f.z.a` and `f.f()` | Accept |
| A struct nested in the aggregate, an unpacked struct, a union whose members have one size and a field of a class type, each read through the parameter | Accept |
| A field of type `U` in `C #(struct packed {U field;})`, where `Outer` overrides `U` | Accept `field.a` when the override supplies a struct declaring `a`. Reject the same read when the override supplies `int`. |
| A net used as a field type inside a second inline aggregate type argument | Reject, `Expecting a data type: 'w'` |
| A typedef of a specialization given the aggregate, a base class given it through a typedef, a nested aggregate of another parameterized class and `C #(struct packed {int a;})::T v;` read as `v.a` | Accept |
| `C #(enum {RED, GREEN}) e;` with `e.x == RED`, `e.x.next()` and `e.x.name()` | Accept |
| A member the aggregate does not declare: by name, through a typedef, in the default, in a nested aggregate, in the class of a field, through a scope qualifier and in a base class; and one of two aggregates that lacks a member | Reject, `Member 'q' not found in structure`, `Member 'q' not found in class 'D'` and `Member 'b' not found in structure` |
| A field declared twice in the aggregate | Reject, `Duplicate declaration of MEMBERDTYPE 'a'` |
| A field of a type that is not declared, and one whose name is a net | Reject, `Can't find typedef/interface: 'Q'` and `Expecting a data type: 'w', found: VAR 'w'` |
| `C #(bit [7:0]) a;` read as `a.x.m` | Reject, `Unsupported: Member call on object 'MEMBERSEL 'x'' which is a 'REFDTYPE 'T''` |

They disagree on one program, which the same test holds to its own
verdict. `c.x.a` in `module leaf #(type T = int); C #(T) c;` for
`leaf #(S) u();`, `S` a typedef of a struct, is accepted by Verilator 5.054
and reported by the resolver, which reads the class as it is written, where
the parameter has its default. A method of `class G #(type T = int)` that
returns `x.a`, for `G #(struct packed {int a;}) s;`, is accepted by both:
the resolver reads the method in each specialization of `G` the design uses,
as it reads a method whose type parameter is given a class.

Verilator 5.054 reports `Implicit enum/struct type created under unexpected
node type` as an internal fault for an aggregate given to a type parameter
of a module at its instantiation, `leaf #(struct packed {int a;}) u();`, and
for one written in a scope qualifier before a static property,
`C #(struct packed {int a;})::s.a`, so those forms are no differential
probe. For an enum name read through a value of the enum type, `e.x.RED`
for `C #(enum {RED, GREEN}) e;` and `e.RED` for `enum {RED, GREEN} e;`, it
reports `Unknown built-in enum method 'RED'` and an internal fault. The
resolver reports the first, a value of an enum having no member (§6.19),
and reports the second too, in `a_value_of_an_enum_type_declared_outside_a_class_has_no_member`,
which is no probe either.

Three further cases have resolver tests because Verilator 5.054 exits with
an internal error. The resolver follows a class-typed field through two
nested aggregate type arguments, reads a nested field of a default aggregate
in the enclosing specialization, and reports `e.x.RED` when a typedef
giving an inline enum to a class is also used as a base class.

An aggregate that a typedef of a specialization gives a type parameter
declares its members once (§7.2, §6.19), whether the typedef is the type of
a variable or the base of one class or of two (§8.26). Before, the resolver
reported nothing of those declarations once a class extended the typedef:
the `extends` clause made the first reading of the type and kept nothing of
what it reported. `aggregates_a_base_typedef_gives_a_type_parameter_agree_with_verilator`
holds Verilator 5.054 and the resolver to these verdicts for
`class C #(type X = int); X f; endclass` and `typedef C#(...) td_t;` on the
second line, read through `td_t d;`, through `class D extends td_t;`, and
through `D` with a second class `E extends td_t`. Each verdict is the same
in the three. Icarus Verilog 13.0 reads no class.

| Probe | Verilator 5.054 | Resolver |
|---|---|---|
| `struct packed {int z; int z;}` | Reject at 2:38, `Duplicate declaration of MEMBERDTYPE 'z'`, the original at 2:31 | One diagnostic at 2:38, the first declaration at 2:31 |
| `union packed {int z; int z;}` | Reject at 2:37, `Duplicate declaration of MEMBERDTYPE 'z'`, the original at 2:30 | One diagnostic at 2:37, the first declaration at 2:30 |
| `enum {Z, Z}` | Reject at 2:21, `Duplicate declaration of enum value: Z`, the original at 2:18 | One diagnostic at 2:21, the first declaration at 2:18 |
| `enum {Z[2]}` | Accept | Accept |
| `struct packed {int z; int w;}`, read as `d.f.z` | Accept | Accept |

A base named through the specialization itself,
`class D extends Outer#(struct packed {int z; int z;})::Base;`, has a
resolver test alone, in
`an_aggregate_a_base_typedef_gives_a_type_parameter_reports_its_declarations_once`:
Verilator 5.054 exits on it with the internal error `Implicit enum/struct
type created under unexpected node type`, with one field as with two. The
resolver reports the second `z` once, at 2:50, and reads `d.f.z` when the
struct declares `z` once.

A member is read through `.` after an instance or a value, never after a
name that denotes a type or a class (§6.18, §6.19, §7.2, §8.7, §23.6).
Before, the resolver read a member of a struct, of a union or of an enum
through the name of its typedef, as if the name were a value, and a class
member through the name of the class. Icarus Verilog 13.0 refuses such a
leading name at parsing, so Verilator 5.054 is the one reference:
`members_after_a_type_or_a_class_name_agree_with_verilator` holds both to
these verdicts.

| Probe | Verilator 5.054 |
|---|---|
| `T.a`, `U.b` and `E.RED` for a typedef of a struct, of a union and of an enum; after an import, after a chain of typedefs and in a method of a class | Refuse, `Found definition of 'T' as a TYPEDEF but expected a scope/variable` |
| `$unit::T.a`, `C::S.a`, `p::C.s` and `C::D.s` | Refuse, `Can't find definition of variable/method` |
| `C.x`, `C.s`, `C.f()` and `cg.cp`, and `C.s` in a method of another class | Refuse, `Not expecting REFDTYPE under a DOT in dotted expression` |
| `T.x` in a class with type parameter `T`, and `h.D.x` for a nested class `D` reached through a handle | Refuse |
| `C::E.RED` | Accept, where the qualifier names a type; the resolver reports the name |
| A member through a value, through an instance, through an object of a class, after `this` and after `::`, and `c.RED` for an enum the class of `c` declares | Accept |

The resolver also reports `h.T.x` when `T` is a typedef reached through a
class handle. Verilator 5.054 gives an internal error on that program, so
the resolver checks it in `a_member_is_not_read_after_the_name_of_a_type`.
Both pinned simulators accept all six enum methods with or without
parentheses when the enum declares literals with the same names.

Verilator 5.054 reports the unadorned name of a parameterized class before
`::` as `%Warning-NONSTD: Reference to parameterized class without #()
(IEEE 1800-2023 8.25.1)` and passes the program. Under `-Werror-NONSTD`,
which makes that warning an error, it refuses the name wherever it is
written outside the class: by a first name, after a package, after `$unit`,
after the class that declares a nested one and in a method of that class.
It accepts a specialization, a typedef of the class, and the name inside
the class and in the body of a method declared outside it. The resolver
refuses and accepts the same programs.

What `::` reaches after the name of a class (§8.7, §8.10), with the same
flag:

| Probe | Verilator 5.054 |
|---|---|
| `C::p`, `pk::C::p`, `$unit::C::p`, `Outer::Inner::q`, and `Inner::q` in a method of `Outer` | Refuse, `Reference to parameterized class without #()` |
| `C#(3)::p`, `pk::C#()::p`, `Outer#()::Inner#()::q`, `C_t::p` for `typedef C C_t`, `C::p` inside `C` and in a method declared outside it | Accept |
| `D::f()`, `D::t()`, `SC#()::f()`, `D_t::f()`, `E::f()` for `E extends D`, `Outer::M::f()`, and `Inner::f()` in a method of `Outer` | Refuse, `Cannot call non-static member function` |
| `D::s`, `D::g()`, `E::s`, `Outer::N::s`, `D_t::g()`, `SC#()::s`, `SC#()::p`, `D::T`, `D::N`, and `D::f()` inside `D` | Accept |
| `B::new(5)` for a declared constructor, and a qualified static outer method in a nested class | Accept |
| A nested class calling an outer instance method through `O::f()` | Refuse, `Cannot call non-static member function` |
| `G#(N)::f()` on a `G#(2)` receiver, and `G#(3)::f()` on a `G#(3)` receiver | Accept |
| `G#(3)::f()` on a `G#(2)` receiver | Refuse, `Cannot call non-static member function` |
| `D::x` outside the class | Accept, where the resolver reports it |

`the_scope_operator_after_a_class_name_agrees_with_verilator` holds both
to the same verdict through the first eight rows and each to its own verdict on the last. A function
or a task that is not static is called on an object (§8.10), so Verilator
5.054 refuses it after `::` outside the class and the classes derived from
it, as the resolver does. A property that is not static belongs to an
object as well (§8.7), and there Verilator 5.054 passes `D::x` and `E::x`;
the resolver reports the property, so the standard decides.

What this found: Verilator 5.054 reports an internal fault for
`Outer#()::Inner::p`, where `Inner` is a parameterized nested class, after
its `NONSTD` warning, so that form is no differential probe.

Where a member is read (§8.10, §8.18). Verilator 5.054 refuses a member
that is `local` outside the class that declares it, and one that is
`protected` outside that class and the classes derived from it, wherever
the name is written: after `::`, through a handle, after `super` and by
name, a constructor after `::` and `super.new()` included. It refuses a
property or a method that is not static, read or called by a static method
by name, after `::`, after `this` or `super`. The resolver refuses and
accepts the same programs, which `class_member_access_agrees_with_verilator`
holds both to. Each names the member: Verilator `'s' is hidden as 'local'
within this context (IEEE 1800-2023 8.18)`, the resolver `` `s` is `local`
in the class `C` ``; Verilator `Cannot access non-static member variable 'x'
from a static method 'g' without object (IEEE 1800-2023 8.10)`, the
resolver `` `x` is a property of the class `C` that is not static ``.

A method of `C#(1)` can read a hidden member of `C#(P)` when its parameter
`P` is 1. Both tools report the same access to `C#(2)`, through either a
class qualifier or a handle. A class extending `B#(1)` can read a
`protected` member of that base specialization. Both tools report a read
of the same member through `B#(2)`. When a generic class or a module instance
forwards its parameter `Q` to `C#(Q)::f()`, both tools permit a read of
`C#(2)::s` inside `f` for `Q = 2` and report the local member for `Q = 1`.
Both also report it when the module forwards `\W+ ` and the instance gives it 3.

IEEE 1800-2017 Annex A supplies `class_new` in a class-variable initializer
and on the right-hand side of a blocking assignment. The return value and
call arguments use the expression grammar. Iapyx, Verilator 5.054 and
Icarus Verilog 13.0 report a syntax error for `return new;` and `take(new)`
even with a public constructor, and accept `C c; c = new; take(c); return c;`.
The syntax rule test checks each `new` token in positional, named, nested
and parenthesized uses. The differential test compares the syntax verdicts
and the handle example across all three tools.

A constructor declared `local` or `protected` is also called by `new` and
`new(...)` without a class name, which constructs an object of the class its
context names (§8.7): the variable whose declaration it initializes or the
value it is assigned to. Verilator 5.054 refuses such a `new` written
outside the classes that call the constructor, wherever the class is named:
by its name, through a typedef, in a constructor declared outside the class,
at the compilation unit, in a task, in a method of another class, through a
member of a handle and through an element of an array of handles,
`'new' is hidden as 'local' within this context (IEEE 1800-2023 8.18)`. It
accepts one written in the class, in a class derived from a class whose
constructor is `protected`, a derived class whose own constructor is
implicit, a class that declares no constructor and one whose constructor
anyone calls. Both tools accept a shallow copy, `new handle`, in a
declaration or an assignment even when the constructor is `local` or
`protected` (§8.12). The class a member of a handle names is read in the
handle's specialization (§8.25), so `box.item = new` constructs `Public` for
a `Box#(Public)` whose `T` defaults to a class with a `local` constructor,
and `Hidden` for a `Box#(Hidden)` whose `T` defaults to `int`; a `protected`
constructor is held for the specialization the calling class extends and no
other, so `B#(2) b = new;` in a class that extends `B#(1)` is refused. In
the generic class itself, `T item = new;` and `item = new;` construct the
class each specialization the design uses gives `T`: accepted for
`Box#(Public)` where the default cannot be constructed, refused at the
`new` for `Box#(Hidden)` where the default can, a `protected` constructor
included, and also when a specialization that can is used beside one that
cannot. A member read there, `item.only_public`, is read in each
specialization the same way: accepted where the default lacks the member,
refused at the member where a used specialization lacks it. A named
argument of `item.f(.x(1))` is checked against the selected method. A class
type named only in a function return type, a nested type argument, a
concrete base clause, a module type argument, or a `$typename` or `$bits`
operand selects that specialization too. A derived class forwarding its type
parameter to its base checks an inherited type in the selected specialization. Both tools read the class type supplied by a module instance when it
forwards the type to `Box#(U)`. A protected constructor of `B#(1)` is
available to a derived class extending that specialization, and is refused
when the selected type is `B`, `B#()` or `B#(0)` with `P=0` as its default.
A class no specialization of which is used is not read. The resolver agrees
on all fifty-eight programs, which
`constructors_declared_local_or_protected_agree_with_verilator` holds both
to. The return type of a function and an argument of a call name no class
the resolver reads, so `return new;` and `f(new)` are not checked.

Verilator 5.054 and the resolver disagree in nine programs, where the
resolver keeps its reading of IEEE 1800-2017 and
`class_member_access_agrees_with_verilator` holds each to its own verdict:

| Probe | Verilator 5.054 | Resolver and clause |
|---|---|---|
| `item.x` in `Box #(type T = Closed)`, `x` being `local` in `Closed` | Accept. The same read through a handle declared `Closed` is refused. | Refuse at `x`. §8.18 holds for a member reached through a type parameter as through a handle of the class named directly. |
| `item.x` in `D #(type T=B#(1)) extends B#(1)`, with `T` given `B`, `B#()` or `B#(0)` and `x` protected, where `B #(int P=0)` | Accept all three spellings and the control `B#(1)`. | Refuse all three at `x` because they select a different base specialization (§8.18, §8.25). Accept the control. |
| `box.item.s` inside `C#(bit)`, with `box.item` of type `C#(int)` and `s` a local instance property | Accept. A local static property in the same program is refused. | Refuse. The two specializations are distinct classes for local access (§8.18, §8.25). |
| `O::s` in `M`, a class nested in `N` nested in `O`, which declares `s` `local`; and `s` by name in `M` | Refuse, `'s' is hidden as 'local' within this context` | Accept: a nested class is a member of the class that declares it, so a name written in it is read there, at any depth (§8.18, §8.23). |
| `C::s`, `D::s` and `s` by name in a class nested in `D extends C`, `s` being `protected` in `C` | Refuse, `'s' is hidden as 'protected' within this context` | Accept: the nested class reads what `D` reads, and `D` is derived from `C` (§8.18, §8.23). |

Each refuses two programs for a different reason. `C::x` outside the class,
for a property `x` that is `local` or `protected` and not static, Verilator
5.054 refuses as hidden and the resolver as a property that is not static,
which is read through an object (§8.7). `x` by name in a static method of a
nested class, `x` being a property of the outer class that is not static,
Verilator 5.054 refuses as read by a static method without an object (§8.10)
and the resolver as read by a nested class with no object of its outer
class (§8.23).

A class parameter with an access qualifier, `class C #(local int p = 1);`,
is a syntax error to Verilator 5.054 and to the parser, so no probe says
what `C#()::p` would be.

The names `C::T` and `C::D` in `function C::T C::f()` and
`function C::D C::g()` are allowed in the out-of-block method declaration
(§8.24, §8.25.1). The resolver and Verilator 5.054 agree, with no
`NONSTD` warning, as `parameterized_external_method_return_types_agree_with_verilator`
checks.

Verilator 5.054 reports an internal fault for `T#(2)::p` where
`typedef C T;`, so that form is no differential probe.

## Checker probes against the pinned simulators

Icarus Verilog 13.0 reads no checker: `checker c; endchecker` is a syntax
error to it, so Verilator 5.054 is the one reference for them. It ran with
`--lint-only --timing -Wno-fatal --top-module top`, and
`iapyx/tests/name_resolution_differential.rs` runs each program through name
resolution, Icarus Verilog and Verilator.

IEEE 1800-2017 §17.2, p. 486, says that when the direction is omitted,
"the direction of the previous argument shall be inferred." The first
formal defaults to `input`. When both direction and type are omitted, the
first formal is `input untyped`, and for later formals "the type of the
previous formal argument is inferred" under §16.8 and §16.12. A formal with
an explicit direction requires a type. [IEEE 1800-2017 §17.2](https://ieeexplore.ieee.org/document/8299595)

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `checker c(logic a, b)` instantiated as `c ck(x, y)`, `c ck(.b(y), .a(x))`, `c ck(.a, .b)` and `c ck(.*)` | The formals of a checker's instance are connected as a module's ports are (§17.3, §23.3.2). | Accept |
| `c ck(x)` and `c ck(x, )` for a checker with two formals | Fewer connections than formals leave the rest unconnected, and a blank one is a connection (§23.3.2.1). | Accept, `PINMISSING` |
| `checker c(input logic a, output bit f)` with `assign f = a;`, instantiated as `c ck(x)` | The explicitly declared output formal is left unconnected (§17.2, §17.3). | Accept, `PINMISSING` |
| `checker c(pair_t p, pair_t q)` reading `p.hi` and `q.lo`, where `pair_t` is a packed struct | Both formals explicitly declare `pair_t` (§17.2). | Accept |
| `checker c(input logic a, output bit f, output bit g)` assigning to `f` and `g` | Both assigned formals are explicitly outputs (§17.2). | Accept |
| `checker c(logic a)` with `initial a = 1;`, and `assign`, `++`, a select in a concatenation and a struct member written to an input formal | An input checker formal argument is not modified by the checker (§17.2). | `ASSIGNIN` |
| An input passed to a named `inout` task argument or an `output` of a package function, a method, a constructor or a call within an index | Copy-out writes the checker input (§13.5.1, §17.2). | `ASSIGNIN` |
| A checker input passed by mutable reference, used as a legacy random seed, or used as a cast, I/O or plusarg destination | The argument requires writable storage (§6.24.2, §13.5.2, §17.2, §20.15, §21.3–§21.6). | `ASSIGNIN` |
| A checker input passed by const reference, used as the seed of `$urandom`, or supplied as the memory in `$writememh` | Each call reads that argument (§13.5.2, §18.13.1, §21.5). | Accept |
| An input used to select an output destination, or a local that hides the input passed as the output | The destination is the selected variable or local (§13.5.1, §17.2). | Accept |
| A block variable or a property local variable named as an input formal, and assigned | The assignment names the declaration that hides the formal (§17.2, §23.9). | Accept |
| A checker declaring `default clocking @clock`, a function and a property, with `assert property (@clock a \|-> f(a))` | A clocking event, a function and a property declared in a checker are its names, and the assertion reads them there (§17.2). | Accept |
| A checker of the compilation unit reading a variable of the compilation unit | A name used in a checker is resolved in the scope the checker is declared in (§17.2). | Accept |
| `checker c(logic a, b)` reading `q` | A name no scope declares is reported where it is used. | Reject, `Can't find definition of variable: 'q'` |
| `c ck(.a(x), .nosuch(y))` | A named connection binds a formal the checker declares. | Reject, `Pin not found: 'nosuch'` |
| `c ck(x, y, x)` | An ordered connection past the last formal has no formal to connect to (§23.3.2.1). | Reject, `Pin not found: '__pinNumber3'` |
| `c ck(.a(x), y)` | Positional and named connections are not mixed in one instantiation (§23.3.2). | Reject, `Mixing positional and .*/named instantiation connection` |
| `c ck(.a(x), .a(y))` | A formal is connected once. | Reject, `Duplicate pin connection: 'a'` |
| `c ck(.*)` in a module that declares neither `a` nor `b` | `.*` binds each formal to the name in the instantiating scope (§23.3.2.4). | Reject, `Can't find definition of variable: 'a'` |
| `nosuch ck(x, y)` | The instantiation names a checker. | Reject, `Cannot find file containing module: 'nosuch'` |

On these Verilator differs from IEEE 1800-2017, and the resolver follows the
standard:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `initial $display(ck.v)` for an instance `ck` of a checker that declares `v` | "Hierarchical references into checkers ... shall not be permitted" (§23.6). | Accept |
| `initial $display(u.q)` in a checker of the compilation unit, instantiated in `top`, which declares `leaf u()` | "Variables used in a checker that are neither formal arguments to the checker nor internal variables of the checker are resolved according to the scoping rules from the scope in which the checker is declared" (§17.2). The compilation unit has no enclosing instance, so the upward name finds none (§23.8). | Accept |
| `checker c(pair_t p, q)` reading `p.hi` and `q.lo`, where `pair_t` is a packed struct | `q` inherits `pair_t` from `p`, so `q.lo` resolves to the struct member (§17.2). | Rejects `q.lo` because it gives `q` type `logic`. |
| `checker c(input logic a, output bit f, g)` assigning to `f` and `g` | `g` inherits the `output` direction and `bit` type from `f`, so assigning to it is permitted (§17.2). The direction rule test checks `g`'s port symbol directly. | Rejects the assignment to `g` with `ASSIGNIN` because it treats `g` as an input. |

Verilator 5.054 rejects a checker instance in the body of another checker at
syntax, including a legal connection between two output formals. Icarus
Verilog 13.0 stops at the checker declaration. The resolver accepts the
output-to-output connection and diagnoses a child output connected to a
parent input (§17.2, §17.3). The differential test
`checker_outputs_and_copy_out_arguments_resolve_their_destinations` records
both cases alongside the subroutine calls above.

`checker_inputs_passed_as_writable_arguments_match_verilator` compares
the reference, seed, cast and I/O cases above. Verilator 5.054 reports the
queue tasks and function, `$countdrivers` and the programmable logic array
tasks as unsupported. Their destination positions have resolver rule tests.

Verilator 5.054 and the resolver differ on a default that names a checker
input. §13.5.3 evaluates the default of an omitted argument in the scope
that declares the subroutine, and the call writes it when the formal is
`output`, `inout` or `ref`, which §17.2 forbids for the input. Verilator
accepts the `inout` and `ref` forms, and refuses the call that omits an
`output` argument as missing it.
`checker_inputs_written_through_default_arguments_differ_from_verilator`
records the three.

The `checker_lookup_in_source_order_matches_the_standard` probes cover
checker instantiations under §3.12.1, §17.3 and §26.3. Verilator 5.054
accepts an unqualified checker name both before and after its declaration
in the compilation unit. The resolver reports the forward reference.
Verilator rejects `$unit::ck u(.x(1));` at syntax even with a prior
declaration. It rejects the package declarations in the two-import probe
before reaching either instance. Icarus Verilog 13.0 rejects the checker
declaration at syntax in all four probes.

Verilator 5.054 also refuses a checker declared below the compilation unit
with `Unsupported: 'checker' below unit-level`, so a checker declared in a
module, an interface, a program, a checker or a package has no agreeing reference. A module instantiated
in a checker, `checker c(logic a); child u(); endchecker`, and a checker
instantiated in procedural code, `initial begin c ck(x, y); end`, are a
syntax error to it: the standard refuses the first (§17.2) and permits the
second (§17.3), which the resolver reads, so it has a rule test only. A
default on a formal is `Unsupported: checker port variable default value`
to it. A connection by position whose actual is an event
expression, `c ck(x, posedge clk)`, is a syntax error to it. Among the items
the parser reads an expression there and reports it too, where the standard
takes a `property_actual_arg` (A.2.10). A procedural checker instance and an
item with an explicit `$unit::` checker name both read property actuals.

Verilator 5.054 and Icarus Verilog 13.0 each refuse a method of a class
declared with a static lifetime (§6.21), and each accepts a static method, a
static task and an `automatic` lifetime. The resolver reports the lifetime
where it is written. `static_members_match_the_references_or_the_standard`
holds each of the three to these verdicts.

| Probe | Verilator 5.054 | Icarus Verilog 13.0 | Resolver |
|---|---|---|---|
| `function static int g();` in a class | Reject, `Class function/task cannot be static lifetime ('function static')` | Reject, `Lifetime of method ... must not be static` | Reject at `static` after `function` (§6.21) |
| `task static g();` in a class | Reject, `Class function/task cannot be static lifetime ('task static')` | Reject, `Lifetime of method ... must not be static` | Reject at `static` after `task` (§6.21) |
| `static function int g();`, `static task g();` and `function automatic int g();` | Accept | Accept | Accept |

A nested class can read a static member of its outer class by name (§8.23).
In `const static int q`, the constant property carries the class-item
qualifier `static` (A.1.9, §8.9). In `var static int q`, `static` is the
lifetime of the variable (A.2.1.1, §6.21), so the read requires an object.
Icarus Verilog 13.0 reports `Invalid class item` for each nested class.
The table records how Verilator 5.054 and the resolver handle each bare name.

| Probe | Verilator 5.054 | Resolver and clause |
|---|---|---|
| `static function int g();`, called | Accept | Accept |
| `function int g();`, called | Reject, `Cannot call non-static member function 'g' without object` | Reject at the call (§8.23) |
| `const static int q = 1;` | Accept | Accept (§8.9, A.1.9) |
| `var static int q = 1;` | Accept under `--lint-only` and under `--binary` | Reject at the name: `static` after `var` is the lifetime (A.2.1.1), so `q` is not a static property (§8.23) |
| `function static int g();`, called | Reject at the declaration, `Class function/task cannot be static lifetime` | Reject at the lifetime (§6.21) and at the call (§8.23) |

A typedef of a class type is another name of that class (§6.18), so an
`extends` clause naming one has that class as its base (§8.26). Both
references accept it and refuse a typedef of a type that is no class;
`the_references_and_iapyx_accept_the_same_names` and
`the_references_and_iapyx_refuse_the_same_names` hold each to these verdicts.
The inherited member is read in a method, because Icarus Verilog 13.0
faults on a class member `$display` reads, `v.m` (`ivl: t-dll.cc:300:
Assertion '0' failed`), with a direct base as with a typedef.

| Probe | Verilator 5.054 | Icarus Verilog 13.0 | Resolver and clause |
|---|---|---|---|
| `typedef D B;` with `class X extends B;` and `function int f(); return m; endfunction` in `X`, for `int m;` in `D`, called as `v.f()` | Accept | Accept | Accept |
| The same with `return nope;` | Reject, `Can't find definition of variable: 'nope'` | Reject, `Unable to bind wire/reg/memory 'nope' in '$unit.X.f'` | Reject at the name (§8.26) |
| `typedef int B;` with `class X extends B;` | Reject, `Class for 'extends' not found: 'B'` | Reject, `Base type of X is not a class` | Reject at the clause, `` `B` is not a class and cannot be extended `` (§8.26) |

A typedef that declares a dimension names an array of class handles (§6.18,
§7.4), and so does a typedef of that typedef. An `extends` and an
`implements` clause take a class type (§8.13, §8.26.2, A.1.2), which an
array is not: the clause is reported at the name it writes, in the words of
a typedef of any other type that is no class, and it gives the class no
base, so `d.k` is reported as well where the program reads it. Before, the
resolver read the class of an element as the base and accepted each
program. Rows 1 to 8 are `class K; int k; endclass`, the typedef,
`class D extends Via; endclass` and
`module top; D d = new; int v = d.k; endmodule`, with the change the row
names; rows 9 and 10 declare `interface class IC; endclass` in place of
`K`, and their module constructs a `D` and reads no member. Each was run with Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`) and Icarus Verilog 13.0 (`-g2012 -s top`), beside its
scalar counterpart, the same program without the dimension, which the
resolver and Verilator 5.054 accept in every row.

| Row | Probe | Verilator 5.054 | Icarus Verilog 13.0 | Icarus Verilog 13.0, scalar |
|---|---|---|---|---|
| 1 | `typedef K Via[2];` | Reject at `Via`, `Class for 'extends' not found: 'Via'` | Reject, `Base type of D is not a class` | Accept |
| 2 | `typedef K Via[$];` | As row 1 | `Sorry: Queue of type ... is not yet supported`, then as row 1 | Accept |
| 3 | `typedef K Via[];` | As row 1 | `Sorry: Dynamic array of type ... is not yet supported`, then as row 1 | Accept |
| 4 | `typedef K Via[int];` | As row 1 | `Type names are not valid expressions here` and `Dimensions must be constant` at the typedef, then as row 1 | Accept |
| 5 | `typedef K Arr[2]; typedef Arr Via;` | Reject at `Via`, `Unsupported: TYPEDEF 'Via' in 'class extends'` | As row 1 | Accept |
| 6 | `class C; typedef K Via[2]; endclass` with `class D extends C::Via;` | As row 1 | `syntax error` at the clause | The same `syntax error` |
| 7 | `package p; class K; int k; endclass typedef K Via[2]; endpackage` with `class D extends p::Via;` | As row 1 | ``sorry: Can not find the scope type definition `Via` ``, then as row 1 | The same two |
| 8 | `class B; int b; endclass` and `class Box #(type X = int); X x; int k; endclass` in place of `K`, with `typedef Box#(B) Via[2];` | As row 1 | `syntax error` at the parameterized class | The same `syntax error` |
| 9 | `typedef IC Via[2];` with `class D implements Via;` | Reject at `Via`, `Class for 'implements' not found: 'Via'` | `syntax error` at the interface class | The same `syntax error` |
| 10 | `typedef IC Via[2];` with `interface class J extends Via;` and `class D implements J;` | As row 1 | `syntax error` at the interface class | The same `syntax error` |

The resolver reports `` `Via` is not a class and cannot be extended `` in
rows 1 to 5, 8 and 10, the path the clause writes, `C::Via` and `p::Via`,
in rows 6 and 7, and `` `Via` is not a class and cannot be implemented `` in
row 9. Verilator 5.054 reports each row at the typedef in the clause, the
line and column the resolver reports a simple name at; the resolver
reports a path at its first name, as it reports `extends p::B` for
`typedef int B;`. Verilator 5.054 separates the array from the scalar in
every row. In row 5 it calls the second typedef unsupported, and accepts
a second typedef of the scalar, as Icarus Verilog 13.0 and the resolver
do. Icarus Verilog 13.0 separates the array from the scalar in rows 1 to 5
alone: it reads no class typedef through a class or a package, no
parameterized class and no interface class, so in rows 6 to 10 it refuses
the scalar as it refuses the array and gives no verdict on the clause.
`a_typedef_of_an_array_of_a_class_in_extends_or_implements_matches_the_references`
holds the resolver and both references to these verdicts.

A typedef of a specialization has Verilator 5.054 as its one reference,
Icarus Verilog 13.0 reading no parameterized class. For `typedef C#(D) B;`
with `class X extends B; endclass`, it accepts `v.x.m` and refuses `v.x.n`,
`Member 'n' not found in class 'D'`, as for the specialization itself;
`parameterized_classes_agree_with_verilator` holds both to these verdicts.
It also accepts a chain of typedefs, `typedef D A; typedef A B;`, a typedef
of a nested class, a typedef declared in a parameterized class and read in
its specialization, a typedef of a typedef of a specialization, a typedef
named through its package and a parameter assignment written on a typedef
base, `extends B#(D)`, of which it says nothing; the resolver does not read
that assignment either. For `extends Outer#(D)::B` with `typedef C#(U) B;`
declared in `Outer`, it refuses the typedef, `Can't find typedef/interface:
'U'`, so that form has no differential probe and `name_resolution.rs`
covers it alone.

## Bind probes against the pinned simulators

Icarus Verilog 13.0 reads no `bind`: `bind top sub s();` is a syntax error
to it, so Verilator 5.054 is the one reference for them. It ran with
`--lint-only --timing -Wno-fatal --top-module top`, and
`iapyx/tests/name_resolution_differential.rs` runs each program through name
resolution, Icarus Verilog and Verilator.

IEEE 1800-2017 §23.11 has two forms of the directive. In the first,
`bind_target_scope` "shall be a module or an interface" and, without a list
of target instances, "the bind_instantiation is inserted into all instances
of the specified target scope, designwide." Its names are read from the
target: "All actual ports and parameters in the bind_instantiation refer to
objects from the viewpoint of the bind_target_instance", the instance is as
at "the very end of the target scope", "Wildcard import candidates that
have been imported into the scope are visible, but a bind statement cannot
cause the import of a wildcard candidate", and "Declarations present or
imported into $unit are not visible in the bind statement." It "shall be an
error for a bind_instantiation to introduce an instance name that clashes
with another name in the module name space of the target scope", and "It
shall be an error for a bind statement to bind a bind_instantiation
underneath the scope of another bind_instantiation." By Syntax 23-9 a bind
into an interface takes an interface or a checker instantiation, and by
A.1.1 and A.1.4 the directive is an item of a module, of an interface and
of the compilation unit. [IEEE 1800-2017 §23.11](https://ieeexplore.ieee.org/document/8299595)

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `bind cpu fpu_props fpu_rules_1(a, b, c)` for a program `fpu_props` and a module `cpu` declaring `a`, `b` and `c` | The instance is declared in every instance of the target scope, and its connections are read there (§23.11). | Accept |
| `bind cpu sub s(a.m)` where `a` is a struct in `cpu` and an `int` in the module the directive is written in | An actual is read from the viewpoint of the target. | Accept |
| `bind cpu sub s(a.m)` where `a` is an `int` in `cpu` and a struct in the module the directive is written in | The declaration of the scope of the directive is not seen. | Reject, `Member call on object 'VARREF 'a'' which is a 'BASICDTYPE 'int''` |
| `bind cpu sub s(top.z)` read in `top.c`, where `top` declares `z`, and where it does not | A hierarchical actual is read from the target, in each instance of it (§23.6, §23.8). | Accept; reject, `Can't find definition of 'z' in dotted variable/method: 'top.z'` |
| `bind cpu sub #(.W(P)) s(V)` reading a parameter of `cpu` and a name its wildcard import exports | The parameters and the wildcard imports of the target are read there. | Accept |
| `bind m child #(.W(p::N)) u()`, `#(.U(p::t_t))` and `u(.i(p::sig))` for a parameter, a type and a variable of a package `p` | A package is not a declaration of `$unit`: the package name space is apart from that of the compilation-unit scope (§3.13), so the directive names the package and reads the name after `::` in it (§26.3). | Accept |
| `initial $display(a.u.v.c);` written in `top` before `bind m child #(.U(p::t_t)) u();`, and after it | A hierarchical name is read in the instance tree, where the bound instance is wherever its directive is written (§23.6, §23.11): it reads the type the directive gives the type parameter in either order. | Accept |
| A checker and an interface bound into every instance of their target | A checker is bound as it is instantiated (§17.3); an interface is bound an interface (Syntax 23-9). | Accept |
| `bind cpu sub s1(a), s2(a)`, and the directive written before its target and before the instantiated element, or in a module | The order of declarations does not apply to the target name; the directive can be in a module. | Accept |
| `bind cpu sub s(.y(a))`, `s(a, a)`, `s(a, .y(a))` and `sub #(.Z(1))` | The connections are checked as those of any instantiation (§23.3.2, §23.10). | Reject, `Pin not found: 'y'`, `'__pinNumber2'`, `Mixing positional and .*/named instantiation connection` and `Parameter not found: 'Z'` |
| `bind cpu sub s(q), t(.x(~q))` where `cpu` declares no `q` | The instance is as at the very end of the target scope, so `q` is an implicit net (§23.11, §6.10). | Accept |
| `bind cpu sub s(q)` where `cpu` declares no `q` and has one instance, `c`, and `top` reads `c.q`, and where `top` holds the directive and reads `q` | The net is declared in the target and not in the scope of the directive (§23.11, §6.10). | Accept; reject, `Can't find definition of variable: 'q'` |
| The first of these under `default_nettype none` | No implicit net is declared (§22.8). | Reject, `Signal definition not found, and implicit disabled with` |
| `bind cpu sub a1(q), b1(q);` with `default_nettype none` at `a1` and `wire` at `b1` | The second connection declares a net after the first was forbidden (§22.8). | Reject at `a1`, `implicit disabled with` |
| `bind cpu sub s(g.data[i].f);` where `data` is an instance array in the generate block `g` of `top` and a module `g` declares a vector `data` | The path reads the instance array, whose index is constant, so no net is declared (§23.6). | Reject, `Can't find definition of variable: 'i'` |
| `bind cpu sub s(q); bind cpu bus q();` where the port of `sub` is of the interface `bus`, and the same directives in the other order | The connection names the interface instance and declares no net (§25.3). | Accept |
| `bind cpu sub s(q);` where only a disabled generate branch instantiates `cpu` | No instance reads the connection (§23.11). | Accept |
| `bind cpu sub u(p::sig), s(p);` where `p` is a package | The net `p` is declared after `p::sig` is read, which names the package (§23.7.1, §6.5). | Accept |
| `bind cpu sub s(randomize(q));` where `top` instantiates `cpu` and declares a function `randomize` | The name alone is the scope randomize function (§18.12), whose argument declares no net. | Reject, `Passed wire on output or inout subroutine argument` |
| `bind cpu nosuch s(a)` | The instantiation names an element. | Reject, `Cannot find file containing module: 'nosuch'` |
| An instance name that clashes with a variable of the target, and one two directives introduce | An instance name shall not clash with another name in the module name space of the target (§23.11). | Reject, `Instance has the same name as variable: 's'` and `Duplicate declaration of instance: 's'` |
| `bind cpu1 fpu_props fpu_rules_1(a, b, c)` written in `top`, which instantiates `cpu` as `cpu1` and `cpu2` | The second form names the instance its name resolves to, and binds into that one (§23.11). | Accept |
| A checker bound into one instance of the target of the directive | A checker is bound as it is instantiated (§17.3), into the instance named. | Accept |

On these Verilator differs from IEEE 1800-2017, and the resolver follows the
standard:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `bind cpu sub s(q)` where `$unit` declares the variable `q`, and `bind cpu sub #(.U(t_t)) s()` where it declares the typedef `t_t` | "Declarations present or imported into $unit are not visible in the bind statement" (§23.11). | Accept |
| `bind cpu sub s(q)` where `cpu` declares no `q` and has two instances, and `top` reads `c.q` | The net is declared in the target (§23.11, §6.10), where a hierarchical name reaches it. | Reject, `Can't find definition of 'q' in dotted variable/method: 'c.q'` |
| `bind cpu sub s(q)` where `cpu` writes `assign y = q;` and declares no `q` | The net is at the very end of the target, so `q` is used before its declaration (§6.5). | Accept |
| `bind cpu sub s(.x), t(x);` and the same with `s(.*)` | A shorthand connection declares no net and uses `x` before its declaration (§6.5, §6.10). | Accept |
| `bind cpu sub s(data[i].f);` where `top` instantiates `cpu` and declares `data`, a packed array of structures | The upward search reaches the value (§23.8), so the connection declares the net `i` in `cpu` (§6.10). | Reject, `Can't find definition of variable: 'i'` |
| `bind cpu sub s(p), u(p::sig);` where `p` is a package | The net `p` is declared before `p::sig` is read and hides the package (§23.7.1). | Accept |
| `bind cpu sub s(T::P[i]);` where `T` is a type parameter of `cpu` and `P` a static vector of its class | The index selects a value, so the connection declares the net `i` (§6.10). | Reject, `Can't find definition of variable: 'i'` |
| `bind cpu dst d(); bind cpu sub s(d.data[i].f);` where `data` is a packed array of structures | The index selects a value, so the connection declares the net `i` (§6.10). | Reject, `Can't find definition of variable: 'i'` |
| `bind prog sub s(a)` and `bind pk sub s(a)` for a program and a package | "A bind target scope shall be a module or an interface" (§23.11). | Accept |
| `bind nosuch sub s(a)` and `bind v sub s(1)` for a variable `v` | An unknown target is reported at its name. The compilation-unit variable is visible there but cannot be a target instance (§23.8, §23.11). | Accept |
| `bind bus sub s(a)` binding a module into an interface `bus` | The instantiation shall be an interface or a checker instantiation (Syntax 23-9). | Accept |
| `bind cpu: c1, c2 sub s(a);` | "If a bind_target_instance_list is present, the bind_instantiation is only inserted into the specified instances of the target scope" (§23.11). | Reject, `Unsupported: Bind with instance list` |
| `bind $root.top.c1 sub s(a);` | A target instance is a `hierarchical_identifier constant_bit_select` (Syntax 23-9), read as any hierarchical name is. | Reject, `syntax error` |
| `bind c9 sub s(a)` and `bind q sub s(a)` for a variable `q`, written in `top` | "A bind target instance shall be an instance of a module or an interface" (§23.11). | Accept |
| `bind c1 sub s(q[0])` where `q` is declared in `top` and not in `cpu` | "All actual ports and parameters in the bind_instantiation refer to objects from the viewpoint of the bind_target_instance" (§23.11). | Accept |
| `bind c1 sub s(a)` where `cpu` declares `s`, and `bind c1 sub s(.y(a))` | The name space of the target and the connections of the instantiation are checked as for any target (§23.11, §23.3.2). | Accept |

Verilator 5.054 reads nothing of a directive that names its target by an
instance. The second form with a simple name, `bind cpu1 sub s(a)`, it
accepts and says nothing of, so it agrees with the two programs above only
in accepting them; the names of the instantiation are not read. It refuses
a list of target instances with `Unsupported: Bind with instance list`,
and a hierarchical identifier, `$root` or an index as a target instance
with a syntax error, and a directive in a program, in a package, in a
generate region or in procedural code with a syntax error. Icarus Verilog
13.0 refuses every program with a `bind` with a syntax error. Those have
rule tests only.

## Covergroup probes against the pinned simulators

Icarus Verilog 13.0 reads no covergroup: `covergroup cg; endgroup` is a
syntax error to it, so Verilator 5.054 is the one reference for them. It
ran with `--lint-only --timing -Wno-fatal --top-module top`, and
`iapyx/tests/name_resolution_differential.rs` runs each program through
name resolution, Icarus Verilog and Verilator. A `COVERIGN` warning of
Verilator's is not a refusal under those flags, so a program it only warns
about counts as one it elaborates.

Verilator agrees with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| A covergroup with formals, a clocking event, options and a coverpoint with bins | The formals are its names and the event, the options and the bins are read in the covergroup (§19.3, §19.5.1). | Accept |
| A cross of two coverpoints with `binsof`, `with` filters, `matches` and `ignore_bins` | A cross lists coverpoints of its covergroup; `binsof` names one of them or a bin of one; `item` is the candidate value (§19.6.1, §19.5.1.1). | Accept |
| `xr: cross x, py;` before `py: coverpoint y;`, `x` a variable | A cross reads the coverpoints of the whole covergroup and makes one for a variable (§19.6). | Accept, `COVERIGN` |
| `covergroup cg(int a);` with `a: coverpoint a;` | A coverpoint's label and a formal are in two name spaces (§19.5). | Accept |
| A covergroup embedded in a class, reading `m_x`, `this.m_y` and `@m_z` | It declares an instance variable and reads the class (§19.4, §8.11). | Accept |
| A covergroup in a package and one in a checker | A covergroup is declared in either and reads the scope it is in (§19.3, §17.6). | Accept |
| `c.sample()`, `c.set_inst_name("n")`, `c.start()`, `c.stop()`, `c.get_coverage()`, `c.cp.get_inst_coverage()`, `c.option.comment`, `cg::type_option.comment` | The methods of Table 19-5, and the options (§19.7.1). | Accept |
| `cp: coverpoint b;` with `b` declared nowhere | A name no scope declares is reported where it is used. | Reject, `Can't find definition of variable: 'b'` |
| `bins lo = {x};` with `x` declared nowhere | The same, in a bins expression. | Reject, `Can't find definition of variable: 'x'` |
| `X: cross a, b { bins one = binsof(c); }` with a coverpoint `c` | `binsof` names a coverpoint the cross lists (§19.6.1). | Reject, `binsof coverpoint 'c' is not an item of cross 'X'` |
| `binsof(a.nosuch)` | Or a bin that coverpoint declares. | Reject, `Cannot find bin 'nosuch' in coverpoint 'a'` |
| `a: coverpoint x; a: coverpoint y;` | A coverpoint declared twice is reported at the second. | Reject, `Duplicate declaration of member name` |
| `bins f[] = cp with (...)` in another coverpoint | A bin's selection names its own coverpoint (§19.5.1.1). | Reject, `A bin 'with' filter may name only its own coverpoint` |
| `covergroup cg(output int a);` | An `output` is illegal as a formal argument (§19.3). | Reject, `Covergroup formal arguments cannot be output or inout` |
| `covergroup C1 (int v) with function sample (int v, bit b);` | The two lists are one lexical scope (§19.8.1). | Reject, `Duplicate declaration of signal: 'v'` |
| `option.foo = 1;` | `option` has the members of §19.10. | Reject, `Unknown coverage option name 'option.foo'` |
| `with (itm % 3 == 0)` | The candidate value is `item` (§19.5.1.1). | Reject, `Can't find definition of variable: 'itm'` |
| `c.zz.option.weight = 2;` | A covergroup instance has its coverage items (§19.5). | Reject, `Member 'zz' not found in covergroup 'cg'` |

On these Verilator differs from IEEE 1800-2017, and the resolver follows the
standard:

| Probe | IEEE 1800-2017 | Verilator 5.054 |
|---|---|---|
| `option.weight = 1; option.weight = 2;` in one covergroup | "Specifying a value for the same option more than once within the same covergroup definition shall be an error" (§19.7). | Accept |
| `$display(c.r)` for a formal `r` of the covergroup of `c` | "The formal arguments of a covergroup cannot be accessed using a hierarchical name" (§19.3). | Accept |
| `xr: cross p1, p2;` where `p1` is a coverpoint of another covergroup | "Cross coverage is allowed only between coverage points defined within the same coverage group" (§19.6). | Accept, `COVERIGN` |
| `xr: cross cp, nowhere;` | A cross item is a coverpoint or a variable (§19.6). | Accept, `COVERIGN` |
| `option.name` in a coverpoint | `name` is an option of a covergroup (Table 19-2). | Accept, `COVERIGN` |
| `w = cg::cp::get_coverage();` and `cg::cp::type_option.weight = 3;` | A coverpoint is named after `::` through a covergroup type (§19.5, §19.6, §19.8). | Reject, `Package/class for ':: reference' not found: 'cp'` |
| `c.cp.option.weight = 2;` | "g1.a.option.weight = 3; // Set weight for coverpoint "a" of instance g1" (§19.7.1). | Reject, `Unsupported: 'option' of coverpoint or cross 'cp'` |

What the probes found, for the next increment: Verilator 5.054 reports
`Internal Error` for the example of §19.5.1 whose bins take the bounds from
non-ref arguments, `bins good = { [low : high] };`, so that program is no
probe, and refuses `bins lo = {[0:lim]};` for a formal `lim` with
`Non-constant expression in bin range`, which needs the type system. It
refuses a member that is the coverpoint a cross makes for a variable,
`c.x` after `xr: cross x, py`, `Member 'x' not found in covergroup 'cg'`,
where §19.6 names that coverpoint after the variable; the resolver's rule
tests cover that. The parser does not read a function
in a cross body, a transition set whose item is a list of ranges or
`intersect` inside parentheses, each of which the standard's examples use;
those have rule tests only once they parse.

## Configuration probes against the pinned simulators

Neither reference is an oracle for what a configuration names. Icarus
Verilog 13.0 skips one, `sorry: config declarations are not supported and
will be skipped`, and accepts the program. Verilator 5.054 reads one and
says nothing of the cells, the libraries and the instance paths it names,
but for the first name of an instance path. It ran with
`--lint-only --timing -Wno-fatal --top-module top`, and
`iapyx/tests/name_resolution_differential.rs` runs each program through
name resolution, Icarus Verilog and Verilator. Verilator reports
`Internal Error` for `instance top use child;`, which selects the top-level
instance itself, so that program is no probe.

The references agree with the resolver on these probes:

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `design work.top;`, a default liblist, two instance clauses and a cell clause | The cells are read in `work`, the library that contains the configuration (§33.3.1, §33.4.1.1). | Accept | Accept |
| `config top; design top;` with `module top` | A configuration may share its name with a module (§33.2.1). | Accept | Accept |
| A second `design` statement | "There shall be one and only one design statement" (§33.4.1.1). | Reject, `syntax error` | Reject, `syntax error, unexpected design` |
| `default liblist work;` before `design top;` | "The design statement shall appear before any config rule statements in the config" (§33.4.1.1). | Reject, `syntax error` | Reject, `syntax error, unexpected default, expecting design` |
| `instance top.*.a liblist work;` | The instance name is a path of instance identifiers (A.1.5). | Reject, `syntax error` | Reject, `syntax error, unexpected .*` |
| `instance nosuchtop.a liblist work;` | An instance clause starts at a top-level cell of the design statement (§33.4.1.3). | Accept | Reject, `Can't find top-level module for instance path: 'nosuchtop.a'` |
| `instance top.a use top:config;` with `top` a module | `:config` names a configuration (§33.4.1.6). | Accept | Reject, `Unsupported: hierarchical config rule` |
| `endconfig : cfg` | The label after `endconfig` is the name of the configuration (A.1.5). | Reject, `syntax error` | Accept |
| `endconfig : other` | The label after `endconfig` is the name of the configuration (A.1.5). | Reject, `syntax error` | Reject, `End label 'other' does not match begin label 'cfg'` |

On these the references differ from IEEE 1800-2017, and the resolver
follows the standard:

| Probe | IEEE 1800-2017 | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `design nosuchtop;`, and `cell nosuch liblist work;` | A cell is a design element the compilation declares (§33.2.1). | Accept | Accept |
| `design other;` with `other` a configuration | "The cell or cells identified cannot be configurations themselves" (§33.4.1.1). | Accept | Accept |
| `design pk;` with `pk` a package | The design statement names the top-level modules of the design (§33.4.1.1). | Accept | Accept |
| `cell other liblist work;` with `other` a configuration | A cell clause selects instances of a module, a primitive, an interface or a program (§33.4.1.4). | Accept | Accept |
| `cell lib1.top liblist work;` | "It is an error if a library name is included in a cell selection clause and the corresponding expansion clause is a library list expansion clause" (§33.4.1.4). | Accept | Accept |
| Two `default liblist work;` clauses | "There cannot be more than one default clause that specifies the expansion clause" (§33.4.1.2). | Accept | Accept |
| `instance top.w liblist work;` with `w` a net, and `instance top.nosuch liblist work;` | The instance name is a hierarchical name of instances (§33.4.1.3, A.1.5). | Accept | Accept |
| `instance top.a use rtlLib.child;` | A library another name than `work` names, and iapyx reads no library map file (§33.3.1). | Accept | Accept |
| `design top, child;` | "Multiple top-level modules can be listed in the design statement" (§33.4.1.1). | Reject, `syntax error` | Reject, `syntax error, unexpected ','` |
| `instance top.a use work.other:config;` with `other` a configuration | An instance is bound to the design hierarchy a configuration specifies (§33.4.2). | Accept | Reject, `Unsupported: hierarchical config rule` |
| `localparam P = 4;` before `design top;`, read in `instance top.a use child.W(P);` | A configuration declares local parameters before its design statement, which the parameter overrides of its use clauses read (§33.4.3, A.1.5). | Reject, `syntax error` | Reject, `Unsupported: config localparam declaration` |
| `design top; localparam P = 4;` | The local parameters of a configuration come before its design statement (A.1.5). | Reject, `syntax error` | Reject, `syntax error, unexpected localparam, expecting cell or default or endconfig or instance` |
| `instance top.a use child.W(4);` | A use clause overrides a parameter of the cell it binds to (§33.4.3, A.1.5). | Reject, `syntax error` | Reject, `syntax error, unexpected '('` |
| `instance top.a use child.NOSUCH(4);` and `instance top.a use child.L(4);` with `L` a local parameter of `child` | Each override names a parameter of the cell, and a local parameter cannot be overridden. | Reject, `syntax error` | Reject, `syntax error, unexpected '('` |
| `cell child use child.W(SIZE);` with `child` instantiated in two modules and `SIZE` declared by one | A cell clause overrides each instance of its cell, and a parameter identifier in the value is resolved starting in the parent scope of each instance (§33.4.3). | Reject, `syntax error` | Reject, `syntax error, unexpected '('` |

What the probes found: neither reference reads a parameter override of a
use clause, a cell clause's included, and neither does anything with a
local parameter of a configuration: Verilator 5.054 refuses one before the
design statement as unsupported and one after it at syntax, as the grammar
places them before it, and Icarus Verilog refuses both at syntax. A
configuration does not change what elaborates: a design statement names no
top for elaboration and no liblist or use clause reaches an instance.

## Instance type argument probes against the pinned simulators

Each probe has the one top `top`, `leaf #(type T = int)` with the value
`T v;`, and was run with Icarus Verilog 13.0 (`-g2012 -s top`) and Verilator
5.054 (`--lint-only --timing -Wno-fatal --top-module top`). A value of a
module, an interface or a program is declared against the parameters of its
element, and each instance reads the declaration with the arguments its own
instantiation gives (§6.20.3, §23.3.2.1), so a hierarchical name that enters
the instance (§23.6) reads a member of the value in the type the instance
gives the type parameter. Before, the resolver read the member in the
default of the parameter, whatever the instantiation gave. Icarus Verilog
13.0 and Verilator 5.054 agree with the resolver on every probe below.
Where the instantiation gives `int`, or nothing, Verilator does not read
the member and reports the read unsupported; the resolver reports that the
value has no member, and the verdict is the same.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `leaf #(s_t) u()` and `u.v.a`, by position as by name, through a typedef of `s_t` and through an import of it | The member is read in `s_t`, the type the instantiation gives (§6.20.3, §23.6). | Accept | Accept |
| `leaf u()` and `u.v.a` | The default of the parameter is read (§6.20.3). | Reject, `Variable u.v does not have a field named: a` | Reject, `Unsupported: Member call on object` |
| `leaf #(.T(q[1])) u(); leaf d();` with `int q` and a default type of `other [1:0]` | A type override requires a data type (§6.20.3). The resolver diagnoses the variable select and leaves `u.v[0].fallback` unresolved. The sibling read `d.v[0].fallback` resolves to the field of `other`. | Rejects the override because `q[1]` is a value | Rejects the type parameter assignment, then reports an internal error on the select |
| `leaf #(s_t) u(); leaf #(int) w();` and `w.v.a` | Each instance is read with its own arguments. | Reject, naming `w.v` | Reject, `Unsupported: Member call on object` |
| `leaf #(s_t) u()` and `u.v.c` | A member the type lacks is reported at the member. | Reject, `Member c is not a member of struct type of v` | Reject, `Member 'c' not found in structure` |
| `middle #(s_t) m();`, `leaf #(U) u()` in `middle #(type U = int)`, and `m.u.v.a` | A type parameter of the instance given a type parameter of the element that instantiates it is read in the outer instantiation's type. | Accept | Accept |
| `middle m();` and `m.u.v.a` | The default, read through the outer instance. | Reject | Reject, `Unsupported: Member call on object` |
| `leaf #(s_t) u[2]()` and `u[1].v.a`; `g[1].u.v.a` for an instance a loop generate block repeats | An element of an instance array and an instance a loop repeats are instances with the arguments of the instantiation (§23.6, §27.4). | Accept | Accept |
| `u.g.v.a` in a conditional block of the instance and `u.g[1].v.b` in a loop block of it; `u.g[0].v.c` | A generate block of the instance is entered with the arguments of the instance. | Accept; reject the third, `Member c is not a member` | Accept; reject the third, `Member 'c' not found in structure` |
| `module leaf #(W = 3, type T = int)` and `leaf #(.T(s_t), .W(2)) u()` | A value parameter beside the type parameter changes nothing. | Accept | Accept |
| `interface ib #(type T = int)` as `ib #(s_t) i()` and `i.v.a`; `program pg #(type T = int)` as `pg #(s_t) u()` and `u.v.a` | An interface and a program are instantiated elements as a module is. | Accept | Accept |
| `leaf #(e_t) u()` for an enum `e_t`, and `u.v.name()`, `u.v.next()` | An enum given to the parameter keeps its methods (§6.19.5). | Accept | Accept |
| `module peek; int y = u.v.a;`, a sibling of `leaf #(s_t) u()` | An upward name reaches the instance through the instances that enclose the name (§23.8). | Accept | Accept |
| `leaf #(struct packed {int a;}) u()` and `u.v.a` | An aggregate given in place declares its members where it is written (§7.2). | Accept | Internal Error, `Implicit enum/struct type created under unexpected node type` |

A class handle of an instance, a class given to the type parameter and an
interface port have Verilator 5.054 for their one reference, Icarus Verilog
13.0 reading no class and no interface port.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `C #(T) c` in `leaf #(s_t) u()` and `u.c.x.a`, `u.c.f(.i(1))` | A class handle of the instance is the specialization the instance gives its declared type (§8.25). | Accept |
| `u.c.x.nope`; `u.c.f(.nope(1))` | A member the type lacks, and a named argument the method does not declare, are reported (§13.5.2.1). | Reject, `Member 'nope' not found in structure`; reject, `No such argument 'nope' in call to function 'f'` |
| `u.c.secret`, `secret` being `local` in `C` | A member that is `local` is reported outside the class (§8.18). | Reject, `'secret' is hidden as 'local' within this context` |
| `leaf u()` and `u.c.x.a` | The default, through a class handle. | Reject, `Unsupported: Member call on object` |
| `leaf #(Open) u()` and `u.d.x`, `u.d = new` | A class given to the parameter is the class of the value in that instance (§8.7). | Accept |
| `leaf #(Hidden) u()`, the constructor of `Hidden` being `local`, and `u.d = new` | The `new` constructs the class the instance gives and calls its constructor under §8.18 (§8.7). | Reject, `'new' is hidden as 'local' within this context` |
| `u.v.d = new` reaches `A.d` and `B.d`, or `p.d = new` reaches fields in two different interfaces | Each instance checks the constructor of its own field's declared type (§8.7, §8.18). | Reject when either field constructs `Hidden`, whose constructor is local |
| `D extends C#(1)` reads the protected field `g[IDX].u.v.x`, with `IDX` declared in `D` and shadowing a module parameter | The class constant selects the generate iteration (§23.6, §27.4). Access is legal at index 1 and rejected at index 0, where the field belongs to `C#(0)` (§8.18, §8.25). | Accept at both indices |
| `leaf #(Hidden) u()`, `x` being `local` in `Hidden`, and `u.d.x` | §8.18 holds through a type parameter as through a handle of a class type. | Accept |
| `class C; T v; function T f() ... endclass` and `C c;` in `leaf #(s_t) u()`, and `u.c.v.a`, `u.c.f().b` | A class declared in the element captures its parameters, and is read with the arguments of the instance (§8.25). | Accept |
| `leaf(ib p)` connected to `ib #(s_t) i()` and `p.v.a`; the port naming a modport `ib.m` | A generic interface port has, in each instance, the interface its connection gives it (§25.3.3). | Accept |
| `leaf(ib p)` connected to `ib i()` and `p.v.a` | The default, through an interface port. | Reject, `Unsupported: Member call on object` |

`iapyx/tests/name_resolution_differential.rs` runs these programs:
`members_through_instances_with_type_arguments_match_the_references` and
`a_variable_select_as_a_type_override_is_rejected_by_both_references` check
the first table against both references and the resolver.
`members_through_instances_of_classes_agree_with_verilator` holds Verilator
5.054 to the verdicts of the second. Verilator accepts two accesses the
resolver diagnoses under §8.18. One reads the local field `u.d.x` through a
type parameter. The other reads a protected field through a different specialization. An aggregate written in place at the
instantiation is in neither, Verilator faulting on it; it has a rule test.

### A type parameter given a named type with packed dimensions

A type parameter may be given any data type (§6.20.3), and a named type with
packed dimensions after it, `s_t [1:0]`, is one (§7.4.1): a value of the
parameter is a packed array of the named type, an element of it is a value
of that type, and a member is read in the element as it is where the value
is declared with the type in place, `s_t [1:0] v;`. The grammar reads such
an override as an expression. A trailing select of the form `[left:right]`
supplies a packed range, including when the type name is resolved later
through a parameter, as in `T::TD [1:0]`. A single index and either indexed
part-select are diagnosed at the brackets (A.2.5). Previously the resolver
discarded even valid ranges. It read `u.v[0]` as a bit of the struct and
refused the programs both references accept, and it read a member of the
whole value, `u.v.a`, which Verilator refuses. Each probe has `leaf #(type T
= int)` with `T v;` and the packed struct `s_t` with the fields `a` and `b`.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `leaf #(.T(s_t [1:0])) u()` in `m`, `m a()` and `a.u.v[0].a`; `leaf #(s_t [1:0]) u()` and `u.v[1].b`, by position | An element of the value is an `s_t`, whose member is read (§6.20.3, §7.4.1). | Accept | Accept |
| `module leaf; s_t [1:0] v; endmodule` and `a.u.v[0].a` | The control, the type declared in place. | Accept | Accept |
| `leaf #(s_t [1:0][2:0]) u()` and `u.v[0][1].a` | Each dimension the override writes is indexed before the member. | Accept | Accept |
| `parameter N = 2; leaf #(.T(s_t [N-1:0])) u()` and `u.v[1].a` | A bound is read where the override is written. | Accept | Accept |
| `middle #(s_t [1:0]) m()` with `leaf #(U) u()` in `middle #(type U = int)`, and `m.u.v[0].a`; `middle #(s_t) m()` with `leaf #(U [1:0]) u()` | The dimensions follow the parameter through the element that forwards it, and may be written after the parameter forwarded. | Accept | Accept |
| `int y = v[0].a;` in the body of `leaf`, with `leaf #(s_t [1:0]) u()` | The body is read in each instantiation with the same type. | Accept | Accept |
| `a.u.v[0].missing` for the first probe | A member the struct lacks is reported at the member. | Reject, `Member missing is not a member of struct type of v` | Reject, `Member 'missing' not found in structure` |
| `s_t [0+:2]` and `s_t [1-:2]` as type overrides | An indexed part-select cannot declare a packed range (A.2.5). | Reject | Reject |
| `s_t [1]` as a type override | A single index cannot declare a packed range (A.2.5). | Accept | Reject |

A type named through a class and a class given the type have Verilator
5.054 for their one reference, Icarus Verilog 13.0 reading no class. On the
probes of the last two rows Icarus Verilog 13.0 fails an internal
assertion, `failed assertion base_index.size()+1 ==
net->packed_dimensions()`, so it does not say.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `class C; typedef s_t TD; endclass`, `leaf #(.T(C::TD [1:0])) u()` in `m` and `a.u.v[0].a`; `leaf #(C::TD [1:0]) u()` and `u.v[1].b` | A type named through a class is given with packed dimensions as a type of the compilation unit is. | Accept |
| `a.u.v[0].missing` through `C::TD [1:0]` | A member the struct lacks is reported at the member. | Reject, `Member 'missing' not found in structure` |
| `class K #(type U = int); U v;` reading `v[0].a` in a method, `K #(s_t [1:0]) k = new` and `k.v[1].b` | A class given the type keeps the dimensions, in its body and through a handle (§8.25). | Accept |
| `leaf #(s_t [1:0]) u()` and `u.v.a`; `leaf #(s_t [1:0][2:0]) u()` and `u.v[0].a` | A packed array of structs is not a struct (§7.4.1): a member read before each dimension is indexed is reported. | Reject, `Member selection of non-struct/union object` |
| `leaf #(s_t [1:0]) u(); leaf #(s_t) w();` with `u.v[0].a` and `w.v[0].a` | Each instance keeps the dimensions of its own instantiation: `w.v[0]` is a bit of the struct. | Reject, `Unsupported: Member call on object` |

`members_of_an_element_of_a_type_parameter_given_packed_dimensions_match_the_references`
holds both references and the resolver to the verdicts of the first table,
and
`members_of_an_element_of_a_class_scoped_type_given_packed_dimensions_agree_with_verilator`
holds Verilator 5.054 to those of the second.

For `leaf #(.T(U::TD [1:0]))` inside `m #(type U = C)`, the instance gives
`U` the class `C`, so the field resolves as it does through `C::TD [1:0]`
(§6.20.3, §7.4.1). Verilator 5.054 rejects this override with
`Parameter type pin value isn't a type`.
`a_deferred_type_given_packed_dimensions_follows_the_standard` checks the
two verdicts.

### A member read in the body of an element with a type parameter

The body of an element is elaborated in each of its instantiations, with the
arguments its own instantiation gives (§6.20.3, §23.3.2.1), so a member of a
value of the element read in the body, `v.a` in a function of `leaf #(type T
= int)`, is read in the type each instance gives `T`. Before, the resolver
read the body once, in the default of the parameter, and refused the
programs both references accept. Both references read the member in the
instance given the struct and refuse it in an instance given `int` or
nothing; where the type lacks the member Verilator 5.054 reports the read
unsupported and Icarus Verilog 13.0 reports the member once.

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `leaf #(s_t) u()` and `v.a` in a function of `leaf #(type T = int)`, by position as by name, beside a value parameter and through a typedef of `s_t`; in a task and in a procedure of the body; for `leaf #(s_t) u[2]()` and for an instance a loop generate block repeats; `interface ib #(type T = int)` as `ib #(s_t) i()` | The member is read in `s_t` in each instantiation. | Accept | Accept |
| `leaf u()` and `v.a`; `leaf #(s_t) u(); leaf #(int) w();` and `v.a` | The default is read where an instantiation gives nothing, and each instance with its own arguments: reported once, where `T` is `int`. | Reject, `Variable v does not have a field named: a` | Reject, `Unsupported: Member call on object` |
| `leaf #(s_t) u()` and `v.c` | A member the type lacks is reported at the member, naming what the parameter is given. | Reject, `Member c is not a member of struct type of v` | Reject, `Member 'c' not found in structure` |
| `v.a.b` for `T v;` in `leaf #(type T)`, `leaf #(s_t) l()` and `a` an `int` of `s_t` | The resolver reads `a` in `s_t` and reports at `b` that `int` has no member. | Accept | Reject, `Unsupported: Member call on object 'SEL' which is a 'BASICDTYPE 'int''` |
| `module leaf #(type T = Public); T v = new;` as `leaf #(Hidden) w()`, `Hidden` declaring `new` `local` | The class of each instantiation is constructed, and its constructor is called as the body calls it (§8.7, §8.18). | Accept | Reject, `'new' is hidden as 'local' within this context` |

`members_read_in_the_body_of_an_element_with_a_type_parameter_match_the_references`
holds both references and the resolver to the verdicts of the first three
rows, and to the fourth row's disagreement, Verilator 5.054 refusing and
Icarus Verilog 13.0 accepting, and
`a_new_in_the_body_of_an_element_with_a_type_parameter_agrees_with_verilator`
holds Verilator 5.054 to the last, Icarus Verilog 13.0 reading no class.

A `bind` instantiation reads its type arguments in the target instance
(§23.11). The bound member and constructor probes check both omitted and
forwarded arguments against Verilator in
`parameter_dependent_reads_in_the_body_of_a_bound_instance_agree_with_verilator`.
When a lexical member resolves differently across instances,
`Reference::sites` records each target in instance-tree order, including
an unresolved target. Missing-member diagnostics qualify scoped aggregate
typedefs such as `p::item_t` and `q::item_t`.

## Virtual interface probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), Icarus Verilog 13.0
reading no virtual interface. A virtual interface is a variable that
represents an interface instance (§25.9): its components are reached by
name, and the modport its type selects is part of its type (§25.5). Before,
the resolver declared an instance of the interface for each virtual
interface variable, read the members there and ignored the modport, so a
typedef of one, a class property and a package variable were refused, and a
virtual interface used as a port was an interface port.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `virtual bus vif;`, `virtual interface bus vif;` and `vif.x`, `vif.W`; a class property, a subprogram argument, an element of an array, a package variable and the result of a function; through a typedef without a modport; an instance the interface declares, `vo.sub.x` | The components of the interface are reached through the virtual interface, a parameter and a nested instance included. | Accept |
| `vif.zz` and `f().zz` | A name the interface does not declare is reported at the member, naming the interface. | Reject, `Member 'zz' not found in interface 'bus'` |
| `virtual bus.m vif;` and `vif.x`; a task and a function `m` imports, called; a clocking block `m` names | A member the modport reaches is read. | Accept |
| `vif.y` and `f().y` for `y` outside `m`, also through a class property, a subprogram argument, an array element and a package variable | A member outside the modport is reported at the member, naming the modport. | Reject, `Member 'y' found in interface 'bus' but not in modport 'm' (IEEE 1800-2023 25.5)` |
| `virtual bus.nobody vif;` | A modport the interface does not declare is reported at the modport. | Reject, `Modport not found under interface 'bus': 'nobody'` |
| `module top(virtual bus vif);`, `module top(input virtual bus vif);` and `module top(virtual bus.m vif);` | A virtual interface shall not be used as a port, reported at the declaration. | Reject, `Unsupported: Cannot detect changes on expression of complex type 'virtual interface bus'` |
| `leaf u(.p(vif))` for `leaf(bus p)` and `virtual bus vif;` | A virtual interface is a variable and is not connected to an interface port (§25.3). | Reject, `Illegal port connection 'p', interface port connected to a virtual interface (IEEE 1800-2023 23.3.3.4)` |
| `virtual m vm;` for a module `m`; `virtual C vc;` for a class `C`; `virtual T v;` for a typedef `T` | The name shall be an interface's, reported at the name. | Reject, `Non-interface used as an interface: 'm'`; `Cannot find file containing interface: 'C'`; `Cannot find file containing interface: 'T'` |
| `interface other; virtual bus vif; endinterface` | A virtual interface shall not be used as an interface item, reported at the declaration. | Accept |
| `typedef union { virtual bus v; int i; } u_t;` | A virtual interface shall not be used as a member of a union, reported at the declaration. | Accept |
| `typedef virtual bus.m v1_t; v1_t v;` and `v.y` | A typedef names the type, the modport included (§6.18). | Accept |
| `modport m(input .v(x));` and `vif.v` | An alias the modport declares is read through it (§25.5.4). | Reject, `Member 'v' not found in interface 'bus'` |
| `virtual bus.m vif;` and `vif.cb.x` for a clocking block `cb` | A signal of a clocking block is a member of the block, through a virtual interface too (§14.3, §25.9). | Accept |
| `assign w = vif.x;`, `wire w = vif.x;` and `always @(vif.x)` | A component of a virtual interface shall not be used in a continuous assignment or a sensitivity list, reported at the member. | Accept |
| `initial assign y = vif.x;`, `initial force y = vif.x;` and `always @* y = vif.x;` | A procedural continuous assignment (§10.6) is a continuous assignment, and the list of `@*` is a sensitivity list (§9.4.2.2), so the component is reported. | Accept |
| `sub s(.i(vif.a), .o(vif.b));`, `inv g(w, vif.a);` for a primitive `inv`, and `and g(w, vif.a, c);` | A port or gate terminal connection is a continuous assignment (§23.3.3), so the component is reported. | Accept |

`virtual_interfaces_agree_with_verilator` holds Verilator 5.054 and the
resolver to the verdicts of the first eight rows, and
`virtual_interface_disagreements_with_verilator_follow_the_standard` holds
each to its own verdict on the next four, where Verilator accepts what §25.9
forbids and reads neither an alias nor the modport a typedef names, and on the
last three rows, where Verilator accepts what §25.9 forbids. Icarus Verilog 13.0
reports a syntax error for a `virtual` interface variable. The clocking block
row has rule tests only.

For `initial @* y = vif.x;`, iapyx reports `x` in the implicit sensitivity
list (§9.4.2.2, §25.9). In `initial begin @(*) vif.x = c; y = vif.x; end`,
the controlled statement only writes `vif.x`, and the later read is legal.
In `initial @* wait (c ? vif.ready : y) y = vif.data;`, iapyx reports
`data` in the body and excludes the entire wait condition from the list.
Verilator 5.054 rejects the event control itself in all three cases as unsupported.
`virtual_interface_disagreements_with_verilator_follow_the_standard` checks
all three programs.

`wildcard_controls_exclude_procedural_destinations` checks a block that passes
`vif.data` to a task output and uses it as the target of `release` and
`deassign`. With `initial @*` and `vif.ready` as the task input, iapyx reports
only `ready` and Verilator 5.054 rejects the event control. With `always @*`
and a local signal as the input, both accept the block. Icarus Verilog 13.0
rejects the virtual interface declaration in both programs.

The formal of a call is that of the instance that reads the actual (§23.8),
and an unqualified `new` calls the constructor of the class it constructs
(§8.7). A query such as `$bits` or `$size` of a fixed-size type reads no value
(§20.6.2, §20.7); one of a `string`, a queue or a dynamic array does, as does
one of what a method such as `find` returns (§7.12). `$dimensions`,
`$unpacked_dimensions` and `$typename` need only the type.
The size is that of the whole operand: a cast to `string` or a replication of
one reads what gives its characters (§6.16), and a condition between branches
of fixed sizes reads nothing. A class takes the type arguments of the instance
that assigns the `new`. The initializer of a static local is not in the list,
for it runs before the processes start (§6.21).
`wildcard_controls_read_what_a_size_depends_on_and_no_static_initializer`
checks a cast, a condition and an initializer.
`wildcard_controls_read_no_constructor_output_and_no_fixed_size_query` checks
a constructor output, a fixed-width query, a queue's rank, the size of a `find`
result, and two instances whose tasks or constructors differ in direction.
Verilator 5.054 rejects the event control in the programs with one module and
the upward reference `s.h.data` in the others, and Icarus Verilog 13.0 rejects
the virtual interface declaration.

## Interface class probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), Icarus Verilog 13.0
reading no class. An interface class contains only type declarations, pure
virtual methods and parameter declarations (§8.26, Syntax 8-3); it is not
nested within another class; it extends interface classes and implements
none, a class or a virtual class implements interface classes, extends at
most one class and none of them an interface class, and a type parameter is
neither extended by an interface class nor implemented (§8.26.2, §8.26.4).
An interface class inherits the member types, pure virtual methods and
parameters of every interface class it extends (§8.26, §8.26.3). Before,
the resolver read every item of an interface class, read an `implements`
clause as names alone, read a member of an interface class through its
first base only, and compared neither what an `extends` clause of an
interface class nor one of a class names.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `interface class A; typedef int T; parameter P = 3; localparam int L = 2; pure virtual function int get(); pure virtual task set(T v); endclass` and `A::P`, `A::L` | The items an interface class may contain are read. | Accept |
| `int prop;` in `A` | A property is reported at the declaration: an interface class shall only contain pure virtual methods, type declarations and parameter declarations. | Refuse, `Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'prop'` |
| `function int f(); return 1; endfunction` and `virtual function int g(); return 2; endfunction` in `A` | A method that is not pure virtual is reported at its name. | Refuse, `Interface class functions must be pure virtual (IEEE 1800-2023 8.26): 'f'`, `: 'g'` |
| `;` beside `pure virtual function int get();` in `A` | The empty item is read. | Accept |
| `event ev;` in `A` | An event is a data type (§6.17), so its declaration is a property, reported at the declaration. | Refuse, `Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'ev'` |
| `wire w;` and `initial ;` in `A` | An item of no class is reported at the item: an interface class shall only contain pure virtual methods, type declarations and parameter declarations. | Refuse, `syntax error, unexpected wire`, `unexpected initial` |
| `pure function int f();` and `pure task t();` in `A` | `pure` without `virtual` is a method that is not pure virtual, reported at its name. | Refuse, `syntax error, unexpected function, expecting constraint`, `unexpected task, expecting constraint` |
| `pure virtual function new();` in `A` | A constructor is not the prototype of a function or a task, reported at `new` (Syntax 8-3). | Refuse, `syntax error, unexpected new-then-paren` |
| `pure virtual static function int s();` in `A` | A method of an interface class takes no qualifier beside `pure virtual`, reported at its name (Syntax 8-3). | Refuse, `Static methods cannot be virtual` |
| `constraint c { 1; }` and `covergroup cg; endgroup` in `A` | A constraint block and a covergroup are reported at the declaration. | Refuse, `Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'constraint'`, `: 'cg'` |
| `class F extends A;` for an interface class `A` | A class or a virtual class may not extend an interface class, reported at the base. | Refuse, `Attempting to extend from interface class 'A'` |
| `class G implements D;` for a class `D` | A class or a virtual class implements interface classes only, reported at the name. | Refuse, `Attempting to implement from non-interface class 'D'` |
| `class D implements A; virtual function int a(); return 1; endfunction endclass` for `interface class A; pure virtual function int a(); endclass`, and the type of a method written `A::t1_t` | A class implements an interface class, whose types it reaches through the class (§8.26.3); its virtual method implements the prototype (§8.26). | Accept |
| `class Derived extends Base implements Iface;` for `class Base; typedef I Iface; endclass` and `interface class I;` | An `implements` name is read through the types the base inherits before the enclosing scopes, as the reference at the name is. | Accept |
| The same, with `typedef Plain Iface;` in `Base` and an outer `interface class Iface;` | The inherited typedef shadows the outer interface class, so the clause names the ordinary class `Plain`, reported at the name. | Refuse, `Attempting to implement from non-interface class 'Plain'` |
| `interface class C extends B;` for `interface class B extends A;`, `v.a()` and `v.b()` | A member is read through the base of a base. | Accept |
| `class Outer; interface class Inner; endclass endclass` | An interface class shall not be nested within another class, reported at the class. | Accept |
| `class Inner; int z; endclass` and `function new(); endfunction` in `A` | A nested class is reported at the class, and a constructor as a method that is not pure virtual. | Accept |
| `interface class C extends A, B;`, `c.a()` and `c.b()` | A member of every interface class it extends is read: `c.b()` is `B::b`. | Refuse, `Class method 'b' not found in class 'C'` |
| `interface class C extends A0, M;` for `interface class M extends B1, B2;`, `c.b2()` | A member reached through a later base at each level is inherited: `c.b2()` is `B2::b2`. | Refuse, `Class method 'b2' not found in class 'C'` |
| `interface class E extends D;` for a class `D`, and `interface class F implements A;` | An interface class may extend interface classes only, at the base, and may not implement one, at the clause. | Accept |
| `class D #(type T = A) implements T;` and `interface class E #(type T = A) extends T;` | A type parameter is neither implemented nor extended by an interface class, reported at the name (§8.26.4). | Accept |
| `pure virtual local function int l();` in `A` | A method of an interface class takes no qualifier beside `pure virtual`, reported at its name (Syntax 8-3). | Accept |
| `class B implements A; ... endclass` and `interface class C extends A; endclass` written before `interface class A;` in a package | An interface class shall be declared before it is implemented or extended, reported at the name in the clause (§8.26.4). | Accept |
| `typedef interface class D;`, then `class B implements D;` or `interface class E extends D;`, then `interface class D;` | A class shall not implement a forward typedef for an interface class, nor shall an interface class extend one, reported at the name in the clause (§8.26.4). | Accept |
| `typedef interface class D;` after `interface class D;`, then `class B implements D;` | The interface class is declared before the class that implements it, whatever follows its declaration (§8.26.4). | Accept |
| `typedef interface class Alias;` followed by `implements Alias` and `extends Alias`, with `typedef I Alias;` after both clauses | Even when interface class `I` is already defined, both uses of the incomplete alias are reported at `Alias` (§8.26.4). | Internal error at the completing typedef, `REFDTYPE 'I' not linked to type` |
| The same clauses with `typedef I Alias;` before both | Both clauses may use the completed alias (§8.26.4). | Accept |

`interface_classes_agree_with_verilator` holds Verilator 5.054 and the
resolver to the verdicts of the first sixteen rows, and
`interface_class_disagreements_with_verilator_follow_the_standard` holds
each to its own verdict on the next seven, and
`interface_classes_declared_after_their_use_follow_the_standard` on the last
five and on the forward declarations of a class. Verilator reports methods
inherited through later bases at one or more levels and encounters an internal
error for the incomplete alias. It refuses `pure` without `virtual`, a pure
virtual constructor, a net and a process as syntax errors, where the
resolver, whose parser reads them, reports the rule of §8.26. An export
declaration, the qualifiers `extern` and `protected` and the order `virtual
pure` have rule tests only.

## Pure virtual methods in concrete classes

The differential test `concrete_classes_with_pure_virtual_methods_follow_section_8_21`
runs these designs through the resolver and both pinned simulators. Icarus
Verilog 13.0 rejects the pure virtual prototype at parse time in every case.

| Design | Resolver (§8.20, §8.21) | Verilator 5.054 |
|---|---|---|
| Concrete class declares a pure virtual task | Reject at the task name | Reject |
| Concrete class inherits a pure virtual function through an abstract intermediate class | Reject at the concrete class name | Reject |
| Concrete class overrides the function, or inherits its implementation from an abstract intermediate class | Accept | Accept |
| Concrete class declares a property or task with the name of the pure virtual function | Reject, the function still needs an implementation | Accept |
| Concrete class declares a static function with that name | Reject, the override must be an instance method (§8.10) | Reject |
| Concrete class extends `Base#(int)` and inherits its pure virtual function | Reject | Accept |

## Implemented interface method probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), Icarus Verilog 13.0
reading no class. "Each pure virtual method from an interface class shall
have a virtual method implementation in order to be implemented by a
non-abstract class", which a base class may provide; "An inherited
non-virtual method does not provide an implementation"; "The keyword
virtual shall be used unless the virtual method is inherited"; a virtual
class defines or inherits a pure virtual method prototype or a virtual
method implementation of each; and a subclass implicitly implements the
interface classes its superclass implements (§8.26, §8.26.2, §8.26.7).
Before, the resolver read an `implements` clause as names alone. Verilator
reports at the class; the resolver reports at the interface class in the
clause, or at the name of a class that implements one through a base class.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `class C implements I; endclass` for `interface class I; pure virtual function bit f(); endclass`, and with `pure virtual task t(int a);` too | A class that is not virtual has no method `f`, or `t`: reported at `I`, once per method. | Refuse, `Class 'C' implements 'I' but is missing implementation for 'f' (IEEE 1800-2023 8.26)`, then `'t'` |
| `class C implements I; int f; endclass` | A property of the name is no method implementation: reported at `I`. | Accept |
| `class C implements I; function bit f(); return 1; endfunction endclass` | The keyword `virtual` is used unless the virtual method is inherited: reported at `I`. | Accept |
| `class C implements I; pure virtual function bit f(); endclass` | A class that is not virtual holds a pure prototype, which is no implementation: reported at `I`. | Refuse, `Illegal to have 'pure virtual' in non-virtual class (IEEE 1800-2023 8.21)` |
| `class ExtClass extends BaseClass implements IntfClass; endclass` for `function void f();` in `BaseClass` and `pure virtual function void f();` in `IntfClass` | An inherited method that is not virtual provides no implementation: reported at `IntfClass`. | Refuse, `Class 'ExtClass' implements 'IntfClass' but is missing implementation for 'f' (IEEE 1800-2023 8.26)` |
| The clause's example, `class ExtClass extends BaseClass implements IntfClass;` with `virtual function bit funcBase();` in `BaseClass` and `virtual function bit funcExt();` in `ExtClass` | An inherited virtual method implements the prototype. | Accept |
| `class C extends B implements I; function bit f(); return 0; endfunction endclass` for `virtual function bit f();` in `B` | A method stays virtual in the classes that override it (§8.20): the method written without the keyword implements the prototype. | Accept |
| `class C implements I; extern virtual function bit f(); endclass` and `function bit C::f();` outside | An `extern` prototype declares the implementation (§8.24). | Accept |
| `class C implements Alias; endclass` for `typedef I Alias;` | The interface class is the one the typedef names (§6.18): reported at `Alias`, naming `I`. | Refuse, `Class 'C' implements 'I' but is missing implementation for 'f'` |
| `class C implements I2; virtual function bit f(); return 1; endfunction endclass` for `interface class I2 extends I1;` declaring `g`, `I1` declaring `f` | A method an interface class inherits from one it extends is required too (§8.26.3): `g` is reported at `I2`. | Refuse, `Class 'C' implements 'I2' but is missing implementation for 'g' (IEEE 1800-2023 8.26)` |
| `class C implements I1, I2;` implementing `f` of `I1` only, `I2` declaring `g` | Each interface class of the clause requires its own methods: `g` is reported at `I2`. | Refuse, `Class 'C' implements 'I2' but is missing implementation for 'g' (IEEE 1800-2023 8.26)` |
| `class Fifo #(type T = logic) implements PutImp #(T); endclass` for `pure virtual function void put(PUT_T a);` | A parameterized interface class requires its methods in any specialization (§8.25): `put` is reported at `PutImp`. | Accept |
| `class ClassExt extends ClassBase implements IntfBase1, IntfBase2;` with one `virtual function bit funcBase();`, both interface classes and the base declaring `funcBase` | One method implements the method of that name of every interface class the class implements, and overrides the prototype of the base (§8.26.6.1). | Accept |
| `virtual class ClassA implements IntfClass;` implementing `funcA` and re-declaring `pure virtual function bit funcB();`, and `class ClassB extends ClassA;` implementing `funcB` | The example of §8.26.7: a virtual class may implement an interface class in part. | Accept |
| `virtual class V implements I; endclass`, with `int f;`, and with `function bit f(); return 1; endfunction endclass` | A virtual class neither implements `f` nor re-declares its prototype with the pure qualifier: reported at `I` (§8.26.7). | Accept |
| `virtual class V implements I; endclass` and `class C extends V; virtual function bit f(); return 1; endfunction endclass` | The virtual class is reported; the class derived from it implements the method and is not. | Accept |
| `virtual class B implements I; pure virtual function bit f(); endclass` and `class C extends B; endclass` | A subclass implicitly implements what its base implements: `C` is not virtual and holds the prototype, reported at the name `C`, naming `B`. | Refuse, `Class 'C' extends 'B' but is missing implementation for 'f' (IEEE 1800-2023 8.26)` |
| `class B implements I; endclass` and `class C extends B; endclass` | `B` is reported at `I`; `C` is not, a base class being reported for the method. | Refuse, `Class 'B' implements 'I' but is missing implementation for 'f' (IEEE 1800-2023 8.26)` |
| `class B implements I; endclass` and `class C extends B implements I; endclass` | A class that names the interface class again is reported at the name in its clause, whatever its base classes. | Refuse, `B` and `C`, each `implements 'I' but is missing implementation for 'f'` |
| `virtual class B implements I; pure virtual function bit f(); endclass` and `class C extends B implements I; endclass` | `C` names the interface class and holds the prototype: reported at `I` in its clause. | Refuse, `C` for the prototype it extends, for the clause and for the collision of the name (§8.26.6.2) |
| `virtual class V implements I1, I2; endclass` for two interface classes declaring `f` | Each interface class requires the method: two reports (§8.26.7). | Refuse, `Class 'V' implements 'I2' but missing inheritance conflict resolution for 'f' (IEEE 1800-2023 8.26.6.2)` |

`implemented_interface_methods_agree_with_verilator` holds Verilator 5.054
and the resolver to the same verdicts on nineteen of these programs, and
`implemented_interface_methods_follow_the_standard_where_verilator_differs`
holds the resolver to the standard on the seven Verilator reads: an
implementation that is not virtual, one whose return type is a type of the
interface class, a property of the name, a parameterized interface class,
and a virtual class that neither implements a method nor re-declares its
prototype, alone, with a method that is not virtual and completed by the
class derived from it. Verilator reports a `pure virtual` method of a class
that is not virtual under §8.21, where the resolver reports the class under
§8.26.

## Inherited interface class name probes against the pinned simulator

Run with Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module
top`). Icarus Verilog 13.0 reads no class. Verilator lints every one of these
programs, so the clause decides.

| Program | IEEE 1800-2017 and the resolver | Verilator 5.054 |
|---|---|---|
| `interface class PutGet #(type TYPE = logic) extends PutImp #(TYPE), GetImp #(TYPE); endclass`, both bases with a parameter `T` | `T` is inherited from two interface classes and not overridden: reported at `PutGet` (§8.26.6.2). | Accept |
| The same with `typedef TYPE T;` in `PutGet` | The declaration overrides the collision. | Accept |
| `E3 extends E1, E2`, both extending `B #(bit)` | A diamond: one copy of the names of `B` (§8.26.6.3). | Accept |
| `E3 extends E1, E2`, extending `B #(bit)` and `B #(logic)` | Two specializations: `T` collides (§8.26.6.3). | Accept |
| `C extends A, B` with `typedef int t;` in `A` and a method `t` in `B` | The type and the method name collide: reported at `C`. | Accept |

`inherited_interface_class_names_that_collide_follow_the_standard_where_verilator_differs`
holds each to its verdict.

## Inherited interface class specialization probes against the pinned simulator

Run with Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module
top`). Icarus Verilog 13.0 reads no class. Verilator lints every one of these
programs, so the clause decides. Each has `interface class Base #(type T =
int); typedef int t; endclass` and `E3 extends E1, E2`, where `E1` and `E2`
extend `Base` as the first two columns write.

| `E1` extends | `E2` extends | IEEE 1800-2017 and the resolver | Verilator 5.054 |
|---|---|---|---|
| `Base#(TI)`, `typedef int TI;` | `Base#(TB)`, `typedef bit TB;` | Two specializations: `T` collides, reported at `E3` (§8.26.6.3, §6.18). | Accept |
| `Base#(TI)`, `typedef int TI;` | `Base#(bit)` | A typedef is another name of its type: two specializations. | Accept |
| `Base#(pk::TI)`, `pk` declaring `typedef int TI; typedef bit TB;` | `Base#(pk::TB)` | The same through a package. | Accept |
| `Base#(CA)`, `class C; endclass class D; endclass typedef C CA; typedef D CB;` | `Base#(CB)` | Two classes are two types. | Accept |
| `Base#(C #(bit))`, `class C #(type X = int); endclass` | `Base#(C #(logic))` | Two specializations of the class given: two specializations of `Base` (§8.25.1). | Accept |
| `Base#(logic [1:0])` | `Base#(logic [3:0])`, `Base#(logic)` | A type with dimensions is not the vector and not one of another size. | Accept |
| `Base#(L2)`, `typedef logic [1:0] L2; typedef logic [3:0] L4;` | `Base#(L4)` | Two packed arrays of another size. | Accept |
| `Base#(IA2)`, `typedef int IA2 [2]; typedef int IA3 [3];` | `Base#(IA3)` | Two unpacked arrays of another size. | Accept |
| `Base#(s1)`, two `typedef struct {int a;}` | `Base#(s2)` | Two declarations of a struct are two types (§7.2). | Accept |
| `Base#(TI)`, `typedef int TI;` | `Base#(int)` | One type through a typedef: one specialization. | Accept |
| `Base#(C)`, `package pk; class C; endclass typedef C CA; endpackage` and `import pk::C;` | `Base#(pk::CA)` | One class by two names: one specialization. | Accept |
| `Base#(logic [1:0])` | `Base#(reg [1:0])` | `reg` is `logic` (§6.11.2): one specialization. | Accept |

`B #(type U = int) extends Base#(U), Base#(bit)` is reported at `B` once
where a class extends `B#(logic)`, since that specialization inherits `T` from
two specializations of `Base`, and not where a class extends `B#(bit)`, which
inherits it once. `inherited_interface_names_through_a_typedef_a_class_and_a_dimensioned_type_follow_the_standard_where_verilator_differs`
holds each to its verdict.

The same specialization is read wherever the design names it (§8.26.6.2,
§8.26.6.3, §6.20.3), and each is reported at `B` once:

| Program, with `Base` and `B` as above | IEEE 1800-2017 and the resolver | Verilator 5.054 |
|---|---|---|
| `module top; B#(logic) b; endmodule` | A handle names the specialization: `T` and `t` collide. | Accept |
| `module top; B b; endmodule` | The default specialization is `U = int`, beside `U = bit`: they collide. | Accept |
| `module top; B#(bit) b; endmodule` | The specialization inherits `T` once. | Accept |
| `typedef B#(logic) BL;` | A typedef names it: they collide. | Accept |
| `class D implements B#(logic); endclass` | An `implements` clause names it: they collide, at `B`. | Accept |
| `class D implements B#(bit); endclass` | The specialization inherits `T` once. | Accept |
| `class D implements B#(bit), B#(logic); endclass`, in either order | Both entries select specializations. `B#(logic)` reports both collisions once. | Accept both |
| `class D implements W#(B#(logic)); endclass` with `interface class W #(type X=int)` | The type actual selects `B#(logic)`. | Accept |
| `class D implements W#(logic); endclass` with `typedef B#(X) Alias;` in `W` | The typedef selects `B#(logic)` in the implemented specialization. | Accept |
| `class D #(type V = int) implements B#(V); endclass` with `D#(logic) d;` | The clause names one specialization per its own; the one the design uses has the collision. | Accept |
| `typedef type(B#(logic)) Alias; Alias h;` | The operand of the type reference selects the specialization and both names collide. | Accept |
| `class D implements W#(type(B#(logic))); endclass` | The operand inside the type actual selects the same specialization. | Accept |
| `E extends L, R` inside `m #(int P=0)`, with `L extends Base#(P)`, `R extends Base#(0)`, and `m #(1) u();` | The value argument reaches both paths. `E` inherits `V` and `t` from two specializations. | Accept |
| `module m #(type P = int);` with `E1 extends Base#(P)`, `E2 extends Base#(bit)` and `E3 extends E1, E2`; `m #(.P(logic)) u();` | Each instantiation of `m` reads its classes with what it gives `P`; in this one `E3` inherits `T` from two specializations. | Accept |

`a_collision_in_a_used_specialization_of_an_interface_class_follows_the_standard_where_verilator_differs`
holds each to its verdict.

## Forward typedef probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`) and Icarus Verilog 13.0
(`-g2012 -s top`). A forward declaration is legal in the same scope before
or after the definition of its type, and several are legal for one name; the
definition completes it where it is written, and gives the type its
dimensions; a forward declaration nothing completes is an error, and so is a
definition that does not conform to the basic data type the forward
declaration names (§6.18, §8.27).

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 | Icarus 13.0 |
|---|---|---|---|
| `typedef E; typedef enum E; typedef enum { ONE, TWO } E;` | Several forward declarations and the definition of one enum, each legal (§6.18). | Accept | Accept |
| `typedef F; typedef E_t F[2];` after `typedef enum { A, B } E_t;` | A forward declaration is completed by a typedef of an array (§6.18). | Accept | Accept |
| `typedef S;` with no definition of `S` | The actual data type definition shall be resolved within the same local scope; the forward declaration is reported (§6.18). | Accept | Accept |
| `typedef S;` with `S s;` and no definition of `S` | The same, reported at the forward declaration; the references refuse the use. | Refuse, `Can't find typedef/interface: 'S'` | Refuse, `Undefined type \`S\`` |
| `typedef struct S; class S; ... endclass` | A definition of another basic data type than the forward declaration names is reported at the later of the two (§6.18). | Accept | Refuse, `It was forward declared as \`struct\`` |
| `typedef class S; typedef struct packed { int a; } S;` | The same. | Accept | Refuse, `It was forward declared as \`class\`` |
| `module top; typedef class C; ... endmodule` with `class C;` at the compilation unit | The definition is resolved in the scope of the forward declaration, not in one that encloses it (§6.18, §8.27). | Accept | Refuse, `Undefined type \`C\`` |
| `typedef S; typedef struct { int a; } S[2];` and `s[0].a` for `S s;` | The definition gives the type its dimensions: an element of the array is the struct (§6.18). | Accept | `sorry: Unpacked structs not supported` |
| `typedef S; typedef struct packed { int a; } [1:0] S;` and `s[0].a` | The same, for a packed dimension. | Accept | Accept |
| `typedef S; typedef int \S ;` and `typedef class \C ; class C; ... endclass` | An escaped identifier is the identifier it escapes, in the forward declaration and in the definition (§5.6.1). | Accept | Accept |
| `typedef int S; typedef \\S ; typedef int \\S ;`, with variables of both types | The second backslash belongs to the identifier. The forward declaration and definition refer to the same escaped name (§5.6.1). | Accept | Accept |
| `typedef struct S; typedef int S;`, the same two in the other order, and `typedef class S; typedef int S;` | A built-in type is none of the basic data types, so the definition does not conform, reported at the later of the two (§6.18). | Accept | Refuse, `It was forward declared as \`struct\`` and `\`class\`` |
| `typedef enum E; typedef T E;` for `typedef int T;`, and with 40 successive aliases of `int` | Each alias denotes its terminal type. The resolver reports the mismatch at the definition of `E` (§6.18). | Accept | Refuse, `It was forward declared as \`enum\`` |
| `typedef struct S; typedef T S;` for `typedef struct packed { int a; } T;`, and `typedef class S; typedef C S;` for a class `C` | The same: the named type is the basic data type the forward declaration names, so the definition conforms. | Accept | Accept |
| `typedef struct S; typedef T S;` for `typedef enum { A, B } T;`, and for a class `T` | The same: the named type is another basic data type, reported at the definition. | Accept | Refuse, `It was forward declared as \`struct\`` |
| `typedef enum S; typedef enum { A, B } S[2];` and `typedef struct S; typedef struct packed { int a; } [1:0] S;` | A definition with a dimension defines an array, which is not the basic data type of its element (§6.18). | Accept | Refuse, `It was forward declared as \`enum\`` and `\`struct\`` |
| `typedef class C; C::T x;` in a module, with `class C;` declared after it | Only a typedef declaration may select a type through an incomplete forward type (§6.18). | Accept | Refuse, `syntax error` (no class is read) |
| `typedef class A; module top; A::T x; endmodule typedef C A;` for a class `C` declared before | The typedef the path selects through is incomplete before its own definition, whatever it stands for (§6.18). | Accept | Refuse, `syntax error` |
| `typedef class C; typedef C::T c_t; c_t y;` with the same class | A typedef declaration may (§6.18). | Accept | Refuse, `syntax error` |
| `typedef S; typedef struct S; typedef enum { A } S;`, and the last two in the other order | The later of the two declarations that disagree is reported, naming the earlier where it is written: the second line. | Accept | Refuse, `It was forward declared as \`struct\``, naming line 1 |

`forward_typedefs_match_the_references` runs each through name resolution,
Verilator and Icarus Verilog and holds each to its verdict; the programs
with a class declared after its forward declaration have Verilator alone,
in `interface_classes_declared_after_their_use_follow_the_standard`. Icarus
Verilog 13.0 reads no unpacked struct, so its refusal of the array of
structs says nothing of the forward declaration, and it names the first
declaration of the name in each refusal, where the resolver names the
declaration that says the other basic data type. A definition in a later
file of the compilation unit and the index type of an associative array
type have rule tests only. Before this was read, the resolver reported
every definition after a forward declaration as a second declaration of
the name, which no reference does.

## Abstract class probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), Icarus Verilog 13.0
reading no class. An object of an abstract class shall not be constructed
directly (§8.21), and an object of an interface class neither (§8.26.5). A
`new` and a `new(...)` without a class name construct an object of the
class their context names (§8.7), and a typed constructor call `C::new` an
object of the class its scope names (§8.8). Before, the resolver read
neither, so an abstract class was constructed without a report.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `virtual class V; endclass` with `V v = new;` and `V v; initial v = new ();` | A `new` without a class name that constructs an object of a `virtual` class is reported at the `new`. | Refuse, `Illegal to call 'new' using an abstract virtual class 'V' (IEEE 1800-2023 8.21)` |
| `interface class I; endclass` with `I i = new;` and `initial i = new();` | An object of an interface class shall not be constructed, reported at the `new`. | Refuse, `Illegal to call 'new' using an abstract virtual class 'I' (IEEE 1800-2023 8.21)` |
| `typedef V T;` with `T t = new;`, a member of a handle, `h.i = new`, an element of an array, `v[1] = new`, `pk::I i = new;` and `V#(2) v = new;` for `virtual class V #(int P = 1);` | The class is the one the declared type names, through a typedef, a handle's member, an array, a package and a parameter assignment. | Refuse, the same diagnostic |
| `virtual class B extends A;` with `B b = new;`, and `Outer::Inner i = new;` for a virtual class nested in `Outer` | A virtual class extending a virtual class and a virtual class nested in a class are abstract. | Refuse, the same diagnostic, naming `B` and `Inner` |
| `virtual class V; local function new(); endfunction endclass` with `V v = new;` | The construction is reported; the access to the constructor is not read beside. | Refuse, `'new' is hidden as 'local' within this context (IEEE 1800-2023 8.18)` and the construction |
| `initial v = V::new;`, `initial i = I::new();`, `t = T::new()` for `typedef pk::I T;`, `v = pk::V::new();` and `v = V#(2)::new();` | A typed constructor call constructs an object of the class its scope names, reported at the `new` (§8.8). | Refuse, the same diagnostic |
| `class Box #(type T = C); T item = new;` with `Box#(V) b = new;`, and `class Box #(type T = I);` with `Box b = new;` | In a generic class the class each specialization used gives a type parameter is read (§8.25). | Refuse, the same diagnostic |
| `function V make(); V v = new; return v; endfunction` in `V`, and `v = new;` and `v = V::new();` in a class that extends `V` | An abstract class is not constructed in the abstract class or in a class derived from it either (§8.21). | Accept |
| `class D extends V; function new(); super.new(); endfunction endclass` with `D d = new;`, `v = d` and `d = D::new()`, and the same classes with implicit constructors | The constructor of an abstract class is called through the constructor of a derived class that is not virtual, and an object of the derived class is constructed (§8.21). | Accept |
| `V v[]; V a; V b = new a;` with `v = new[3]; a = new b; i = new[2];` | An array allocation and a shallow copy construct no object (§8.12). | Accept |
| `C c = C::new;` and `c = C::new();` for a class that is not abstract | A typed constructor call of a class that is not abstract is read (§8.8). | Accept |

`objects_of_abstract_classes_are_not_constructed_as_verilator_refuses_them`
holds Verilator 5.054 and the resolver to the verdicts of all but the
fourth row from the end, and
`an_abstract_class_constructed_in_its_class_follows_the_standard` holds
each to its own verdict on that row, where Verilator accepts what §8.21
refuses. `$unit::V::new` has a rule test only: Verilator 5.054 refuses it
at syntax, `unexpected new`.

## Suffix after a class `new` probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal`) and Icarus Verilog 13.0 (`-g2012`).
Before, the parser read the suffix, and the resolver reported a member of a
class that declares a constructor as a member of a one-bit value and read
nothing of one of a class that declares none.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 and Icarus Verilog 13.0 |
|---|---|---|
| `i = C::new().a;`, `i = C::new().f();`, `C::new().f();` and `C::new().a = 1;` | No member or method follows a `class_new` (A.2.4, A.8.2, A.8.4). | Refuse, syntax error |
| `i = C::new()[0];` | No select follows it either. | Refuse, syntax error |
| `super.new().a = 1;` and `return T::new().a;` | The same through `super` and a type parameter. | Refuse, syntax error |
| `c = C::new; c = C::new();` | A typed constructor call as the whole right-hand side is read. | Verilator accepts; Icarus Verilog aborts in code generation on the class handle |

`a_suffix_after_a_class_new_is_refused_at_syntax_by_the_references` holds
the parser and the references to these verdicts.

## Type parameter scope probes against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), Icarus Verilog 13.0
reading no class. A path whose first name is a type parameter, `T::new` and
`T::P`, is read from the class each specialization of the generic class, or
each instantiation of a module, gives the parameter (§8.25, §6.20.3), as the
path is read from a class named by its name. Before, the resolver reported
the parameter as no scope for `::`.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `class Box #(type T = C); T item; function void make(); item = T::new(); endfunction endclass` with `Box#(C) b = new;`, `item = T::new;` and `Box b = new;` | A typed constructor call through a type parameter constructs an object of the class each specialization used gives it (§8.8, §8.25). | Accept |
| `item = T::new(.y(2));` for `function new(int y);` | The named arguments of the call are checked against the constructor each specialization selects (§13.5.2.1). | Accept |
| `Box#(V) b = new;` for `virtual class V;`, `Box#(I) b = new;` for `interface class I;`, and both beside `Box#(C)` | An abstract class is reported at the `new` where a specialization gives one, once for each (§8.21, §8.26.5). | Refuse, `Illegal to call 'new' using an abstract virtual class 'V'`, `: 'I'` |
| `class C; local function new(); endfunction endclass` and `protected function new();` with `item = T::new();` in `Box` | The constructor is called under §8.18: reported at the `new` as written outside the class that declares it. | Refuse, `'new' is hidden as 'local' within this context`, `: 'protected'` |
| `item = T::new(.zzz(2));` for `function new(int y);` | A named argument the constructor does not declare is reported at the argument. | Refuse, `No such argument 'zzz' in call to function 'new'` |
| `class Box #(type T = int);` with `item = T::new();` | A type that is no class is reported at the parameter: `` `T` is `int`, which is not a scope ``. | Refuse, `dotted expressions in parameters` |
| `typedef C A[2];` and `Box#(A)` with `x = T::new();` | The array type cannot qualify a constructor (§8.8). The diagnostic points to `T`. | Refuse, `dotted expressions in parameters` |
| `a = T::P;`, `a = T::S;`, `a = T::f();` and `a = T::N::q;` in `Box` for `class C; parameter P = 3; static int S = 1; class N; static int q = 2; endclass static function int f(); return 4; endfunction endclass` | A class parameter, a static property, a static method and a nested class are reached after the type parameter, a member inherited from a base included (§8.25.1). | Accept |
| `T::obj.b` with `T = C#(B)`, where `C #(type U = A)` declares `static U obj` and `B` declares `b` | The actual type argument `B` determines the type of `obj` and the member it supplies (§8.25.1). | Accept |
| `typedef C D;` with `Box#(D) b = new;`, and `class C #(int P = 1);` with `Box#(C#(2)) b = new;` and `Box b = new;` | The class is read through a typedef, and what the parameter is given is a specialization, whose name needs none written (§8.25.1). | Accept |
| `a = T::g();` for `function int g();` in `C` | A method that is not static is reported at the member (§8.10). | Refuse, `Cannot call non-static member function 'g' without object` |
| `a = T::zzz;` in `C`, and `a = T::P;` beside `Box#(D) b = new;` for `class D; endclass` | A member the class lacks is reported naming the class, in the specialization that gives it. | Refuse, `Can't find definition of scope/variable/func: 'zzz'`, `: 'P'` |
| `local static int l = 1;` in `C` with `a = T::l;` | A member declared `local` is read in its class alone (§8.18). | Refuse, `'l' is hidden as 'local' within this context` |
| `a = T::f(.zzz(1));` | A named argument the static method does not declare is reported at the argument. | Refuse, `No such argument 'zzz' in call to function 'f'` |
| `module m #(type T = C); T item; initial item = T::new(); endmodule` with `m#(C) a(); m#(V) b();`, and `int a; initial a = T::P;` with `m#(C) u();` | The body of a module with a type parameter reads the path in each instantiation, with the class that instantiation gives (§6.20.3). | Refuse, the abstract class; Accept |
| `item = T::zzz();` in `Box`, which no module uses | A class no specialization of which is used is not read. | Accept |
| `int x;` in `C` with `a = T::x;`, and `class N; int q = 2; endclass` with `a = T::N::q;` | A property that is not static is read through an object, not after `::` outside the class (§8.10). | Accept |
| `typedef enum { RED, BLUE } E;` with `Box#(E) b = new;` and `a = T::RED;` | The names of an enum are read through the type after `::` (§6.19). | Refuse, `dotted expressions in parameters` |

`names_after_a_type_parameter_agree_with_verilator` holds Verilator 5.054
and the resolver to the verdicts of all but the last two rows, and
`names_after_a_type_parameter_follow_the_standard_where_verilator_differs`
holds each to its own verdict on those. Verilator 5.054 reads a property that
is not static after a type parameter, as it does after the name of a class,
and refuses the name of an enum reached through one. A member after a
typed call, `T::new().x`, is a syntax error, among the suffix probes above;
a type parameter reached after another scope qualifier, and one declared in
the compilation unit, are among the probes that follow.

## Type parameter scope probes after a type parameter of the compilation unit against the pinned simulators

A type parameter may be declared at the compilation unit (A.1.1, A.1.2),
`parameter type T = C;`. The unit is instantiated nowhere, so nothing gives
the parameter another type (§6.20.1): a path whose first name is the
parameter is read from the class its default names, as one whose first name
is a type parameter of a package is, and as the path is read after the name
of a class. Before, the resolver reported the parameter as no scope for
`::`. Each probe has the one top `top` and was run with Icarus Verilog 13.0
(`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`). Icarus Verilog 13.0 reads a typed constructor call
through the parameter, and reports a syntax error for each of the other
names after `::` the probes write:

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `class C; endclass` with `parameter type T = C;`, `T item;`, `item = T::new();` and `item = T::new;`; `item = T::new(.y(2));` for `function new(int y);` | A typed constructor call through the parameter constructs an object of the class its default names (§8.8, §6.20.1), and its named arguments name the constructor's formals (§13.5.2.1). | Accept | Accept |
| `parameter type T = V;` for `virtual class V;` | An abstract class is reported at the `new` (§8.21). | Reject, ``Can not create object of virtual class `V`.`` | Reject, `Illegal to call 'new' using an abstract virtual class 'V'` |
| `item = T::new(.zzz(2));` for `function new(int y);` | A named argument the constructor does not declare is reported at the argument. | Reject, ``No argument called `zzz`.`` | Reject, `No such argument 'zzz' in call to function 'new'` |
| `parameter type T = int;` with `item = T::new();` | A type that is no scope is reported at the parameter, naming the type. | Reject, `Class/null r-value not allowed in this context.` | Reject, `dotted expressions in parameters` |

Verilator 5.054 is the one reference for every other name after `::`:

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `a = T::P;`, `a = T::S;`, `a = T::f();` and `a = T::N::q;` in `top` for `class C; parameter P = 3; static int S = 1; class N; static int q = 2; endclass static function int f(); return 4; endfunction endclass`; `a = T::s;` for a static member `s` of a base of `C` | A class parameter, a static property, a static method, a nested class and a member inherited from a base are reached after the parameter (§8.25.1). | Accept |
| `a = $unit::T::P;`; `localparam type T = C;` with `a = T::P;`; `typedef C D;` with `parameter type T = D;` and `a = T::S;` | The unit named before the parameter, a local parameter of the unit and a typedef of the class change nothing. | Accept |
| `parameter type T = I;` for `interface class I;` with `item = T::new;` | An object of an interface class is not constructed (§8.26.5). | Reject, `Illegal to call 'new' using an abstract virtual class 'I'` |
| `local function new();` and `protected function new();` in `C` with `item = T::new();` | The constructor is called under §8.18: reported at the `new` as written outside the class that declares it. | Reject, `'new' is hidden as 'local' within this context`, `: 'protected'` |
| `a = T::zzz;` | A member the class lacks is reported naming the class. | Reject, `Can't find definition of scope/variable/func: 'zzz'` |
| `local static int l = 1;` in `C` with `a = T::l;` | A member declared `local` is read in its class alone (§8.18). | Reject, `'l' is hidden as 'local' within this context` |
| `a = T::f(.zzz(1));` | A named argument the static method does not declare is reported at the argument. | Reject, `No such argument 'zzz' in call to function 'f'` |
| `a = T::g();` for `function int g();` in `C` | A method that is not static is reported at the member (§8.10). | Reject, `Cannot call non-static member function 'g' without object` |
| `a = T::make().good;` and `a = T::make().missing;` for `static function R make();` in `C` | A member after the call is read in the type its header declares, and one that type lacks is reported (§13.4.1). | Accept; reject, `Member 'missing' not found in class 'R'` |
| `typedef C A[2];` with `parameter type T = A;` and `x = T::new();` | An array type is no scope (§8.8). | Reject, `dotted expressions in parameters` |
| `return T::P;` in a function of the unit; `a = T::P;` in an interface, in a program, in a class and in a module `#(type U = int)` instantiated twice | The path is read in each scope it is written in, in each instantiation of a module with a type parameter, and once where the scope has no instantiation of its own. | Accept |
| `T v;` and `a = v.x;` | A value of the type the parameter names has the members of that class. | Accept |

`names_after_a_type_parameter_of_the_unit_match_the_references`
holds both references and the resolver to the verdicts of the first table,
`names_after_a_type_parameter_of_the_unit_agree_with_verilator`
holds Verilator 5.054 and the resolver to the verdicts of the second, and
`names_after_a_type_parameter_of_the_unit_follow_the_standard_where_verilator_differs`
holds each to its own verdict on three more: Verilator 5.054 reads a
property that is not static after the parameter, `T::x` and `T::N::q`, as
it does after the name of a class, and refuses the name of an enum,
`dotted expressions in parameters`. A typedef of a type parameter before
`::`, `typedef T TD;` and `TD::P`, is read the same way as the parameter,
and the probes after a class name are followed by those through a typedef.
A type parameter that declares no
default is refused at its declaration by both references and reported at
its use by the resolver,
`tests/name_resolution.rs::a_type_parameter_that_names_no_type_qualifies_no_path`;
it has no probe either.

## Type parameter scope probes after a class name against the pinned simulators

Each probe has the one top `top` and was run with Verilator 5.054
(`--lint-only --timing -Wno-fatal --top-module top`), Icarus Verilog 13.0
reading no class. A type parameter reached after another scope qualifier
is the type the specialization gives it, as a type parameter named first
is (§8.25, §8.25.1): `Box#(V)::T::new` is `V::new`, through a package, a
typedef, a class derived from the one that declares the parameter and the
class that declares a nested class, and `Box::T::new` written in `Box` is
read in each specialization of `Box` the design uses. Before, the resolver
reported the parameter as no scope for `::`.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `item = Box#(C)::T::new();` in `Box` with `Box#(V) b = new;`; `V v; v = Box#(V)::T::new();` with `Box#(C) b = new;`; `C c; c = Box#()::T::new();` with `Box#(V) b = new;` | The specialization written decides, whichever specialization the design uses, and `Box#()` is the default one (§8.25.1): a typed constructor call constructs an object of the class it gives, which shall not be abstract (§8.8, §8.21). | Accept; Refuse, `Illegal to call 'new' using an abstract virtual class 'V'`; Accept |
| `Box#(T)::T::new()` and static properties through `Box#(T)::T` inside `Box` | Each use of `Box` supplies the forwarded argument (§8.25.1). A virtual class forbids construction. For `Box#(D)`, a property of `D` resolves and one found only in the default class is reported. | Refuse construction of `V`; accept `d`; refuse `S` |
| `Box#(U)::V v = new;` in `Reader#(D)`, where `V` defaults to `T` and `U` supplies `T` | The default sees the forwarded argument (§8.25.1). The resolver reads the members of `v` in `D`. | Accept `v.d`; refuse `v.c` |
| `Box#(T)::V v = new;` inside `Box#(D,C)`, and `Box#(D)::V v = new;` inside `Box#(C)`, where `V` defaults to `T` | Each written qualifier gives `V` its default from the selected `T` (§8.25.1). The resolver reads the members of `v` in `D`. | Accept `v.d`; refuse `v.c` |
| `Box#()::T v = new;` and `Box#()::V v = new;` inside `Box#(D)`, with defaults `T=C, V=T` | The empty assignment selects the default specialization (§8.25.1), so both declarations name `C`. | Accept `v.c`; refuse `v.d` |
| `Derived#(U)::T v = new;` and `Derived#(U)::V v = new;` inside `Reader#(D)`, for `Derived #(type W=C) extends Box#(W)` | The inherited arguments and defaults are read in the specialization selected through `U` (§8.25.1, §8.26), so both declarations name `D`. | Accept `v.d`; refuse `v.c` |
| `item = Box::T::new();` in `Box` with `Box#(C) b = new;` | The receiver class named in the class denotes the current specialization, so the names after the parameter are read in each specialization used (§8.25.1). | Accept |
| `item = Box::T::new();` with `Box#(V) b = new;`, and with `Box#(V) a = new; Box#(I) b = new;` for `interface class I;` | An abstract class a specialization gives is reported at the `new`, once for each (§8.21, §8.26.5). | Refuse, the virtual class `V`; Refuse, `V` and `I` |
| `class C; local function new(); endfunction endclass` with `item = Box#(C)::T::new();` in `Box` | The constructor is called under §8.18: reported at the `new` as written outside the class that declares it. | Refuse, `'new' is hidden as 'local' within this context` |
| `item = Box#(C)::T::new(.zzz(2));` for `function new(int y);` | A named argument the constructor does not declare is reported at the argument. | Refuse, `No such argument 'zzz' in call to function 'new'` |
| `class Box #(type T = int);` with `item = Box#(int)::T::new();`, and `typedef C A[2];` with `x = Box#(A)::T::new();` | A type that is no scope is reported at the parameter, naming the type (§8.8). | Refuse, `dotted expressions in parameters` |
| `a = Box#(C)::T::P;` with `Box#(D) b = new;`, and `a = Box::T::S;` with `Box#(C) b = new;` | A class parameter and a static property are reached in the class the specialization gives. | Accept |
| `a = Box#(C)::T::zzz;`, and `a = Box::T::S;` beside `Box#(D) b = new;` for `class D; endclass` | A member the class lacks is reported naming the class, in the specialization that gives it. | Refuse, `Can't find definition of scope/variable/func: 'zzz'`, `: 'S'` |
| `a = Box#(C)::T::g();` for `function int g();` in `C` | A method that is not static is reported at the member (§8.10). | Refuse, `Cannot call non-static member function 'g' without object` |
| `local static int l = 1;` in `C` with `a = Box::T::l;` | A member declared `local` is read in its class alone (§8.18). | Refuse, `'l' is hidden as 'local' within this context` |
| `a = Box::T::f(.zzz(1));` | A named argument the static method does not declare is reported at the argument. | Refuse, `No such argument 'zzz' in call to function 'f'` |
| `package p; parameter type T = V; endpackage` with `v = p::T::new();`; `typedef Box#(V) B;` with `v = B::T::new();`; `Outer::Inner#(V)::T::new()` | A package gives its parameter its default (§6.20.1), a typedef names a specialization and the class that declares a nested class is a qualifier (§8.25.1): each names `V`, which is abstract. | Refuse, the virtual class `V`, each |
| `class N; ... a = Box::T::S;` in `Box` with `Box#(D)::N n = new; n.f();`, and with `Box#(C)::N n = new;` | A class nested in the receiver class reads the parameter in each specialization of the class that declares it. | Refuse, `: 'S'`; Accept |
| `item = Box::T::zzz();` in `Box`, which no module uses | A class no specialization of which is used is not read. | Accept |

`names_after_a_type_parameter_and_a_class_name_agree_with_verilator` holds
Verilator 5.054 and the resolver to their shared verdicts.
`qualified_type_parameter_declarations_use_the_written_specialization`
compares the twelve member reads through written default specializations
and forwarded inherited parameters in the fourth through sixth rows.
`names_after_a_type_parameter_and_a_class_name_follow_the_standard_where_verilator_differs`
holds each to its own verdict on three more: Verilator 5.054 reads a
property that is not static after the specialization, passes the unadorned
name outside the class with a `NONSTD` warning, where outside the class
that name is not a prefix of `::` (§8.25.1), and refuses a parameter a
derived class inherits, `D::T::new` for `class D extends Box#(V);`, with
`Package/class for ':: reference' not found: 'T'`, where the resolver reads
it as it reads a static property the derived class inherits.

## Type parameter scope probes through a typedef of the parameter against the pinned simulators

A typedef is another name of its type (§6.18), so a path written after a
typedef of a type parameter, `TD::P` and `TD::new` for `typedef T TD;`, is
read as it is after the parameter itself, as the probes above read it: in
each specialization of the generic class and each instantiation of the
element, from the default of a parameter of a package or of the unit
(§6.20.1), and after a class name or a specialization (§8.25.1). Before,
the resolver reported the typedef as no scope for `::`, for a parameter of
an element, of a package and of the unit alike. Each probe has the one top
`top` and was run with Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`), Icarus Verilog 13.0 reading no class; the typed
constructor calls after a typedef of a type parameter of the compilation
unit were run with Icarus Verilog 13.0 (`-g2012 -s top`) too.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `item = TD::new();` and `item = TD::new;` in `Box #(type T = C)` with `typedef T TD;`, with `Box#(C) b = new;` and with `Box b = new;` | A typed constructor call through the typedef constructs an object of the class each specialization gives the parameter (§8.8, §8.25). | Accept |
| `Box#(V) b = new;` for `virtual class V;` | An abstract class is reported at the `new` (§8.21). | Refuse, `Illegal to call 'new' using an abstract virtual class` |
| `local function new();` in `C` with `item = TD::new();`; `item = TD::new(.zzz(2));` for `function new(int y);` | The constructor is called under §8.18, and a named argument the constructor does not declare is reported at the argument (§13.5.2.1). | Refuse, `'new' is hidden as 'local' within this context`; `No such argument 'zzz' in call to function 'new'` |
| `class Box #(type T = int);` with `item = TD::new();` | A type that is no scope is reported at the typedef, naming the parameter and the type given. | Refuse, `dotted expressions in parameters` |
| `a = TD::P;`, `a = TD::S;`, `a = TD::f(1);`, `a = TD::N::q;` and `a = TD::s;` for a static member `s` of a base of `C`; `a = TD2::P;` for `typedef TD TD2;`; `Box#(D) b = new;` for `typedef C D;`; `Box#(C#(2)) b = new;` for `class C #(int P = 1);` with `a = TD::P; a = TD::s;` | A class parameter, a static property, a static method, a nested class and a member inherited from a base are reached after the typedef, through a typedef of the typedef, a typedef of the class given and a specialization (§8.25.1). | Accept |
| `a = TD::g();` for `function int g();` in `C` | A method that is not static is reported at the member (§8.10). | Refuse, `Cannot call non-static member function 'g' without object` |
| `a = TD::zzz;`; `a = TD::P;` beside `Box#(D) b = new;` for `class D; endclass` | A member the class lacks is reported naming the class, in the specialization that gives it. | Refuse, `Can't find definition of scope/variable/func: 'zzz'`, `: 'P'` |
| `local static int l = 1;` in `C` with `a = TD::l;`; `a = TD::f(.zzz(1));` | A member declared `local` is read in its class alone (§8.18), and a named argument the static method does not declare is reported at the argument. | Refuse, `'l' is hidden as 'local' within this context`; `No such argument 'zzz' in call to function 'f'` |
| `typedef T TA[2];` with `a = TA::P;` | A typedef with a dimension of its own names an array, which is no scope. | Refuse, `Package/class for ':: reference' not found: 'TA'` |
| `a = Box#(C)::TD::P;` beside `Box#(D) b = new;`; `a = Box::TD::P;` written in `Box` with `Box#(C) b = new;`; `a = TD::P;` in `class E #(type U = C) extends Box#(U);` with `E#(C) e = new;`; `class Inner; int a = TD::P; endclass` in `Outer #(type T = C)` with `Outer#(C) o = new;` | The typedef is reached after a specialization, after the receiver class named in the class, in a class derived from the one that declares the parameter and in a class nested in the generic one, in the specialization each gives (§8.25.1, §8.26). | Accept |
| `a = Box#(D)::TD::P;` beside `Box#(C) b = new;`; `a = TD::P;` in `E` with `E#(D) e = new;` | A member the class of the specialization written lacks is reported naming that class. | Refuse, `Can't find definition of scope/variable/func: 'P'` |
| `a = TD::zzz;` in a method of `Box` no module uses | A class no specialization of which is used is not read. | Accept |
| `initial a = TD::P;` in `module m #(type T = C);` with `m#(C) u();`, and with `m#(int) u();` | The path is read in each instantiation of the element (§6.20.3). | Accept; refuse, `dotted expressions in parameters` |
| `static int Q = TD::P;` in `package pk; parameter type T = C;` with `a = pk::TD::P;`; `a = TD::P;`, `a = $unit::TD::P;` and `return TD::P;` in a function of the unit for `parameter type T = C;`; `a = TD::zzz;` | A parameter of a package or of the unit keeps its default (§6.20.1, §3.12.1), and a member the class lacks is reported. | Accept; refuse, `Can't find definition of scope/variable/func: 'zzz'` |

`names_after_a_typedef_of_a_type_parameter_agree_with_verilator` holds
Verilator 5.054 and the resolver to these verdicts, and
`names_after_a_typedef_of_a_type_parameter_follow_the_standard_where_verilator_differs`
holds each to its own verdict on two more: Verilator 5.054 reads a property
that is not static after the typedef, `TD::x`, as it does after the
parameter, and passes the unadorned name of a parameterized class before
the typedef, `Box::TD::P` written in a class derived from `Box`, with a
`NONSTD` warning, where outside the class that name is not a prefix of
`::` (§8.25.1) and the resolver reports it.

The typed constructor calls through a typedef of a type parameter of the
compilation unit are read by both references as they are through the
parameter:

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `class C; endclass` with `parameter type T = C;` and `typedef T TD;`, `T item;`, `item = TD::new();` and `item = TD::new;`; `item = TD::new(.y(2));` for `function new(int y);` | A typed constructor call through the typedef constructs an object of the class the default names (§8.8, §6.20.1), and its named arguments name the constructor's formals (§13.5.2.1). | Accept | Accept |
| `parameter type T = V;` for `virtual class V;` with `item = TD::new();` | An abstract class is reported at the `new` (§8.21). | Refuse, ``Can not create object of virtual class `V`.`` | Refuse, `Illegal to call 'new' using an abstract virtual class 'V'` |
| `item = TD::new(.zzz(2));` for `function new(int y);` | A named argument the constructor does not declare is reported at the argument. | Refuse, ``No argument called `zzz`.`` | Refuse, `No such argument 'zzz' in call to function 'new'` |
| `parameter type T = int;` with `item = TD::new();` | A type that is no scope is reported at the typedef, naming the parameter and the type given. | Refuse, `Class/null r-value not allowed in this context.` | Refuse, `dotted expressions in parameters` |

`names_after_a_typedef_of_a_type_parameter_of_the_unit_match_the_references`
holds both references and the resolver to the verdicts of this table;
Icarus Verilog 13.0 reports a syntax error for each of the other names
after `::` through the typedef, as it does through the parameter. A type
read through the typedef and given to another type parameter, `Use #(TD::N)`,
is reported as not supported (#728), as one read through the parameter is,
and Verilator 5.054 faults on it, `Internal Error`, so it has no probe.

## Type parameter scope probes through a specialized class in an override against the pinned simulators

A type parameter is given any data type (§6.20.3), and `::` after a
specialization of a parameterized class reaches what the class declares,
read in that specialization (§8.25.1). So an override that names its type
through a type parameter of the instantiating element may write a parameter
assignment on a name of the path, `child #(.U(T::Inner#(X)::TD))` in
`m #(type T = Outer)`: `U` is the type `TD` names in `Inner#(X)` of the
class each instantiation of `m` gives `T`. Before, the resolver reported
the override as not supported. Each probe has the one top `top`, `class
Outer; class Inner #(type X = s_t); typedef X TD; static int V; endclass
endclass` for two packed structs `s_t`, with the fields `a` and `b`, and
`t_t`, with `c` and `d`, and `module child #(type U = int); U v;
endmodule`, and was run with Verilator 5.054 (`--lint-only --timing
-Wno-fatal --top-module top`). Icarus Verilog 13.0 stops at the nested
class with a syntax error, on the first probe and on its spelling through
the class.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `child #(.U(T::Inner#(t_t)::TD)) u();` with `m a();` and `int y = a.u.v.c;`, and `child #(.U(T::Inner#(byte)::TD)) u();` for `class Inner #(type X = int);` | The type is the one `TD` names in the specialization written (§6.20.3, §8.25.1). | Refuse, `Parameter type pin value isn't a type: Param 'U' of 'u'`, then `Internal Error: ... AstNode is not of expected type, but instead has type 'DOT'` |
| `.U(T::Inner#(s_t)::TD)` for `u1` and `.U(T::Inner#(t_t)::TD)` for `u2`, with `a.u1.v.a + a.u2.v.c` | Two specializations give two instances their own types. | Refuse, the same two errors |
| `module m #(type T = Outer, type A = s_t);` with `.U(T::Inner#(A)::TD)`, `m a(); m #(.A(t_t)) b();` and `a.u.v.a + b.u.v.c` | An argument that forwards a type parameter of `m` is read in each instance of `m`. | Refuse, the same two errors |
| `.U(T::Inner#()::TD)` with `a.u.v.a` | The empty assignment names the default specialization (§8.25). | Refuse, the same two errors |
| `.U(T::Inner#(t_t)::V)` | A value so named is reported as not a type: `` `T::Inner::V` is a variable, not a type ``. | Refuse, the same two errors |
| `.U(T::Inner#(t_t)::TD)` with `a.u.v.a` | A member the type lacks is reported at the member. | Refuse, the same two errors |
| Each of the first four probes written through the class, `Outer::Inner#(t_t)::TD`, `Outer::Inner#(A)::TD` and `Outer::Inner#()::TD` | The same types, read where the override is written. | Accept |
| `.U(Outer::Inner#(t_t)::TD)` with `a.u.v.a`, and `.U(Outer::Inner#(A)::TD)` with `b.u.v.a` | A member the type lacks is reported at the member. | Refuse, `Member 'a' not found in structure` |
| `.U(Outer::Inner#(t_t)::V)` | A value is reported as not a type. | Refuse, `Parameter type pin value isn't a type`, then the same `Internal Error` |

`types_named_through_a_specialized_class_of_a_type_parameter_follow_the_standard_where_verilator_differs`
holds Verilator 5.054 and the resolver each to its verdict on every row.
Verilator 5.054 refuses every path through the type parameter that writes
a parameter assignment, whatever the path names, so no reference reads
the first four rows; written through the class it reads them, and gives
each instance the type the resolver gives it through either spelling.

When the override ends at the class, `.U(T::Inner#(A))` gives the child
that specialization of `Inner` (§6.20.3, §8.25.1). The probe
`a_dependent_class_override_selects_the_written_specialization` reads
`h.f` through the child and checks the selected field for two children,
two instantiations forwarding different types, and the empty assignment.
Verilator 5.054 stops on each spelling through `T` with the internal error
`REFDTYPE 'Inner' not linked to type`. It accepts `a.u.h.f.c` when the
override is written as `.U(Outer::Inner#(t_t))`. A struct the argument
writes in place declares its fields where it is written (§7.2): for
`struct packed {int z; int z;}` the resolver reports the second `z` once,
through `T::Inner#(...)` as through `Outer::Inner#(...)`, and Verilator
5.054 refuses both with `Duplicate declaration of MEMBERDTYPE 'z'`. Icarus
Verilog 13.0 reports a syntax error on the nested class in all nine probes.

## Array typedef scope probes against the pinned simulators

The class scope resolution operator takes a class type before `::`
(§8.23). A typedef that declares a dimension names an array of class
handles, which is no class type, and a typedef of that typedef names the
same array (§6.18). A path written through either names nothing: it is
reported at the typedef as an array type that is no scope, and a value
declared with the path has no member of the class of an element. Before,
the resolver read the name after `::` in the class of an element and
accepted each form. Each probe has the one top `top`, with
`class B; int b; endclass` and
`class Box #(type X = int); typedef X TD; endclass`, and was run with
Verilator 5.054 (`--lint-only --timing -Wno-fatal --top-module top`) and
Icarus Verilog 13.0 (`-g2012 -s top`). Each form but the second was run
with `Via` declared as `Via[2]`, `Via[$]`, `Via[]` and `Via[int]`, with
one verdict for the four, and each form with the scalar typedef, which the
resolver and Verilator 5.054 accept.

| Probe | Resolver rule (IEEE 1800-2017) | Verilator 5.054 |
|---|---|---|
| `class C; typedef Box#(B) Via[2]; endclass` with `child #(.U(C::Via::TD)) u();` for `module child #(type U = byte); U v; endmodule`, and `a.u.v.b` read from the top | The type an override gives a type parameter is read through the typedef (§6.20.3): reported at `Via`, and the child is given no type, so `v` has no member `b`. | Refuse, `Package/class for ':: reference' not found: 'Via'` |
| The same with `typedef Box#(B) Arr[2]; typedef Arr Via;` | A typedef of the array typedef names the array (§6.18): reported at `Via`, as the first is. | Refuse, `Parameter type pin value isn't a type` at the override, then `Internal Error`; neither names `Via` |
| `C::Via::TD v;` with `int value = v.b;` | The path is the type of a declaration: reported at `Via`, and `v` has no member `b`. | Refuse, `Package/class for 'class/package reference' not found: 'Via'` |
| `typedef Box#(B) Via[2]; Via::TD v;` in the module | The typedef is the first name of the path. | Refuse, with both messages |
| `package p; typedef Box#(B) Via[2]; endpackage` with `p::Via::TD v;` | The typedef is read after a package. | Refuse, `Package/class for 'class/package reference' not found: 'Via'` |
| `class K; static int s; endclass` and `class C; typedef K Via[2]; endclass` with `int value = C::Via::s;` | A static member is read after a class type (§8.23). | Refuse, `Package/class for ':: reference' not found: 'Via'` |
| `class K; typedef B TD; endclass` and `class C; typedef K Via[2]; endclass`, with the override of the first probe | The class of an element has no parameters. | Refuse, `Package/class for ':: reference' not found: 'Via'` |

Where Verilator 5.054 names `Via`, it reports it at the line and column the
resolver does. Icarus Verilog 13.0 stops with a syntax error on every
probe, the scalar ones included, at the parameterized class or at the
path, so it gives no verdict on the name before `::`.
`a_typedef_of_an_array_of_a_class_before_the_scope_operator_follows_the_standard`
holds the resolver and both references to these verdicts.

## End label probes against the pinned simulators

Each probe has the one top `top` and was run with Icarus Verilog 13.0
(`-g2012 -s top`) and Verilator 5.054 (`--lint-only --timing -Wno-fatal
--top-module top`). A label of another name after the keyword that closes a
declaration is refused by the resolver at the label, and a label that names
the declaration is a reference to it (A.1.2, A.2.3, A.2.4, A.2.10, A.2.11,
A.4.2, A.5.1, A.6.11).

| Probe | Resolver rule (IEEE 1800-2017) | Icarus 13.0 | Verilator 5.054 |
|---|---|---|---|
| `module top; endmodule : other` | `endmodule [ : module_identifier ]` (A.1.2). | Reject, `module end label other doesn't match module name top` | Reject, `End label 'other' does not match begin label 'top'` |
| `module leaf; endmodule : other` with `module top; leaf u(); endmodule` | The same for an instantiated module. | Reject | Reject |
| `program p; endprogram : other` | `endprogram [ : program_identifier ]` (A.1.2). | Reject, `program end label other doesn't match program name p` | Reject |
| `package p; int x; endpackage : other` | `endpackage [ : package_identifier ]` (A.1.2). | Reject, `package end label other doesn't match package name p` | Reject |
| `class c; endclass : other` | `endclass [ : class_identifier ]` (A.1.2). | Reject, `class end label other doesn't match class name c` | Reject |
| `primitive p (output o, input a, input b); … endprimitive : other` | `endprimitive [ : udp_identifier ]` (A.5.1). | Reject, `primitive end label other doesn't match primitive name p` | Reject, `End label 'other' does not match begin label 'p'` |
| `module top; endmodule : top::other` and `endprimitive : p::other` | The label is one identifier, which a scoped name is not (A.1.2, A.5.1): the parser refuses it after every closing keyword. | Reject, `syntax error` | Reject, `syntax error, unexpected IDENTIFIER-::` |
| `primitive \new (output o, input a, input b); … endprimitive : new` | `new` is a keyword, and only the label of a constructor is one (A.1.9): refuse it, and accept `: \new`. | Reject `: new`, `syntax error`; accept `: \new` | Accept both |
| `module top; function void f(); endfunction : other endmodule` | `endfunction [ : function_identifier ]` (A.2.3). | Reject, `function end label other doesn't match function name f` | Reject |
| `module top; task t(); endtask : other endmodule` | `endtask [ : task_identifier ]` (A.2.4). | Reject, `task end label other doesn't match task name t` | Reject |
| `class c; task t(); endtask : other endclass` | A method of a class is a task. | Reject | Reject |
| `module top; if (1) begin : g end : other endmodule` | The `end` of a generate block takes the name of the block (A.4.2). | Reject, `block end label other doesn't match block name g` | Reject, `End label 'other' does not match begin label 'g'` |
| The same in `case (1) default:`, in `for (genvar i = 0; i < 2; i++)` and around a nested block | Each construct's block is named by its own label. | Reject | Reject |
| `module top; endmodule : top` | A label that names the declaration is a reference to it. | Accept | Accept |
| `module top; function void f(); endfunction : f task t(); endtask : t endmodule` | The same. | Accept | Accept |
| `module top; if (1) begin : g wire w; end : g else begin : g wire w; end : g endmodule` | The alternatives of a conditional share one symbol (§27.5). | Accept | Accept |
| `interface i; endinterface : other` | `endinterface [ : interface_identifier ]` (A.1.2). | Reject, `interface end label other doesn't match interface name i` | Accept |
| `checker c; endchecker : other` | `endchecker [ : checker_identifier ]` (A.1.2). | Reject, `syntax error`: it reads no checker | Reject, `End label 'other' does not match begin label 'c'` |
| `class c; extern function void f(); endclass` and `function void c::f(); endfunction : other` | The label of a method whose body a declaration outside the class gives names the method (§8.24, A.2.3). | Reject, `sorry: External methods are not yet supported` | Reject, `End label 'other' does not match begin label 'f'` |
| `module top; covergroup cg; endgroup : other endmodule`, and the same in a class | `endgroup [ : covergroup_identifier ]` (A.2.11). | Reject, `syntax error`: it reads no covergroup | Reject, `End label 'other' does not match begin label 'cg'` |
| `module top; sequence s; 1; endsequence : other endmodule` | `endsequence [ : sequence_identifier ]` (A.2.10). | Reject, `syntax error` | Reject, `End label 'other' does not match begin label 's'` |
| `module top; property p; 1; endproperty : other endmodule` | `endproperty [ : property_identifier ]` (A.2.10). | Reject, `syntax error` | Reject, `End label 'other' does not match begin label 'p'` |
| `module top; logic c; clocking ck @(posedge c); endclocking : other endmodule` | `endclocking [ : clocking_identifier ]` (A.6.11). | Reject, `syntax error`, with `: ck` too | Accept |
| A sequence and a property declared in `clocking ck @(posedge c)`, each with an end label | Each label must name its own declaration (A.2.10, A.6.11). | Reject, `syntax error` | Reject a mismatch with `ENDLABEL`. With matching labels, report unsupported assertion items in clocking blocks. |
| `default clocking name;` naming a later clocking block, a variable, or nothing | The name is that of a clocking block (§14.11): accept the first, refuse the others. | Reject all three, `syntax error` | Accept the first; reject the others, `'c' is not a clocking identifier` and `Can't find definition of clocking` |

`user_defined_primitives_are_read_as_both_references_read_them` checks
the primitive labels against both references during elaboration.
`a_closing_label_is_one_identifier_as_the_references_part` in
`iapyx-syntax/tests/conformance.rs` holds the parser and both references to
the scoped and the keyword labels.
`end_labels_match_the_references` holds all three to the verdicts they share,
and `end_labels_a_reference_does_not_read_follow_the_standard` each to its
own, as is `end_labels_of_verification_constructs_follow_the_standard` for the
constructs above; `a_default_clocking_selection_follows_the_standard`
holds the `default clocking name;` row.

## How the table is kept true

- A rule that becomes done adds its test to the `Tests` of its block
  under the table in the same change; a rule that starts to be resolved
  moves out of the `not started` rows.
- The package probes use both versions in `tools/oracle/pins.toml`.
  Other simulator observations in this table identify the version probed.
- `array_methods_of_class_arrays_agree_with_verilator` compares class-array
  methods with Verilator. The manual Icarus probes above distinguish
  unsupported queue and dynamic array element types, a rejected associative
  index type, and a lookup of `reverse` in the fixed array's element class.
  `array_methods_of_struct_arrays_follow_the_standard_where_icarus_disagrees`
  checks each packed-struct spelling against both simulators.
- The randomize probes are checked against Verilator alone, as Icarus Verilog 13.0 reads no constraint and no `randomize`: `randomize_names_agree_with_verilator` on the verdicts both share and `randomize_disagreements_with_verilator_follow_the_standard` on the rest.
- `iapyx/tests/name_resolution_differential.rs` runs programs the pinned
  references accept, and programs they refuse, through name resolution and
  through both simulators in the `pinned-oracles` job of
  `.github/workflows/oracles.yml`. The upward references of the §23.8 rows,
  the accepted programs of the declaration-order probes, the ordered
  connection probes, the wildcard connection probes (Icarus Verilog reads
  neither the checker nor the `bind` among them, and its syntax error is
  what is checked there) and the instance select probes are checked
  against both, and so is the static lifetime of a class method and a base named
  through a typedef of a class among the class probes, and a base or an
  interface class named through a typedef of an array of a class,
  `a_typedef_of_an_array_of_a_class_in_extends_or_implements_matches_the_references`,
  where Icarus Verilog 13.0 gives a verdict in five of the ten rows; the
  instance type
  argument probes and the probes of a member read in the body of an element
  with a type parameter are checked against both, and those with a class handle,
  a class given to the parameter or an interface port, and the `new` in such
  a body, against Verilator alone; the probes of a type parameter given a
  named type with packed dimensions are checked against both, and those
  through a class or read before each dimension is indexed against
  Verilator alone; the interface port
  probes, the nested-class probes among the class probes, the checker
  probes and the covergroup probes are checked
  against Verilator alone, as Icarus Verilog reads no interface port, no
  nested class, no checker, no covergroup and no `bind`, and a typedef of a
  specialization as a base with the parameterized class probes, as it reads
  no parameterized class; the configuration
  probes are checked against both for the verdict alone, as Icarus Verilog
  reads no configuration and Verilator reads none of what one names but the
  first name of an instance path; the virtual interface probes are checked
  against Verilator alone, as Icarus Verilog reads no virtual interface,
  `virtual_interfaces_agree_with_verilator` on the verdicts both share and
  `virtual_interface_disagreements_with_verilator_follow_the_standard` on
  the rest; the interface class probes are checked against Verilator alone,
  as Icarus Verilog reads no class, `interface_classes_agree_with_verilator`
  on the verdicts both share and
  `interface_class_disagreements_with_verilator_follow_the_standard` on the
  rest; the abstract class probes are checked against Verilator alone, as
  Icarus Verilog reads no class,
  `objects_of_abstract_classes_are_not_constructed_as_verilator_refuses_them`
  on the verdicts both share and
  `an_abstract_class_constructed_in_its_class_follows_the_standard` on the
  rest; the type parameter scope probes, after a type parameter alone and
  after a class name, are checked against Verilator alone, as Icarus
  Verilog reads no class, `names_after_a_type_parameter_agree_with_verilator`
  and `names_after_a_type_parameter_and_a_class_name_agree_with_verilator`
  on the verdicts both share and
  `names_after_a_type_parameter_follow_the_standard_where_verilator_differs`
  and `names_after_a_type_parameter_and_a_class_name_follow_the_standard_where_verilator_differs`
  on the rest; the probes after a type parameter of the compilation unit
  are checked against both for the typed constructor calls, Icarus Verilog
  13.0 reading no other name after `::` through the parameter,
  `names_after_a_type_parameter_of_the_unit_match_the_references`
  on those, and against Verilator alone on the rest,
  `names_after_a_type_parameter_of_the_unit_agree_with_verilator`
  on the verdicts both share and
  `names_after_a_type_parameter_of_the_unit_follow_the_standard_where_verilator_differs`
  on the others; the probes through a typedef of a type parameter are
  checked the same way, against Verilator alone for everything but the
  typed constructor calls of the unit,
  `names_after_a_typedef_of_a_type_parameter_agree_with_verilator`
  on the verdicts both share and
  `names_after_a_typedef_of_a_type_parameter_follow_the_standard_where_verilator_differs`
  on the rest, and against both for those calls,
  `names_after_a_typedef_of_a_type_parameter_of_the_unit_match_the_references`;
  the forward typedef probes are checked against both,
  `forward_typedefs_match_the_references`, and the forward declarations of
  a class and the programs of an interface class implemented or extended
  before its declaration against Verilator alone,
  `interface_classes_declared_after_their_use_follow_the_standard`; the
  array typedef scope probes are checked against both, Icarus Verilog 13.0
  stopping at syntax on each,
  `a_typedef_of_an_array_of_a_class_before_the_scope_operator_follows_the_standard`;
  a type that is no class given to a header type parameter that is the base
  is checked against Verilator alone, Icarus Verilog 13.0 stopping at syntax
  on each row, `a_base_that_is_a_header_type_parameter_given_no_class_matches_the_references`.
  For an interface class given to the parameter,
  `a_header_type_parameter_given_an_interface_class_matches_the_references`
  checks Verilator 5.054's diagnostic at `extends T` and its acceptance of
  the ordinary-class controls. For a package-qualified default, Verilator
  reports a lookup error for both bases. Icarus Verilog 13.0 stops at
  syntax for every pair.
  The other rules rest on the standard and on the probes.
- The upward references a class body reads are checked three ways. The
  programs both references give a verdict on are among the accepted and the
  refused programs the differential test runs, and
  `an_upward_name_in_a_class_body_one_instance_cannot_find_names_it_as_icarus_does`
  holds Icarus Verilog to the instance it names.
  `an_upward_name_in_a_class_body_agrees_with_verilator` holds Verilator
  5.054 to the programs Icarus Verilog 13.0 gives no verdict on: a nested
  class, a method declared outside its class, a parameterized class, a
  constraint, a class in a generate block and a generic interface port. A
  class in a generate block that is not elaborated is the one disagreement,
  which `a_class_in_a_generate_block_that_is_not_elaborated_follows_the_standard`
  records against §27.5.
- `tests/name_resolution.rs` asserts what each name resolves to in each
  instance that reads it, which a verdict of a reference does not say.
