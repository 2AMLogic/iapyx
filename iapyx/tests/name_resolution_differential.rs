//! Differential test of name resolution against Icarus Verilog and Verilator.
//!
//! The references do not say what a name resolves to; what they do say is
//! whether a program elaborates. Each program here is therefore one whose
//! every construct is within the rules `iapyx::names` implements, and what is
//! compared is the verdict: a program both references elaborate must leave
//! name resolution with no diagnostic, and a program both refuse must make it
//! report the name they refuse, in the instance they refuse it in.
//!
//! The programs about declaration order (IEEE 1800 §6.5, §3.12.1) are the
//! other way round: both references accept a use before the declaration of a
//! task or a function, which the standard permits (§13.7), and those are in
//! `ACCEPTED`; Icarus Verilog refuses a net or a variable used before its
//! declaration while Verilator accepts it, so that disagreement has a test
//! of its own, as does the `$unit::` forward reference the standard's own
//! example marks illegal.
//!
//! The programs about the loop index of a loop generate block (IEEE 1800
//! §27.4) are where the references disagree with each other and with the
//! standard. Each block of the loop holds an implicit localparam of the
//! genvar's name, and "It can be referenced with a hierarchical name".
//! Icarus Verilog 13.0 reads `g[1].i` so, for a genvar declared in the loop
//! header and for one declared before the loop, and Verilator 5.054 refuses
//! the name, so none of those programs can be in `ACCEPTED`;
//! `a_loop_index_read_through_a_hierarchical_name_matches_icarus_and_the_standard`
//! holds each reference to its verdict. A block that also declares its loop
//! index by name declares it twice: the resolver reports the declaration,
//! Icarus Verilog 13.0 accepts both forms and Verilator 5.054 refuses each
//! for a reason of its own, which
//! `a_block_declaring_its_loop_index_by_name_is_reported_where_the_references_disagree`
//! records. What the block does not declare, an index that selects no block
//! and the index of the loop around it, all three refuse; those are in
//! `REJECTED`.
//!
//! "It is not possible to have two nested loop generate constructs that use
//! the same genvar" (§27.4): a loop nested in the block of another over the
//! same genvar, declaring none of its own, is refused by both references,
//! with the blocks and the conditionals between the two loops or without a
//! block around the nested one; the resolver reports the index of the nested
//! loop, and those programs are in `REJECTED` too. A nested loop whose
//! header declares a genvar of its own, two loops side by side over one
//! genvar and two nested ones over two genvars, both references accept, and
//! they are in `ACCEPTED`. Around a loop of no iteration the nesting is
//! still one: the resolver reports it, Verilator 5.054 refuses the program
//! and Icarus Verilog 13.0 accepts it, which
//! `a_nested_loop_over_one_genvar_in_a_loop_of_no_iteration_is_refused_as_verilator_refuses_it`
//! records.
//!
//! The programs with an interface port are about what the expression
//! connected to the port denotes (IEEE 1800 §25.3), about a generic
//! interface port, which has the interface its connection names in each
//! instance of the element that declares it (§25.3.3), and about an array
//! of instances that takes one element or subarray of an interface array
//! to each instance (§23.3.3.5). Icarus Verilog 13.0
//! reads no interface port, so Verilator 5.054 is their one reference: it
//! agrees on the programs of `interface_ports_agree_with_verilator`, those
//! connected by position (§23.3.2.1) included, and where it differs from
//! the standard, in
//! `interface_port_disagreements_with_verilator_follow_the_standard`, the
//! resolver follows the standard. Among the programs both refuse is an
//! array of interface ports connected to an actual with another number of
//! dimensions (§23.3.3.5), or with another size in one of them, an index
//! of an array of interface ports that selects no element of the dimension
//! it declares (§23.6), a range select on an actual that reaches past the
//! dimension it selects, and an array of interface ports with an unsized
//! dimension, which has no size to compare (A.2.5). Verilator 5.054 also
//! refuses a range select whose order runs against the dimension, which no
//! clause of the standard states, and there the resolver reads the elements
//! the range names; `a_range_select_reversed_against_the_dimension_is_read_where_verilator_refuses_it`
//! holds each to its own verdict.
//!
//! The programs about an ordered connection past the last port of the
//! header (IEEE 1800 §23.3.2.1) have no interface port, so both references
//! read them: each refuses every connection past the ports, a blank one
//! included, and each accepts a connection at an empty slot of a non-ANSI
//! header, which holds its position.
//!
//! The programs about a `.*` written more than once in the connections of
//! an instance (IEEE 1800 §23.3.2.4; Annex A, footnote 29) are where the
//! references disagree: Verilator 5.054 refuses each `.*` after the first
//! and Icarus Verilog 13.0 accepts the list. The standard gives a list one
//! `.*`, so the resolver reports each where Verilator does, which
//! `a_repeated_wildcard_connection_follows_the_standard_and_verilator_where_icarus_accepts_it`
//! holds all three to.
//!
//! The programs with a checker (IEEE 1800 §17.2, §17.3) have Verilator
//! 5.054 as their one reference as well: it connects the formals of a
//! checker's instance as a module's ports are connected, and resolves a
//! name used in the checker in the checker, then in the scope the checker
//! is declared in. Where it differs from the standard, in
//! `checker_disagreements_with_verilator_follow_the_standard`,
//! the resolver follows the standard.
//!
//! The programs with a `let` (IEEE 1800 §11.12) have Verilator 5.054 for
//! their one reference as well, Icarus Verilog 13.0 reading no `let`. It
//! accepts a formal that writes no type and one declared `untyped`, and
//! reads a member of either against the actual of each use; the resolver
//! reads no member of an untyped formal in the declaration, which
//! `let_formals_match_verilator` holds each to, and
//! `docs/name-resolution-coverage.md` lists under what is not resolved.
//!
//! The programs with a covergroup (IEEE 1800 §19.3) have Verilator 5.054
//! as their one reference as well, Icarus Verilog 13.0 reading no
//! covergroup. It resolves a covergroup's formals, its event, its
//! coverpoints, their bins and filters, its crosses and its options in the
//! covergroup, then in the scope it is declared in, and refuses the names
//! the standard refuses. Where it differs from the standard, in
//! `covergroup_disagreements_with_verilator_follow_the_standard`, the
//! resolver follows the standard.
//!
//! The programs with a `bind` directive (IEEE 1800 §23.11) have Verilator
//! 5.054 as their one reference as well, Icarus Verilog 13.0 reading no
//! `bind`. It reads the ports and the parameters of the instantiation from
//! the viewpoint of the target, checks the connections as those of any
//! instantiation, and refuses an instance name that clashes with a name of
//! the target. Where it differs from the standard, in
//! `bind_disagreements_with_verilator_follow_the_standard`, the resolver
//! follows the standard. Of a directive that names its target by an
//! instance it reads nothing: it accepts `bind c1 sub s(a)` and says
//! nothing of the names, it refuses a list of target instances with
//! `Unsupported: Bind with instance list` and a hierarchical identifier
//! with a syntax error, and a directive in a program or a package is a
//! syntax error to it; those the rule tests of `name_resolution.rs` cover
//! and these programs hold it to what it says.
//!
//! The programs with a configuration (IEEE 1800 §33.4) have no oracle for
//! what a configuration names. Icarus Verilog 13.0 skips one, `sorry:
//! config declarations are not supported and will be skipped`, and Verilator
//! 5.054 reads one and says nothing of the cells, the libraries and the
//! instance paths it names, but for the first name of an instance path,
//! which it compares with the design statement. Both parsers refuse a
//! second design statement, a design statement after a rule and `*` in an
//! instance path, which the resolver reports as well, and Verilator refuses
//! a `use` clause with `:config` as unsupported. Where the references
//! differ from the standard, in
//! `configuration_disagreements_with_the_references_follow_the_standard`,
//! the resolver follows the standard. Of the local parameters of a
//! configuration, the parameter overrides of its use clauses (§33.4.3) and
//! the label of `endconfig` (A.1.5), Verilator reads the label and a local
//! parameter before the design statement: it accepts the name of the
//! configuration after `endconfig` and refuses another, and it refuses the
//! local parameter as `Unsupported: config localparam declaration`. It
//! refuses a local parameter after the design statement and every
//! parameter override at syntax, and Icarus Verilog refuses each of them
//! at syntax; the rule tests of `name_resolution.rs` cover those, and
//! `configuration_parameters_follow_ieee_1800` holds the references to
//! what they say.
//!
//! The programs with a parameterized class (IEEE 1800 §8.25) have Verilator
//! 5.054 as their one reference as well, Icarus Verilog 13.0 reading no
//! class. It reads a member of a value whose declared type is a type
//! parameter in the specialization that gives the parameter its type, and
//! refuses the unadorned name of a class with no default specialization, a
//! parameter the class does not declare, a local parameter overridden and a
//! value given to a type parameter; the resolver agrees on each, which
//! `parameterized_classes_agree_with_verilator` holds both to.
//!
//! The programs with an aggregate written in place where a type parameter
//! is given its type (IEEE 1800 §8.25, §7.2) have Verilator 5.054 for
//! their one reference as well. It reads a member of a value of that type
//! and refuses one the aggregate does not declare, a field declared twice
//! in it and a field of a type that is not declared or is not a type; the
//! resolver agrees on each, which
//! `aggregates_given_to_type_parameters_agree_with_verilator` holds both
//! to. It passes a method of the generic class that reads a member for a
//! specialization giving the parameter an aggregate, and the resolver reads
//! the method in each specialization the design uses. It passes a member
//! read through a type parameter of a module that an instantiation gives a
//! typedef of a struct, where the resolver reads the class as it is
//! written; the same test holds that program to its own verdict.
//!
//! An aggregate that a typedef of a specialization gives a type parameter
//! declares its members once, whether the typedef is the type of a variable
//! or the base of one class or of two (IEEE 1800 §7.2, §6.19, §8.26).
//! Verilator 5.054 refuses a field or an enum name declared twice at its
//! second declaration in each, where the resolver reports it once, which
//! `aggregates_a_base_typedef_gives_a_type_parameter_agree_with_verilator`
//! holds both to. Both expand a ranged enum name (§6.19.2).
//!
//! The programs with `::` after the name of a class (IEEE 1800 §8.7,
//! §8.10, §8.25.1) have Verilator 5.054 as their one reference as well. It
//! warns of the unadorned name of a parameterized class before `::` and
//! passes the program, so each program there is linted with
//! `-Werror-NONSTD`, which makes that warning an error: it then refuses the
//! name wherever it is written outside the class and accepts a
//! specialization, a typedef and the name inside the class. It refuses a
//! function or a task that is not static, called after `::` outside the
//! class and the classes derived from it, and accepts a static property,
//! function or task, a class parameter, a typedef and a nested class; the
//! resolver agrees on each, which `the_scope_operator_after_a_class_name_agrees_with_verilator`
//! holds both to. It passes a property that is not static, read after `::`
//! outside the class, which belongs to an object (§8.7); the resolver
//! reports it, and the same test holds each to its own verdict.
//!
//! The programs about where a class member is read (IEEE 1800 §8.10, §8.18)
//! use Verilator 5.054 because Icarus Verilog 13.0 does not read classes.
//! Verilator refuses a member
//! that is `local` outside the class that declares it and one that is
//! `protected` outside that class and the classes derived from it, wherever
//! the name is written, and a property or a method that is not static, read
//! or called by a static method without an object; the resolver refuses and
//! accepts the same programs, which `class_member_access_agrees_with_verilator`
//! holds both to. Verilator 5.054 refuses a name written in a class nested
//! in the declaring class beyond the first level of nesting; the resolver
//! accepts it, and it passes a member that is `local` read through a value
//! whose type a type parameter gives; the resolver refuses it (§8.18); the
//! same test holds those programs each to its own verdict, including a
//! protected instance member accessed through a type parameter of another
//! specialization of the base class.
//!
//! The programs with a constructor declared `local` or `protected` that
//! `new` or `new(...)` calls without naming its class (IEEE 1800 §8.7,
//! §8.18) have Verilator 5.054 for their one reference as well. The class
//! constructed is the one the context names, the variable whose declaration
//! the `new` initializes or the value it is assigned to. Verilator refuses
//! the call outside the classes that may call the constructor and accepts
//! it inside them. Both tools accept a shallow copy, `new handle`, which
//! calls no constructor (§8.12). The member of a handle is read in the handle's
//! specialization, and a `protected` constructor is held for the
//! specialization the calling class extends (§8.25). In a generic class the
//! class a `new` constructs and the member a read finds are those of each
//! specialization the design uses, and a class no specialization of which is
//! used is not read. The resolver agrees on all fifty-eight programs, which
//! `constructors_declared_local_or_protected_agree_with_verilator`
//! holds both to.
//!
//! The programs with `.` after the name of a type or of a class (IEEE 1800
//! §6.18, §6.19, §7.2, §8.7, §23.6) have Verilator 5.054 for their one
//! reference as well: Icarus Verilog 13.0 refuses such a leading name at
//! parsing. A member is read through an instance or a value, never through
//! a typedef, a covergroup type or the name of a class; Verilator refuses
//! each and accepts a value, an instance, an object, `this` and `::`, and
//! `members_after_a_type_or_a_class_name_agree_with_verilator` holds both
//! to those verdicts. It accepts a name of an enum read after a scope
//! qualifier that names the type, `C::E.RED`, which the resolver reports,
//! the qualifier naming a type; the same test holds that program to each
//! verdict. A value of an enum type declared outside a class has no member
//! either, its names being declared in the scope of the enum (§6.19);
//! Verilator 5.054 reports `Unknown built-in enum method` and then an
//! internal error, so those programs have rule tests only.
//!
//! The programs with a method built into a string or into an enum value
//! called on a value whose members lack it (IEEE 1800 §6.16, §6.19.5) are
//! among `REJECTED`: the string method `compare`, the enum method `next` and
//! the array method `size` on a class object, `compare` on a class whose
//! base classes lack it too and on a packed struct, the string method `len`
//! on an enum value, and `strlen` and `puts`, methods of no built-in type,
//! on a string, whose type a local type parameter also names.
//! Both references refuse each call, Icarus Verilog 13.0 with
//! `is not a method of class C`, `has no method` or
//! `is not a string method`, and Verilator 5.054 with
//! `Class method ... not found`, `Unsupported: Member call on object` or
//! `Unknown built-in ... method`; the resolver reports each at the method.
//! The built-ins a receiver does have are
//! `builtin_methods_a_receiver_does_have_match_the_references`, which holds
//! each reference to its own verdict: every class has `srandom()`
//! (§18.13.3), which Verilator accepts and Icarus Verilog 13.0 reports as no
//! task of the class, and a class whose base is a type parameter of its
//! header has members lookup does not follow (§8.25), so a string method
//! called on an object of it is still read by name, which Verilator accepts
//! and Icarus Verilog 13.0 refuses at syntax, reading no parameterized
//! class. The same test holds the calls of `strlen` and `puts` a class
//! declares on a value whose type `type(v)` writes (§6.23), which Verilator
//! accepts and Icarus Verilog 13.0 refuses at syntax, and a call through a
//! base that is a type parameter of the module around the class, which both
//! accept: the resolver reports the base alone.
//!
//! The same methods called by a class on its own object, in a method of the
//! class that is not static, are read after `this`, after `super` and by
//! name, as they are on a handle (IEEE 1800 §8.10, §18.7, §18.13.3).
//! Verilator 5.054 accepts each call, and Icarus Verilog 13.0 finds the
//! method in no class, reads no nested class and no method declared outside
//! its class and supports no constraint, so it refuses each program; the
//! resolver follows the standard, and
//! `builtin_methods_a_class_calls_on_its_own_object_match_the_references`
//! holds each reference to its own verdict. A static method has no object
//! (§8.10), and a call after the name of the class or outside a class
//! names none: both references refuse those and the resolver reports them.
//! `builtin_methods_in_the_body_of_a_class_match_the_references` does the
//! same for the other places in a class, an initializer, a constraint, a
//! covergroup and a dimension (§8.7, §8.11, §18.5.12), and for the calls
//! without parentheses (§13.5.5).
//!
//! The programs with an inline constraint of `randomize()` (IEEE 1800
//! §18.7, §18.7.1) have Verilator 5.054 for their one reference as well:
//! Icarus Verilog 13.0 refuses `randomize() with` at syntax. The names of
//! the constraint are searched in the class of the object being randomized
//! first, then where the call is written; an identifier list limits the
//! first search to the names it lists, `this` and `super` name the object
//! and its base class, and `local::` skips the class for the scope of the
//! call. Verilator accepts each call on a handle, on an element of an
//! array, in parentheses, as a statement and on a handle whose type a type
//! parameter gives, with every member of the class read, and refuses a name
//! of the class that is not in the identifier list, a list naming no member
//! of the class, a name declared nowhere, a member the class hides and
//! `local::` outside a call of `randomize()`; the resolver agrees on each.
//! It refuses `rand_mode` in the constraint too, which the resolver reports
//! as a function in a constraint does not change the constraints (§18.5.12).
//! It refuses three forms the standard allows, the call on a complex
//! expression `make().randomize() with`, `super` on a handle and
//! `local::this`, and `local::` in a call on the object of its own class;
//! there the resolver follows the standard, and
//! `inline_constraints_match_verilator_or_the_standard` holds each to its
//! own verdict.
//!
//! The programs with a base class a typedef names (IEEE 1800 §6.18, §8.26)
//! are among `ACCEPTED` and `REJECTED`: a typedef of a class type is
//! another name of that class, so both references accept a class extending
//! one and reading a member of the class it names in a method, and both
//! refuse a member that class lacks and a typedef of a type that is no
//! class. Icarus Verilog 13.0 faults on a class member `$display` reads,
//! `v.m`, with a direct base as with a typedef, so the member is read in a
//! method. A class extending a typedef of a specialization is in
//! `parameterized_classes_agree_with_verilator`, Icarus Verilog 13.0
//! reading no parameterized class.
//!
//! The programs with `super.new()` in the constructor of a class derived
//! from a class that declares no constructor (IEEE 1800 §8.7) are among
//! `ACCEPTED` and `REJECTED`: an implicit constructor is provided for the
//! base, so both references accept the call, as they do when the base
//! declares the constructor and when only a further ancestor declares one,
//! and both refuse a member the base lacks after `super`. A parameterized
//! base has Verilator 5.054 for its one reference, Icarus Verilog 13.0
//! reading no parameterized class, which
//! `super_new_after_a_parameterized_base_agrees_with_verilator` holds to
//! accepting the call.
//!
//! A `super.new()` call is the first statement executed in a constructor
//! (IEEE 1800 §8.15), after its declarations. Both references refuse a
//! call a statement precedes, in the body of the constructor as in a
//! block of it, and accept one after the declarations; those programs are
//! among `REJECTED` and `ACCEPTED`. Icarus Verilog 13.0 reads no
//! constructor declared outside its class, so Verilator 5.054 is the one
//! reference of those. Where the references disagree, in
//! `super_new_placement_disagreements_follow_the_standard`, the resolver
//! follows the standard: a sequential block holds the first statement
//! executed, which Verilator 5.054 refuses as a statement before the
//! call, and a call under a condition is not executed first, which Icarus
//! Verilog 13.0 accepts.
//!
//! The same clause scopes the call to the constructor: a method that is
//! not a constructor has no first statement of a constructor for the call
//! to be, so the resolver reports every call in one, at the call. Both
//! references refuse a call a statement precedes, in a function as in a
//! task and in a block of the method; those programs are among `REJECTED`
//! too. They accept the call first in such a method, with an argument list
//! and without one, and Icarus Verilog 13.0 accepts one under a condition
//! in it, which is the disagreement
//! `super_new_placement_disagreements_follow_the_standard` holds to the
//! standard; a method declared outside the class has Verilator 5.054 for
//! its one reference, Icarus Verilog 13.0 reading none.
//!
//! The programs with a class that extends itself (IEEE 1800 §8.13) have
//! Verilator 5.054 as their one reference as well. It refuses the class at
//! the name in its `extends` clause, as the resolver does, and both accept
//! a chain of base classes that is no cycle. A cycle of two classes has no
//! probe: Verilator 5.054 refuses it at each of its clauses and the
//! resolver reports it once, which `docs/name-resolution-coverage.md`
//! records.
//!
//! The programs with `$unit ::` before a type, as the base of an `extends`
//! clause and as the class of a method declared outside it (IEEE 1800
//! §3.12.1, §8.24, A.1.9) each resolve without a diagnostic. Both references
//! read the type, Icarus Verilog 13.0 reads the base while Verilator 5.054
//! refuses it at syntax, and neither reads the external method, which
//! follows the standard; `unit_scope_forms_match_the_references` holds each
//! to its own verdict.
//!
//! The programs with an instance select (IEEE 1800 §23.6, §27.4) have no
//! interface port either. Both references refuse an index of an instance
//! array or of a loop generate block that selects no element, in each
//! instance and iteration in which it does so, and accept every index that
//! selects one. An index of a loop generate block names one iteration of it,
//! and an array the loop repeats with another extent in each iteration is
//! the one that iteration declares (§27.4): both refuse an index past it,
//! from outside the loop, from inside another iteration, through another
//! instance, and for a loop within a loop. Icarus Verilog reports the name
//! it cannot bind in that
//! instance, `Unable to bind ... in `top.m2'`; Verilator 5.054 reports the
//! index, `Can't find definition of 'u[2]'`; the resolver reports the index
//! too, naming the instance when the others do not fail, and the generate
//! block of the first iteration that fails.
//!
//! The programs with a member read after a range select (IEEE 1800 §11.5.1)
//! have Verilator 5.054 for their one reference as well: Icarus Verilog 13.0
//! aborts with an assertion on `v[7:4].a`, and on `arr[0].a` for an array of
//! packed structs, and accepts `v.s[7:0].a`. Verilator refuses a range
//! select written before a dot at parsing, and reads `v.s[7:0]` as a select
//! of `logic`, which has no member; the resolver reports the member in each
//! program and reads a range select that no member follows, which
//! `members_after_a_range_select_agree_with_verilator` holds both to.
//!
//! The programs with a hierarchical name that enters an instance of a module,
//! an interface or a program having a type parameter (IEEE 1800 §6.20.3,
//! §23.6) read a member of a value of the instance in the type the
//! instantiation gives the parameter. Both references accept each program
//! that gives the parameter a struct and refuse each one that gives `int` or
//! nothing, where the member is read in the default: Icarus Verilog 13.0
//! reports `does not have a field named: a` and Verilator 5.054 reports
//! `Unsupported: Member call on object`, so both refuse, and
//! `members_through_instances_with_type_arguments_match_the_references`
//! holds all three to those verdicts. A class handle of the instance and an
//! interface port have Verilator 5.054 for their one reference, Icarus
//! Verilog 13.0 reading no class and no interface port;
//! `members_through_instances_of_classes_agree_with_verilator` records both
//! verdicts where Verilator accepts a local or protected field access. An aggregate written in place at the
//! instantiation has a rule test only: Verilator 5.054 faults on it.
//!
//! The programs are about upward name referencing from an element that is
//! instantiated more than once (IEEE 1800 §23.8): each instance of `child`
//! resolves `l.q` through the instances that enclose it, so one name may
//! denote a different declaration in each instance, and a name that resolves
//! in one instance is still an error in another. Icarus Verilog reports each
//! instance by its path, `Unable to bind ... in `top.b.c'`; the diagnostic
//! here names the same instances. Every program has the one top `top`, so
//! both references elaborate the whole hierarchy and neither can accept a
//! program by never reaching the instance that fails.
//!
//! The programs with a parameterless array method written on an array
//! variable whose element type has members (IEEE 1800 A.8.2, §7.12) have
//! Verilator 5.054 for their one automated reference where the element is
//! a class: Icarus Verilog 13.0 reads no queue and no dynamic array of a
//! class, no associative array whose index type is written as a type, and
//! on a fixed array reads `reverse` as a task of the element class, so
//! `docs/name-resolution-coverage.md` records those verdicts from manual
//! probes and no test compares them. Verilator reads the method as the
//! array's on a queue, a dynamic array, an associative array and a fixed
//! array of classes, through a typedef of the array, and before a member of
//! an element named like the method, and refuses a name that is neither;
//! the resolver agrees on each, which
//! `array_methods_of_class_arrays_agree_with_verilator` holds both to.
//! With a packed struct for the element both references read the programs
//! and they disagree: Verilator reads the methods as the array's, while
//! Icarus Verilog 13.0 reads no queue and no dynamic array of a struct and
//! no associative array whose index type is written as a type, and on a
//! fixed array of packed structs it reports a missing field for `f.sum`,
//! a missing method for `f.sum()`, and an unknown task for either spelling
//! of the `reverse` statement. The misspelling `summ` produces the same
//! field and method diagnostics. A fixed array of integers also produces
//! different field and method diagnostics for the two spellings of `sum`.
//! The argument list is optional (A.8.2) and the methods are the array's
//! (§7.12), so the resolver follows the standard with Verilator, and
//! `array_methods_of_struct_arrays_follow_the_standard_where_icarus_disagrees`
//! holds each reference to its own verdict. A queue and a dynamic array of
//! a built-in element type written without parentheses are among
//! `ACCEPTED`: both references read them.
//!
//! The programs with a member read in the body of an element with a type
//! parameter (IEEE 1800 §6.20.3, §23.3.2.1) have both references: each
//! elaborates the body in every instantiation, and reads the member in the
//! type the instantiation gives the parameter, in a function, in a task and
//! in a procedure of the body, for an instance array and for an instance a
//! loop generate block repeats. Where the type lacks the member Verilator
//! 5.054 reports the read unsupported and Icarus Verilog 13.0 reports the
//! member once; the resolver agrees with both on the verdict. A member of a
//! member, `v.a.b` for `a` an `int`, the resolver reads `a` in the type the
//! instantiation gives and reports at `b`; there Verilator 5.054 refuses the
//! read as unsupported and Icarus Verilog 13.0 accepts the program, which
//! `members_read_in_the_body_of_an_element_with_a_type_parameter_match_the_references`
//! holds all three to, each to its own verdict. A `new` in such a body has
//! Verilator for its one reference, Icarus Verilog reading no class, which
//! `a_new_in_the_body_of_an_element_with_a_type_parameter_agrees_with_verilator`
//! holds to refusing a constructor declared `local` (§8.7, §8.18).
//!
//! The programs with a virtual interface (IEEE 1800 §25.9, §25.5) have
//! Verilator 5.054 for their one reference as well, Icarus Verilog 13.0
//! reading no virtual interface. A virtual interface is a variable that
//! represents an interface instance: the components of the interface are
//! reached through it by name, in a module, in a class, as a subprogram
//! argument and as the result of a function, and the modport its type
//! selects is part of its type, so a member outside it is refused and one
//! the interface lacks is refused too. A modport the interface does not
//! declare is refused, so is a virtual interface connected to an interface
//! port (§25.3), and a type that names a module, a class or a typedef. A
//! port of a virtual interface type is refused by Verilator as unsupported,
//! whatever its type, and by the resolver under §25.9; the resolver agrees
//! on each verdict, which `virtual_interfaces_agree_with_verilator` holds
//! both to. Where they differ, in
//! `virtual_interface_disagreements_with_verilator_follow_the_standard`, the
//! resolver follows the standard: Verilator accepts a virtual interface as
//! an item of an interface and as a member of an unpacked union, which
//! §25.9 forbids, reads no alias of the modport (§25.5.4), and loses the
//! modport a typedef of a virtual interface names. An instance the
//! interface declares is reached through a virtual interface by its
//! definition, which Verilator reads for an instance and not for an array
//! of them; the array has a rule test only.
//!
//! The programs with a type parameter declared at the compilation unit
//! (IEEE 1800 A.1.1, A.1.2), `parameter type T = C;`, have a path written
//! after it, `T::new` and `T::P`, read from the class its default names,
//! as it is after a type parameter of a package: the unit is instantiated
//! nowhere, so nothing gives the parameter another type (§6.20.1). Icarus
//! Verilog 13.0 reads a typed constructor call through the parameter and
//! none of the other names after `::` in these programs, so Verilator
//! 5.054 is the one reference for everything but those calls: it reads
//! and refuses the same programs,
//! `names_after_a_type_parameter_of_the_unit_agree_with_verilator`
//! holding both to, and
//! `names_after_a_type_parameter_of_the_unit_match_the_references`
//! holding both references and the resolver to the verdicts of the calls.
//! Where Verilator differs from the standard, in
//! `names_after_a_type_parameter_of_the_unit_follow_the_standard_where_verilator_differs`,
//! the resolver follows the standard. Before, the resolver reported the
//! parameter as no scope for `::`.
//!
//! The programs with a type parameter of an element given a type named
//! through a type parameter of the element that instantiates it (IEEE 1800
//! §6.20.3), `child #(.U(T::TD))` in `m #(type T)`, have Verilator 5.054
//! for their one reference as well, Icarus Verilog 13.0 reading no class:
//! it reads `U` as the type `TD` names in the class each instantiation of
//! `m` gives `T`, and refuses a value named through the parameter and a
//! type that is no scope, `Parameter type pin value isn't a type`; the
//! resolver agrees on each, which
//! `types_named_through_a_type_parameter_agree_with_verilator` holds both
//! to. Before, the resolver reported the override as unsupported.
//!
//! The programs whose override writes a parameter assignment on a name of
//! that path, `child #(.U(T::Inner#(X)::TD))` (IEEE 1800 §6.20.3,
//! §8.25.1), have no reference that reads them: Verilator 5.054 refuses
//! each path through the type parameter, `Parameter type pin value isn't a
//! type`, and then stops on an internal error, and Icarus Verilog 13.0
//! stops at the nested class with a syntax error. The resolver follows
//! the standard and gives `U` the type `TD` names in that specialization
//! of `Inner`. Written through the
//! class, `Outer::Inner#(X)::TD`, Verilator reads the same programs, and
//! its verdicts are the resolver's for both spellings;
//! `types_named_through_a_specialized_class_of_a_type_parameter_follow_the_standard_where_verilator_differs`
//! holds each to its verdicts. Before, the resolver reported the override
//! through the parameter as unsupported.
//!
//! The programs with a typedef of a type parameter (IEEE 1800 §6.18, §8.25)
//! have a path written after the typedef, `TD::P` and `TD::new` for
//! `typedef T TD;`. A typedef is another name of its type, so the path is
//! read as it is after the parameter itself: in each specialization of the
//! generic class, in each instantiation of the element, from the default of
//! a parameter of a package or of the unit (§6.20.1), and after a class
//! name or a specialization (§8.25.1). Icarus Verilog 13.0 reads a typed
//! constructor call through the typedef of the unit and none of the other
//! names, as through the parameter, so Verilator 5.054 is the one
//! reference for everything but those calls:
//! `names_after_a_typedef_of_a_type_parameter_agree_with_verilator` holds
//! both to the verdicts they share,
//! `names_after_a_typedef_of_a_type_parameter_of_the_unit_match_the_references`
//! holds both references and the resolver to the verdicts of the calls,
//! and `names_after_a_typedef_of_a_type_parameter_follow_the_standard_where_verilator_differs`
//! holds each to its own verdict on the rest. Before, the resolver reported
//! the typedef as no scope for `::`.
//!
//! The programs with a forward typedef (IEEE 1800 §6.18, §8.27) both
//! references read where no class is written: each accepts a definition
//! after its forward declaration, and neither refuses a forward declaration
//! nothing completes until it is used. Icarus Verilog 13.0 refuses a class
//! defined after a forward declaration as a struct, as the standard does;
//! Verilator 5.054 accepts it, and `forward_typedefs_match_the_references`
//! holds each to its verdict. The programs with a class declared after its
//! forward declaration, and those of an interface class implemented or
//! extended before its declaration (§8.26.4), have Verilator 5.054 for their
//! one reference as well: it accepts each, and
//! `interface_classes_declared_after_their_use_follow_the_standard` holds
//! the resolver to the standard.
//! `a_type_selected_through_an_incomplete_forward_type_follows_the_standard`
//! has `::` select a type through a class before its definition (§6.18),
//! which Verilator 5.054 accepts outside a typedef declaration too.
//!
//! The programs about the package name space (IEEE 1800 §3.13, §23.7.1)
//! have a package `p` and another use of its name. Icarus Verilog 13.0
//! reads `p::N` where nothing else is named `p`, which is in `ACCEPTED`,
//! and answers `syntax error` to every other one, so Verilator 5.054 is
//! their one reference. It finds no package by a simple name, as a value,
//! as a type, after `$unit::` or as an actual of a `bind` directive, lets
//! a declaration of the compilation unit share the name of a package, and
//! reads a class of that name before `::`; the resolver agrees on each,
//! which `package_names_agree_with_verilator` holds both to. It reads the
//! package before `::` where the scope rules resolve the name to a
//! variable or a parameter, which §23.7.1 makes the class scope
//! resolution operator; the resolver reports the name, and
//! `package_names_hidden_before_the_scope_operator_follow_the_standard`
//! holds each to its own verdict.
//!
//! The programs about the built-in package `std` (IEEE 1800-2017 §26.7) name
//! its classes, `mailbox`, `semaphore` and `process`. Icarus Verilog 13.0
//! answers `syntax error` to each, so Verilator 5.054 is their one
//! reference. `std_classes_agree_with_verilator` holds both to the verdicts
//! they share, and `std_class_disagreements_with_verilator_follow_the_standard`
//! holds each to its own on the rest, among them a mailbox with no type
//! argument and a user package that exports a class `mailbox`.
//!
//! The programs with a hierarchical name whose first name is an instance
//! found where the name is written (IEEE 1800 §23.8, §27.5) read it in a
//! block that is elaborated and in one that is not: through a condition, a
//! loop of no iteration, a condition no instantiation makes true, an
//! element instantiated only in such blocks, an instance array and an
//! instance of an interface. The seven are among `ACCEPTED`, both
//! references elaborating them. In a block that is not elaborated the name
//! is in no instance and nothing of its path is checked, as it is for the
//! upward reference of the same block. A member that does not exist,
//! `foo.nosuch`, is where the references part: Icarus Verilog 13.0 accepts
//! it there and Verilator 5.054 refuses it, reading the member against the
//! module; in a block that is elaborated both refuse it.
//! `a_member_through_an_instance_in_an_inactive_block_follows_icarus` holds
//! each reference to its own verdict on each program, and the resolver
//! reads as Icarus Verilog does.
//!
//! Either simulator that is not on `PATH` is reported and skipped. The
//! `pinned-oracles` CI job sets `IAPYX_REQUIRE_ORACLES`, which makes a
//! missing simulator fail the test there, and the version each simulator
//! reports must equal the one `tools/oracle/pins.toml` pins.

use std::fs;
use std::path::Path;
use std::process::Command;

use iapyx::names::Design;
use iapyx_syntax::Language;

#[path = "common/array_base.rs"]
mod array_base;
#[path = "common/array_qualifier.rs"]
mod array_qualifier;
mod differential_common;
#[path = "common/nested_type_actual.rs"]
mod nested_type_actual;
#[path = "common/via_typedef.rs"]
mod via_typedef;

#[path = "../../tools/oracle/scratch.rs"]
mod oracle_scratch;

use differential_common::references;
use oracle_scratch::Scratch;

/// Programs both references elaborate, so name resolution reports nothing.
const ACCEPTED: &[(&str, &str)] = &[
    (
        "ranged_enum_literals_in_a_package",
        concat!(
            "package p; typedef enum {A[2], B[2:4], C[4:3]} E; endpackage\n",
            "module top; import p::*; initial $display(A0, A1, B2, B3, B4, C4, p::C3); endmodule\n",
        ),
    ),
    (
        "inline_enum_return_declares_literals_in_the_module",
        concat!(
            "module top; function enum {RED, BLUE} f(); return RED; endfunction\n",
            "initial $display(RED); endmodule\n",
        ),
    ),
    (
        "enum_methods_with_same_named_literals",
        concat!(
            "module top; typedef enum {idle, first, last, next, prev, num, name} E; E e;\n",
            "initial $display(e.first, e.first(), e.last, e.last(), e.next, e.next(), ",
            "e.prev, e.prev(), e.num, e.num(), e.name, e.name()); endmodule\n",
        ),
    ),
    (
        "two_parents",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; leaf l(); child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "two_elements",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module leaf2; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; leaf2 l(); child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "two_levels_up",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module mid; child c(); endmodule\n",
            "module top; leaf l(); mid m1(); mid m2(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "generate_blocks",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module top; leaf l();\n",
            "  if (1) begin : g1 child c(); end\n",
            "  if (1) begin : g2 child c(); end\n",
            "endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "only_instantiation_in_an_inactive_block",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module child; wire z = l.q; endmodule\n",
            "module top; if (0) begin : gone leaf l(); child c(); end endmodule\n",
        ),
    ),
    // A hierarchical name whose first name is an instance found where the
    // name is written is read in the instance of the block that is
    // elaborated. In a block that is not elaborated, or in an element
    // instantiated only in such blocks, it is in no instance and nothing
    // of its path is checked (IEEE 1800 §23.8, §27.5).
    (
        "instance_in_the_module_read_in_an_inactive_block",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo(); if (0) begin : g int w = foo.y; end endmodule\n",
        ),
    ),
    (
        "instance_and_read_in_an_inactive_block",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; if (0) begin : g leaf foo(); int w = foo.y; end endmodule\n",
        ),
    ),
    (
        "instance_and_read_in_a_loop_of_no_iteration",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; for (genvar i = 0; i < 0; i++) begin : g leaf foo(); int w = foo.y; end endmodule\n",
        ),
    ),
    (
        "read_in_a_branch_no_instantiation_selects",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid #(int P = 0); if (P) begin : g leaf foo(); assign foo.y = 1; end endmodule\n",
            "module top; mid m(); endmodule\n",
        ),
    ),
    (
        "module_instantiated_only_in_an_inactive_block",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module child; leaf foo(); int w = foo.y; endmodule\n",
            "module top; if (0) begin : g child c(); end endmodule\n",
        ),
    ),
    (
        "instance_array_read_in_an_inactive_block",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo[2](); if (0) begin : g int w = foo[0].y; end endmodule\n",
        ),
    ),
    (
        "interface_instance_read_in_an_inactive_block",
        concat!(
            "interface bus; int y = 5; endinterface\n",
            "module top; bus b(); if (0) begin : g int w = b.y; end endmodule\n",
        ),
    ),
    (
        "instance_array",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module top; leaf l(); child c[1:0](); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    // A declaration before the reference hides a wildcard import, and a
    // call searches the identifiers of the scope to its end, so that no
    // import is made visible (§26.3).
    (
        "declaration_before_the_reference_hides_a_wildcard_import",
        concat!(
            "package p; int v = 1; endpackage\n",
            "module m; import p::*; int v = 2; wire a = v; endmodule\n",
            "module top; m u(); endmodule\n",
        ),
    ),
    // A package is named before `::` where nothing else has its name
    // (§23.7.1, §26.3).
    (
        "a_package_named_before_the_scope_operator",
        concat!(
            "package p; parameter int N = 3; endpackage\n",
            "module top; int x = p::N; initial $display(x); endmodule\n",
        ),
    ),
    (
        "call_before_a_local_task_with_a_wildcard_import",
        concat!(
            "package p; task v(); endtask endpackage\n",
            "module m; import p::*; initial v(); task v(); endtask endmodule\n",
            "module top; m u(); endmodule\n",
        ),
    ),
    (
        "enclosing_by_name",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module top; leaf l(); child c(); endmodule\n",
            "module child; wire z; assign z = top.l.q; endmodule\n",
        ),
    ),
    (
        "nested_twice",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module mid; leaf l(); child c(); endmodule\n",
            "module top; mid m1(); mid m2(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
    ),
    (
        "string_generate_condition",
        concat!(
            "module top; wire w;\n",
            "  if (\"abc\") begin : g wire y; end\n",
            "  assign w = g.y;\n",
            "endmodule\n",
        ),
    ),
    (
        "declared_before_the_use",
        "module top; wire a = 1; wire y = a; initial $display(y); endmodule\n",
    ),
    (
        "function_declared_after_its_call",
        concat!(
            "module top; int r; initial r = f(1);\n",
            "  function int f(int y); return y + 1; endfunction\n",
            "endmodule\n",
        ),
    ),
    (
        "task_declared_after_its_call",
        concat!(
            "module top; initial t;\n",
            "  task t; $display(\"t\"); endtask\n",
            "endmodule\n",
        ),
    ),
    (
        "unit_function_declared_after_its_call",
        concat!(
            "task t; int x; x = f(1); endtask\n",
            "function int f(int y); return y + 1; endfunction\n",
            "module top; initial t; endmodule\n",
        ),
    ),
    (
        "instance_declared_after_the_hierarchical_name",
        concat!(
            "module leaf; wire q = 1; endmodule\n",
            "module top; wire z; assign z = u.q; leaf u(); endmodule\n",
        ),
    ),
    (
        "later_declaration_leaves_the_earlier_one_visible",
        concat!(
            "int x = 1;\n",
            "module top; initial $display(x); int x = 2; endmodule\n",
        ),
    ),
    // An empty slot of a non-ANSI header holds its position (§23.2.2.1), so
    // a connection there is not past the ports (§23.3.2.1), and fewer
    // connections than ports leave the rest unconnected.
    (
        "empty_header_slot_keeps_its_position",
        concat!(
            "module leaf(, p); input p; endmodule\n",
            "module top; logic x, y; leaf u(x, y); endmodule\n",
        ),
    ),
    (
        "fewer_ordered_connections_than_ports",
        concat!(
            "module leaf(input logic a, input logic b); endmodule\n",
            "module top; logic x; leaf u(x); endmodule\n",
        ),
    ),
    (
        "no_connection_to_an_element_without_ports",
        concat!(
            "module leaf; endmodule\n",
            "module top; leaf u(); leaf v( ); endmodule\n",
        ),
    ),
    // "The expression shall evaluate to one of the legal index values of the
    // array" (§23.6): each instance select here selects an element, by a
    // literal, by a parameter and by the genvar of a loop the name is in.
    (
        "instance_selects_in_range",
        concat!(
            "module child; wire z; endmodule\n",
            "module sub; wire y = top.c[2].z; endmodule\n",
            "module top; parameter I = 1; child u[1:0](), c[0:2](), g[2](); sub s();\n",
            "wire a = u[1].z; wire b = u[I].z; wire d = c[0].z; wire e = g[0].z; wire h = u[I-1].z; endmodule\n",
        ),
    ),
    // "The index values in this array are the values assumed by the genvar
    // during elaboration" (§27.4): a loop need not count from zero up by
    // one.
    (
        "loop_generate_block_selects_in_range",
        concat!(
            "module top;\n",
            "for (genvar i = 0; i < 2; i++) begin : b wire x; end\n",
            "for (genvar i = 1; i < 6; i = i + 2) begin : s wire x; end\n",
            "for (genvar i = 2; i > 0; i = i - 1) begin : d wire x; end\n",
            "initial $display(b[0].x, b[1].x, s[1].x, s[5].x, d[1].x, d[2].x); endmodule\n",
        ),
    ),
    (
        "loop_generate_block_select_in_another_instance",
        concat!(
            "module mid; for (genvar i = 0; i < 2; i++) begin : b wire x; end endmodule\n",
            "module top; parameter I = 1; mid m(); wire y = m.b[I].x; endmodule\n",
        ),
    ),
    (
        "instance_select_by_the_genvar",
        concat!(
            "module child; wire z; endmodule\n",
            "module top; child u[1:0]();\n",
            "for (genvar i = 0; i < 2; i++) begin : g wire y = u[i].z; end endmodule\n",
        ),
    ),
    // "It is not possible to have two nested loop generate constructs that
    // use the same genvar" (§27.4): the index of the loop around is an
    // implicit localparam inside its block. A nested loop whose header
    // declares a genvar of its own uses another one, and two loops side by
    // side over one genvar and two nested ones over two genvars are legal.
    (
        "nested_loops_each_declaring_their_genvar_in_their_header",
        concat!(
            "module top;\n",
            "  for (genvar i = 0; i < 2; i = i + 1) begin : g\n",
            "    for (genvar i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
            "  end\n",
            "endmodule\n",
        ),
    ),
    (
        "a_nested_loop_declaring_a_genvar_of_its_own_over_one_declared_before_the_loop",
        concat!(
            "module top; genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g\n",
            "    for (genvar i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
            "  end\n",
            "endmodule\n",
        ),
    ),
    (
        "two_loops_side_by_side_over_one_genvar_declared_before_them",
        concat!(
            "module top; genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g reg q; end\n",
            "  for (i = 2; i < 4; i = i + 1) begin : h reg q; end\n",
            "endmodule\n",
        ),
    ),
    (
        "nested_loops_over_two_genvars_declared_before_them",
        concat!(
            "module top; genvar i, j;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g\n",
            "    for (j = 0; j < 2; j = j + 1) begin : h reg q; end\n",
            "  end\n",
            "endmodule\n",
        ),
    ),
    // An index after an index of a loop generate block selects from what
    // that iteration declares (§23.6, §27.4).
    (
        "instance_array_in_a_loop_indexed_from_outside",
        concat!(
            "module child; wire z; endmodule\n",
            "module top;\n",
            "  for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end\n",
            "  wire y = g[2].u[1].z;\n",
            "  wire w = g[1].u[0].z;\n",
            "endmodule\n",
        ),
    ),
    (
        "explicit_generate_index_from_inside_the_loop",
        concat!(
            "module child; wire z; endmodule\n",
            "module top;\n",
            "  for (genvar i = 1; i <= 2; i++) begin : g child u[i-1:0]();\n",
            "    wire y = top.g[2].u[1].z;\n",
            "  end\n",
            "endmodule\n",
        ),
    ),
    (
        "instance_array_sized_by_the_iteration_through_an_instance",
        concat!(
            "module child; wire z; endmodule\n",
            "module holder #(parameter N = 1); child u[N-1:0](); endmodule\n",
            "module top;\n",
            "  for (genvar i = 1; i <= 2; i++) begin : g holder #(.N(i)) m(); end\n",
            "  wire y = g[2].m.u[1].z;\n",
            "endmodule\n",
        ),
    ),
    // A typedef of a class type is another name of that class (§6.18,
    // §8.26), so a class extending it reads the members of the class it
    // names. Icarus Verilog 13.0 faults on a class member `$display` reads,
    // `v.m`, with a direct base as with a typedef, so the member is read in
    // a method.
    (
        "base_class_named_through_a_typedef",
        concat!(
            "class D; int m; endclass\n",
            "typedef D B;\n",
            "class X extends B; function int f(); return m; endfunction endclass\n",
            "module top; X v; initial $display(v.f()); endmodule\n",
        ),
    ),
    // A class that declares no constructor has an implicit one (§8.7),
    // which `super.new()` calls from a constructor of a class derived from
    // it, and which it names when only a further ancestor declares one; a
    // constructor the base declares is what it calls then.
    (
        "super_new_after_a_base_without_a_constructor",
        concat!(
            "class Base; int id; function int get(); return id; endfunction endclass\n",
            "class Derived extends Base; function new(); super.new(); endfunction endclass\n",
            "module top; Derived d = new; initial $display(d.get()); endmodule\n",
        ),
    ),
    (
        "super_new_after_a_base_that_declares_a_constructor",
        concat!(
            "class Base; int id; function new(); id = 3; endfunction\n",
            "  function int get(); return id; endfunction endclass\n",
            "class Derived extends Base; function new(); super.new(); endfunction endclass\n",
            "module top; Derived d = new; initial $display(d.get()); endmodule\n",
        ),
    ),
    (
        "super_new_names_the_implicit_constructor_of_the_immediate_base",
        concat!(
            "class A; int id; function new(); id = 4; endfunction endclass\n",
            "class Base extends A; function int get(); return id; endfunction endclass\n",
            "class Derived extends Base; function new(); super.new(); endfunction endclass\n",
            "module top; Derived d = new; initial $display(d.get()); endmodule\n",
        ),
    ),
    // A `super.new()` call is the first statement executed in a
    // constructor (§8.15), after its declarations: one that follows them is
    // accepted, with a constructor the base declares and without one.
    (
        "super_new_after_the_declarations_of_a_constructor",
        concat!(
            "class Base; int id; function int get(); return id; endfunction endclass\n",
            "class Derived extends Base; int x;\n",
            "  function new(); int y; super.new(); x = y; endfunction endclass\n",
            "module top; Derived d = new; initial $display(d.get()); endmodule\n",
        ),
    ),
    (
        "super_new_without_a_list_after_the_declarations_of_a_constructor",
        concat!(
            "class Base; int id; function int get(); return id; endfunction endclass\n",
            "class Derived extends Base; int x;\n",
            "  function new(); int y; super.new; x = y; endfunction endclass\n",
            "module top; Derived d = new; initial $display(d.get()); endmodule\n",
        ),
    ),
    (
        "super_new_after_the_declarations_of_a_constructor_the_base_declares",
        concat!(
            "class Base; int id; function new(); id = 3; endfunction\n",
            "  function int get(); return id; endfunction endclass\n",
            "class Derived extends Base; int x;\n",
            "  function new(); int y = 0; super.new(); x = y; endfunction endclass\n",
            "module top; Derived d = new; initial $display(d.get()); endmodule\n",
        ),
    ),
    // The arguments the header gives the base class are passed on by the
    // constructor (§8.17). §8.11 does not list them among the places for
    // `this`, and both references read `this` and `super` there.
    (
        "this_in_the_arguments_the_header_gives_the_base_class",
        concat!(
            "class B; function new(int a); endfunction endclass\n",
            "class C extends B(this.x); int x; endclass\n",
            "module top; C c = new; endmodule\n",
        ),
    ),
    (
        "super_in_the_arguments_the_header_gives_the_base_class",
        concat!(
            "class B; int bx; function new(int a); endfunction endclass\n",
            "class C extends B(super.bx); endclass\n",
            "module top; C c = new; endmodule\n",
        ),
    ),
    // A member is read through `.` after an instance or a value (IEEE 1800
    // §23.6, §7.2): through a value of a typedef of a typedef, and through
    // an instance named as its module and as the top-level instance, which
    // has the name of its module.
    (
        "member_through_a_value_of_a_typedef_of_a_typedef",
        concat!(
            "module top;\n",
            "  typedef struct packed {int a;} T;\n",
            "  typedef T T2;\n",
            "  T2 t;\n",
            "  initial $display(t.a);\n",
            "endmodule\n",
        ),
    ),
    (
        "instance_named_as_its_module",
        concat!(
            "module m; int x; endmodule\n",
            "module top; m m(); int r = m.x; endmodule\n",
        ),
    ),
    (
        "top_instance_named_as_its_module",
        concat!(
            "module child; int x; endmodule\n",
            "module top; child u(); int r = top.u.x; endmodule\n",
        ),
    ),
    // The upward search of the first name goes on through the enclosing
    // scopes until every name of the path is matched (§23.8): past an
    // instance array whose index selects none of its elements, to the array
    // of an enclosing instance of which it selects one.
    (
        "upward_name_past_an_instance_array_index_out_of_range",
        concat!(
            "module leaf; reg [3:0] x; endmodule\n",
            "module user; wire [3:0] y; assign y = s[3].x; endmodule\n",
            "module mid; leaf s [0:1] (); user u(); endmodule\n",
            "module top; mid m(); leaf s [0:3] (); endmodule\n",
        ),
    ),
    // A parameterless array method may omit its parentheses on an array
    // variable (IEEE 1800 A.8.2).
    (
        "parameterless_array_methods_without_parentheses_on_a_queue_and_a_dynamic_array",
        concat!(
            "module top; int q[$]; int d[]; int r;\n",
            "  initial begin q.push_back(1); d = new[1]; r = q.size + q.size() + d.size + d.size(); end\n",
            "endmodule\n",
        ),
    ),
    // An upward name written in a class body is searched from each instance
    // of the element that declares the class (IEEE 1800 §23.8, §23.9): a
    // class is a scope and not a design element (§3.2), so the search
    // leaves it in step a). Through the two parents that instantiate the
    // element the name denotes a different declaration in each.
    (
        "an_upward_name_in_a_class_body",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid;\n",
            "  class C; function int f(); return foo.y; endfunction endclass\n",
            "  C c = new;\n",
            "  initial #1 $display(\"y=%0d\", c.f());\n",
            "endmodule\n",
            "module top; mid m(); leaf foo(); endmodule\n",
        ),
    ),
    (
        "a_class_body_names_its_element_and_its_instance_upward",
        concat!(
            "module mid;\n",
            "  int q = 3;\n",
            "  class C; function int f(); return mid.q + m.q; endfunction endclass\n",
            "  C c = new;\n",
            "  initial #1 $display(\"q=%0d\", c.f());\n",
            "endmodule\n",
            "module top; mid m(); endmodule\n",
        ),
    ),
    (
        "an_upward_name_in_a_class_body_through_each_instance",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module leaf7; int y = 7; endmodule\n",
            "module mid; class C; function int f(); return foo.y; endfunction endclass C c = new; endmodule\n",
            "module pa; mid m(); leaf foo(); endmodule\n",
            "module pb; mid m(); leaf7 foo(); endmodule\n",
            "module top; pa a(); pb b(); initial $display(\"%0d %0d\", a.m.c.f(), b.m.c.f()); endmodule\n",
        ),
    ),
    (
        "a_class_of_an_interface_searches_upward",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "interface mid; class C; function int f(); return foo.y; endfunction endclass C c = new; endinterface\n",
            "module top; mid m(); leaf foo(); initial $display(\"%0d\", m.c.f()); endmodule\n",
        ),
    ),
    (
        "a_class_of_an_element_instantiated_in_a_live_generate_block_searches_upward",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; if (1) begin : g mid m(); leaf foo(); initial $display(\"%0d\", m.c.f()); end endmodule\n",
            "module mid; class C; function int f(); return foo.y; endfunction endclass C c = new; endmodule\n",
        ),
    ),
    (
        "a_task_called_upward_from_a_class_body",
        concat!(
            "module leaf; task t(); $display(\"t\"); endtask endmodule\n",
            "module mid; class C; task f(); foo.t(); endtask endclass C c = new; endmodule\n",
            "module top; mid m(); leaf foo(); initial m.c.f(); endmodule\n",
        ),
    ),
    // A name of a top-level instance is found from `$root` from a class of
    // the compilation unit, which no instance encloses (§23.8).
    (
        "a_top_instance_named_from_a_class_of_the_compilation_unit",
        concat!(
            "class C; function int f(); return top.foo.y; endfunction endclass\n",
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo(); C c = new; initial $display(\"%0d\", c.f()); endmodule\n",
        ),
    ),
    // A declaration of the name is read before the method built into
    // every object (§18.13.3), an enclosing instance of it included (§23.8).
    (
        "an_instance_enclosing_a_class_is_read_before_the_builtin_object_method",
        concat!(
            "module leaf; function int len(); return 3; endfunction endmodule\n",
            "module mid; class C; function int f(); return get_randstate.len(); endfunction endclass C c = new; endmodule\n",
            "module top; mid m(); leaf get_randstate(); initial $display(\"%0d\", m.c.f()); endmodule\n",
        ),
    ),
    // An instance declared beside a class is read by its name from the class
    // body, in each instance of the element that declares the class: a name
    // found in an enclosing scope is a downward reference from the scope it
    // is found in (§23.8 step a), and a class has no instance of its own.
    (
        "an_instance_beside_a_class_is_read_by_its_name_from_the_class_body",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo(); class C; function int f(); return foo.y; endfunction endclass endmodule\n",
        ),
    ),
    (
        "an_instance_beside_a_class_is_read_in_each_instance_of_the_element",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid; leaf foo(); class C; function int f(); return foo.y; endfunction endclass endmodule\n",
            "module top; mid a(); mid b(); endmodule\n",
        ),
    ),
    (
        "a_generate_block_of_the_element_is_read_from_a_class_body",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; if (1) begin : g leaf foo(); end\n",
            "  class C; function int f(); return g.foo.y; endfunction endclass endmodule\n",
        ),
    ),
    (
        "a_loop_generate_block_of_the_element_is_indexed_from_a_class_body",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; for (genvar i = 0; i < 2; i++) begin : g leaf foo(); end\n",
            "  class C; function int f(); return g[1].foo.y; endfunction endclass endmodule\n",
        ),
    ),
    (
        "an_instance_array_beside_a_class_is_indexed_from_the_class_body",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo[2](); class C; function int f(); return foo[1].y; endfunction endclass endmodule\n",
        ),
    ),
    (
        "a_task_of_an_instance_beside_a_class_is_called_from_the_class_body",
        concat!(
            "module leaf; task t(); endtask endmodule\n",
            "module top; leaf foo(); class C; task run(); foo.t(); endtask endclass endmodule\n",
        ),
    ),
    (
        "an_interface_instance_beside_a_class_is_read_by_its_name_from_the_class_body",
        concat!(
            "interface ia; int x = 1; endinterface\n",
            "module top; ia b(); class C; function int f(); return b.x; endfunction endclass endmodule\n",
        ),
    ),
    (
        "a_property_initializer_reads_an_instance_beside_its_class",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo(); class C; int q = foo.y; endclass endmodule\n",
        ),
    ),
    // An index of the name is a constant expression of the instance that
    // reads it, and is compared with what the name denotes there (§23.6).
    (
        "an_instance_array_index_written_in_a_class_body_selects_an_element_in_each_instance",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid #(int N = 1, int S = 2); leaf foo[S](); ",
            "class C; function int f(); return foo[N].y; endfunction endclass endmodule\n",
            "module top; mid #(1, 2) a(); mid #(4, 5) b(); endmodule\n",
        ),
    ),
    (
        "an_upward_instance_array_index_written_in_a_class_body_selects_an_element_in_each_instance",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid #(int N = 1); class C; function int f(); return foo[N].y; endfunction endclass endmodule\n",
            "module p1; leaf foo[2](); mid #(1) m(); endmodule\n",
            "module p2; leaf foo[5](); mid #(4) m(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
        ),
    ),
    (
        "a_loop_generate_block_index_written_in_a_class_body_selects_an_iteration_in_each_instance",
        concat!(
            "module mid #(int N = 1, int S = 2); genvar i;\n",
            "  for (i = 0; i < S; i++) begin : g int v = i; end\n",
            "  class C; function int f(); return g[N].v; endfunction endclass endmodule\n",
            "module top; mid #(1, 2) a(); mid #(4, 5) b(); endmodule\n",
        ),
    ),
];

/// Programs both references refuse, and what name resolution says of each.
const REJECTED: &[(&str, &str, &[&str])] = &[
    (
        "ranged_enum_literal_conflicts_with_a_written_name",
        "module top; typedef enum {A[3], A2} E; endmodule\n",
        &["`A2` is already declared in this scope as an enum literal"],
    ),
    (
        "ranged_enum_literal_has_no_unsuffixed_name",
        "module top; typedef enum {A[3]} E; initial $display(A); endmodule\n",
        &["`A` is not declared"],
    ),
    (
        "inline_enum_return_literal_is_not_a_function_local",
        concat!(
            "module top; function enum {RED, BLUE} f(); return RED; endfunction\n",
            "initial $display(f.RED); endmodule\n",
        ),
        &["`RED` is not declared in `f`"],
    ),
    (
        "case_equality_selects_the_missing_name",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module child; wire z = l.q; endmodule\n",
            "module top; case (4'shf)\n",
            "  4'hf: begin : bad child c(); end\n",
            "  default: begin : unused leaf l(); child c(); end\n",
            "endcase endmodule\n",
        ),
        &["`l` is not declared", "(l.q)"],
    ),
    (
        "wire_in_one_parent",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; wire l; child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
        &["`l` is a net and has no member `q` (l.q in the instance `top.b.c`)"],
    ),
    (
        "nowhere",
        concat!(
            "module p1; child c(); endmodule\n",
            "module p2; child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = nowhere.q; endmodule\n",
        ),
        &["`nowhere` is not declared: no declaration in this scope, its enclosing scopes, `$unit`, a package import or an enclosing instance (nowhere.q)"],
    ),
    (
        "member_missing_in_one_parent",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module leaf2; wire r; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; leaf2 l(); child c(); endmodule\n",
            "module top; p1 a(); p2 b(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
        &["`q` is not declared in `l` (l.q in the instance `top.b.c`)"],
    ),
    (
        "three_parents",
        concat!(
            "module leaf; wire q; endmodule\n",
            "module p1; leaf l(); child c(); endmodule\n",
            "module p2; wire l; child c(); endmodule\n",
            "module p3; child c(); endmodule\n",
            "module top; p1 a(); p2 b(); p3 d(); endmodule\n",
            "module child; wire z; assign z = l.q; endmodule\n",
        ),
        &[
            "`l` is a net and has no member `q` (l.q in the instance `top.b.c`)",
            "`l` is not declared in the instance `top.d.c`: ",
        ],
    ),
    // "Once a component of the item name matches a structure, union, class
    // or covergroup object, no further upwards steps shall occur" (§23.8):
    // the path reached the `q` of the nearest `s`, a structure without `b`.
    (
        "upward_name_into_a_struct_past_a_struct_without_the_member",
        concat!(
            "module leafb; typedef struct packed {int a; int b;} q_t; q_t q; endmodule\n",
            "module leafa; typedef struct packed {int a;} q_t; q_t q; endmodule\n",
            "module user; wire [31:0] y; assign y = s.q.b; endmodule\n",
            "module mid; leafa s(); user u(); endmodule module top; mid m(); leafb s(); endmodule\n",
        ),
        &["`q` is a variable and has no member `b` (s.q.b)"],
    ),
    // The first name is found in the scopes of the module the name is
    // written in (§23.8 a)): the path is decided there, whatever an
    // enclosing instance declares of the name.
    (
        "first_name_of_the_module_itself_decides_the_path",
        concat!(
            "module leaf; reg [3:0] x; endmodule module none; endmodule\n",
            "module user; none s(); wire [3:0] y; assign y = s.x; endmodule\n",
            "module mid; user u(); endmodule module top; mid m(); leaf s(); endmodule\n",
        ),
        &["`x` is not declared in `s` (s.x)"],
    ),
    // A top-level instance with the name of a method built into every
    // object is what the name refers to in a method of a class (§23.8),
    // and it does not have the `len` of the string the method returns.
    (
        "top_level_instance_named_as_a_builtin_object_method",
        concat!(
            "module get_randstate; endmodule\n",
            "module top; class C; int x;\n",
            "  function void f(); x = get_randstate.len(); endfunction\n",
            "endclass C c = new; endmodule\n",
        ),
        &["`len` is not declared in `get_randstate` (get_randstate.len)"],
    ),
    // "The port expressions listed for the module instance shall be in the
    // same order as the ports listed in the module declaration" (§23.3.2.1):
    // an ordered connection past the last position of the header, an
    // expression or a blank, has no port to connect to.
    (
        "ordered_connection_past_the_ports",
        concat!(
            "module leaf(input logic a, input logic b); endmodule\n",
            "module top; logic x, y; leaf u(x, y, x); endmodule\n",
        ),
        &["`leaf` declares 2 ports; ordered connection 3 (`x`) has no port"],
    ),
    (
        "blank_ordered_connection_past_the_ports",
        concat!(
            "module leaf(input logic a, input logic b); endmodule\n",
            "module top; logic x, y; leaf u(x, y, ); endmodule\n",
        ),
        &["`leaf` declares 2 ports; ordered connection 3 (blank) has no port"],
    ),
    (
        "ordered_connection_to_an_element_without_ports",
        concat!(
            "module leaf; endmodule\n",
            "module top; logic x; leaf u(x); endmodule\n",
        ),
        &["`leaf` declares no ports; ordered connection 1 (`x`) has no port"],
    ),
    (
        "ordered_connection_past_an_empty_header_slot",
        concat!(
            "module leaf(, p); input p; endmodule\n",
            "module top; logic x, y, z; leaf u(x, y, z); endmodule\n",
        ),
        &["`leaf` declares 2 ports; ordered connection 3 (`z`) has no port"],
    ),
    // "The expression shall evaluate to one of the legal index values of the
    // array" (§23.6): an instance select that selects nothing names no
    // element. Each reference refuses it where it binds the name; the
    // resolver reports the index.
    (
        "instance_select_out_of_range",
        concat!(
            "module child; wire z; endmodule\n",
            "module top; child u[1:0](); wire y = u[2].z; endmodule\n",
        ),
        &["index 2 of instance array `u` is out of range: its elements are indexed from 0 to 1 (u[2].z)"],
    ),
    (
        "instance_select_by_a_parameter_and_below_zero",
        concat!(
            "module child; wire z; endmodule\n",
            "module top; parameter I = 3; child c[0:2](); wire y = c[I].z; wire v = c[-1].z; endmodule\n",
        ),
        &[
            "index 3 of instance array `c` is out of range: its elements are indexed from 0 to 2 (c[I].z)",
            "index -1 of instance array `c` is out of range: its elements are indexed from 0 to 2 (c[-1].z)",
        ],
    ),
    (
        "instance_select_out_of_range_in_one_instance",
        concat!(
            "module mid #(parameter N = 2); child u[1:0](); wire y = u[N].z; endmodule\n",
            "module top; mid #(.N(1)) m1(); mid #(.N(2)) m2(); endmodule\n",
            "module child; wire z; endmodule\n",
        ),
        &[
            "index 2 of instance array `u` is out of range: its elements are indexed from 0 to 1 (u[N].z in the instance `top.m2`)",
        ],
    ),
    // The index values of a loop generate block are those its genvar
    // assumed, none when the loop ran no iteration (§27.4).
    (
        "loop_generate_block_select_out_of_range",
        concat!(
            "module top;\n",
            "for (genvar i = 0; i < 2; i++) begin : b wire x; end\n",
            "for (genvar i = 1; i < 6; i = i + 2) begin : s wire x; end\n",
            "for (genvar i = 0; i < 0; i++) begin : n wire x; end\n",
            "initial $display(b[5].x, s[2].x, n[0].x); endmodule\n",
        ),
        &[
            "index 5 of loop generate block `b` is out of range: its blocks are indexed from 0 to 1 (b[5].x)",
            "index 2 of loop generate block `s` is out of range: its blocks are indexed 1, 3, 5 (s[2].x)",
            "index 0 of loop generate block `n` is out of range: the loop ran no iteration (n[0].x)",
        ],
    ),
    (
        "loop_generate_block_select_out_of_range_in_another_instance",
        concat!(
            "module mid; for (genvar i = 0; i < 2; i++) begin : b wire x; end endmodule\n",
            "module top; parameter I = 5; mid m(); wire y = m.b[I].x; endmodule\n",
        ),
        &[
            "index 5 of loop generate block `b` is out of range: its blocks are indexed from 0 to 1 (m.b[I].x)",
        ],
    ),
    (
        "instance_select_out_of_range_in_each_iteration",
        concat!(
            "module child; wire z; endmodule\n",
            "module top; child u[1:0]();\n",
            "for (genvar i = 0; i < 2; i++) begin : g wire y = u[i].z; wire w = u[i+2].z; end endmodule\n",
        ),
        &[
            "index 2 of instance array `u` is out of range: its elements are indexed from 0 to 1 (u[i+2].z in the generate block `top.g[0]`)",
        ],
    ),
    // An index of a loop generate block names one iteration of it, and what
    // the path reads after it is what that iteration declares (§23.6,
    // §27.4): an array the loop repeats with another extent in each
    // iteration.
    (
        "instance_array_in_a_loop_out_of_range_from_outside",
        concat!(
            "module child; wire z; endmodule\n",
            "module top;\n",
            "  for (genvar i = 1; i < 3; i++) begin : g child u[i-1:0](); end\n",
            "  wire y = g[2].u[1].z;\n",
            "  wire w = g[1].u[1].z;\n",
            "endmodule\n",
        ),
        &["index 1 of instance array `u` is out of range: its elements are indexed 0 (g[1].u[1].z)"],
    ),
    (
        "instance_array_in_a_loop_out_of_range_from_inside_the_loop",
        concat!(
            "module child; wire z; endmodule\n",
            "module top;\n",
            "  for (genvar i = 1; i <= 2; i++) begin : g child u[i-1:0]();\n",
            "    wire y = top.g[1].u[1].z;\n",
            "  end\n",
            "endmodule\n",
        ),
        &["index 1 of instance array `u` is out of range: its elements are indexed 0 (top.g[1].u[1].z in the generate block `top.g[1]`)"],
    ),
    (
        "loop_block_in_a_loop_out_of_range_from_outside",
        concat!(
            "module top;\n",
            "  for (genvar i = 0; i < 2; i++) begin : g\n",
            "    for (genvar j = 0; j < i + 1; j++) begin : h wire x; end\n",
            "  end\n",
            "  wire y = g[0].h[1].x;\n",
            "  wire w = g[1].h[0].x;\n",
            "endmodule\n",
        ),
        &["index 1 of loop generate block `h` is out of range: its blocks are indexed 0 (g[0].h[1].x)"],
    ),
    // A block of a loop generate construct declares its loop index and what
    // else it declares, nothing more (§23.6, §27.4), for a genvar declared
    // in the loop header as for one declared before the loop.
    (
        "loop_block_name_not_declared",
        concat!(
            "module top;\n",
            "  for (genvar i = 0; i < 2; i++) begin : g reg q; end\n",
            "  initial $display(g[1].nope);\n",
            "endmodule\n",
        ),
        &["`nope` is not declared in loop generate block `g` (g[1].nope)"],
    ),
    (
        "loop_block_over_a_genvar_declared_before_the_loop_name_not_declared",
        concat!(
            "module top;\n",
            "  genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g reg q; end\n",
            "  initial $display(g[1].nope);\n",
            "endmodule\n",
        ),
        &["`nope` is not declared in loop generate block `g` (g[1].nope)"],
    ),
    (
        "loop_index_select_out_of_range_over_a_genvar_declared_before_the_loop",
        concat!(
            "module top;\n",
            "  genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g reg q; end\n",
            "  initial $display(g[5].i);\n",
            "endmodule\n",
        ),
        &[
            "index 5 of loop generate block `g` is out of range: its blocks are indexed from 0 to 1 (g[5].i)",
        ],
    ),
    (
        "outer_loop_index_read_in_an_inner_block",
        concat!(
            "module top;\n",
            "  genvar i, j;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g\n",
            "    for (j = 0; j < 2; j = j + 1) begin : h reg q; end\n",
            "  end\n",
            "  initial $display(g[1].h[0].i);\n",
            "endmodule\n",
        ),
        &["`i` is not declared in loop generate block `h` (g[1].h[0].i)"],
    ),
    // Two nested loop generate constructs cannot use one genvar (§27.4): a
    // loop nested in the block of another over the same genvar, declaring
    // none of its own, is refused at its index. The generate blocks and the
    // conditionals between the two loops do not end the nesting, nor does a
    // single item of the loop around. Elaboration refuses that loop, so
    // name resolution also says its active scopes cannot be determined.
    (
        "nested_loops_over_one_genvar",
        concat!(
            "module top;\n",
            "  genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g\n",
            "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
            "  end\n",
            "endmodule\n",
        ),
        &[
            "cannot determine the active generate scopes for name lookup",
            "`i` is the index of an enclosing loop generate construct",
        ],
    ),
    (
        "nested_loops_over_one_genvar_with_a_conditional_between_them",
        concat!(
            "module top;\n",
            "  genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1) begin : g\n",
            "    if (1) begin : c\n",
            "      for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
            "    end\n",
            "  end\n",
            "endmodule\n",
        ),
        &[
            "cannot determine the active generate scopes for name lookup",
            "`i` is the index of an enclosing loop generate construct",
        ],
    ),
    (
        "nested_loops_over_one_genvar_without_a_block_around_the_inner_one",
        concat!(
            "module top;\n",
            "  genvar i;\n",
            "  for (i = 0; i < 2; i = i + 1)\n",
            "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
            "endmodule\n",
        ),
        &[
            "cannot determine the active generate scopes for name lookup",
            "`i` is the index of an enclosing loop generate construct",
        ],
    ),
    (
        "instance_array_in_a_loop_out_of_range_through_another_instance",
        concat!(
            "module child; wire z; endmodule\n",
            "module mid #(parameter N = 2);\n",
            "  for (genvar i = 1; i <= N; i++) begin : g child u[i-1:0](); end\n",
            "endmodule\n",
            "module top; mid #(.N(3)) m(); wire y = m.g[3].u[2].z; wire w = m.g[1].u[1].z; endmodule\n",
        ),
        &["index 1 of instance array `u` is out of range: its elements are indexed 0 (m.g[1].u[1].z)"],
    ),
    // The class a typedef names gives a class extending it no other member
    // (§8.26), and a typedef of a type that is no class is no base (§6.18).
    (
        "base_class_named_through_a_typedef_lacks_the_member",
        concat!(
            "class D; int m; endclass\n",
            "typedef D B;\n",
            "class X extends B; function int f(); return nope; endfunction endclass\n",
            "module top; X v; initial $display(v.f()); endmodule\n",
        ),
        &["`nope` is not declared"],
    ),
    (
        "typedef_of_a_type_that_is_no_class_as_a_base",
        concat!(
            "typedef int B;\n",
            "class X extends B; endclass\n",
            "module top; initial $display(1); endmodule\n",
        ),
        &["`B` is not a class and cannot be extended"],
    ),
    // A class that declares no constructor has an implicit `new` alone
    // (§8.7): another member the base lacks is reported after `super`.
    (
        "a_member_the_base_lacks_after_super",
        concat!(
            "class Base; endclass\n",
            "class Derived extends Base;\n",
            "  function new(); super.new(); endfunction\n",
            "  function int f(); return super.missing; endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial $display(d.f()); endmodule\n",
        ),
        &["`missing` is not declared in class `Base`"],
    ),
    // A method built into a string or into an enum value is a member of
    // neither a class nor an aggregate (§6.16, §6.19.5): called on a class
    // object, on a class whose base classes lack it too, on a packed struct
    // or on an enum value, each reference refuses it at the method, and a
    // string has no `strlen` or `puts` method (§6.16).
    (
        "string_method_on_a_class_object",
        concat!(
            "class C; int x; endclass\n",
            "module top; C c = new; int n; initial n = c.compare(c); endmodule\n",
        ),
        &["`c` is a variable and has no member `compare` (c.compare)"],
    ),
    (
        "enum_method_on_a_class_object",
        concat!(
            "class C; int x; endclass\n",
            "module top; C c = new; int n; initial n = c.next(); endmodule\n",
        ),
        &["`c` is a variable and has no member `next` (c.next)"],
    ),
    (
        "array_method_on_a_class_object",
        concat!(
            "class C; int x; endclass\n",
            "module top; C c = new; int n; initial n = c.size(); endmodule\n",
        ),
        &["`c` is a variable and has no member `size` (c.size)"],
    ),
    (
        "string_method_on_a_class_whose_bases_lack_it_too",
        concat!(
            "class B; int y; endclass\n",
            "class C extends B; int x; endclass\n",
            "module top; C c = new; int n; initial n = c.compare(c); endmodule\n",
        ),
        &["`c` is a variable and has no member `compare` (c.compare)"],
    ),
    (
        "string_method_on_a_packed_struct",
        concat!(
            "module top; typedef struct packed { int a; int b; } s_t;\n",
            "  s_t v; int n; initial n = v.compare(\"x\"); endmodule\n",
        ),
        &["`v` is a variable and has no member `compare` (v.compare)"],
    ),
    (
        "string_method_on_an_enum_value",
        concat!(
            "module top; typedef enum { red, green } color_t;\n",
            "  color_t c; int n; initial n = c.len(); endmodule\n",
        ),
        &["has no member `len`", "(c.len)"],
    ),
    (
        "strlen_on_a_string",
        "module top; string s; initial $display(s.strlen()); endmodule\n",
        &["`s` is a variable and has no member `strlen` (s.strlen)"],
    ),
    (
        "puts_on_a_string",
        "module top; string s; initial s.puts(\"x\"); endmodule\n",
        &["`s` is a variable and has no member `puts` (s.puts)"],
    ),
    (
        "puts_on_a_string_a_local_type_parameter_names",
        "module top; localparam type T = string; T s; initial s.puts(\"x\"); endmodule\n",
        &["`s` is a variable and has no member `puts` (s.puts)"],
    ),
    // A `super.new()` call is the first statement executed in a
    // constructor (§8.15): a call a statement precedes is reported at the
    // call, in the body of the constructor as in a block of it.
    (
        "a_super_new_after_a_statement_in_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  function new();\n",
            "    x = 1;\n",
            "    super.new();\n",
            "  endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial $display(d.x); endmodule\n",
        ),
        &["`super.new()` shall be the first statement executed"],
    ),
    (
        "a_super_new_without_a_list_after_a_statement_in_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  function new();\n",
            "    x = 1;\n",
            "    super.new;\n",
            "  endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial $display(d.x); endmodule\n",
        ),
        &["`super.new()` shall be the first statement executed"],
    ),
    (
        "a_super_new_after_a_statement_in_a_block_of_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  function new();\n",
            "    begin\n",
            "      x = 1;\n",
            "      super.new();\n",
            "    end\n",
            "  endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial $display(d.x); endmodule\n",
        ),
        &["`super.new()` shall be the first statement executed"],
    ),
    // A `super.new()` call in a method that is not a constructor (§8.15):
    // both references refuse a call a statement precedes, in a function as
    // in a task, with an argument list and without one, and in a block of
    // the method. The call first in such a method, which both references
    // accept, is among the disagreements below.
    (
        "a_super_new_after_a_statement_in_a_method_that_is_not_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  function void f();\n",
            "    x = 1;\n",
            "    super.new();\n",
            "  endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial d.f(); endmodule\n",
        ),
        &[
            "`super.new()` shall be the first statement executed in a constructor of the class `Derived`, and `f` is not a constructor",
        ],
    ),
    (
        "a_super_new_without_a_list_after_a_statement_in_a_method_that_is_not_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  function void f();\n",
            "    x = 1;\n",
            "    super.new;\n",
            "  endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial d.f(); endmodule\n",
        ),
        &[
            "`super.new()` shall be the first statement executed in a constructor of the class `Derived`, and `f` is not a constructor",
        ],
    ),
    (
        "a_super_new_after_a_statement_in_a_task_that_is_not_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  task t();\n",
            "    x = 1;\n",
            "    super.new();\n",
            "  endtask\n",
            "endclass\n",
            "module top; Derived d = new; initial d.t(); endmodule\n",
        ),
        &[
            "`super.new()` shall be the first statement executed in a constructor of the class `Derived`, and `t` is not a constructor",
        ],
    ),
    (
        "a_super_new_after_a_statement_in_a_block_of_a_method_that_is_not_a_constructor",
        concat!(
            "class Base; int id; endclass\n",
            "class Derived extends Base; int x;\n",
            "  function void f();\n",
            "    begin\n",
            "      x = 1;\n",
            "      super.new();\n",
            "    end\n",
            "  endfunction\n",
            "endclass\n",
            "module top; Derived d = new; initial d.f(); endmodule\n",
        ),
        &[
            "`super.new()` shall be the first statement executed in a constructor of the class `Derived`, and `f` is not a constructor",
        ],
    ),
    // A hierarchical name starts with an instance (IEEE 1800 §23.6, §23.8):
    // the name of an interface, of a module or of a program names its
    // definition, and no instance of it has that name here.
    (
        "interface_name_names_no_instance",
        concat!(
            "interface bus; logic x; endinterface\n",
            "module top; bus b(); int r = bus.x; endmodule\n",
        ),
        &["`bus` is not declared", "(bus.x)"],
    ),
    (
        "module_name_names_no_instance",
        concat!(
            "module m; int x; endmodule\n",
            "module top; m u(); int r = m.x; endmodule\n",
        ),
        &["`m` is not declared", "(m.x)"],
    ),
    (
        "program_name_names_no_instance",
        concat!(
            "program pg; int x; endprogram\n",
            "module top; pg p(); int r = pg.x; endmodule\n",
        ),
        &["`pg` is not declared", "(pg.x)"],
    ),
    // An upward name in a class body that no instance of the declaring
    // element finds is reported once, and one that only some of them find
    // in each that does not (IEEE 1800 §23.8). A class in a package or in
    // the compilation unit no instance encloses has `$root` alone to start
    // from. A simple name in a class does not reach an enclosing instance
    // (§23.9), and an enclosing instance the name of a built-in object
    // method (§18.13.3) resolves to is read without the method.
    (
        "an_upward_name_in_a_class_body_one_instance_cannot_find",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid; class C; function int f(); return foo.y; endfunction endclass C c = new; endmodule\n",
            "module pa; mid m(); leaf foo(); endmodule\n",
            "module pb; mid m(); endmodule\n",
            "module top; pa a(); pb b(); endmodule\n",
        ),
        &["`foo` is not declared in the instance `top.b.m`: "],
    ),
    (
        "an_upward_name_in_a_class_body_no_instance_finds",
        concat!(
            "module mid; class C; function int f(); return foo.y; endfunction endclass C c = new; endmodule\n",
            "module top; mid m(); endmodule\n",
        ),
        &["`foo` is not declared: "],
    ),
    (
        "an_upward_name_in_a_class_of_a_package",
        concat!(
            "package pk; class C; function int f(); return foo.y; endfunction endclass endpackage\n",
            "module leaf; int y = 5; endmodule\n",
            "module top; import pk::*; leaf foo(); pk::C c = new; initial $display(\"%0d\", c.f()); endmodule\n",
        ),
        &["`foo` is not declared: "],
    ),
    (
        "an_upward_name_in_a_class_of_the_compilation_unit",
        concat!(
            "class C; function int f(); return foo.y; endfunction endclass\n",
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo(); C c = new; initial $display(\"%0d\", c.f()); endmodule\n",
        ),
        &["`foo` is not declared: "],
    ),
    (
        "an_instance_enclosing_a_class_without_the_builtin_object_method",
        concat!(
            "module leaf; endmodule\n",
            "module mid; class C; function int f(); return get_randstate.len(); endfunction endclass C c = new; endmodule\n",
            "module top; mid m(); leaf get_randstate(); endmodule\n",
        ),
        &["`len` is not declared in `get_randstate` (get_randstate.len)"],
    ),
    (
        "a_simple_name_in_a_class_body_does_not_reach_an_enclosing_instance",
        concat!(
            "module mid; class C; function int f(); return z; endfunction endclass C c = new; endmodule\n",
            "module top; int z; mid m(); endmodule\n",
        ),
        &["`z` is not declared: "],
    ),
    // A member an instance beside a class does not declare is reported at
    // the member, in the class body as outside one.
    (
        "a_member_an_instance_beside_a_class_does_not_declare",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module top; leaf foo(); class C; function int f(); return foo.nosuch; endfunction endclass endmodule\n",
        ),
        &["`nosuch` is not declared in `foo`"],
    ),
    // An index written in a class body selects no element in one instance
    // of the element, which is named alone (§23.6).
    (
        "an_instance_array_index_written_in_a_class_body_selects_no_element_in_one_instance",
        concat!(
            "module leaf; int y = 5; endmodule\n",
            "module mid #(int N = 1, int S = 2); leaf foo[S](); ",
            "class C; function int f(); return foo[N].y; endfunction endclass endmodule\n",
            "module top; mid #(1, 2) a(); mid #(4, 3) b(); endmodule\n",
        ),
        &[
            "index 4 of instance array `foo` is out of range",
            "in the instance `top.b`",
        ],
    ),
];

/// Compiles the program, which is where Icarus Verilog elaborates it and
/// binds its names.
fn iverilog(source: &Path, work: &Path, index: usize) -> Result<(), String> {
    let compiled = Command::new("iverilog")
        .args(["-g2012", "-s", "top", "-o"])
        .arg(work.join(format!("case{index}.vvp")))
        .arg(source)
        .output()
        .map_err(|error| format!("iverilog: {error}"))?;
    if !compiled.status.success() {
        return Err(format!(
            "iverilog refused the program: {}",
            String::from_utf8_lossy(&compiled.stderr)
        ));
    }
    Ok(())
}

fn verilator(source: &Path) -> Result<(), String> {
    lint_with_verilator(source, &[])
}

fn verilator_strict(source: &Path) -> Result<(), String> {
    lint_with_verilator(source, &["-Werror-NONSTD"])
}

fn lint_with_verilator(source: &Path, warnings: &[&str]) -> Result<(), String> {
    let linted = Command::new("verilator")
        .args(["--lint-only", "--timing", "-Wno-fatal"])
        .args(warnings)
        .args(["--top-module", "top"])
        .arg(source)
        .output()
        .map_err(|error| format!("verilator: {error}"))?;
    if !linted.status.success() {
        return Err(format!(
            "verilator refused the program: {}",
            String::from_utf8_lossy(&linted.stderr)
        ));
    }
    Ok(())
}

/// The diagnostics of name resolution, one per line.
fn ours(program: &str) -> Result<Vec<String>, String> {
    let parsed = Language::SystemVerilog.parse(program);
    if !parsed.is_ok() {
        return Err(format!("the parser reports: {}", parsed.render("top.sv")));
    }
    Ok(Design::resolve_one("top.sv", program)
        .render()
        .lines()
        .map(str::to_owned)
        .collect())
}

/// Whether the verdict of a reference on a program is what is expected of
/// it: a program it accepts has no diagnostic expected, and one it refuses
/// has every expected fragment in its diagnostics.
fn verdict_as_expected<S: AsRef<str>>(verdict: &Result<(), String>, expected: &[S]) -> bool {
    match verdict {
        Ok(()) => expected.is_empty(),
        Err(diagnostics) => {
            !expected.is_empty()
                && expected
                    .iter()
                    .all(|fragment| diagnostics.contains(fragment.as_ref()))
        }
    }
}

/// Whether what name resolution says of a program is what is expected of
/// it: one diagnostic per expected fragment, each containing its fragment,
/// and never a parser error.
fn ours_as_expected<S: AsRef<str>>(ours: &Result<Vec<String>, String>, expected: &[S]) -> bool {
    match ours {
        Ok(diagnostics) => {
            diagnostics.len() == expected.len()
                && expected.iter().all(|fragment| {
                    diagnostics
                        .iter()
                        .any(|line| line.contains(fragment.as_ref()))
                })
        }
        Err(_) => false,
    }
}

/// With neither simulator: a reference's verdict is as expected when an
/// accepted program has no fragment expected and a refused one has every
/// fragment expected in its diagnostics, and nothing else is as expected.
#[test]
fn a_verdict_is_as_expected_only_when_it_says_what_is_expected_of_it() {
    let refused = Err("error: 'f' is a method of the class that is not static".to_owned());
    let none: &[&str] = &[];
    assert!(verdict_as_expected(&Ok(()), none));
    assert!(!verdict_as_expected(&Ok(()), &["not static"]));
    assert!(!verdict_as_expected(&refused, none));
    assert!(verdict_as_expected(&refused, &["not static"]));
    assert!(!verdict_as_expected(&refused, &["local"]));
    assert!(verdict_as_expected(&refused, &["error", "not static"]));
    assert!(!verdict_as_expected(&refused, &["error", "local"]));
    let owned = ["error".to_owned(), "not static".to_owned()];
    assert!(verdict_as_expected(&refused, &owned));
}

/// With neither simulator: what name resolution says of a program is as
/// expected when it reports one diagnostic per expected fragment, each
/// containing its fragment, and nothing else is, a parser error included.
#[test]
fn ours_is_as_expected_only_when_each_diagnostic_is_one_expected_fragment() {
    let x = "top.sv:1:1: error: `x`";
    let y = "top.sv:2:1: error: `y`";
    let reported = |lines: &[&str]| {
        Ok(lines
            .iter()
            .copied()
            .map(str::to_owned)
            .collect::<Vec<String>>())
    };
    let error = Err("the parser reports: top.sv:1:1: error: unexpected token".to_owned());
    let none: &[&str] = &[];
    assert!(ours_as_expected(&reported(&[]), none));
    assert!(!ours_as_expected(&reported(&[y]), none));
    assert!(!ours_as_expected(&reported(&[]), &["`x`"]));
    assert!(ours_as_expected(&reported(&[x]), &["`x`"]));
    assert!(!ours_as_expected(&reported(&[y]), &["`x`"]));
    assert!(ours_as_expected(&reported(&[x, y]), &["`x`", "`y`"]));
    assert!(!ours_as_expected(&reported(&[x, y]), &["`y`", "`z`"]));
    assert!(!ours_as_expected(&reported(&[x, y]), &["`x`"]));
    assert!(!ours_as_expected(&reported(&[x]), &["`x`", "`y`"]));
    assert!(!ours_as_expected(&error, none));
    assert!(!ours_as_expected(&error, &["`x`"]));
    let owned = ["`x`".to_owned(), "`y`".to_owned()];
    assert!(ours_as_expected(&reported(&[x, y]), &owned));
}

#[test]
fn the_references_and_iapyx_accept_the_same_names() {
    let references = references();
    let work = Scratch::new("iapyx-names", "accepted");
    let mut failures = Vec::new();
    for (index, (name, program)) in ACCEPTED.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("case {index} ({name}): {ours:?}");
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({name}): iapyx: {error}"));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            match (&reference, &ours) {
                (Ok(()), Ok(diagnostics)) if diagnostics.is_empty() => {}
                (Ok(()), Ok(diagnostics)) => failures.push(format!(
                    "case {index} ({name}) against {simulator} {version}: iapyx reports {diagnostics:?}"
                )),
                (Err(error), _) => failures.push(format!(
                    "case {index} ({name}): {simulator} {version} refused the program: {error}"
                )),
                (Ok(()), Err(_)) => {}
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Only top.live.c exists (§27.4–§27.5). Its upward search finds top.live.l
/// (§23.8). Icarus accepts this design and Verilator diagnoses the name.
#[test]
fn upward_lookup_from_a_live_generate_block_matches_icarus() {
    let program = concat!(
        "module leaf; wire q; endmodule\n",
        "module child; wire z = l.q; endmodule\n",
        "module top; localparam OFF = 0;\n",
        "  if (1) begin : live leaf l(); child c(); end\n",
        "  if (OFF) begin : dead child c(); end\n",
        "  for (genvar i=0; i<OFF; ++i) begin : empty_loop child c(); end\n",
        "endmodule\n",
    );
    assert_eq!(ours(program).unwrap(), Vec::<String>::new());
    let work = Scratch::new("iapyx-names", "active-generate");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for (name, _, version) in references() {
        if name == "iverilog" {
            iverilog(&source, work.path(), 0).unwrap();
        } else {
            let error = verilator(&source).expect_err("Verilator rejects the upward reference");
            assert!(error.contains("scope/variable: 'l'"), "{version}: {error}");
        }
    }
}

/// A hierarchical name whose first name is an instance is read in the
/// instance of the block it is written in (IEEE 1800 §27.5). In a block
/// that is not elaborated it is in no instance and nothing of its path is
/// checked, as for the upward reference of the same block. Icarus Verilog
/// 13.0 reads it so and accepts `foo.nosuch` there, through an instance
/// the lexical scopes find and through one an upward search finds; Verilator
/// 5.054 reads the member against the module and refuses it. In a block
/// that is elaborated both refuse it.
#[test]
fn a_member_through_an_instance_in_an_inactive_block_follows_icarus() {
    let in_the_block = concat!(
        "module leaf; int y = 5; endmodule\n",
        "module top; if (0) begin : g leaf foo(); int w = foo.nosuch; end endmodule\n",
    );
    let elaborated = in_the_block.replace("if (0)", "if (1)");
    let programs = [
        (in_the_block, false),
        (
            concat!(
                "module leaf; int y = 5; endmodule\n",
                "module top; leaf foo(); if (0) begin : g int w = foo.nosuch; end endmodule\n",
            ),
            false,
        ),
        (
            concat!(
                "module leaf; int y = 5; endmodule\n",
                "module mid; int w = foo.nosuch; endmodule\n",
                "module top; leaf foo(); if (0) begin : g mid m(); end endmodule\n",
            ),
            false,
        ),
        (elaborated.as_str(), true),
    ];
    let work = Scratch::new("iapyx-names", "inactive-block-member");
    for (index, (program, elaborated)) in programs.iter().enumerate() {
        let ours = ours(program).unwrap();
        if *elaborated {
            assert_eq!(ours.len(), 1, "case {index}: {ours:?}");
            assert!(
                ours[0].contains("`nosuch` is not declared in `foo`"),
                "case {index}: {ours:?}"
            );
        } else {
            assert!(ours.is_empty(), "case {index}: {ours:?}");
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in references() {
            if name == "iverilog" {
                let read = iverilog(&source, work.path(), index);
                if *elaborated {
                    let error = read.expect_err(
                        "Icarus Verilog refuses the member in a block that is elaborated",
                    );
                    assert!(error.contains("Unable to bind"), "{version}: {error}");
                } else {
                    read.unwrap_or_else(|error| {
                        panic!("Icarus Verilog {version} refuses the name in a block that is not elaborated: {error}")
                    });
                }
            } else {
                let error =
                    verilator(&source).expect_err("Verilator reads the member against the module");
                assert!(
                    error.contains("Can't find definition of 'nosuch' in dotted variable/method"),
                    "{version}: {error}"
                );
            }
        }
    }
}

/// "Within the generate block of a loop generate construct, there is an
/// implicit localparam declaration" of the name of the loop index variable,
/// and "It can be referenced with a hierarchical name" (§27.4). Icarus
/// Verilog 13.0 reads it so, for a genvar declared in the loop header and
/// for one declared before the loop: from the module, from a block of a
/// nested loop, upward from a child instance and in two loops over one
/// genvar. Verilator 5.054 refuses each name, so none of these programs can
/// be in `ACCEPTED`; the resolver follows the standard.
#[test]
fn a_loop_index_read_through_a_hierarchical_name_matches_icarus_and_the_standard() {
    let programs = [
        (
            concat!(
                "module top;\n",
                "  genvar i;\n",
                "  for (i = 0; i < 2; i = i + 1) begin : g reg q; end\n",
                "  initial $display(g[1].i);\n",
                "endmodule\n",
            ),
            "Can't find definition of 'i' in dotted variable/method",
        ),
        (
            concat!(
                "module top;\n",
                "  for (genvar i = 0; i < 2; i = i + 1) begin : g reg q; end\n",
                "  initial $display(g[1].i);\n",
                "endmodule\n",
            ),
            "Genvar 'i' used outside generate for loop",
        ),
        (
            concat!(
                "module top;\n",
                "  genvar i, j;\n",
                "  for (i = 0; i < 2; i = i + 1) begin : g\n",
                "    for (j = 0; j < 2; j = j + 1) begin : h reg q; end\n",
                "  end\n",
                "  initial $display(g[1].h[0].j, g[1].i);\n",
                "endmodule\n",
            ),
            "Can't find definition of 'j' in dotted variable/method",
        ),
        (
            concat!(
                "module child; integer y; initial y = g[1].i; endmodule\n",
                "module top;\n",
                "  genvar i;\n",
                "  for (i = 0; i < 2; i = i + 1) begin : g child c(); reg q; end\n",
                "endmodule\n",
            ),
            "Can't find definition of 'i' in dotted variable/method",
        ),
        (
            concat!(
                "module top;\n",
                "  genvar i;\n",
                "  for (i = 0; i < 2; i = i + 1) begin : g reg q; end\n",
                "  for (i = 2; i < 4; i = i + 1) begin : k reg q; end\n",
                "  initial $display(g[0].i, k[3].i);\n",
                "endmodule\n",
            ),
            "Can't find definition of 'i' in dotted variable/method",
        ),
    ];
    let work = Scratch::new("iapyx-names", "loop-index");
    for (index, (program, verilator_says)) in programs.iter().enumerate() {
        let ours = ours(program).unwrap();
        assert!(ours.is_empty(), "case {index}: {ours:?}");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in references() {
            if name == "iverilog" {
                iverilog(&source, work.path(), index).unwrap_or_else(|error| {
                    panic!(
                        "Icarus Verilog {version} refuses the loop index read through its block: {error}"
                    )
                });
            } else {
                let error = verilator(&source)
                    .expect_err("Verilator refuses the loop index read through its block");
                assert!(error.contains(verilator_says), "{version}: {error}");
            }
        }
    }
}

/// A block of a loop generate construct that declares its loop index by
/// name declares the name twice, the block holding "an implicit localparam
/// declaration" of it (§27.4). The resolver reports the declaration of the
/// block, for a genvar declared in the loop header and for one declared
/// before the loop. Icarus Verilog 13.0 accepts both programs. Verilator
/// 5.054 refuses each for a reason of its own, neither being the standard's:
/// the duplicate, after which it ends in an internal fault, in the header
/// form, and `Non-genvar used in generate for` in the other, where it reads
/// the `reg` of the block as the loop index.
#[test]
fn a_block_declaring_its_loop_index_by_name_is_reported_where_the_references_disagree() {
    let programs = [
        (
            concat!(
                "module top;\n",
                "  for (genvar i = 0; i < 2; i = i + 1) begin : g\n",
                "    reg i;\n",
                "  end\n",
                "endmodule\n",
            ),
            &[
                "Duplicate declaration of signal: 'i'",
                "Verilator internal fault",
            ][..],
        ),
        (
            concat!(
                "module top;\n",
                "  genvar i;\n",
                "  for (i = 0; i < 2; i = i + 1) begin : g\n",
                "    reg i;\n",
                "  end\n",
                "endmodule\n",
            ),
            &["Non-genvar used in generate for: 'i'"][..],
        ),
    ];
    let work = Scratch::new("iapyx-names", "loop-index-declared-twice");
    for (index, (program, verilator_says)) in programs.iter().enumerate() {
        let ours = ours(program).unwrap();
        assert_eq!(ours.len(), 1, "case {index}: {ours:?}");
        assert!(
            ours[0].contains("`i` is already declared in this scope as a genvar"),
            "case {index}: {ours:?}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in references() {
            if name == "iverilog" {
                iverilog(&source, work.path(), index).unwrap_or_else(|error| {
                    panic!("Icarus Verilog {version} refuses the block declaring its loop index: {error}")
                });
            } else {
                let error = verilator(&source)
                    .expect_err("Verilator refuses the block declaring its loop index");
                for fragment in *verilator_says {
                    assert!(
                        error.contains(fragment),
                        "{version}: {fragment:?} is not in {error}"
                    );
                }
            }
        }
    }
}

/// "It is not possible to have two nested loop generate constructs that use
/// the same genvar" (§27.4): the nesting is a property of the source, so
/// name resolution reports a loop nested in a loop of no iteration as any
/// other, for a genvar declared before the loop around it and for one the
/// header of that loop declares. Elaboration refuses the loop around, so
/// the resolver also says that its active scopes cannot be determined.
/// Verilator 5.054 refuses each program at the loop around, after its
/// `Unsupported` report, and Icarus Verilog 13.0 accepts each: the loop
/// around runs no iteration, so it never reads the nested one.
#[test]
fn a_nested_loop_over_one_genvar_in_a_loop_of_no_iteration_is_refused_as_verilator_refuses_it() {
    let references = references();
    let work = Scratch::new("iapyx-names", "nested-loop-no-iteration");
    for (index, (program, expected)) in [
        (
            concat!(
                "module top;\n",
                "  genvar i;\n",
                "  for (i = 0; i < 0; i = i + 1) begin : g\n",
                "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
                "  end\n",
                "endmodule\n",
            ),
            &[
                "top.sv:3:8: error: cannot determine the active generate scopes for name lookup",
                "top.sv:4:10: error: `i` is the index of an enclosing loop generate construct: two \
                 nested loop generate constructs cannot use the same genvar",
            ][..],
        ),
        (
            concat!(
                "module top;\n",
                "  for (genvar i = 0; i < 0; i = i + 1) begin : g\n",
                "    for (i = 0; i < 2; i = i + 1) begin : h reg q; end\n",
                "  end\n",
                "endmodule\n",
            ),
            &[
                "top.sv:2:8: error: cannot determine the active generate scopes for name lookup",
                "top.sv:3:10: error: `i` is the index of an enclosing loop generate construct: two \
                 nested loop generate constructs cannot use the same genvar",
            ][..],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let ours = ours(program).unwrap();
        assert_eq!(ours, expected, "case {index}");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in &references {
            if *name == "iverilog" {
                iverilog(&source, work.path(), index).unwrap_or_else(|error| {
                    panic!(
                        "Icarus Verilog {version} refuses a nested loop in a loop of no iteration: {error}"
                    )
                });
            } else {
                let error = verilator(&source).expect_err("Verilator refuses the nested loop");
                assert!(
                    error.contains("For loop doesn't have genvar index, or is malformed"),
                    "{version}: {error}"
                );
            }
        }
    }
}

/// The enclosing instance gives x a struct type (§6.20.3, §23.8). Neither
/// reference binds the upward name, even when every reader has the field.
#[test]
fn an_upward_value_with_a_struct_type_follows_the_standard() {
    let program = concat!(
        "typedef struct packed {int a;} s_t;\n",
        "module mid #(type T = int); T x; leaf l(); endmodule\n",
        "module leaf; int y = x.a; endmodule\n",
        "module top; mid #(s_t) good(); endmodule\n",
    );
    assert_eq!(ours(program).unwrap(), Vec::<String>::new());
    let work = Scratch::new("iapyx-names", "upward-type-parameter");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for (name, _, version) in references() {
        if name == "iverilog" {
            let error = iverilog(&source, work.path(), 0).unwrap_err();
            assert!(
                error.contains("Unable to bind wire/reg/memory `x.a' in `top.good.l'"),
                "{version}: {error}"
            );
        } else {
            let error = verilator(&source).unwrap_err();
            assert!(error.contains("scope/variable: 'x'"), "{version}: {error}");
        }
    }
}

/// A class declared in an element two parents instantiate searches an
/// upward name in each of them (IEEE 1800 §23.8). The parent that lacks the
/// name is the instance Icarus Verilog reports, as it does outside a class.
#[test]
fn an_upward_name_in_a_class_body_one_instance_cannot_find_names_it_as_icarus_does() {
    let program = concat!(
        "module leaf; int y = 5; endmodule\n",
        "module mid; class C; function int f(); return foo.y; endfunction endclass C c = new; endmodule\n",
        "module pa; mid m(); leaf foo(); endmodule\n",
        "module pb; mid m(); endmodule\n",
        "module top; pa a(); pb b(); endmodule\n",
    );
    let said = ours(program).unwrap();
    assert!(
        said.len() == 1 && said[0].contains("`foo` is not declared in the instance `top.b.m`: "),
        "{said:?}"
    );
    let work = Scratch::new("iapyx-names", "class-upward-instance");
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "iverilog")
    else {
        return;
    };
    let error = iverilog(&source, work.path(), 0).expect_err("Icarus Verilog refuses the name");
    assert!(
        error.contains("Unable to bind wire/reg/memory `foo.y' in `top.b.m.C.f'"),
        "{version}: {error}"
    );
}

/// Icarus Verilog 13.0 reads no nested class, no method declared outside
/// its class, no parameterized class and no constraint, and it stops with
/// an assertion failure on a class declared in a generate block, so Verilator
/// 5.054 is the one reference for an upward name (IEEE 1800 §23.8) read
/// from a class declared in each of those places. It reads no interface
/// port either: a generic interface port read in a class body has the
/// interface of its connection in each instance of the element that
/// declares the class (§25.3.3), and a member the interface of one
/// connection lacks is reported in that instance.
#[test]
fn an_upward_name_in_a_class_body_agrees_with_verilator() {
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "nested_class",
            concat!(
                "module mid; class C; class D; function int f(); return foo.y; endfunction endclass endclass C c = new; endmodule\n",
                "module top; mid m(); leaf foo(); endmodule\n",
                "module leaf; int y = 5; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "method_declared_outside_the_class",
            concat!(
                "module mid; class C; extern function int f(); endclass\n",
                "  function int C::f(); return foo.y; endfunction C c = new; endmodule\n",
                "module top; mid m(); leaf foo(); endmodule\n",
                "module leaf; int y = 5; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "parameterized_class",
            concat!(
                "module mid; class C #(int W = 1); function int f(); return foo.y; endfunction endclass C c = new; endmodule\n",
                "module top; mid m(); leaf foo(); endmodule\n",
                "module leaf; int y = 5; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "constraint",
            concat!(
                "module mid; class C; rand int x; constraint k { x > foo.y; } endclass C c = new; endmodule\n",
                "module top; mid m(); leaf foo(); endmodule\n",
                "module leaf; int y = 5; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "class_declared_in_a_live_generate_block",
            concat!(
                "module leaf; int y = 5; endmodule\n",
                "module sub; if (1) begin : g class C; function int f(); return foo.y; endfunction endclass end endmodule\n",
                "module top; sub s(); leaf foo(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "generic_interface_port_connected",
            concat!(
                "interface bus; int x = 8; endinterface\n",
                "module mid(interface ib); class C; function int f(); return ib.x; endfunction endclass C c = new; endmodule\n",
                "module top; bus b(); mid m(b); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "generic_interface_port_connected_to_an_interface_without_the_member",
            concat!(
                "interface bus; int x = 8; endinterface interface bare; int w; endinterface\n",
                "module mid(interface ib); class C; function int f(); return ib.x; endfunction endclass C c = new; endmodule\n",
                "module top; bus b(); mid m(b); bare n(); mid m2(n); endmodule\n",
            ),
            &[
                "Can't find definition of 'x' in dotted variable/method: 'ib.x'",
                "In instance 'top.m2'",
            ],
            &["`x` is not declared in interface `bare` (ib.x in the instance `top.m2`)"],
        ),
    ];
    check_with_verilator("class-upward", programs);
}

/// A class declared in a generate block that is not elaborated is read in
/// no instance: only the selected block of a conditional generate construct
/// is instantiated (IEEE 1800 §27.5), so the name written there is searched
/// nowhere and reported in none, as the resolver does outside a class.
/// Verilator 5.054 reads the name and refuses it. Icarus Verilog 13.0 stops
/// with an assertion failure on the program and gives no verdict.
#[test]
fn a_class_in_a_generate_block_that_is_not_elaborated_follows_the_standard() {
    let program = concat!(
        "module top;\n",
        "  if (0) begin : dead class C; function int f(); return nosuch.y; endfunction endclass end\n",
        "endmodule\n",
    );
    assert_eq!(ours(program).unwrap(), Vec::<String>::new());
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let work = Scratch::new("iapyx-names", "class-upward-dead-block");
    let source = work.path().join("case0.sv");
    fs::write(&source, program).expect("the source");
    let error = verilator(&source).expect_err("Verilator refuses the name");
    assert!(
        error.contains("Can't find definition of scope/variable: 'nosuch'"),
        "{version}: {error}"
    );
}

/// An upward name and what each reference says of it: the fragments of its
/// refusal, or none when the reference accepts the program.
struct Upward<'a> {
    name: &'a str,
    program: &'a str,
    icarus: &'a [&'a str],
    verilator: &'a [&'a str],
}

/// The upward search of the first name of a path goes on through the
/// enclosing scopes until every name of the path is matched (§23.8 b), c)).
/// In each program `user`, under `mid` under `top`, reads a path from `s`;
/// `mid` has an `s` without what the path reads after it, and a scope
/// around has one with it. Icarus Verilog 13.0 and Verilator 5.054 stop at
/// the first `s`: each refuses the instance, the generate block, the
/// top-level instance and the second parent. Icarus Verilog alone reads on
/// past a net and past an instance to a task, as the standard does. The
/// resolver follows the standard and reads the path in each;
/// `docs/name-resolution-coverage.md` records what each reference says.
#[test]
fn an_upward_name_goes_on_past_a_scope_that_lacks_the_rest_of_the_path_follows_the_standard() {
    let programs = [
        Upward {
            name: "an instance without the member",
            program: concat!(
                "module leaf; reg [3:0] x; endmodule module none; endmodule\n",
                "module user; wire [3:0] y; assign y = s.x; endmodule\n",
                "module mid; none s(); user u(); endmodule module top; mid m(); leaf s(); endmodule\n",
            ),
            icarus: &["Unable to bind wire/reg/memory `s.x' in `top.m.u'"],
            verilator: &["Can't find definition of 'x' in dotted variable/method: 's.x'"],
        },
        Upward {
            name: "an instance in the generate block around the name",
            program: concat!(
                "module leaf; reg [3:0] x; endmodule module none; endmodule\n",
                "module user; wire [3:0] y; assign y = s.x; endmodule\n",
                "module mid; if (1) begin : g none s(); user u(); end endmodule\n",
                "module top; mid m(); leaf s(); endmodule\n",
            ),
            icarus: &["Unable to bind wire/reg/memory `s.x' in `top.m.g.u'"],
            verilator: &["Can't find definition of 'x' in dotted variable/method: 's.x'"],
        },
        Upward {
            name: "a top-level instance",
            program: concat!(
                "module leaf; reg [3:0] x; endmodule module none; endmodule\n",
                "module user; wire [3:0] y; assign y = s.x; endmodule\n",
                "module mid; none s(); user u(); endmodule module top; mid m(); endmodule\n",
                "module s; reg [3:0] x; endmodule\n",
            ),
            icarus: &["Unable to bind wire/reg/memory `s.x' in `top.m.u'"],
            verilator: &["Can't find definition of 'x' in dotted variable/method: 's.x'"],
        },
        Upward {
            name: "the instance of a second parent",
            program: concat!(
                "module leaf; reg [3:0] x; endmodule module none; endmodule\n",
                "module user; wire [3:0] y; assign y = s.x; endmodule\n",
                "module p1; leaf s(); user u(); endmodule module p2; none s(); user u(); endmodule\n",
                "module top; p1 a(); p2 b(); leaf s(); endmodule\n",
            ),
            icarus: &["Unable to bind wire/reg/memory `s.x' in `top.b.u'"],
            verilator: &["Can't find definition of 'x' in dotted variable/method: 's.x'"],
        },
        Upward {
            name: "a net",
            program: concat!(
                "module leaf; reg [3:0] x; endmodule\n",
                "module mid; wire s; user u(); endmodule\n",
                "module user; wire [3:0] y; assign y = s.x; endmodule module top; mid m(); leaf s(); endmodule\n",
            ),
            icarus: &[],
            verilator: &["Can't find definition of scope/variable: 's'"],
        },
        Upward {
            name: "an instance without the task",
            program: concat!(
                "module leaf; task t; $display(\"t\"); endtask endmodule module none; endmodule\n",
                "module user; initial s.t; endmodule\n",
                "module mid; none s(); user u(); endmodule module top; mid m(); leaf s(); endmodule\n",
            ),
            icarus: &[],
            verilator: &["Can't find definition of 't' in dotted task/function: 's.t'"],
        },
    ];
    let work = Scratch::new("iapyx-names", "upward-onward");
    for (index, upward) in programs.iter().enumerate() {
        let Upward {
            name,
            program,
            icarus: refused_by_icarus,
            verilator: refused_by_verilator,
        } = upward;
        assert_eq!(ours(program).unwrap(), Vec::<String>::new(), "{name}");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (simulator, _, version) in references() {
            let verdict = if simulator == "iverilog" {
                iverilog(&source, work.path(), index)
            } else {
                verilator(&source)
            };
            let expected = if simulator == "iverilog" {
                refused_by_icarus
            } else {
                refused_by_verilator
            };
            assert!(
                verdict_as_expected(&verdict, expected),
                "{name}: {simulator} {version} says {verdict:?}, not {expected:?}; \
                 update docs/name-resolution-coverage.md if the reference changed"
            );
        }
    }
}

/// A path that reached a class object after its first name takes no further
/// upward step, whatever scope the path fails in behind the object (§23.8
/// b)). In each program `user`, under `mid` under `top`, reads
/// `s.h.a.<member>.P`: `mid` instantiates `near s()`, whose `h` is a class
/// handle whose virtual interface `a` has a `member` without `P`, and `top`
/// instantiates `far s()`, whose `h`, `a` and `member` are instances that
/// reach the `P` of `leaf`. Verilator 5.054 refuses the modport at `P`, as
/// the resolver does. It reads the function as a call and refuses a member
/// of its result, and it stops with an internal error on the generate
/// block: neither is a verdict on the rule, which the standard decides.
/// Icarus Verilog 13.0 reads no virtual interface property of a class, so
/// it gives no verdict. Without `near s()` in `mid` the path is read from
/// the `s` of `top`: the resolver and Verilator accept it.
#[test]
fn a_path_that_reached_a_class_object_takes_no_further_upward_step_follows_the_standard() {
    fn program(interface: &str, inner: &str, member: &str, near: bool) -> String {
        format!(
            "interface bus; int n; modport mp(input n); {interface} endinterface\n\
             class Box; virtual bus a; endclass\n\
             module near; Box h = new; endmodule module leaf; int P = 3; endmodule\n\
             module inner; leaf mp(); {inner} endmodule\n\
             module outer; inner a(); endmodule module far; outer h(); endmodule\n\
             module user; initial #1 $display(\"%0d\", s.h.a.{member}.P); endmodule\n\
             module mid; {} user u(); endmodule module top; mid m(); far s(); endmodule\n",
            if near { "near s();" } else { "" }
        )
    }
    let cases = [
        (
            "a modport of the interface",
            "",
            "",
            "mp",
            "Member 'P' not found in interface 'bus'",
            "`mp` is a modport and has no member `P` (s.h.a.mp.P)",
        ),
        (
            "a function of the interface",
            "function void fn(); endfunction ",
            "leaf fn(); ",
            "fn",
            "Member selection of non-struct/union object 'METHODCALL 'fn''",
            "`P` is not declared in `fn` (s.h.a.fn.P)",
        ),
        (
            "a generate block of the interface",
            "if (1) begin : gb int q; end ",
            "leaf gb(); ",
            "gb",
            "Internal Error",
            "`P` is not declared in generate block `gb` (s.h.a.gb.P)",
        ),
    ];
    let work = Scratch::new("iapyx-names", "class-object-upward");
    for (index, (name, interface, inner, member, verilator_says, reported)) in
        cases.iter().enumerate()
    {
        let nearest = program(interface, inner, member, true);
        assert!(
            ours_as_expected(&ours(&nearest), &[reported]),
            "{name}: {:?}",
            ours(&nearest)
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &nearest).unwrap();
        for (simulator, _, version) in references() {
            let verdict = if simulator == "iverilog" {
                iverilog(&source, work.path(), index)
            } else {
                verilator(&source)
            };
            let expected: &[&str] = if simulator == "iverilog" {
                &["syntax error"]
            } else {
                &[verilator_says]
            };
            assert!(
                verdict_as_expected(&verdict, expected),
                "{name}: {simulator} {version} says {verdict:?}, not {expected:?}; \
                 update docs/name-resolution-coverage.md if the reference changed"
            );
        }
        // Without the instance that holds the class object, the nearest `s`
        // is the one of `top`, which reads the whole path.
        let far = program(interface, inner, member, false);
        assert_eq!(
            ours(&far).unwrap(),
            Vec::<String>::new(),
            "{name}: without `near s()`"
        );
        fs::write(&source, &far).unwrap();
        for (simulator, _, version) in references() {
            let verdict = if simulator == "iverilog" {
                iverilog(&source, work.path(), index)
            } else {
                verilator(&source)
            };
            let expected: &[&str] = if simulator == "iverilog" {
                &["syntax error"]
            } else {
                &[]
            };
            assert!(
                verdict_as_expected(&verdict, expected),
                "{name}: without `near s()`: {simulator} {version} says {verdict:?}"
            );
        }
    }
}

/// A net or a variable is declared before it is used, wherever the use is
/// (§6.5). Icarus Verilog follows the clause and refuses each program.
/// Verilator 5.054 reads a name as visible in its whole scope and accepts
/// them, so none of them can be in `REJECTED`.
#[test]
fn use_before_declaration_matches_icarus_and_the_standard() {
    let programs = [
        "module top;\n  assign z = 1;\n  wire z;\nendmodule\n",
        "module top;\n  initial v = 1;\n  int v;\nendmodule\n",
        concat!(
            "task t;\n  int x;\n  x = 5 + b;\nendtask\n",
            "bit b;\n",
            "module top; initial t; endmodule\n",
        ),
    ];
    let work = Scratch::new("iapyx-names", "declaration-order");
    for (index, program) in programs.iter().enumerate() {
        let ours = ours(program).unwrap();
        assert_eq!(ours.len(), 1, "case {index}: {ours:?}");
        assert!(
            ours[0].contains("is used before its declaration"),
            "case {index}: {ours:?}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in references() {
            if name == "iverilog" {
                let error = iverilog(&source, work.path(), index)
                    .expect_err("Icarus Verilog refuses the use before the declaration");
                assert!(error.contains("error:"), "{version}: {error}");
            } else {
                verilator(&source).unwrap_or_else(|error| {
                    panic!("Verilator {version} refuses the program, as §6.5 requires; update docs/name-resolution-coverage.md: {error}")
                });
            }
        }
    }
}

/// An implicit net (IEEE 1800 §6.10; IEEE 1364-2005 §4.5): an identifier
/// used in a port connection, in a terminal of a gate or on the left of a
/// continuous assignment, which nothing declares, declares a net there.
/// Icarus Verilog 13.0 and Verilator 5.054 accept each of these programs,
/// Verilator 5.054 with a warning of the implicit net, and so does the
/// resolver, which declares the net in the scope the identifier is written
/// in. Verilator 5.054 reads no checker, so the checker connection is its
/// probe alone.
#[test]
fn implicit_nets_match_the_references() {
    check_typed(
        "implicit-nets",
        &[
            Typed {
                name: "the_left_of_a_continuous_assignment",
                program: "module top; assign x = 1; initial $display(x); endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_connection_by_name",
                program: concat!(
                    "module leaf(input p); endmodule\n",
                    "module top; leaf u(.p(x)); assign x = 1; endmodule\n"
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_connection_by_position",
                program: concat!(
                    "module leaf(input p); endmodule\n",
                    "module top; assign x = 1; leaf u(x); endmodule\n"
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "an_output_port_connection",
                program: concat!(
                    "module leaf(output p); assign p = 1; endmodule\n",
                    "module top; leaf u(.p(x)); initial $display(x); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "the_terminals_of_a_gate",
                program: "module top; and g(x, a, b); assign a = 1, b = 1; endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_concatenation_on_the_left",
                program: "module top; assign {x, y} = 2'b10; initial $display(x, y); endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_concatenation_in_a_connection",
                program: concat!(
                    "module leaf(input [1:0] p); endmodule\n",
                    "module top; leaf u({x, y}); initial $display(x, y); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_select_beside_a_simple_name_in_a_concatenation",
                program: concat!(
                    "module top; wire [1:0] y; assign {y[1], x} = 2'b10;",
                    " initial $display(x); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_generate_block_read_from_within",
                program: concat!(
                    "module top; if (1) begin : g assign x = 1;",
                    " initial $display(x); end endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_connection_then_an_assignment",
                program: concat!(
                    "module leaf(input p); endmodule\n",
                    "module top; leaf u(.p(x)); assign x = 1; endmodule\n"
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "two_assignments_to_one_net",
                program: "module top; assign x = 1; assign x = 2; initial $display(x); endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_block_and_the_module_each_their_own_net",
                program: concat!(
                    "module top; if (1) begin : g assign x = 1;",
                    " initial $display(\"g\", x); end assign x = 2;",
                    " initial $display(\"top\", x); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "resetall_after_default_nettype_none",
                program: concat!(
                    "`default_nettype none\nmodule a; wire x; assign x = 1; endmodule\n",
                    "`resetall\nmodule top; assign y = 1; initial $display(y); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_module_of_the_same_name",
                program: concat!(
                    "module x; endmodule\n",
                    "module top; assign x = 1; initial $display(x); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "an_escaped_identifier",
                program: concat!(
                    "module top;\n",
                    "  assign \\x = 1;\n",
                    "  initial $display(\\x );\n",
                    "endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "an_interface_body",
                program: concat!(
                    "interface ibus; assign x = 1; endinterface\n",
                    "module top; ibus i(); initial $display(i.x); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_program_body",
                program: concat!(
                    "program p; assign x = 1; initial $display(x); endprogram\n",
                    "module top; p p1(); endmodule\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_checker_connection",
                program: concat!(
                    "checker c(input logic a); endchecker\n",
                    "module top; c ck(x); endmodule\n",
                ),
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
        ],
    );
}

/// No implicit net is declared outside the three positions of §6.10, nor
/// under `default_nettype none`. Icarus Verilog 13.0 and Verilator 5.054
/// refuse each program, and the resolver reports the name they refuse.
#[test]
fn implicit_nets_the_references_refuse_are_refused() {
    let forbidden = "` is not declared, and `default_nettype none` forbids an implicit net";
    check_typed(
        "no-implicit-net",
        &[
            Typed {
                name: "default_nettype_none_on_the_left",
                program: "`default_nettype none\nmodule top; assign x = 1; endmodule\n",
                iverilog: "Net x is not defined in this context",
                verilator: "implicit disabled with `default_nettype",
                ours: &[forbidden],
            },
            Typed {
                name: "default_nettype_none_in_a_connection",
                program: concat!(
                    "`default_nettype none\n",
                    "module leaf(input p); endmodule\n",
                    "module top; leaf u(.p(x)); endmodule\n",
                ),
                iverilog: "Unable to bind wire/reg/memory `x'",
                verilator: "implicit disabled with `default_nettype",
                ours: &[forbidden],
            },
            Typed {
                name: "a_dot_name_connection",
                program: concat!(
                    "module leaf(input x); endmodule\n",
                    "module top; leaf u(.x); endmodule\n",
                ),
                iverilog: "Unable to bind wire/reg/memory `x'",
                verilator: "Can't find definition of variable: 'x'",
                ours: &["`x` is not declared"],
            },
            Typed {
                name: "a_wildcard_connection",
                program: concat!(
                    "module leaf(input p); endmodule\n",
                    "module top; leaf u(.*); endmodule\n"
                ),
                iverilog: "Wildcard named port connection (.*) did not find",
                verilator: "Can't find definition of variable: 'p'",
                ours: &["`.*` finds no `p` in scope"],
            },
            Typed {
                name: "a_procedural_assignment",
                program: "module top; initial x = 1; endmodule\n",
                iverilog: "Could not find variable ``x''",
                verilator: "Can't find definition of variable: 'x'",
                ours: &["`x` is not declared"],
            },
            Typed {
                name: "a_procedural_continuous_assignment",
                program: "module top; initial assign x = 1; endmodule\n",
                iverilog: "Could not find variable ``x''",
                verilator: "Can't find definition of variable: 'x'",
                ours: &["`x` is not declared"],
            },
            Typed {
                name: "a_hierarchical_name_on_the_left",
                program: "module top; assign top.x = 1; endmodule\n",
                iverilog: "Net top.x is not defined in this context",
                verilator: "Can't find definition of 'x' in dotted variable/method: 'top.x'",
                ours: &["`x` is not declared in `top`"],
            },
            Typed {
                name: "a_select_of_an_undeclared_name_on_the_left",
                program: "module top; assign x[0] = 1; endmodule\n",
                iverilog: "is not defined in this context",
                verilator: "Illegal bit or array select",
                ours: &["`x` is not declared"],
            },
        ],
    );
}

/// Where the references disagree about an implicit net, the resolver
/// follows the standard. The net is declared where its identifier stands
/// in one of the three positions (§6.10), so a use before that is a use
/// before its declaration (§6.5): Icarus Verilog 13.0 refuses each and
/// Verilator 5.054 accepts it, reading a name as visible in its whole
/// scope. The net belongs to the scope the identifier is written in, a
/// generate block included (§23.6): Icarus Verilog 13.0 reads it there and
/// refuses the name from outside the block, where Verilator 5.054 declares
/// it in the module instead, refuses `g.x` and reads it from outside.
#[test]
fn implicit_nets_where_the_references_disagree_follow_the_standard() {
    check_typed(
        "implicit-net-order",
        &[
            Typed {
                name: "a_use_before_the_assignment_that_declares_the_net",
                program: "module top; assign y = x; assign x = 1; initial $display(y); endmodule\n",
                iverilog: "declaration after use",
                verilator: "",
                ours: &["top.sv:1:24: error: `x` is used before its declaration: the net is declared at 1:34"],
            },
            Typed {
                name: "a_declaration_after_the_assignment",
                program: "module top; assign x = 1; wire x; endmodule\n",
                iverilog: "declaration after use",
                verilator: "",
                ours: &["top.sv:1:20: error: `x` is used before its declaration: the net is declared at 1:32"],
            },
            Typed {
                name: "a_net_of_a_generate_block_read_from_outside",
                program: concat!(
                    "module top; if (1) begin : g assign x = 1; end",
                    " assign w = x; endmodule\n",
                ),
                iverilog: "Unable to bind wire/reg/memory `x' in `top'",
                verilator: "",
                ours: &["top.sv:1:59: error: `x` is not declared"],
            },
            Typed {
                name: "a_net_of_a_single_item_read_from_outside",
                program: "module top; if (1) assign x = 1; initial $display(x); endmodule\n",
                iverilog: "Unable to bind wire/reg/memory `x' in `top'",
                verilator: "",
                ours: &["`x` is not declared"],
            },
            Typed {
                name: "a_net_of_a_generate_block_read_by_name",
                program: concat!(
                    "module top; if (1) begin : g assign x = 1; end",
                    " initial $display(g.x); endmodule\n",
                ),
                iverilog: "",
                verilator: "Can't find definition of 'x' in dotted variable/method: 'g.x'",
                ours: &[],
            },
            Typed {
                name: "a_net_of_a_loop_body_read_by_iteration",
                program: concat!(
                    "module top; for (genvar i = 0; i < 2; i = i + 1) begin : g",
                    " assign x = i; end initial $display(g[0].x, g[1].x); endmodule\n",
                ),
                iverilog: "",
                verilator: "Can't find definition of 'x' in dotted variable/method",
                ours: &[],
            },
        ],
    );
}

/// "If a wildcard imported symbol is made locally visible in a scope, any
/// later locally visible declaration of the same name in that scope shall
/// be illegal" (§26.3). Icarus Verilog 13.0 and the resolver reject the
/// later declaration. Verilator 5.054 accepts it.
#[test]
fn a_declaration_after_a_wildcard_import_matches_icarus_and_differs_from_verilator() {
    let programs = [
        concat!(
            "package p; int v = 1; endpackage\n",
            "module m; import p::*; wire a = v; int v = 2; wire c = v; endmodule\n",
            "module top; m u(); endmodule\n",
        ),
        concat!(
            "package a; parameter V=1; endpackage\n",
            "package p; import a::*; export a::V; parameter V=2; endpackage\n",
            "module top; localparam R=p::V; endmodule\n",
        ),
    ];
    let work = Scratch::new("iapyx-names", "wildcard-import-order");
    let simulators = references();
    for (index, program) in programs.iter().enumerate() {
        let ours = ours(program).unwrap();
        assert_eq!(ours.len(), 1, "{ours:?}");
        assert!(
            ours[0].contains("is declared after a reference made it locally visible"),
            "{ours:?}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in &simulators {
            if *name == "iverilog" {
                let error = iverilog(&source, work.path(), index)
                    .expect_err("Icarus Verilog refuses the declaration after the reference");
                assert!(
                    error.contains("has already been imported into this scope"),
                    "{version}: {error}"
                );
            } else {
                verilator(&source).unwrap_or_else(|error| {
                    panic!(
                        "Verilator {version} rejected the declaration after the reference: {error}"
                    )
                });
            }
        }
    }
}

/// "When using .*, however, the default value shall be used if the name does
/// not exist in the instantiating scope" (§23.3.2.4). Icarus Verilog 13.0
/// reads it so and accepts the program; Verilator 5.054 refuses the missing
/// name, as it does for a port with no default, which both references and
/// the resolver report.
#[test]
fn a_wildcard_over_a_defaulted_input_matches_icarus_and_the_standard() {
    let work = Scratch::new("iapyx-names", "wildcard-default");
    for (index, (program, clean)) in [
        (
            concat!(
                "module leaf(input logic a, input logic b = 1'b0); endmodule\n",
                "module top; logic a; leaf u(.*); endmodule\n",
            ),
            true,
        ),
        (
            concat!(
                "module leaf(input logic a, input logic b); endmodule\n",
                "module top; logic a; leaf u(.*); endmodule\n",
            ),
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let ours = ours(program).unwrap();
        if clean {
            assert!(ours.is_empty(), "case {index}: {ours:?}");
        } else {
            assert_eq!(ours.len(), 1, "case {index}: {ours:?}");
            assert!(
                ours[0].contains("`.*` finds no `b` in scope"),
                "case {index}: {ours:?}"
            );
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).unwrap();
        for (name, _, version) in references() {
            if name == "iverilog" {
                let read = iverilog(&source, work.path(), index);
                if clean {
                    read.unwrap_or_else(|error| {
                        panic!("Icarus Verilog {version} refuses the defaulted input under `.*`: {error}")
                    });
                } else {
                    let error = read.expect_err("Icarus Verilog refuses the unnamed port");
                    assert!(
                        error.contains("did not find a matching identifier"),
                        "{version}: {error}"
                    );
                }
            } else {
                let error = verilator(&source)
                    .expect_err("Verilator refuses the name the wildcard does not find");
                assert!(
                    error.contains("Can't find definition of variable: 'b'"),
                    "{version}: {error}"
                );
            }
        }
    }
}

/// `$unit::` does not reach a name the compilation unit defines later
/// (§3.12.1). Both references accept the program, against the clause: Icarus
/// Verilog reads `$unit::` over the whole compilation unit, and Verilator
/// reads every name that way.
#[test]
fn unit_qualification_forward_reference_matches_the_standard_not_the_references() {
    let program = concat!(
        "task t;\n  int x;\n  x = 5 + $unit::b;\nendtask\n",
        "bit b;\n",
        "module top; initial t; endmodule\n",
    );
    let ours = ours(program).unwrap();
    assert_eq!(ours.len(), 1, "{ours:?}");
    assert!(
        ours[0].contains("is used before its declaration"),
        "{ours:?}"
    );
    let work = Scratch::new("iapyx-names", "unit-order");
    let source = work.path().join("top.sv");
    fs::write(&source, program).unwrap();
    for (name, _, version) in references() {
        let accepted = match name {
            "iverilog" => iverilog(&source, work.path(), 0),
            _ => verilator(&source),
        };
        accepted.unwrap_or_else(|error| {
            panic!("{name} {version} refuses the program, as §3.12.1 requires; update docs/name-resolution-coverage.md: {error}")
        });
    }
}

/// `$unit ::` is a `package_scope` (§A.1.9, §3.12.1): a type is named
/// through it, as is the base of an `extends` clause and the class of a
/// method declared outside it (§8.24). The resolver reads each form. Both
/// references read the type, Icarus Verilog 13.0 reads the base and
/// Verilator 5.054 refuses it at syntax, `syntax error, unexpected
/// IDENTIFIER, expecting ';'`, and neither reads the external method: the
/// standard decides (§8.24, A.1.4, A.2.2.2).
#[test]
fn unit_scope_forms_match_the_references() {
    let programs: [(&str, &str); 3] = [
        (
            "type",
            concat!(
                "typedef logic T;\n",
                "module top;\n",
                "  $unit::T x = 1;\n",
                "  wire $unit::T w = 2;\n",
                "  initial $display(x, w, $unit::T'(3));\n",
                "endmodule\n",
            ),
        ),
        (
            "base",
            concat!(
                "class G; int p = 1; endclass\n",
                "class D extends $unit::G; endclass\n",
                "module top; D d; initial begin d = new; $display(d.p); end endmodule\n",
            ),
        ),
        (
            "method",
            concat!(
                "class G;\n",
                "  int p = 1;\n",
                "  extern function int f(int i);\n",
                "endclass\n",
                "function int $unit::G::f(int i); return i + p; endfunction\n",
                "module top; initial begin automatic G h = new; $display(h.f(1)); end endmodule\n",
            ),
        ),
    ];
    let work = Scratch::new("iapyx-names", "unit-scope");
    for (index, (name, program)) in programs.iter().enumerate() {
        let ours = ours(program);
        assert_eq!(
            ours.as_ref().unwrap(),
            &Vec::<String>::new(),
            "case {index} ({name}): {ours:?}"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in references() {
            let verdict = match simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            let expected: &[&str] = match (simulator, *name) {
                ("iverilog", "type") | ("iverilog", "base") | ("verilator", "type") => &[],
                ("verilator", "base") => {
                    &["syntax error, unexpected IDENTIFIER, expecting ';'"][..]
                }
                ("iverilog", "method") => &["External methods are not yet supported"][..],
                _ => &["Extern declaration's scope is not a defined class"][..],
            };
            assert!(
                verdict_as_expected(&verdict, expected),
                "case {index} ({name}): {simulator} {version} {verdict:?}"
            );
        }
    }
}

/// "The .* token shall appear at most once in a list of port connections"
/// (IEEE 1800-2017 Annex A, footnote 29, on `list_of_port_connections`,
/// A.4.1.1, and on `list_of_checker_port_connections`, A.4.1.4), and "The
/// .* token can only appear at most once in the port list" (§23.3.2.4).
/// Verilator 5.054 refuses each `.*` after the first where it is written,
/// `Duplicate .* in an instance`, and the resolver reports each at the same
/// position. Icarus Verilog 13.0 accepts the list in each form it reads,
/// the instance of a module, of an interface and of a program; a checker
/// and a `bind` are syntax errors to it. All three read the one `.*`.
#[test]
fn a_repeated_wildcard_connection_follows_the_standard_and_verilator_where_icarus_accepts_it() {
    let leaf = "module leaf(input logic a, input logic b);\nendmodule\n";
    let top = |instance: &str| format!("module top;\n  logic a, b;\n  {instance}\nendmodule\n");
    // Each program with the element its instance names, where each `.*`
    // after the first is written, and whether Icarus Verilog reads the form.
    let programs: [(&str, String, &str, &[&str], bool); 8] = [
        (
            "one_wildcard",
            format!("{leaf}{}", top("leaf u(.*);")),
            "leaf",
            &[],
            true,
        ),
        (
            "two_wildcards",
            format!("{leaf}{}", top("leaf u(.*, .*);")),
            "leaf",
            &["5:14"],
            true,
        ),
        (
            "a_wildcard_after_a_named_connection_after_a_wildcard",
            format!("{leaf}{}", top("leaf u(.*, .a(a), .*);")),
            "leaf",
            &["5:21"],
            true,
        ),
        (
            "three_wildcards",
            format!("{leaf}{}", top("leaf u(.*, .*, .*);")),
            "leaf",
            &["5:14", "5:18"],
            true,
        ),
        (
            "two_wildcards_of_an_interface_instance",
            format!(
                "interface bus(input logic a, input logic b);\nendinterface\n{}",
                top("bus u(.*, .*);")
            ),
            "bus",
            &["5:13"],
            true,
        ),
        (
            "two_wildcards_of_a_program_instance",
            format!(
                "program prog(input logic a, input logic b);\nendprogram\n{}",
                top("prog u(.*, .*);")
            ),
            "prog",
            &["5:14"],
            true,
        ),
        (
            "two_wildcards_of_a_checker_instance",
            format!(
                "checker chk(logic a, logic b);\nendchecker\n{}",
                top("chk u(.*, .*);")
            ),
            "chk",
            &["5:13"],
            false,
        ),
        (
            "two_wildcards_of_a_bound_instance",
            format!(
                "{leaf}module target;\n  logic a, b;\nendmodule\nmodule top;\n  target t();\nendmodule\n\
                 bind target leaf u(.*, .*);\n"
            ),
            "leaf",
            &["9:24"],
            false,
        ),
    ];
    let work = Scratch::new("iapyx-names", "repeated-wildcard");
    let simulators = references();
    for (index, (name, program, element, refused, icarus_reads)) in programs.iter().enumerate() {
        let expected: Vec<String> = refused
            .iter()
            .map(|at| {
                format!(
                    "top.sv:{at}: error: `.*` shall appear at most once in the port \
                     connections of an instance of `{element}`"
                )
            })
            .collect();
        assert_eq!(
            ours(program).unwrap(),
            expected,
            "case {index} ({name}): make the record of docs/name-resolution-coverage.md again"
        );
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _, version) in &simulators {
            let (verdict, fragments): (_, Vec<String>) = if *simulator == "iverilog" {
                let fragments = if *icarus_reads {
                    Vec::new()
                } else {
                    vec!["syntax error".to_owned()]
                };
                (iverilog(&source, work.path(), index), fragments)
            } else {
                let fragments = refused
                    .iter()
                    .map(|at| format!("case{index}.sv:{at}: Duplicate .* in an instance"))
                    .collect();
                (verilator(&source), fragments)
            };
            assert!(
                verdict_as_expected(&verdict, &fragments[..]),
                "case {index} ({name}): {simulator} {version} reads a repeated `.*` otherwise \
                 than docs/name-resolution-coverage.md records; make the record again: {verdict:?}"
            );
        }
    }
}

#[test]
fn the_references_and_iapyx_refuse_the_same_names() {
    let references = references();
    let work = Scratch::new("iapyx-names", "refused");
    let mut failures = Vec::new();
    for (index, (name, program, expected)) in REJECTED.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("refused case {index} ({name}): {ours:?}");
        match &ours {
            Ok(diagnostics) => {
                for fragment in *expected {
                    if !diagnostics.iter().any(|line| line.contains(fragment)) {
                        failures.push(format!(
                            "refused case {index} ({name}): iapyx does not report {fragment:?}: {diagnostics:?}"
                        ));
                    }
                }
            }
            Err(error) => failures.push(format!("refused case {index} ({name}): iapyx: {error}")),
        }
        for (simulator, _path, version) in &references {
            let refused = match *simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            if refused.is_ok() {
                failures.push(format!(
                    "refused case {index} ({name}) against {simulator} {version}: the reference accepted the program"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A program with an interface port or a checker, and what Verilator 5.054
/// says of it against what name resolution says: a fragment of the
/// diagnostic of each, or nothing when it elaborates the program.
struct Port<'a> {
    name: &'a str,
    program: &'a str,
    verilator: &'a str,
    ours: &'a [&'a str],
}

/// Runs each program through name resolution and both references, and holds
/// each to what the program says of it. Icarus Verilog 13.0 reads no
/// interface port: `module leaf(bus_a p)` and `module leaf(interface ib)`
/// are syntax errors to it, nor any checker: `checker c; endchecker` is one
/// too, so it is no oracle for these programs and only that refusal is
/// checked.
fn check_ports(scratch: &str, programs: &[Port<'_>]) {
    let references = references();
    let work = Scratch::new("iapyx-names", scratch);
    let mut failures = Vec::new();
    for (index, port) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, port.program).expect("the source");
        let ours = ours(port.program);
        eprintln!("case {index} ({}): {ours:?}", port.name);
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({}): iapyx: {error}", port.name));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            let as_expected = match (*simulator, &reference) {
                ("iverilog", Err(error)) => error.contains("syntax error"),
                (_, Ok(())) => port.verilator.is_empty(),
                (_, Err(error)) => error.contains(port.verilator) && !port.verilator.is_empty(),
            };
            if !as_expected {
                failures.push(format!(
                    "case {index} ({}): {simulator} {version} {reference:?}",
                    port.name
                ));
            }
        }
        let Ok(diagnostics) = &ours else {
            continue;
        };
        let as_expected = diagnostics.len() == port.ours.len()
            && port
                .ours
                .iter()
                .all(|fragment| diagnostics.iter().any(|line| line.contains(fragment)));
        if !as_expected {
            failures.push(format!(
                "case {index} ({}): iapyx {diagnostics:?}",
                port.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Verilator 5.054 reads a generic interface port and resolves it through
/// its connection in each instance of the element that declares it (IEEE
/// 1800 §25.3.3), as the resolver does, by name as by position (§23.3.2.1).
/// It also refuses a hierarchical reference that resolves through an
/// arrayed instance or a generate block, as §25.3 requires, and an ordered
/// connection past the last port of the header, which has no port to
/// connect to (§23.3.2.1). It compares the dimensions of an array of
/// interface ports with those of its actual as the resolver does (§25.3),
/// and the size of each of them, which is the value of a dimension
/// expression in the instance (§23.3.3.5). An array of instances takes one
/// element or subarray of an interface array to each instance, or the whole
/// actual to each where it has the dimensions of the port, and Verilator
/// 5.054 refuses a dimension count or size that fits neither, as the
/// resolver does (§23.3.3.5).
/// It refuses an index of an array
/// of interface ports that selects no element of the dimension the port
/// declares, in each instance and iteration in which it does so, as §23.6
/// requires, and a range select on an actual that reaches past the
/// dimension it selects, as the resolver does; after an index of a loop
/// generate block, from the extent that iteration gives the port (§27.4).
/// These are the programs it
/// elaborates and the resolver reports nothing about, and the programs both
/// refuse.
#[test]
fn interface_ports_agree_with_verilator() {
    check_ports(
        "interface-ports-agree",
        &[
        Port {
            name: "two_instances_wired_to_distinct_interfaces",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; logic y; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "passed_through_a_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); leaf u(.ib(ib)); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); mid m(.ib(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_named_by_the_connection",
            program: concat!(
                "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); leaf u(.ib(a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "element_of_an_instance_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr[1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // An instance select of an interface array at a port is one anywhere
        // else: it selects an element or names nothing (§23.6).
        Port {
            name: "element_of_an_interface_array_at_a_typed_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus ib); wire w = ib.x; endmodule\n",
                "module top; bus a[1:0](); leaf u(.ib(a[1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_select_out_of_range_at_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr[2])); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of instance array `arr` is out of range: its elements are indexed from 0 to 1 (arr[2])"],
        },
        Port {
            name: "instance_select_out_of_range_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a arr[2](); leaf u(arr[2]); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of instance array `arr` is out of range: its elements are indexed from 0 to 1 (arr[2])"],
        },
        Port {
            name: "array_of_interface_ports_takes_an_instance_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib[2]); wire w = ib[1].x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // An interface port declares unpacked dimensions, each a constant
        // range or a constant expression (A.2.5), so that each dimension has
        // a size to compare with the actual (§23.3.3.5). Verilator 5.054
        // refuses the unsized dimension `[]` as well.
        Port {
            name: "unsized_dimension_of_an_interface_port_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib[]); wire w = ib[0].x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr)); endmodule\n",
            ),
            verilator: "is not an interface VAR",
            ours: &["the interface port `ib` of `leaf` declares an unsized dimension `[]`: each dimension of an array of interface ports shall have a size"],
        },
        Port {
            name: "class_index_of_an_interface_port_array",
            program: concat!(
                "class key_t; endclass\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[key_t]); endmodule\n",
                "module top; bus q[3](); leaf u(q); endmodule\n",
            ),
            verilator: "Duplicate declaration of signal: 'p'",
            ours: &["associative array dimension `[key_t]`"],
        },
        Port {
            name: "qualified_class_index_of_an_interface_port_array",
            program: concat!(
                "package pk; class key_t; endclass endpackage\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[pk::key_t]); endmodule\n",
                "module top; bus q[3](); leaf u(q); endmodule\n",
            ),
            verilator: "Duplicate declaration of signal: 'p'",
            ours: &["associative array dimension `[pk::key_t]`"],
        },
        // An index of an array of interface ports selects an element or names
        // nothing, as an index of an instance array does (§23.6). Verilator
        // 5.054 compares it with the dimension the declaration writes, for a
        // generic port array as for one that declares its interface.
        Port {
            name: "each_index_of_a_port_array_that_selects_an_element",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x + p[1].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "index_of_a_generic_port_array_out_of_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[2].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (p[2].x)"],
        },
        Port {
            name: "index_of_a_port_array_with_a_range_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[0:2]); wire w = p[3].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 3 outside 2:0",
            ours: &["index 3 of interface port array `p` is out of range: its elements are indexed from 0 to 2 (p[3].x)"],
        },
        Port {
            name: "each_index_of_a_multidimensional_port_array_out_of_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][3]); wire w = p[2][0].x; wire v = p[1][3].x; endmodule\n",
                "module top; bus a[2][3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &[
                "index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (p[2][0].x)",
                "index 3 of interface port array `p` is out of range: its elements are indexed from 0 to 2 (p[1][3].x)",
            ],
        },
        Port {
            name: "index_of_a_typed_port_array_out_of_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[2].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Can't find definition of 'p[2]'",
            ours: &["index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (p[2].x)"],
        },
        Port {
            name: "index_of_a_port_array_through_an_instance",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); wire y = u.p[2].x; endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (u.p[2].x)"],
        },
        Port {
            name: "index_of_a_port_array_as_an_actual",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus b); wire z = b.x; endmodule\n",
                "module mid(interface q[2]); leaf u(.b(q[2])); endmodule\n",
                "module top; bus a[2](); mid m(.q(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `q` is out of range: its elements are indexed from 0 to 1 (q[2])"],
        },
        Port {
            name: "index_of_a_port_array_in_each_instance",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter N = 2)(interface p[N]); wire w = p[2].x; endmodule\n",
                "module top; bus a[2](); bus b[3](); leaf #(.N(2)) m1(.p(a)); leaf #(.N(3)) m2(.p(b)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (p[2].x in the instance `top.m1`)"],
        },
        // Verilator 5.054 reports each iteration that selects nothing; the
        // resolver the first.
        Port {
            name: "index_of_a_port_array_inside_a_generate_loop",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]);\n",
                "  for (genvar i = 0; i < 2; i++) begin : g wire w = p[i+2].x; end\n",
                "endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (p[i+2].x in the generate block `top.u.g[0]`)"],
        },
        Port {
            name: "forwarding_a_port_subarray",
            program: concat!(
                "interface bus; wire x; modport mp(input x); endinterface\n",
                "module leaf(bus p[3]); wire z = p[0].x; endmodule\n",
                "module mid(bus q[2][3]); leaf plain(.p(q[1])); leaf view(.p(q[1].mp)); endmodule\n",
                "module top; bus a[2][3](); mid m(.q(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "index_of_a_forwarded_port_subarray_out_of_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[3]); wire z = p[0].x; endmodule\n",
                "module mid(bus q[2][3]); leaf u(.p(q[2])); endmodule\n",
                "module top; bus a[2][3](); mid m(.q(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `q` is out of range: its elements are indexed from 0 to 1 (q[2])"],
        },
        Port {
            name: "index_of_a_forwarded_port_subarray_modport_out_of_range",
            program: concat!(
                "interface bus; wire x; modport mp(input x); endinterface\n",
                "module leaf(bus p[3]); wire z = p[0].x; endmodule\n",
                "module mid(bus q[2][3]); leaf u(.p(q[2].mp)); endmodule\n",
                "module top; bus a[2][3](); mid m(.q(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `q` is out of range: its elements are indexed from 0 to 1 (q[2].mp)"],
        },
        Port {
            name: "index_of_a_known_dimension_next_to_a_package_bound",
            program: concat!(
                "package pk; parameter N=3; endpackage\n",
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][pk::N]); wire z = p[2][0].x; endmodule\n",
                "module top; bus a[2][3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 2 outside 1:0",
            ours: &["index 2 of interface port array `p` is out of range: its elements are indexed from 0 to 1 (p[2][0].x)"],
        },
        Port {
            name: "modport_of_an_array_element",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module top; bus a[2](); leaf u(a[0].m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_of_a_whole_array_by_position",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(a.m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_of_a_whole_array_by_name",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "row_modport_by_position",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(a[0].m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "row_modport_by_name",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0].m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // An array of instances takes one element or subarray of an
        // interface array to each of its instances, or the whole actual to
        // each where it has the dimensions of the port (§23.3.3.5, §25.3).
        Port {
            name: "instance_array_takes_an_interface_array_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_an_interface_array_by_name",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_dimensional_instance_array_takes_a_two_dimensional_interface_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2][2](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_one_interface_each",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a(); leaf u[2](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_an_element_each",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2](.p(a[0])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_a_slice",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2](.p(a[0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_a_subarray",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](.p(a[0])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_dimensional_instance_array_takes_a_two_dimensional_slice",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2][2](.p(a[0:1][0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // An array of interface ports takes one subarray to each instance,
        // or the whole array where the port alone has its dimensions.
        Port {
            name: "instance_array_takes_subarrays_to_an_array_port_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_subarrays_to_an_array_port_by_name",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_takes_a_modport_of_an_interface_array",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(bus.m p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](a.m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_of_a_port_forwarded_through_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module mid(bus q[2]); leaf u[2](q); endmodule\n",
                "module top; bus a[2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_array_with_an_implicit_name_connection",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p, input logic c); wire w = p.x & c; endmodule\n",
                "module top; bus p[2](); logic c; leaf u[2](.p, .c(c)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // The dimensions the instance array takes match it in count and in
        // size (§23.3.3.5). Verilator 5.054 reports each at the actual, as
        // the resolver does.
        Port {
            name: "instance_array_takes_dimensions_neither_it_nor_the_port_takes",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2][2](); leaf u[2](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 2 dimensions; the instance array `u` of `leaf` takes 1 dimension and the port `p` of `leaf` takes none (a)"],
        },
        Port {
            name: "instance_array_with_more_dimensions_than_the_actual",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2][2](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 1 dimension; the instance array `u` of `leaf` takes 2 dimensions and the port `p` of `leaf` takes none (a)"],
        },
        Port {
            name: "instance_array_leaves_a_dimension_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2][2](); leaf u[2](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 3 dimensions; the instance array `u` of `leaf` takes 1 dimension and the port `p` of `leaf` takes 1 dimension (a)"],
        },
        Port {
            name: "two_dimensional_instance_array_at_a_two_dimensional_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2][2]); wire w = p[0][0].x; endmodule\n",
                "module top; bus a[2][2][2](); leaf u[2][2](.p(a)); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 3 dimensions; the instance array `u` of `leaf` takes 2 dimensions and the port `p` of `leaf` takes 2 dimensions (a)"],
        },
        Port {
            name: "two_dimensional_instance_array_at_a_one_dimensional_interface_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[2][2](.p(a)); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 1 dimension; the instance array `u` of `leaf` takes 2 dimensions and the port `p` of `leaf` takes none (a)"],
        },
        Port {
            name: "instance_array_with_fewer_instances_than_interfaces",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[3](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a)"],
        },
        Port {
            name: "instance_array_with_more_instances_than_interfaces",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[4](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 2 elements; the instance array `u` of `leaf` has 4 instances (a)"],
        },
        Port {
            name: "instance_array_with_another_size_than_a_modport_of_an_interface_array",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[3](a.m); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a.m` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a.m)"],
        },
        Port {
            name: "instance_array_with_another_size_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4][2](); leaf u[2](.p(a)); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 2 instances (a)"],
        },
        Port {
            name: "instance_array_sized_by_a_parameter",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; parameter N = 3; bus a[4](); leaf u[N](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a)"],
        },
        Port {
            name: "interface_array_sized_by_a_parameter_at_an_instance_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; parameter M = 4; bus a[M](); leaf u[3](a); endmodule\n",
            ),
            verilator: "as part of a module instance array requires the connection's leading unpacked dimensions to match the instance array dimensions",
            ours: &["`a` is an array of 4 elements; the instance array `u` of `leaf` has 3 instances (a)"],
        },
        // An index needs a dimension of the actual, at an array of
        // instances as elsewhere.
        Port {
            name: "excess_index_on_an_interface_array_at_an_instance_array",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[2](); leaf u[2](.p(a[0][1])); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["instance array `a` requires 1 index, found 2 (a[0][1])"],
        },
        // An array of interface ports takes an actual with as many
        // dimensions as it declares (§25.3): a whole array, a subarray its
        // leading indices select, or a range that keeps its dimension.
        // Verilator 5.054 compares the dimensions as the resolver does.
        Port {
            name: "range_at_a_port_with_as_many_dimensions",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][2]); wire w = p[0][1].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "implicit_connection_of_an_array_with_as_many_dimensions",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus p[2](); leaf u(.p); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "width_select_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[0+:2])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // A single index consumes a dimension; a range keeps it.
        Port {
            name: "range_then_index_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0:1][0])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "index_then_range_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[1][0:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "typed_array_port_forwarded_from_a_typed_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire y = p[0].x; endmodule\n",
                "module mid(bus q[2]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // Each dimension of the port has the size of the dimension of the
        // actual it corresponds to (§23.3.3.5): the value of a dimension
        // expression, a parameter's included, read in each instance.
        Port {
            name: "parameterized_port_with_the_size_of_its_actual",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter N = 2)(interface p[N]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf #(.N(3)) u(.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "indexed_range_with_the_size_of_the_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[3]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[1+:3])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "a_dimension_written_as_a_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[1:0]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_dimensional_array_at_a_one_dimensional_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)"],
        },
        Port {
            name: "two_dimensional_array_at_a_one_dimensional_port_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(a); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)"],
        },
        Port {
            name: "one_dimensional_array_at_a_two_dimensional_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][2]); wire w = p[0][1].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2x2, and expression which is an interface array of size 2",
            ours: &["`a` is an array of 1 dimension; the port `p` of `leaf` is an array of 2 dimensions of interface ports (a)"],
        },
        Port {
            name: "subarray_with_more_dimensions_than_the_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2][2](); leaf u(.p(a[0])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a[0]` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a[0])"],
        },
        Port {
            name: "element_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a[0])); endmodule\n",
            ),
            verilator: "mismatch between port which is an array, and expression which is not an array",
            ours: &["`a[0]` is not an array; the port `p` of `leaf` is an array of 1 dimension of interface ports (a[0])"],
        },
        Port {
            name: "modport_of_a_two_dimensional_array_at_a_one_dimensional_port",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a.m)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a.m` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a.m)"],
        },
        Port {
            name: "range_with_more_dimensions_than_the_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0:1])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a[0:1]` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a[0:1])"],
        },
        Port {
            name: "implicit_connection_of_an_array_with_more_dimensions",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus p[2][2](); leaf u(.p); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`p` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (p)"],
        },
        Port {
            name: "two_dimensional_array_at_a_typed_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (a)"],
        },
        Port {
            name: "typed_array_port_forwarded_from_a_port_with_another_rank",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire y = p[0].x; endmodule\n",
                "module mid(bus q[2][2]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[2][2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 2x2",
            ours: &["`q` is an array of 2 dimensions; the port `p` of `leaf` is an array of 1 dimension of interface ports (q)"],
        },
        Port {
            name: "index_on_a_scalar_interface_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a(); leaf u(a[0]); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["`a` is not an array and cannot be indexed (a[0])"],
        },
        Port {
            name: "excess_index_on_an_interface_array_at_an_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a[0][0])); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["instance array `a` requires 1 index, found 2 (a[0][0])"],
        },
        // A dimension of the actual with another size than the dimension of
        // the port it corresponds to (§23.3.3.5), by position, through a
        // modport, as an implicit connection, a range, a subarray and in one
        // dimension of two; Verilator 5.054 names the two sizes.
        Port {
            name: "instance_array_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "instance_array_with_another_size_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(a); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "modport_of_an_array_with_another_size",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a.m)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a.m` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a.m)"],
        },
        Port {
            name: "implicit_connection_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus p[3](); leaf u(.p); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`p` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (p)"],
        },
        Port {
            name: "range_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(.p(a[0:1])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 4, and expression which is an interface array of size 2",
            ours: &["`a[0:1]` is an array of 2 elements; the port `p` of `leaf` is an array of interface ports with 4 elements (a[0:1])"],
        },
        Port {
            name: "indexed_range_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[3]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[1+:2])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 3, and expression which is an interface array of size 2",
            ours: &["`a[1+:2]` is an array of 2 elements; the port `p` of `leaf` is an array of interface ports with 3 elements (a[1+:2])"],
        },
        Port {
            name: "subarray_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[3]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a[0])); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 3, and expression which is an interface array of size 2",
            ours: &["`a[0]` is an array of 2 elements; the port `p` of `leaf` is an array of interface ports with 3 elements (a[0])"],
        },
        Port {
            name: "one_dimension_of_two_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2][3]); wire w = p[0][0].x; endmodule\n",
                "module top; bus a[2][2](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2x3, and expression which is an interface array of size 2x2",
            ours: &["`a` is an array of 2x2 elements; the port `p` of `leaf` is an array of interface ports with 2x3 elements (a)"],
        },
        // The size is the value of the dimension expression in the instance.
        Port {
            name: "a_parameterized_port_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter N = 2)(interface p[N]); wire w = p[0].x; endmodule\n",
                "module top; bus a[3](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "an_actual_whose_size_is_a_localparam",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire w = p[0].x; endmodule\n",
                "module top; localparam N = 3; bus a[N](); leaf u(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "another_size_in_one_instance",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module mid; parameter N = 2; bus a[N](); leaf u(.p(a)); endmodule\n",
                "module top; mid m1(); mid #(.N(3)) m2(); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (a in the instance `top.m2.u`)"],
        },
        // An array forwarded through a port, a port of an interface and a
        // hierarchical actual are compared where they are connected.
        Port {
            name: "forwarded_through_a_port_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire y = p[0].x; endmodule\n",
                "module mid(bus q[3]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[3](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`q` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (q)"],
        },
        Port {
            name: "a_port_of_an_interface_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "interface outer(bus p[2]); wire w = p[0].x; endinterface\n",
                "module top; bus a[3](); outer o(.p(a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`a` is an array of 3 elements; the port `p` of `outer` is an array of interface ports with 2 elements (a)"],
        },
        Port {
            name: "a_hierarchical_actual_with_another_size",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module holder; bus a[3](); endmodule\n",
                "module top; holder h(); leaf u(.p(h.a)); endmodule\n",
            ),
            verilator: "Illegal port connection 'p', mismatch between port which is an interface array of size 2, and expression which is an interface array of size 3",
            ours: &["`h.a` is an array of 3 elements; the port `p` of `leaf` is an array of interface ports with 2 elements (h.a)"],
        },
        Port {
            name: "index_on_a_modport",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module top; bus a(); leaf u(a.m[0]); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &["`m` is not an array and cannot be indexed (a.m[0])"],
        },
        Port {
            name: "range_on_a_modport",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(bus p); wire y = p.x; endmodule\n",
                "module top; bus a(); leaf u(.p(a.m[3:0])); endmodule\n",
            ),
            verilator: "Illegal bit or array select",
            ours: &["`m` is not an array and cannot be indexed (a.m[3:0])"],
        },
        Port {
            name: "index_on_the_modport_of_an_array_element",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module top; bus a[2](); leaf u(a[0].m[0]); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &["`m` is not an array and cannot be indexed (a[0].m[0])"],
        },
        Port {
            name: "index_on_the_modport_of_a_whole_array",
            program: concat!(
                "interface bus; wire x; modport m(input x); endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module top; bus a[2](); leaf u(a.m[0]); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &["`m` is not an array and cannot be indexed (a.m[0])"],
        },
        Port {
            name: "instance_in_a_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); leaf u(.ib(a)); end endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "wildcard_for_the_other_ports",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a b(); leaf u(.*, .ib(b)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "typed_port_takes_an_instance_a_modport_and_a_port",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "module leaf(bus_a p, bus_a q); wire w = p.x & q.x; endmodule\n",
                "module mid(bus_a r); leaf u(.p(r), .q(r.m)); endmodule\n",
                "module top; bus_a a(); mid m(.r(a)); leaf v(.p(a), .q(a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "mismatched_modport_forwarded_from_a_typed_port",
            program: concat!(
                "interface bus; logic x, y; modport m(input x); modport n(input y); endinterface\n",
                "module leaf(bus.m p); endmodule\n",
                "module mid(bus.n q); leaf u(.p(q)); endmodule\n",
                "module top; bus a(); mid m(a); endmodule\n",
            ),
            verilator: "expected 'm' interface modport on pin connection but got 'n' modport",
            ours: &["`q` specifies modport `n` of interface `bus`; the port `p` of `leaf` specifies modport `m`"],
        },
        Port {
            name: "typed_port_through_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); leaf u(.q(ib)); endmodule\n",
                "module leaf(bus_a q); wire w = q.x; endmodule\n",
                "module top; bus_a a(); mid m(.ib(a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "member_of_one_interface_only",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; logic y; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; assign ib.y = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule\n",
            ),
            verilator: "Can't find definition of 'y'",
            ours: &["`y` is not declared in interface `bus_a` (ib.y in the instance `top.u`)"],
        },
        Port {
            name: "a_net_connected_to_a_generic_port",
            program: concat!(
                "module leaf(interface ib); endmodule\n",
                "module top; wire w; leaf u(.ib(w)); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface",
            ours: &["`w` is a net; the port `ib` of `leaf` is an interface port (w)"],
        },
        Port {
            name: "a_net_connected_to_a_typed_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(bus_a p); endmodule\n",
                "module top; wire w; leaf u(.p(w)); endmodule\n",
            ),
            verilator: "Interface 'bus_a' not connected",
            ours: &["`w` is a net; the port `p` of `leaf` is an interface port (w)"],
        },
        Port {
            name: "modport_the_connected_interface_lacks",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(interface.m ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(.ib(a)); leaf v(.ib(b)); endmodule\n",
            ),
            verilator: "Modport not found under interface 'bus_b'",
            ours: &["interface `bus_b` has no modport `m`, which the port `ib` of `leaf` names (b)"],
        },
        Port {
            name: "member_outside_the_modport_a_generic_port_names",
            program: concat!(
                "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
                "module leaf(interface.m ib); wire w = ib.y; endmodule\n",
                "module top; bus_a a(); leaf u(.ib(a)); endmodule\n",
            ),
            verilator: "Can't find definition of 'y'",
            ours: &["`y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y)"],
        },
        Port {
            name: "member_missing_through_a_passed_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic y; endinterface\n",
                "module mid(interface ib); leaf u(.ib(ib)); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule\n",
            ),
            verilator: "Can't find definition of 'x'",
            ours: &["`x` is not declared in interface `bus_b` (ib.x in the instance `top.m2.u`)"],
        },
        Port {
            name: "top_level_port_nothing_connects",
            program: "module top(interface ib); assign ib.x = 1; endmodule\n",
            verilator: "Parameter type without default value is never given value",
            ours: &["`ib` is a generic interface port, and nothing is connected to it (ib.x)"],
        },
        Port {
            name: "open_port_a_member_is_read_through",
            program: concat!(
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; leaf u(.ib()); endmodule\n",
            ),
            verilator: "Interface port 'ib' is not connected",
            ours: &["`ib` is a generic interface port, and nothing is connected to it (ib.x)"],
        },
        Port {
            name: "typed_port_wired_to_another_interface",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(bus_a p); endmodule\n",
                "module top; bus_b b(); leaf u(.p(b)); endmodule\n",
            ),
            verilator: "Interface 'bus_a' not connected",
            ours: &["`b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
        },
        Port {
            name: "typed_port_through_a_generic_port_of_another_interface",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic y; endinterface\n",
                "module mid(interface ib); leaf u(.q(ib)); endmodule\n",
                "module leaf(bus_a q); wire w = q.x; endmodule\n",
                "module top; bus_a a(); bus_b b(); mid m1(.ib(a)); mid m2(.ib(b)); endmodule\n",
            ),
            verilator: "Port 'q' expects 'bus_a' interface but pin connects 'bus_b'",
            ours: &[
                "`ib` is an interface port of interface `bus_b`; the port `q` of `leaf` is an instance of interface `bus_a` (ib in the instance `top.m2.u`)",
            ],
        },
        Port {
            name: "instance_array_connected_without_an_index",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(.ib(arr)); endmodule\n",
            ),
            verilator: "Illegal port connection 'ib'",
            ours: &["instance array `arr` requires an index (arr)"],
        },
        // A connection by position gives the port at that position in the
        // header what a connection by name gives it (§23.3.2.1).
        Port {
            name: "instance_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); leaf u(a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "modport_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u(a.m); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "parenthesized_interface_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u((a)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "parenthesized_modport_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u((a.m)); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "parenthesized_interface_connected_by_name",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u(.ib((a))); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "position_after_a_data_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(a, c); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "position_before_a_data_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(input logic c, interface ib); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(c, a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "passed_through_a_port_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); leaf u(ib); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); mid m(a); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "element_of_an_instance_array_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a arr[2](); leaf u(arr[1]); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "array_of_interface_ports_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib[2]); wire w = ib[1].x; endmodule\n",
                "module top; bus_a arr[2](); leaf u(arr); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "two_instances_connected_by_position_to_distinct_interfaces",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(a); leaf v(b); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "non_ansi_interface_port_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(p, c);\n",
                "  bus_a p;\n",
                "  input c;\n",
                "  wire w = p.x & c;\n",
                "endmodule\n",
                "module top; logic c; bus_a a(); leaf u(a, c); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "instance_in_a_generate_block_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); leaf u(a); end endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // The example of §25.5.3.
        Port {
            name: "modports_of_the_2553_example_connected_by_position",
            program: concat!(
                "interface simple_bus (input logic clk);\n",
                "logic req, gnt;\n",
                "modport slave (input req, clk, output gnt);\n",
                "modport master (input gnt, clk, output req);\n",
                "endinterface: simple_bus\n",
                "module memMod(interface a);\n",
                "always @(posedge a.clk) a.gnt <= a.req;\n",
                "endmodule\n",
                "module cpuMod(interface b);\n",
                "wire w = b.req & b.clk;\n",
                "endmodule\n",
                "module top;\n",
                "logic clk = 0;\n",
                "simple_bus sb_intf(clk);\n",
                "memMod mem(sb_intf.slave);\n",
                "cpuMod cpu(sb_intf.master);\n",
                "endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // What reaches an interface port by position is what reaches it by
        // name (§25.3), and an interface port cannot be left unconnected
        // (§23.3.3.4).
        Port {
            name: "blank_connection_to_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(, c); endmodule\n",
            ),
            verilator: "Interface port 'ib' is not connected to interface/modport pin expression",
            ours: &["`ib` is a generic interface port, and nothing is connected to it (ib.x)"],
        },
        Port {
            name: "typed_port_wired_by_position_to_another_interface",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(bus_a p); wire w = p.x; endmodule\n",
                "module top; bus_b b(); leaf u(b); endmodule\n",
            ),
            verilator: "Interface 'bus_a' not connected",
            ours: &["`b` is an instance of interface `bus_b`; the port `p` of `leaf` is an instance of interface `bus_a` (b)"],
        },
        Port {
            name: "a_net_connected_by_position_to_a_generic_port",
            program: concat!(
                "module leaf(interface ib); endmodule\n",
                "module top; wire w; leaf u(w); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface",
            ours: &["`w` is a net; the port `ib` of `leaf` is an interface port (w)"],
        },
        Port {
            name: "a_module_instance_connected_by_position",
            program: concat!(
                "module other; endmodule\n",
                "module leaf(interface ib); endmodule\n",
                "module top; other o(); leaf u(o); endmodule\n",
            ),
            verilator: "Expected an interface but 'o' is not an interface",
            ours: &["`o` is an instance of module `other`; the port `ib` of `leaf` is an interface port (o)"],
        },
        Port {
            name: "a_concatenation_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); endmodule\n",
                "module top; bus_a a(); leaf u({a}); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`{a}` is not an interface instance, a modport or an interface port; the port `ib` of `leaf` is an interface port ({a})"],
        },
        Port {
            name: "a_modport_the_interface_lacks_connected_by_position",
            program: concat!(
                "interface bus_a; logic x; modport m (input x); endinterface\n",
                "interface bus_b; logic x; endinterface\n",
                "module leaf(interface.m ib); assign ib.x = 1; endmodule\n",
                "module top; bus_b b(); leaf u(b); endmodule\n",
            ),
            verilator: "Modport not found under interface 'bus_b'",
            ours: &["interface `bus_b` has no modport `m`, which the port `ib` of `leaf` names (b)"],
        },
        Port {
            name: "one_of_two_instances_left_unconnected_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a a(); leaf u(a); leaf v(); endmodule\n",
            ),
            verilator: "Interface port 'ib' is not connected to interface/modport pin expression",
            ours: &["`ib` is a generic interface port, and nothing is connected to it in the instance `top.v` (ib.x)"],
        },
        // A hierarchical reference connected to an interface port "shall
        // refer to an interface instance and shall not resolve through an
        // arrayed instance or a generate block" (§25.3). Verilator 5.054
        // refuses every hierarchical reference to an interface; these are
        // refused as the resolver refuses them.
        Port {
            name: "hierarchical_actual_through_an_arrayed_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(.ib(h[0].a)); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`h[0].a` resolves through the arrayed instance `h`"],
        },
        Port {
            name: "hierarchical_actual_through_an_arrayed_instance_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(h[0].a); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`h[0].a` resolves through the arrayed instance `h`"],
        },
        Port {
            name: "hierarchical_actual_through_an_unindexed_arrayed_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(.ib(h.a)); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &["`h.a` resolves through the arrayed instance `h`"],
        },
        Port {
            name: "gate_connected_to_an_unused_interface_port",
            program: concat!(
                "module holder; wire y, x; buf b(y,x); endmodule\n",
                "module leaf(interface p); endmodule\n",
                "module top; holder h[2](); leaf u(h.b); endmodule\n",
            ),
            verilator: "Can't find definition of 'b'",
            ours: &["`h.b` is a gate instance; the port `p` of `leaf` is an interface port"],
        },
        Port {
            name: "nested_generate_in_an_array_of_interfaces",
            program: concat!(
                "interface bus; endinterface\n",
                "interface wrapper; if (1) begin : inner bus a(); end endinterface\n",
                "module leaf(interface q); endmodule\n",
                "module top; if (1) begin : outer wrapper h[2](); end\n",
                "leaf u(outer.h.inner.a); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &["`outer.h.inner.a` resolves through the generate block `outer`"],
        },
        Port {
            name: "hierarchical_actual_through_a_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); end\n",
                "leaf u(.ib(g.a)); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &["`g.a` resolves through the generate block `g`"],
        },
        Port {
            name: "hierarchical_actual_through_a_loop_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; for (genvar i = 0; i < 2; i++) begin : blk bus_a a(); end\n",
                "leaf u(.ib(blk[0].a)); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &["`blk[0].a` resolves through the loop generate block `blk`"],
        },
        Port {
            name: "member_missing_in_one_of_two_instances_wired_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "interface bus_b; logic x; logic y; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; assign ib.y = 1; endmodule\n",
                "module top; bus_a a(); bus_b b(); leaf u(a); leaf v(b); endmodule\n",
            ),
            verilator: "Can't find definition of 'y'",
            ours: &["`y` is not declared in interface `bus_a` (ib.y in the instance `top.u`)"],
        },
        // "Positional and named module port connections shall not be mixed
        // in the same module instantiation" (§23.3.2).
        Port {
            name: "circular_interface_actual",
            program: concat!(
                "module leaf(interface p); wire w=p.x; endmodule\n",
                "module top; leaf u(u.p); endmodule\n",
            ),
            verilator: "Expected an interface but 'p' is not an interface",
            ours: &["circular interface connection for port `p` of `leaf` (u.p)"],
        },
        Port {
            name: "positional_and_named_connections_mixed",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(c, .ib(a)); endmodule\n",
            ),
            verilator: "Mixing positional and .*/named instantiation connection",
            ours: &["positional and named port connections shall not be mixed in one instantiation of `leaf`"],
        },
        // "The port expressions listed for the module instance shall be in
        // the same order as the ports listed in the module declaration"
        // (§23.3.2.1): past the last port of the header, a connection has
        // no port to connect to.
        Port {
            name: "ordered_connection_past_the_ports",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a a(); leaf u(a, c, c); endmodule\n",
            ),
            verilator: "Pin not found",
            ours: &["`leaf` declares 2 ports; ordered connection 3 (`c`) has no port"],
        },
        // An index after an index of a loop generate block selects from
        // what that iteration declares (§23.6, §27.4): here an array of
        // interface ports whose extent is a parameter the iteration's
        // instantiation overrides.
        Port {
            name: "port_array_index_in_the_iteration_the_path_selects",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter W = 1) (interface p[W]); endmodule\n",
                "module top;\n",
                "  bus a[2]();\n",
                "  for (genvar i = 1; i <= 2; i++) begin : g leaf #(.W(i)) m(.p(a[i-1:0])); end\n",
                "  wire y = g[2].m.p[1].x;\n",
                "  wire w = g[1].m.p[0].x;\n",
                "endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "port_array_index_out_of_range_in_the_iteration_the_path_selects",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter W = 1) (interface p[W]); endmodule\n",
                "module top;\n",
                "  bus a[2]();\n",
                "  for (genvar i = 1; i <= 2; i++) begin : g leaf #(.W(i)) m(.p(a[i-1:0])); end\n",
                "  wire y = g[1].m.p[1].x;\n",
                "endmodule\n",
            ),
            verilator: "Selection index out of range of interface array: 1 outside 0:0 (IEEE 1800-2023 23.6)",
            ours: &["index 1 of interface port array `p` is out of range: its elements are indexed 0 (g[1].m.p[1].x)"],
        },
        // A range select on the actual names every element of the dimension
        // from its lowest to its highest index, and each shall be a legal
        // index (§23.6). Verilator 5.054 refuses one that reaches past the
        // dimension, `Slice selection index '[5:2]' outside data type's
        // '[0:3]'`, as the resolver does: by name as by position, at a port
        // that declares its interface as at a generic one, for a dimension
        // written as a size or as a range, for an indexed range, in the
        // instance and in the iteration whose extent it exceeds.
        Port {
            name: "range_past_the_dimension_at_a_typed_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[5:2])); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:2]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[5:2])"],
        },
        Port {
            name: "range_past_the_dimension_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(a[5:2]); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:2]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[5:2])"],
        },
        Port {
            name: "range_past_the_dimension_at_a_generic_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[5:2])); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:2]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[5:2])"],
        },
        Port {
            name: "range_past_a_dimension_written_as_a_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4:1](); leaf u(.p(a[5:2])); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[4:1]'",
            ours: &["index 5 of the range select `[5:2]` of instance array `a` is out of range: its elements are indexed from 1 to 4 (a[5:2])"],
        },
        Port {
            name: "range_one_past_the_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[5]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[0:4])); endmodule\n",
            ),
            verilator: "Slice selection index '[0:4]' outside data type's '[0:3]'",
            ours: &["index 4 of the range select `[0:4]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[0:4])"],
        },
        Port {
            name: "both_bounds_past_the_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4](); leaf u(.p(a[5:6])); endmodule\n",
            ),
            verilator: "Slice selection index '[5:6]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:6]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[5:6])"],
        },
        Port {
            name: "indexed_range_reaching_above_the_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[8](); leaf u(.p(a[6+:4])); endmodule\n",
            ),
            verilator: "Slice selection index '[6:9]' outside data type's '[0:7]'",
            ours: &["index 9 of the range select `[6+:4]` of instance array `a` is out of range: its elements are indexed from 0 to 7 (a[6+:4])"],
        },
        Port {
            name: "indexed_range_reaching_below_the_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[8](); leaf u(.p(a[2-:4])); endmodule\n",
            ),
            verilator: "Slice selection index '[-1:2]' outside data type's '[0:7]'",
            ours: &["index -1 of the range select `[2-:4]` of instance array `a` is out of range: its elements are indexed from 0 to 7 (a[2-:4])"],
        },
        Port {
            name: "indexed_range_reaching_above_a_dimension_written_as_a_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4:1](); leaf u(.p(a[4+:4])); endmodule\n",
            ),
            verilator: "Slice selection index '[7:4]' outside data type's '[4:1]'",
            ours: &["index 7 of the range select `[4+:4]` of instance array `a` is out of range: its elements are indexed from 1 to 4 (a[4+:4])"],
        },
        Port {
            name: "range_past_the_second_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[2][4]); wire w = p[0][0].x; endmodule\n",
                "module top; bus a[2][4](); leaf u(.p(a[1][5:2])); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:2]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[1][5:2])"],
        },
        Port {
            name: "range_past_the_dimension_distributed_to_an_array_of_instances",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p); wire w = p.x; endmodule\n",
                "module top; bus a[4](); leaf u[4](.p(a[5:2])); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:2]` of instance array `a` is out of range: its elements are indexed from 0 to 3 (a[5:2])"],
        },
        Port {
            name: "range_past_the_dimension_forwarded_through_a_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module mid(bus q[4]); leaf u(.p(q[5:2])); endmodule\n",
                "module top; bus a[4](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Slice selection index '[5:2]' outside data type's '[0:3]'",
            ours: &["index 5 of the range select `[5:2]` of interface port array `q` is out of range: its elements are indexed from 0 to 3 (q[5:2])"],
        },
        Port {
            name: "range_past_the_dimension_in_one_instance",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[3]); wire w = p[0].x; endmodule\n",
                "module mid; parameter N = 4; bus a[N](); leaf u(.p(a[0:2])); endmodule\n",
                "module top; mid m1(); mid #(.N(2)) m2(); endmodule\n",
            ),
            verilator: "Slice selection index '[0:2]' outside data type's '[0:1]'",
            ours: &["index 2 of the range select `[0:2]` of instance array `a` is out of range: its elements are indexed from 0 to 1 (a[0:2] in the instance `top.m2`)"],
        },
        Port {
            name: "range_past_the_dimension_in_one_iteration",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter W)(bus p[W]); wire w = p[0].x; endmodule\n",
                "module top;\n",
                "  for (genvar i = 1; i <= 3; i++) begin : g\n",
                "    bus a[i*2]();\n",
                "    leaf #(.W(i+1)) u(.p(a[0:i+1]));\n",
                "  end\n",
                "endmodule\n",
            ),
            verilator: "Slice selection index '[0:2]' outside data type's '[0:1]'",
            ours: &["index 2 of the range select `[0:i+1]` of instance array `a` is out of range: its elements are indexed from 0 to 1 (a[0:i+1] in the generate block `top.g[1]`)"],
        },
        // A known nonpositive width (IEEE 1800 §11.5.1) is invalid even
        // when the plan cannot read the parameters of the package.
        Port {
            name: "indexed_range_upward_with_zero_width",
            program: concat!(
                "package cfg; parameter int N = 4; parameter int B = 1; endpackage\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[1]); endmodule\n",
                "module top; bus a[cfg::N](); leaf u(.p(a[cfg::B +: 0])); endmodule\n",
            ),
            verilator: "mismatch between port which is an interface array of size 1",
            ours: &["must have a positive width, found 0"],
        },
        Port {
            name: "indexed_range_downward_with_zero_width",
            program: concat!(
                "package cfg; parameter int N = 4; parameter int B = 1; endpackage\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[1]); endmodule\n",
                "module top; bus a[cfg::N](); leaf u(.p(a[cfg::B -: 0])); endmodule\n",
            ),
            verilator: "mismatch between port which is an interface array of size 1",
            ours: &["must have a positive width, found 0"],
        },
        Port {
            name: "indexed_range_upward_with_negative_width",
            program: concat!(
                "package cfg; parameter int N = 4; parameter int B = 1; endpackage\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[1]); endmodule\n",
                "module top; bus a[cfg::N](); leaf u(.p(a[cfg::B +: -1])); endmodule\n",
            ),
            verilator: "Width of :+ or :- is < 0",
            ours: &["must have a positive width, found -1"],
        },
        Port {
            name: "indexed_range_downward_with_negative_width",
            program: concat!(
                "package cfg; parameter int N = 4; parameter int B = 1; endpackage\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[1]); endmodule\n",
                "module top; bus a[cfg::N](); leaf u(.p(a[cfg::B -: -1])); endmodule\n",
            ),
            verilator: "Width of :+ or :- is < 0",
            ours: &["must have a positive width, found -1"],
        },
        Port {
            name: "indexed_ranges_with_positive_width_and_package_bounds",
            program: concat!(
                "package cfg; parameter int N = 4; parameter int B = 1; endpackage\n",
                "interface bus; endinterface\n",
                "module leaf(bus p[1], bus q[1]); endmodule\n",
                "module top; bus a[cfg::N](); leaf u(.p(a[cfg::B +: 1]), .q(a[cfg::B -: 1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        // A range within the dimension is read by both.
        Port {
            name: "range_within_the_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[8](); leaf u(.p(a[3:6])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "range_within_a_dimension_written_as_a_range",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[4:1](); leaf u(.p(a[4:1])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "indexed_ranges_within_the_dimension",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4], bus q[4]); wire w = p[0].x, z = q[0].x; endmodule\n",
                "module top; bus a[8](); leaf u(.p(a[4+:4]), .q(a[3-:4])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "a_range_within_the_dimension_by_position",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[8](); leaf u(a[3-:4]); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "a_range_of_the_second_dimension_within_it",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                "module top; bus a[2][4](); leaf u(.p(a[1][0:3])); endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "a_range_within_the_dimension_of_each_iteration",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf #(parameter W)(bus p[W]); wire w = p[0].x; endmodule\n",
                "module top;\n",
                "  for (genvar i = 1; i <= 3; i++) begin : g\n",
                "    bus a[i*2]();\n",
                "    leaf #(.W(i+1)) u(.p(a[0:i]));\n",
                "  end\n",
                "endmodule\n",
            ),
            verilator: "",
            ours: &[],
        },
    ]);
}

/// Verilator 5.054 refuses a range select whose order runs against the
/// dimension of the array unless it covers the whole array: `a[6:3]` of
/// `a[0:7]` is `Slice selection '[6:3]' has reversed range order versus data
/// type's '[0:7]'`, for an interface array as for any other. No clause of
/// IEEE 1800-2017 states an order for a range select: each index of `[6:3]`
/// is a legal index of the dimension, so the resolver reads the elements the
/// range names (§23.6) and compares the size it selects with the port's
/// dimension (§23.3.3.5). The rule is recorded in
/// `docs/name-resolution-coverage.md`, and this test holds each to its own
/// verdict. Icarus Verilog 13.0 reads no interface port, so only its refusal
/// is checked.
#[test]
fn a_range_select_reversed_against_the_dimension_is_read_where_verilator_refuses_it() {
    check_ports(
        "interface-ports-reversed-range",
        &[
            Port {
                name: "a_partial_range_reversed_against_the_dimension",
                program: concat!(
                    "interface bus; wire x; endinterface\n",
                    "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                    "module top; bus a[8](); leaf u(.p(a[6:3])); endmodule\n",
                ),
                verilator:
                    "Slice selection '[6:3]' has reversed range order versus data type's '[0:7]'",
                ours: &[],
            },
            Port {
                name: "a_partial_range_reversed_against_the_dimension_by_position",
                program: concat!(
                    "interface bus; wire x; endinterface\n",
                    "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                    "module top; bus a[8](); leaf u(a[6:3]); endmodule\n",
                ),
                verilator:
                    "Slice selection '[6:3]' has reversed range order versus data type's '[0:7]'",
                ours: &[],
            },
            Port {
                name: "a_partial_range_reversed_against_a_dimension_written_as_a_range",
                program: concat!(
                    "interface bus; wire x; endinterface\n",
                    "module leaf(bus p[2]); wire w = p[0].x; endmodule\n",
                    "module top; bus a[4:1](); leaf u(.p(a[2:3])); endmodule\n",
                ),
                verilator:
                    "Slice selection '[2:3]' has reversed range order versus data type's '[4:1]'",
                ours: &[],
            },
            // The whole array is read in either order by both.
            Port {
                name: "the_whole_array_in_reverse_order",
                program: concat!(
                    "interface bus; wire x; endinterface\n",
                    "module leaf(bus p[4]); wire w = p[0].x; endmodule\n",
                    "module top; bus a[4](); leaf u(.p(a[3:0])); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
        ],
    );
}

/// Icarus Verilog 13.0 lacks support for external methods (IEEE 1800 §8.24),
/// so Verilator 5.054 is their one reference. It and the resolver accept the
/// external definition of an extern prototype and reject a definition with
/// no matching prototype or a second body for a method defined in the class.
/// They agree on a method of a nested class, `D::m` in the scope of the
/// class that declares `D` (§8.23, §8.24): each accepts a body there, and each
/// refuses a name through a class the outer class does not declare, a method
/// the class does not declare, a method with its body in the class, a body in
/// another scope than the class and one before the class. They agree on a
/// static property of the outer class read by name and on an instance
/// property read through a handle (§8.23), and on a type written in the scope
/// of the class in the header of the definition, `function C::T C::f()`: each
/// accepts it, and each refuses `C::T` when the class declares no `T`. They
/// agree on a nested class named through the class that declares it,
/// `function int C::D::m()` in `C`, which each accepts, and on a class named
/// through its package, `function int pk::G::f()`: each refuses it outside
/// the package, before the class, with no prototype, with a second body and
/// through a name the package does not declare as a class. Each refuses an
/// `extern` prototype that no declaration outside the class completes, one
/// beside a declaration that names another member or class included. Where they
/// differ is the next test and `a_method_named_through_its_package_follows_the_standard`.
#[test]
fn out_of_block_methods_agree_with_verilator() {
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "extern_prototype_with_its_body_outside_the_class",
            concat!(
                "class C; extern function int m(int i); endclass\n",
                "function int C::m(int i); return i * 2; endfunction\n",
                "module top; initial begin C c = new; $display(c.m(3)); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "body_outside_the_class_with_no_prototype",
            concat!(
                "class C; extern function int m(); endclass\n",
                "function int C::none(); return 1; endfunction\n",
                "module top; initial begin C c = new; end endmodule\n",
            ),
            &[
                "extern not found that declares 'none'",
                "Definition not found for extern prototype 'm'",
            ],
            &["`C` declares no method `none`", "the method `m` of `C` is declared `extern`"],
        ),
        (
            "second_body_outside_the_class",
            concat!(
                "class C; function int m(); return 1; endfunction endclass\n",
                "function int C::m(); return 2; endfunction\n",
                "module top; initial begin C c = new; end endmodule\n",
            ),
            &["Duplicate declaration of function: 'm'"],
            &["the method `m` of `C` has its body in the class"],
        ),
        (
            "body_of_a_nested_class_method_in_the_scope_of_the_outer_class",
            concat!(
                "class C; static int q = 1; class D; int r = 2; extern function int m(); endclass\n",
                "  function int D::m(); return q + r; endfunction endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "body_of_a_nested_class_method_inside_the_module_in_the_scope_of_the_outer_class",
            concat!(
                "module top; class C; class D; extern function int m(); endclass\n",
                "  function int D::m(); return 5; endfunction endclass\n",
                "initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "static_property_of_the_outer_class_read_by_name",
            concat!(
                "class C; static int q = 1; class D; function int f(); return q; endfunction endclass endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.f()); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "property_of_the_outer_class_read_through_a_handle",
            concat!(
                "class C; int q = 1; class D; C outer; function int f(); return outer.q; endfunction endclass endclass\n",
                "module top; initial begin automatic C::D d = new; d.outer = new; $display(d.f()); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "return_type_written_in_the_scope_of_the_class",
            concat!(
                "class C; typedef int T; extern function T f(int i); endclass\n",
                "function C::T C::f(int i); return i + 1; endfunction\n",
                "module top; initial begin automatic C c = new; $display(c.f(1)); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "argument_type_written_in_the_scope_of_the_class",
            concat!(
                "class C; typedef int T; extern function int f(T x); endclass\n",
                "function int C::f(C::T x); return x + 1; endfunction\n",
                "module top; initial begin automatic C c = new; $display(c.f(1)); end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "nested_class_method_through_a_class_the_outer_class_does_not_declare",
            concat!(
                "class C; class D; extern function int m(); endclass endclass\n",
                "function int C::E::m(); return 5; endfunction\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            &[
                "Package/class for 'External definition :: reference' not found: 'E'",
            ],
            &["`C::E::m` names `E`", "the method `m` of `D` is declared `extern`"],
        ),
        (
            "nested_class_body_with_no_prototype",
            concat!(
                "class C; class D; endclass\n",
                "  function int D::m(); return 5; endfunction endclass\n",
                "module top; initial begin $display(1); end endmodule\n",
            ),
            &["extern not found that declares 'm'"],
            &["`D` declares no method `m`"],
        ),
        (
            "second_body_for_a_nested_class_method",
            concat!(
                "class C; class D; function int m(); return 1; endfunction endclass\n",
                "  function int D::m(); return 2; endfunction endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            &["Duplicate declaration of function: 'm'"],
            &["the method `m` of `D` has its body in the class"],
        ),
        (
            "nested_class_body_in_another_scope_than_the_class",
            concat!(
                "module m; class C; class D; extern function int m(); endclass endclass endmodule\n",
                "module n; function int C::D::m(); return 5; endfunction endmodule\n",
                "module top; m u(); n v(); endmodule\n",
            ),
            &[
                "Package/class for 'External definition :: reference' not found: 'C'",
                "Definition not found for extern prototype 'm'",
            ],
            &["`C::D::m` is declared in another scope than the class `C`"],
        ),
        (
            "nested_class_body_before_the_class",
            concat!(
                "function int C::D::m(); return 5; endfunction\n",
                "class C; class D; extern function int m(); endclass endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            &[
                "Package/class for 'External definition :: reference' not found: 'C'",
            ],
            &["`C::D::m` is declared before the class `C`"],
        ),
        (
            "return_type_the_class_does_not_declare",
            concat!(
                "class C; extern function int f(); endclass\n",
                "function C::T C::f(); return 1; endfunction\n",
                "module top; initial begin automatic C c = new; $display(c.f()); end endmodule\n",
            ),
            &["Can't find typedef/interface: 'T'"],
            &["`T` is not declared in class `C`"],
        ),
        // A nested class is named through the class that declares it, in
        // that class after its `endclass` (§8.23, §8.24).
        (
            "body_of_a_nested_class_method_named_through_its_outer_class",
            concat!(
                "class C; static int q = 1; class D; int r = 2; extern function int m(); endclass\n",
                "  function int C::D::m(); return q + r; endfunction endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            &[],
            &[],
        ),
        // A class is named through its package, `function int pk::G::f()`
        // (A.1.4, A.2.2.2). Verilator 5.054 reads no package there and
        // refuses every such declaration, `Extern declaration's scope is
        // not a defined class`. It refuses the programs below as the
        // resolver does; the one the resolver accepts is in
        // `a_method_named_through_its_package_follows_the_standard`.
        (
            "body_named_through_its_package_outside_the_package",
            concat!(
                "package pk; class G; int p = 1; extern function int f(int i); endclass endpackage\n",
                "function int pk::G::f(int i); return i + p; endfunction\n",
                "module top; initial begin automatic pk::G h = new; $display(h.f(1)); end endmodule\n",
            ),
            &["Extern declaration's scope is not a defined class"],
            &["`pk::G::f` is declared in another scope than the class `G`"],
        ),
        (
            "body_named_through_its_package_with_no_prototype",
            concat!(
                "package pk; class G; extern function int f(); endclass\n",
                "  function int pk::G::none(); return 1; endfunction endpackage\n",
                "module top; initial begin automatic pk::G h = new; end endmodule\n",
            ),
            &["Definition not found for extern prototype 'f'"],
            &["`pk::G` declares no method `none`", "the method `f` of `G` is declared `extern`"],
        ),
        (
            "second_body_named_through_its_package",
            concat!(
                "package pk; class G; function int f(); return 1; endfunction endclass\n",
                "  function int pk::G::f(); return 2; endfunction endpackage\n",
                "module top; initial begin automatic pk::G h = new; end endmodule\n",
            ),
            &["Extern declaration's scope is not a defined class"],
            &["the method `f` of `pk::G` has its body in the class"],
        ),
        (
            "body_named_through_a_name_the_package_does_not_declare_as_a_class",
            concat!(
                "package pk; class G; extern function int f(); endclass\n",
                "  function int pk::Nope::f(); return 1; endfunction endpackage\n",
                "module top; initial begin automatic pk::G h = new; end endmodule\n",
            ),
            &["Package/class for ':: reference' not found: 'Nope'"],
            &["`pk::Nope::f` names `Nope`", "the method `f` of `G` is declared `extern`"],
        ),
        (
            "body_before_the_class_named_through_its_package",
            concat!(
                "package pk;\n",
                "  function int pk::G::f(); return 1; endfunction\n",
                "  class G; extern function int f(); endclass endpackage\n",
                "module top; initial begin automatic pk::G h = new; end endmodule\n",
            ),
            &["Extern declaration's scope is not a defined class"],
            &["`pk::G::f` is declared before the class `G`"],
        ),
        (
            "a_package_alone_before_the_method",
            concat!(
                "package pk; class G; extern function int f(); endclass\n",
                "  function int pk::f(); return 1; endfunction endpackage\n",
                "module top; initial begin automatic pk::G h = new; end endmodule\n",
            ),
            &["Extern declaration's scope is not a defined class"],
            &["`pk::f` names `pk`, which is a package", "the method `f` of `G` is declared `extern`"],
        ),
        // A prototype with no body outside the class (§8.24), which each
        // refuses at the prototype.
        (
            "extern_function_with_no_body",
            concat!(
                "class D; extern function int m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_task_with_no_body",
            concat!(
                "class D; extern task m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_constructor_with_no_body",
            concat!(
                "class D; extern function new(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'new'"],
            &["the method `new` of `D` is declared `extern`"],
        ),
        (
            "extern_static_function_with_no_body",
            concat!(
                "class D; extern static function int m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_virtual_function_with_no_body",
            concat!(
                "class D; extern virtual function int m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_protected_function_with_no_body",
            concat!(
                "class D; extern protected function int m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_local_function_with_no_body",
            concat!(
                "class D; extern local function int m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_no_body_in_an_unused_class",
            concat!(
                "class D; extern function int m(); endclass\n",
                "module top; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_no_body_in_a_nested_class",
            concat!(
                "class C; class D; extern function int m(); endclass endclass\n",
                "module top; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_no_body_in_a_parameterized_class",
            concat!(
                "class D #(int N = 1); extern function int m(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_no_body_in_a_package",
            concat!(
                "package pk; class D; extern function int m(); endclass endpackage\n",
                "module top; pk::D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_no_body_in_a_module",
            concat!(
                "module top; class D; extern function int m(); endclass\n",
                "D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_no_body_in_an_interface",
            concat!(
                "interface bus; class D; extern function int m(); endclass endinterface\n",
                "module top; bus b(); endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_with_a_body_in_a_derived_class_alone",
            concat!(
                "class D; extern function int m(); endclass\n",
                "class E extends D; function int m(); return 1; endfunction endclass\n",
                "module top; E q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["the method `m` of `D` is declared `extern`"],
        ),
        (
            "two_extern_methods_with_no_body",
            concat!(
                "class D; extern function int m(); extern task t(); endclass\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'", "Definition not found for extern prototype 't'"],
            &["the method `m` of `D` is declared `extern`", "the method `t` of `D` is declared `extern`"],
        ),
        (
            "body_for_a_method_a_derived_class_inherits",
            concat!(
                "class D; extern function int m(); endclass class E extends D; endclass\n",
                "function int E::m(); return 1; endfunction\n",
                "module top; D q = new; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["`E` declares no method `m`", "the method `m` of `D` is declared `extern`"],
        ),
        (
            "extern_function_of_an_interface_class",
            concat!(
                "interface class D; extern function int m(); endclass\n",
                "module top; endmodule\n",
            ),
            &["Definition not found for extern prototype 'm'"],
            &["`m` is a method of interface class `D` that is not pure virtual"],
        ),
        (
            "a_task_for_the_prototype_of_a_function",
            concat!(
                "class D; extern function int m(); endclass\n",
                "task D::m(); endtask\n",
                "module top; D q = new; endmodule\n",
            ),
            &["In prototype for 'm', return data type does not match"],
            &["the prototype of `m` in `D` is a function"],
        ),
        (
            "pure_virtual_function_with_no_body",
            concat!(
                "virtual class D; pure virtual function int m(); endclass\n",
                "module top; endmodule\n",
            ),
            &[],
            &[],
        ),
    ];
    let work = Scratch::new("iapyx-names", "out-of-block");
    let mut failures = Vec::new();
    for (index, &(name, program, errors, reported)) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("case {index} ({name}): {ours:?}");
        if !ours_as_expected(&ours, reported) {
            failures.push(format!("case {index} ({name}): iapyx {ours:?}"));
        }
        let verdict = verilator(&source);
        if !verdict_as_expected(&verdict, errors) {
            failures.push(format!(
                "case {index} ({name}): Verilator {version} {verdict:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An instance declared beside a class is read by its name from the class
/// body (§23.8 step a), however the class is written: beside the instance in
/// a generate block, which the name reaches by its own name and through the
/// block; in a nested class; in a method declared outside its class; in a
/// parameterized class; in a constraint; and through an interface port of
/// the element, to an instance in the interface. Verilator 5.054 reads each;
/// Icarus Verilog 13.0 reads none of these forms of class, a class in a
/// generate block making it fail an assertion, so it is held to its refusal
/// alone. The programs both references read are in `ACCEPTED`, and the
/// target of each instance is asserted in `name_resolution.rs`.
#[test]
fn a_downward_name_from_a_class_body_agrees_with_verilator_where_icarus_cannot_read_the_class() {
    let leaf = "module leaf; int y = 5; endmodule\n";
    let read = "class C; function int f(); return foo.y; endfunction endclass";
    let in_block = format!("{leaf}module top; if (1) begin : g leaf foo(); {read} end endmodule\n");
    let through_block = format!(
        concat!(
            "{leaf}module top; if (1) begin : g leaf foo(); ",
            "class C; function int f(); return g.foo.y; endfunction endclass end endmodule\n"
        ),
        leaf = leaf
    );
    let programs = [
        Typed {
            name: "class_and_instance_in_a_generate_block",
            program: &in_block,
            verilator: "",
            iverilog: "failed assertion !pform_cur_generate",
            ours: &[],
        },
        Typed {
            name: "class_in_a_generate_block_names_the_block",
            program: &through_block,
            verilator: "",
            iverilog: "failed assertion !pform_cur_generate",
            ours: &[],
        },
        Typed {
            name: "nested_class",
            program: &format!(
                concat!(
                    "{leaf}module top; leaf foo(); class C; class D; ",
                    "function int f(); return foo.y; endfunction endclass endclass endmodule\n"
                ),
                leaf = leaf
            ),
            verilator: "",
            iverilog: "Invalid class item",
            ours: &[],
        },
        Typed {
            name: "method_declared_outside_its_class",
            program: &format!(
                concat!(
                    "{leaf}module top; leaf foo(); class C; extern function int f(); endclass; ",
                    "function int C::f(); return foo.y; endfunction endmodule\n"
                ),
                leaf = leaf
            ),
            verilator: "",
            iverilog: "External methods are not yet supported",
            ours: &[],
        },
        Typed {
            name: "parameterized_class",
            program: &format!(
                concat!(
                    "{leaf}module top; leaf foo(); class C#(int W = 1); ",
                    "function int f(); return foo.y; endfunction endclass endmodule\n"
                ),
                leaf = leaf
            ),
            verilator: "",
            iverilog: "Invalid module item",
            ours: &[],
        },
        Typed {
            name: "constraint",
            program: &format!(
                "{leaf}module top; leaf foo(); class C; constraint c {{ foo.y == 5; }} endclass endmodule\n"
            ),
            verilator: "",
            iverilog: "sorry: Constraint declarations not supported",
            ours: &[],
        },
        Typed {
            name: "through_an_interface_port_of_the_element",
            program: concat!(
                "module leaf; int z = 3; endmodule\n",
                "interface ia; leaf s(); endinterface\n",
                "module mid(ia ib); class C; function int f(); return ib.s.z; endfunction endclass endmodule\n",
                "module top; ia a(); mid m(a); endmodule\n",
            ),
            verilator: "",
            iverilog: "Module instantiations are not allowed in interfaces",
            ours: &[],
        },
    ];
    check_typed("class-downward", &programs);
}

/// Verilator 5.054 reads no package name in a declaration outside the
/// class: `function int pk::G::f()`, written in the package `pk` where
/// IEEE 1800 §8.24 puts it, is refused as `Extern declaration's scope is not
/// a defined class`. The class is named through its package as any other
/// name is (§26.2, A.1.4, A.2.2.2), so the resolver reads the declaration
/// there, and this test holds each to its own verdict. A nested class named
/// through its package inside the class that declares it makes Verilator
/// report an internal fault, so that form is in `name_resolution.rs` alone.
#[test]
fn a_method_named_through_its_package_follows_the_standard() {
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let refused = "Extern declaration's scope is not a defined class";
    let programs: &[(&str, &str)] = &[
        (
            "function_named_through_its_package_in_the_package",
            concat!(
                "package pk;\n",
                "  class G;\n",
                "    int p = 1;\n",
                "    extern function int f(int i);\n",
                "  endclass\n",
                "  function int pk::G::f(int i); return i + p; endfunction\n",
                "endpackage\n",
                "module top; initial begin automatic pk::G h = new; $display(h.f(1)); end endmodule\n",
            ),
        ),
        (
            "task_named_through_its_package_in_the_package",
            concat!(
                "package pk;\n",
                "  class G;\n",
                "    int p;\n",
                "    extern task t();\n",
                "  endclass\n",
                "  task pk::G::t(); $display(p); endtask\n",
                "endpackage\n",
                "module top; initial begin automatic pk::G h = new; h.t(); end endmodule\n",
            ),
        ),
    ];
    let work = Scratch::new("iapyx-names", "package-out-of-block");
    let mut failures = Vec::new();
    for (index, &(name, program)) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("case {index} ({name}): {ours:?}");
        match &ours {
            Ok(diagnostics) if diagnostics.is_empty() => {}
            _ => failures.push(format!("case {index} ({name}): iapyx {ours:?}")),
        }
        let verdict = verilator(&source);
        if !matches!(&verdict, Err(error) if error.contains(refused)) {
            failures.push(format!(
                "case {index} ({name}): Verilator {version} {verdict:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A constraint declared outside its class, `constraint D::k { ... }`
/// (IEEE 1800 §18.5.1), with what Verilator 5.054 and the resolver report,
/// each by a fragment, and nothing for a program accepted. Icarus Verilog
/// 13.0 refuses the prototype of a constraint at syntax, so Verilator is the
/// one reference. Each program ends with a module `top` that constructs a
/// `D`, unless it declares `top` itself.
struct OutsideConstraint<'a> {
    name: &'a str,
    program: &'a str,
    verilator: &'a [&'a str],
    ours: &'a [&'a str],
}

/// Holds Verilator and the resolver each to its own verdict on each program.
fn check_outside_constraints(scratch: &str, programs: &[OutsideConstraint<'_>]) {
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let work = Scratch::new("iapyx-names", scratch);
    let mut failures = Vec::new();
    for (index, probe) in programs.iter().enumerate() {
        let name = probe.name;
        let mut program = probe.program.to_owned();
        if !program.contains("module top;") {
            program.push_str("module top; D q = new; endmodule\n");
        }
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        let ours = ours(&program);
        eprintln!("case {index} ({name}): {ours:?}");
        if !ours_as_expected(&ours, probe.ours) {
            failures.push(format!("case {index} ({name}): iapyx {ours:?}"));
        }
        let verdict = verilator(&source);
        if !verdict_as_expected(&verdict, probe.verilator) {
            failures.push(format!(
                "case {index} ({name}): Verilator {version} {verdict:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Verilator 5.054 and the resolver agree on a constraint whose block is
/// written outside its class, in the scope of the class and after it (IEEE
/// 1800 §18.5.1). Each reads the names of the block in the class, whatever
/// the enclosing scope declares, and the block declares no name in that
/// scope. Each refuses a name nothing declares, a block for no prototype, a
/// second block and one before the class. Each refuses an `extern` prototype
/// with no block, and accepts the implicit form without one. Where they
/// differ is `external_constraint_disagreements_with_verilator_follow_the_standard`.
#[test]
fn external_constraints_agree_with_verilator() {
    macro_rules! class {
        () => {
            "class D; rand int d; extern constraint k; endclass\n"
        };
    }
    macro_rules! block {
        () => {
            "constraint D::k { d > 3; }\n"
        };
    }
    const NO_PROTOTYPE: &str = "extern not found that declares 'k'";
    const SECOND: &str = "Duplicate declaration of constraint: 'k'";
    const NO_CLASS: &str = "Package/class for 'External definition :: reference' not found: 'D'";
    let accepted = |name, program| OutsideConstraint {
        name,
        program,
        verilator: &[],
        ours: &[],
    };
    check_outside_constraints(
        "external-constraints",
        &[
            accepted("a property of the class", concat!(class!(), block!())),
            accepted(
                "a property a variable of the unit has the name of",
                concat!("int d;\n", class!(), block!()),
            ),
            accepted(
                "an inherited property",
                concat!(
                    "class B; rand int e; endclass\n",
                    "class D extends B; rand int d; extern constraint k; endclass\n",
                    "constraint D::k { d > e; }\n",
                ),
            ),
            accepted(
                "a local property",
                concat!(
                    "class D; local rand int d; extern constraint k; endclass\n",
                    block!(),
                ),
            ),
            accepted(
                "an enum literal of the class",
                concat!(
                    "class D; typedef enum {A, B} e_t; rand e_t d; extern constraint k; endclass\n",
                    "constraint D::k { d == A; }\n",
                ),
            ),
            accepted(
                "a method of the class",
                concat!(
                    "class D; rand int d; function int f(); return 3; endfunction\n",
                    "  extern constraint k; endclass\n",
                    "constraint D::k { d > f(); }\n",
                ),
            ),
            accepted(
                "a property through a handle",
                concat!(
                    "class H; rand int e; endclass\n",
                    "class D; rand int d; rand H h; extern constraint k; endclass\n",
                    "constraint D::k { d > h.e; }\n",
                ),
            ),
            accepted(
                "this and super",
                concat!(
                    "class B; rand int b; endclass\n",
                    "class D extends B; rand int d; extern constraint k; endclass\n",
                    "constraint D::k { this.d > super.b; }\n",
                ),
            ),
            accepted(
                "the implicit prototype",
                concat!("class D; rand int d; constraint k; endclass\n", block!()),
            ),
            accepted(
                "each form of a constraint",
                concat!(
                    "class D; rand int d, e; rand bit b; extern constraint k; endclass\n",
                    "constraint D::k { solve b before d; b -> d > 3; if (b) e > 1; else e < 1;\n",
                    "  d inside {1, [4:e]}; soft d > 2; }\n",
                ),
            ),
            accepted(
                "a parameterized class",
                concat!(
                    "class D #(int N = 4); rand int d; extern constraint k; endclass\n",
                    "constraint D::k { d > N; }\n",
                ),
            ),
            accepted(
                "a parameter between the class and the block",
                concat!(
                    class!(),
                    "parameter P = 3;\n",
                    "constraint D::k { d > P; }\n",
                ),
            ),
            accepted(
                "a class and its block in a package",
                concat!(
                    "package pk;\n",
                    class!(),
                    block!(),
                    "endpackage\n",
                    "module top; pk::D q = new; endmodule\n",
                ),
            ),
            accepted(
                "a class and its block in a module",
                concat!(
                    "module top;\n",
                    class!(),
                    block!(),
                    "D q = new; endmodule\n"
                ),
            ),
            accepted(
                "two classes with a constraint of one name",
                concat!(
                    class!(),
                    block!(),
                    "class E; rand int e; extern constraint k; endclass\n",
                    "constraint E::k { e > 3; }\n",
                ),
            ),
            accepted(
                "a variable of the scope with the name of the constraint",
                concat!(class!(), "int k;\n", block!()),
            ),
            accepted(
                "constraint_mode of the constraint",
                concat!(
                    class!(),
                    block!(),
                    "module top; D q = new; initial q.k.constraint_mode(0); endmodule\n",
                ),
            ),
            OutsideConstraint {
                name: "a name nothing declares",
                program: concat!(class!(), "constraint D::k { d > nosuch; }\n"),
                verilator: &["Can't find definition of variable: 'nosuch'"],
                ours: &["`nosuch` is not declared"],
            },
            OutsideConstraint {
                name: "a class with no prototype",
                program: concat!("class D; rand int d; endclass\n", block!()),
                verilator: &[NO_PROTOTYPE],
                ours: &["`D` declares no constraint `k`"],
            },
            OutsideConstraint {
                name: "a name that is no class",
                program: concat!("int D;\n", block!(), "module top; endmodule\n"),
                verilator: &[NO_CLASS],
                ours: &["`D::k` names `D`, which the scope does not declare as a class"],
            },
            OutsideConstraint {
                name: "a second block",
                program: concat!(class!(), block!(), block!()),
                verilator: &[SECOND],
                ours: &["`D::k` is declared outside the class again"],
            },
            OutsideConstraint {
                name: "a constraint with its block in the class",
                program: concat!(
                    "class D; rand int d; constraint k { d > 1; } endclass\n",
                    block!(),
                ),
                verilator: &[SECOND],
                ours: &["the constraint `k` of `D` has its block in the class"],
            },
            OutsideConstraint {
                name: "a pure constraint",
                program: concat!(
                    "virtual class D; rand int d; pure constraint k; endclass\n",
                    block!(),
                    "class E extends D; constraint k { d > 3; } endclass\n",
                    "module top; E q = new; endmodule\n",
                ),
                verilator: &[SECOND],
                ours: &["the constraint `k` of `D` is pure"],
            },
            OutsideConstraint {
                name: "a block before the class",
                program: concat!(block!(), class!()),
                verilator: &[NO_CLASS],
                ours: &["`D::k` is declared before the class `D`"],
            },
            OutsideConstraint {
                name: "a prototype with no block",
                program: "class D; rand int d; extern constraint k; endclass\n",
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a static prototype with no block",
                program: "class D; rand int d; extern static constraint k; endclass\n",
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a prototype with no block in an unused class",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass\n",
                    "module top; endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a prototype with no block in a nested class",
                program: concat!(
                    "class C; class D; rand int d; extern constraint k; endclass endclass\n",
                    "module top; endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a prototype with no block in a parameterized class",
                program: "class D #(int N = 1); rand int d; extern constraint k; endclass\n",
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a prototype with no block in a package",
                program: concat!(
                    "package pk; class D; rand int d; extern constraint k; endclass endpackage\n",
                    "module top; pk::D q = new; endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a prototype with no block in a module",
                program: concat!(
                    "module top; class D; rand int d; extern constraint k; endclass\n",
                    "D q = new; endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a prototype with no block in an interface",
                program: concat!(
                    "interface bus; class D; rand int d; extern constraint k; endclass endinterface\n",
                    "module top; bus b(); endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a block in a derived class alone",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass\n",
                    "class E extends D; constraint k { d > 1; } endclass\n",
                    "module top; E q = new; endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "two prototypes with no block",
                program: "class D; rand int d; extern constraint j; extern constraint k; endclass\n",
                verilator: &["Definition not found for extern prototype 'j'", "Definition not found for extern prototype 'k'"],
                ours: &["the constraint `j` of `D` is declared `extern`", "the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a block for another name beside a prototype",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass\n",
                    "constraint D::n { d > 3; }\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'", "extern not found that declares 'n'"],
                ours: &["`D` declares no constraint `n`", "the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "a block for a constraint a derived class inherits",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass class E extends D; endclass\n",
                    "constraint E::k { d > 3; }\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["`E` declares no constraint `k`", "the constraint `k` of `D` is declared `extern`"],
            },
            OutsideConstraint {
                name: "an extern constraint of an interface class",
                program: concat!(
                    "interface class D; extern constraint k; endclass\n",
                    "module top; endmodule\n",
                ),
                verilator: &["Definition not found for extern prototype 'k'"],
                ours: &["`k` is a constraint block of interface class `D`"],
            },
            accepted(
                "the implicit prototype with no block",
                "class D; rand int d; constraint k; endclass\n",
            ),
            accepted(
                "a static implicit prototype with no block",
                "class D; rand int d; static constraint k; endclass\n",
            ),
            accepted(
                "a pure constraint nothing overrides",
                concat!(
                    "virtual class D; rand int d; pure constraint k; endclass\n",
                    "module top; endmodule\n",
                ),
            ),
            accepted(
                "static on both the extern prototype and the block",
                concat!(
                    "class D; rand int d; extern static constraint k; endclass\n",
                    "static constraint D::k { d > 3; }\n",
                ),
            ),
            accepted(
                "static on both the implicit prototype and the block",
                concat!(
                    "class D; rand int d; static constraint k; endclass\n",
                    "static constraint D::k { d > 3; }\n",
                ),
            ),
        ],
    );
}

/// Where Verilator 5.054 differs from IEEE 1800-2017 on a constraint
/// declared outside its class, the resolver follows the standard. §18.5.1:
/// the block is in the scope of the class, so one in a module for a class
/// of the compilation unit is outside it; Verilator reads it. A nested
/// class is declared in the scope of its outer class (§8.23), where its
/// constraint is completed, and a class is named through its package
/// (§26.2) and through `$unit` (§3.12.1) there as anywhere, as in
/// `function int pk::D::m()`; Verilator refuses the first at syntax and the
/// others as unsupported. §18.5.11: `static` is written on both the prototype
/// and the block, or on neither; Verilator accepts it on one alone.
#[test]
fn external_constraint_disagreements_with_verilator_follow_the_standard() {
    const UNSUPPORTED: &str = "Unsupported: extern constraint definition with class-in-class";
    check_outside_constraints(
        "external-constraints-differ",
        &[
            OutsideConstraint {
                name: "a block in another scope than the class",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass\n",
                    "module top; constraint D::k { d > 3; }\n",
                    "D q = new; endmodule\n",
                ),
                verilator: &[],
                ours: &["`D::k` is declared in another scope than the class `D`"],
            },
            OutsideConstraint {
                name: "a nested class, in the class that declares it",
                program: concat!(
                    "class C; class D; rand int d; extern constraint k; endclass\n",
                    "constraint D::k { d > 3; } endclass\n",
                    "module top; C::D q = new; endmodule\n",
                ),
                verilator: &["syntax error, unexpected IDENTIFIER-::"],
                ours: &[],
            },
            OutsideConstraint {
                name: "a class named through its package",
                program: concat!(
                    "package pk; class D; rand int d; extern constraint k; endclass\n",
                    "constraint pk::D::k { d > 3; } endpackage\n",
                    "module top; pk::D q = new; endmodule\n",
                ),
                verilator: &[UNSUPPORTED],
                ours: &[],
            },
            OutsideConstraint {
                name: "a class named through the unit",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass\n",
                    "constraint $unit::D::k { d > 3; }\n",
                ),
                verilator: &[UNSUPPORTED],
                ours: &[],
            },
            OutsideConstraint {
                name: "static on the extern prototype alone",
                program: concat!(
                    "class D; rand int d; extern static constraint k; endclass\n",
                    "constraint D::k { d > 3; }\n",
                ),
                verilator: &[],
                ours: &["the prototype of `k` in `D` is `static` and `D::k` is not"],
            },
            OutsideConstraint {
                name: "static on the implicit prototype alone",
                program: concat!(
                    "class D; rand int d; static constraint k; endclass\n",
                    "constraint D::k { d > 3; }\n",
                ),
                verilator: &[],
                ours: &["the prototype of `k` in `D` is `static` and `D::k` is not"],
            },
            OutsideConstraint {
                name: "static on the block of an extern prototype alone",
                program: concat!(
                    "class D; rand int d; extern constraint k; endclass\n",
                    "static constraint D::k { d > 3; }\n",
                ),
                verilator: &[],
                ours: &["`D::k` is `static` and its prototype in `D` is not"],
            },
            OutsideConstraint {
                name: "static on the block of an implicit prototype alone",
                program: concat!(
                    "class D; rand int d; constraint k; endclass\n",
                    "static constraint D::k { d > 3; }\n",
                ),
                verilator: &[],
                ours: &["`D::k` is `static` and its prototype in `D` is not"],
            },
        ],
    );
}

/// Icarus Verilog 13.0 reads no class, so Verilator 5.054 is the one
/// reference for a parameterized class (IEEE 1800 §8.25). It and the
/// resolver accept a member of a value whose declared type is a type
/// parameter, read in the specialization that gives the parameter its type:
/// by name, by position, through a specialization of another parameterized
/// class, through a typedef of a specialization and through the default
/// type of the parameter. They refuse a member the specialization does not
/// declare, the unadorned name of a class with no default specialization
/// (§8.25), a parameter the class does not declare, a local parameter of
/// the class and a value given to a type parameter. A class extends a
/// typedef of a specialization as it extends that specialization (§6.18,
/// §8.26). Outside the class, the
/// unadorned name before `::` is illegal (§8.25.1): Verilator 5.054 warns,
/// `%Warning-NONSTD`, and passes the program, so `name_resolution.rs` covers
/// that rule alone.
#[test]
fn parameterized_classes_agree_with_verilator() {
    let classes = concat!(
        "class D; int m; endclass\n",
        "class E; int n; endclass\n",
        "class B #(int K = 1); int q; endclass\n",
        "class C #(type T = int, int W = 1); T x; endclass\n",
        "class F #(type V = D); V z; endclass\n",
        "class N #(int p, int r = 1); int s; endclass\n",
        "class K #(localparam int q = 1, parameter type T = int); T x; endclass\n",
        "package pk; class D; int m; endclass class Q #(int P); endclass endpackage\n",
        "class G #(type T = pk::D); T x; endclass\n",
        "class H #(type T = D, type U = T); U x; endclass\n",
        "class QE; int n; endclass\n",
        "class QU #(type T = QE, type U = T); endclass\n",
        "class QB #(type T = QE); static T s; typedef T elem_t; endclass\n",
        "class QC #(type U = QE) extends QB#(U); endclass\n",
        "class QN #(type T = QE); class Inner; T x; static T s; endclass Inner i; endclass\n",
    );
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "member_through_a_named_type_parameter",
            "module top; C #(.T(D)) a; initial $display(a.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_positional_type_parameter",
            "module top; C #(D, 2) a; initial $display(a.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_specialization_of_a_parameterized_class",
            "module top; C #(B #(3)) a; initial $display(a.x.q); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_typedef_of_a_specialization",
            "module top; typedef C #(D) CD_t; CD_t a; initial $display(a.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "base_class_named_through_a_typedef_of_a_specialization",
            "typedef C#(D) TD; class X extends TD; endclass\n\
             module top; X v; initial $display(v.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "base_class_named_through_a_typedef_of_a_specialization_rejects_a_member_of_the_default",
            "typedef C#(D) TD; class X extends TD; endclass\n\
             module top; X v; initial $display(v.x.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["`x` is a variable and has no member `n` (v.x.n)"],
        ),
        (
            "member_through_the_default_type_of_a_type_parameter",
            "module top; F a; initial $display(a.z.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "qualified_type_actual_and_default",
            "module top; C #(.T(pk::D)) a; G b; G #(.T()) c; initial $display(a.x.m, b.x.m, c.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "explicit_builtin_overrides_class_default",
            "module top; F #(int) a; initial $display(a.z.m); endmodule\n",
            &["Member"],
            &["`z` is a variable and has no member `m`"],
        ),
        (
            "dependent_default_in_specialization",
            "module top; H #(E) a; H b; initial $display(a.x.n, b.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "derived_parameter_forwarded_to_base",
            "class Mid #(type U = D) extends C#(.T(U)); endclass\n\
             module top; Mid a; Mid#(E) b; initial $display(a.x.m, b.x.n); endmodule\n",
            &[],
            &[],
        ),
        (
            "overridden_derived_parameter_changes_inherited_member",
            "class Mid #(type U = D) extends C#(U); endclass\n\
             module top; Mid#(E) b; initial $display(b.x.m); endmodule\n",
            &["Member 'm' not found in class 'E'"],
            &["`x` is a variable and has no member `m`"],
        ),
        (
            "dependent_default_does_not_use_overridden_type",
            "module top; H #(E) a; initial $display(a.x.m); endmodule\n",
            &["Member 'm' not found in class 'E'"],
            &["`x` is a variable and has no member `m`"],
        ),
        (
            "positional_override_skips_local_parameter",
            "module top; K #(D) a; initial $display(a.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "positional_override_past_overridable_parameters",
            "module top; K #(D, 2) a; endmodule\n",
            &["Parameter not found"],
            &["its assignment gives more"],
        ),
        (
            "required_parameter_in_nested_type",
            "module top; C #(N) a; endmodule\n",
            &["Class parameter without default value is never given value"],
            &["`N` has no default specialization: parameter `p` has no default value"],
        ),
        (
            "empty_required_parameter_override",
            "module top; N #(.p()) a; endmodule\n",
            &["Class parameter without default value is never given value"],
            &["`N` has no default specialization: parameter `p` has no default value"],
        ),
        (
            "required_parameter_in_scope_prefix",
            "module top; int x = N#()::p; endmodule\n",
            &["Class parameter without default value is never given value"],
            &["`N` has no default specialization: parameter `p` has no default value"],
        ),
        (
            "required_parameter_in_qualified_scope_prefix",
            "module top; int x = pk::Q#()::P; endmodule\n",
            &["Class parameter without default value is never given value"],
            &["`Q` has no default specialization: parameter `P` has no default value"],
        ),
        (
            "unknown_parameter_in_scope_prefix",
            "module top; int x = B#(.BAD(2))::K; endmodule\n",
            &["Parameter not found: 'BAD'"],
            &["parameter `BAD` is not declared by `B`"],
        ),
        (
            "required_parameters_supplied",
            "module top; C #(N#(2)) a; N #(.p(2)) b; int x = N#(2)::p; int y = B#(.K())::K; int z = pk::Q#(2)::P; initial $display(a.x.s, b.s); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_the_specialization_does_not_declare",
            "module top; C #(.T(E)) a; initial $display(a.x.m); endmodule\n",
            &["Member 'm' not found in class 'E'"],
            &["`x` is a variable and has no member `m` (a.x.m)"],
        ),
        (
            "class_with_no_default_specialization_used_by_its_name",
            "module top; N a; initial $display(a.s); endmodule\n",
            &["Class parameter without default value is never given value"],
            &["`N` has no default specialization: parameter `p` has no default value"],
        ),
        (
            "parameter_the_class_does_not_declare",
            "module top; C #(.X(1)) a; initial $display(1); endmodule\n",
            &["Parameter not found: 'X'"],
            &["parameter `X` is not declared by `C`"],
        ),
        (
            "local_parameter_of_the_class_overridden",
            "module top; K #(.q(2)) a; initial $display(1); endmodule\n",
            &["it is a local parameter"],
            &["local parameter `q` of `K` cannot be overridden"],
        ),
        (
            "qualified_dependent_default",
            "module top; QU#(D)::U v; initial $display(v.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "qualified_dependent_default_rejects_a_member_of_the_default",
            "module top; QU#(D)::U v; initial $display(v.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["no member `n`"],
        ),
        (
            "qualified_inherited_type",
            "module top; QC#(D)::elem_t v; initial $display(v.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "qualified_inherited_type_rejects_a_member_of_the_default",
            "module top; QC#(D)::elem_t v; initial $display(v.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["no member `n`"],
        ),
        (
            "qualified_inherited_static_property",
            "module top;  initial $display(QC#(D)::s.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "qualified_inherited_static_property_rejects_a_member_of_the_default",
            "module top;  initial $display(QC#(D)::s.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["no member `n`"],
        ),
        (
            "qualified_nested_class",
            "module top; QN#(D)::Inner v; initial $display(v.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "qualified_nested_class_rejects_a_member_of_the_default",
            "module top; QN#(D)::Inner v; initial $display(v.x.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["no member `n`"],
        ),
        (
            "nested_instance_property",
            "module top; QN#(D) v; initial $display(v.i.x.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "nested_instance_property_rejects_a_member_of_the_default",
            "module top; QN#(D) v; initial $display(v.i.x.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["no member `n`"],
        ),
        (
            "qualified_nested_static_property",
            "module top; initial $display(QN#(D)::Inner::s.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "qualified_nested_static_property_rejects_a_member_of_the_default",
            "module top; initial $display(QN#(D)::Inner::s.n); endmodule\n",
            &["Member 'n' not found in class 'D'"],
            &["no member `n`"],
        ),
        (
            "value_given_to_a_type_parameter",
            "module top; C #(.T(1)) a; initial $display(1); endmodule\n",
            &["Parameter type pin value isn't a type"],
            &["a type parameter override requires a type"],
        ),
    ];
    check_with_verilator_by(
        "parameterized-classes",
        programs
            .iter()
            .map(|&(name, body, errors, ours)| (name, format!("{classes}{body}"), errors, ours)),
        verilator,
    );
}

/// A parameterized base that declares no constructor has an implicit one
/// as well (IEEE 1800 §8.7, §8.25): `super.new()` in a constructor of a
/// class extending a specialization of it calls it, and a constructor the
/// base declares is what it calls then. Icarus Verilog 13.0 reads no
/// parameterized class, so Verilator 5.054 is the one reference; the
/// programs with a base that is not parameterized are among `ACCEPTED` and
/// `REJECTED`.
#[test]
fn super_new_after_a_parameterized_base_agrees_with_verilator() {
    check_with_verilator(
        "super-new",
        &[
            (
                "super_new_after_a_parameterized_base_without_a_constructor",
                concat!(
                    "class Base #(type T = int); T x;\n",
                    "  function T get(); return x; endfunction endclass\n",
                    "class Derived extends Base#(byte); function new(); super.new(); endfunction endclass\n",
                    "module top; Derived d = new; initial $display(d.get()); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "super_new_after_a_parameterized_base_that_declares_a_constructor",
                concat!(
                    "class Base #(type T = int); T x; function new(); x = T'(0); endfunction endclass\n",
                    "class Derived extends Base#(byte); function new(); super.new(); endfunction endclass\n",
                    "module top; Derived d = new; initial $display(d.x); endmodule\n",
                ),
                &[],
                &[],
            ),
        ],
    );
}

/// A `super.new()` call is the first statement executed in a constructor
/// (IEEE 1800 §8.15), after its declarations. Icarus Verilog 13.0 reads no
/// constructor declared outside its class, so Verilator 5.054 is the one
/// reference of those programs: it refuses a call a statement precedes and
/// accepts one after the declarations. Where the references disagree, the
/// resolver follows the standard: a sequential block holds the first
/// statement executed, so the call first in a block that is the first
/// statement is the first statement executed, which Verilator 5.054
/// refuses; and a call under a condition is not executed first, which
/// Icarus Verilog 13.0 accepts.
///
/// A method that is not a constructor has no first statement of a
/// constructor for the call to be, so the resolver reports every call in
/// it, which is where the references disagree most: both accept the call
/// first in such a method, with an argument list and without one, and in a
/// method declared outside the class, and Icarus Verilog 13.0 accepts one
/// under a condition in it. A call a statement precedes, both refuse; the
/// programs with both references are among `REJECTED`, and Icarus Verilog
/// 13.0 reads no method declared outside its class, so those have Verilator
/// 5.054 for their one reference.
#[test]
fn super_new_placement_disagreements_follow_the_standard() {
    const PLACEMENT: &str = "`super.new()` shall be the first statement executed";
    const NOT_FIRST: &str = "'super.new' not first statement";
    const OUTSIDE: &str = "External constructors are not yet supported";
    const OUTSIDE_METHOD: &str = "External methods are not yet supported";
    const IN_F: &str = "`super.new()` shall be the first statement executed in a constructor of the class `D`, and `f` is not a constructor";
    const IN_T: &str = "`super.new()` shall be the first statement executed in a constructor of the class `D`, and `t` is not a constructor";
    let programs = [
        Typed {
            name: "a_super_new_after_a_statement_in_a_constructor_outside_its_class",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x; extern function new(); endclass\n",
                "function D::new();\n",
                "  x = 1;\n",
                "  super.new();\n",
                "endfunction\n",
                "module top; D d = new; initial $display(d.x); endmodule\n",
            ),
            verilator: NOT_FIRST,
            iverilog: OUTSIDE,
            ours: &[PLACEMENT],
        },
        Typed {
            name: "a_super_new_after_the_declarations_of_a_constructor_outside_its_class",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x; extern function new(); endclass\n",
                "function D::new();\n",
                "  int y;\n",
                "  super.new();\n",
                "  x = y;\n",
                "endfunction\n",
                "module top; D d = new; initial $display(d.x); endmodule\n",
            ),
            verilator: "",
            iverilog: OUTSIDE,
            ours: &[],
        },
        Typed {
            name: "a_super_new_first_in_a_block_that_is_the_first_statement",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x;\n",
                "  function new();\n",
                "    begin\n",
                "      super.new();\n",
                "      x = 1;\n",
                "    end\n",
                "  endfunction\n",
                "endclass\n",
                "module top; D d = new; initial $display(d.x); endmodule\n",
            ),
            verilator: NOT_FIRST,
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_super_new_under_a_condition",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x;\n",
                "  function new();\n",
                "    if (x) super.new();\n",
                "  endfunction\n",
                "endclass\n",
                "module top; D d = new; initial $display(d.x); endmodule\n",
            ),
            verilator: NOT_FIRST,
            iverilog: "",
            ours: &[PLACEMENT],
        },
        Typed {
            name: "a_super_new_first_in_a_method_that_is_not_a_constructor",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x;\n",
                "  function void f();\n",
                "    super.new();\n",
                "    x = 1;\n",
                "  endfunction\n",
                "endclass\n",
                "module top; D d = new; initial $display(d.x); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[IN_F],
        },
        Typed {
            name: "a_super_new_without_a_list_first_in_a_method_that_is_not_a_constructor",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x;\n",
                "  function void f();\n",
                "    super.new;\n",
                "    x = 1;\n",
                "  endfunction\n",
                "endclass\n",
                "module top; D d = new; initial $display(d.x); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[IN_F],
        },
        Typed {
            name: "a_super_new_under_a_condition_in_a_method_that_is_not_a_constructor",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x;\n",
                "  function void f();\n",
                "    if (x) super.new();\n",
                "  endfunction\n",
                "endclass\n",
                "module top; D d = new; initial d.f(); endmodule\n",
            ),
            verilator: NOT_FIRST,
            iverilog: "",
            ours: &[IN_F],
        },
        Typed {
            name: "a_super_new_after_a_statement_in_a_method_outside_its_class_that_is_not_a_constructor",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x; extern function void f(); endclass\n",
                "function void D::f();\n",
                "  x = 1;\n",
                "  super.new();\n",
                "endfunction\n",
                "module top; D d = new; initial d.f(); endmodule\n",
            ),
            verilator: NOT_FIRST,
            iverilog: OUTSIDE_METHOD,
            ours: &[IN_F],
        },
        Typed {
            name: "a_super_new_after_a_statement_in_a_task_outside_its_class_that_is_not_a_constructor",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x; extern task t(); endclass\n",
                "task D::t();\n",
                "  x = 1;\n",
                "  super.new();\n",
                "endtask\n",
                "module top; D d = new; initial d.t(); endmodule\n",
            ),
            verilator: NOT_FIRST,
            iverilog: OUTSIDE_METHOD,
            ours: &[IN_T],
        },
        Typed {
            name: "a_super_new_first_in_a_method_outside_its_class_that_is_not_a_constructor",
            program: concat!(
                "class Base; int id; endclass\n",
                "class D extends Base; int x; extern function void f(); endclass\n",
                "function void D::f();\n",
                "  super.new();\n",
                "  x = 1;\n",
                "endfunction\n",
                "module top; D d = new; initial d.f(); endmodule\n",
            ),
            verilator: "",
            iverilog: OUTSIDE_METHOD,
            ours: &[IN_F],
        },
    ];
    check_typed("super-new-placement", &programs);
}

/// Any type can be supplied as a type parameter (IEEE 1800 §8.25), an
/// aggregate written in place included. Its members are read as a
/// declaration's are (§7.2, §7.3), and the names inside it are read where
/// it is written; a member it does not declare is refused. Verilator 5.054
/// is the one reference, Icarus Verilog 13.0 reading no class. It reads
/// each member and refuses each name the resolver refuses, a member a
/// method of the generic class reads for a specialization giving the
/// parameter an aggregate included. It passes a member read through a type
/// parameter of a module that an instantiation gives a typedef of a struct,
/// and reports it in a second instance whose parameter keeps a built-in
/// default by that instance alone, as the resolver reads the member in each
/// instance (§6.20.3); the wording of its refusal is Verilator's own.
#[test]
fn aggregates_given_to_type_parameters_agree_with_verilator() {
    let classes = concat!(
        "class D; int m; endclass\n",
        "class C #(type T = int); T x; T y; endclass\n",
        "class F #(type V = struct packed {int a; bit [7:0] b;});\n",
        "  V z;\n",
        "  function int f(); return z.a; endfunction\n",
        "endclass\n",
        "class B #(type U = int); C #(U) c; endclass\n",
    );
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "member_through_an_aggregate_written_by_name",
            "module top; C #(.T(struct packed {int a; bit [7:0] b;})) s; initial $display(s.x.a, s.x.b, s.y.b); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_an_aggregate_written_by_position",
            "module top; C #(struct packed {int a; bit [7:0] b;}) s; initial $display(s.x.a, s.x.b); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_typedef_of_an_aggregate",
            "module top; typedef struct packed {int a; bit [7:0] b;} S; C #(S) s; initial $display(s.x.a, s.x.b); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_the_default_aggregate_and_a_method_of_the_class",
            "module top; F f; initial $display(f.z.a, f.z.b, f.f()); endmodule\n",
            &[],
            &[],
        ),
        // The method is read in each specialization the design uses.
        (
            "member_through_the_aggregate_a_method_is_read_in",
            "class G #(type T = int); T x; function int g(); return x.a; endfunction endclass\n\
             module top; G #(struct packed {int a;}) s; initial $display(s.g()); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_nested_aggregate",
            "module top; C #(struct packed {int a; struct packed {bit [7:0] b;} n;}) s; initial $display(s.x.a, s.x.n.b); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_an_unpacked_aggregate",
            "module top; C #(struct {int a; int b;}) s; initial $display(s.x.a, s.x.b); endmodule\n",
            &[],
            &[],
        ),
        (
            "aggregate_field_uses_its_enclosing_type_override",
            "typedef struct packed {int a;} S;\n\
             class Outer #(type U = int); C #(struct packed {U field;}) value; endclass\n\
             module top; Outer #(S) v; initial $display(v.value.x.field.a); endmodule\n",
            &[],
            &[],
        ),
        (
            "aggregate_field_loses_its_members_with_an_integer_override",
            "typedef struct packed {int a;} S;\n\
             class Outer #(type U = S); C #(struct packed {U field;}) value; endclass\n\
             module top; Outer #(int) v; initial $display(v.value.x.field.a); endmodule\n",
            &["Unsupported: Member call on object", "BASICDTYPE 'int'"],
            &["`field` is a variable and has no member `a` (v.value.x.field.a)"],
        ),
        (
            "net_used_as_a_field_type_in_a_nested_type_argument",
            "class Inner #(type T = int); T x; endclass\n\
             module top; wire w; C #(struct {Inner #(struct {w d;}) inner;}) outer; endmodule\n",
            &["Expecting a data type: 'w'"],
            &["`w` is a net, not a type"],
        ),
        (
            "member_through_a_field_of_a_class_type",
            "module top; C #(struct {D d; int a;}) s; initial $display(s.x.a, s.x.d.m); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_typedef_of_a_specialization",
            "module top; typedef C #(struct packed {int a;}) CD_t; CD_t e; initial $display(e.x.a); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_an_aggregate_a_base_class_is_given",
            "typedef C #(struct packed {int a;}) TD; class X extends TD; endclass\n\
             module top; X v; initial $display(v.x.a); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_union_written_in_place",
            "module top; C #(union packed {bit [7:0] a; bit [7:0] c;}) u; initial $display(u.x.a, u.x.c); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_member_of_each_of_two_aggregates",
            "module top; C #(struct packed {int a; int b;}) s; C #(struct packed {int q;}) t; initial $display(s.x.a, s.y.b, t.x.q); endmodule\n",
            &[],
            &[],
        ),
        (
            "the_names_of_an_enum_written_in_place",
            "module top; C #(enum {RED, GREEN}) e; initial $display(e.x == RED, e.x.next(), e.x.name()); endmodule\n",
            &[],
            &[],
        ),
        (
            "member_through_a_nested_aggregate_of_another_parameterized_class",
            "module top; B #(struct packed {int a;}) b; initial $display(b.c.x.a); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_type_named_through_a_scope_qualifier_with_an_aggregate",
            "module top; C #(struct packed {int a;})::T v; initial $display(v.a); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_member_the_aggregate_does_not_declare",
            "module top; C #(struct packed {int a;}) s; initial $display(s.x.q); endmodule\n",
            &["Member 'q' not found in structure"],
            &["`x` is a variable and has no member `q` (s.x.q)"],
        ),
        (
            "a_member_the_typedef_of_an_aggregate_does_not_declare",
            "module top; typedef struct packed {int a;} S; C #(S) t; initial $display(t.x.q); endmodule\n",
            &["Member 'q' not found in structure"],
            &["`x` is a variable and has no member `q` (t.x.q)"],
        ),
        (
            "a_member_the_default_aggregate_does_not_declare",
            "module top; F f; initial $display(f.z.q); endmodule\n",
            &["Member 'q' not found in structure"],
            &["`z` is a variable and has no member `q` (f.z.q)"],
        ),
        (
            "a_member_a_nested_aggregate_does_not_declare",
            "module top; C #(struct packed {int a; struct packed {bit [7:0] b;} n;}) s; initial $display(s.x.n.q); endmodule\n",
            &["Member 'q' not found in structure"],
            &["`n` is a variable and has no member `q` (s.x.n.q)"],
        ),
        (
            "a_member_the_class_of_a_field_does_not_declare",
            "module top; C #(struct {D d; int a;}) s; initial $display(s.x.d.q); endmodule\n",
            &["Member 'q' not found in class 'D'"],
            &["`d` is a variable and has no member `q` (s.x.d.q)"],
        ),
        (
            "a_member_a_type_named_through_a_scope_qualifier_does_not_declare",
            "module top; C #(struct packed {int a;})::T v; initial $display(v.q); endmodule\n",
            &["Member 'q' not found in structure"],
            &["`v` is a variable and has no member `q` (v.q)"],
        ),
        (
            "a_member_the_aggregate_a_base_class_is_given_does_not_declare",
            "typedef C #(struct packed {int a;}) TD; class X extends TD; endclass\n\
             module top; X v; initial $display(v.x.q); endmodule\n",
            &["Member 'q' not found in structure"],
            &["`x` is a variable and has no member `q` (v.x.q)"],
        ),
        (
            "a_member_of_the_other_of_two_aggregates",
            "module top; C #(struct packed {int a; int b;}) s; C #(struct packed {int q;}) t; initial $display(s.x.a, t.y.b); endmodule\n",
            &["Member 'b' not found in structure"],
            &["`y` is a variable and has no member `b` (t.y.b)"],
        ),
        (
            "a_field_of_the_aggregate_declared_twice",
            "module top; C #(struct packed {int a; int a;}) s; initial $display(s.x.a); endmodule\n",
            &["Duplicate declaration of MEMBERDTYPE 'a'"],
            &["`a` is already declared in this scope as a variable"],
        ),
        (
            "a_field_of_the_aggregate_of_an_undeclared_type",
            "module top; C #(struct packed {Q q; int a;}) s; initial $display(s.x.a); endmodule\n",
            &["Can't find typedef/interface: 'Q'"],
            &["`Q` is not declared"],
        ),
        (
            "a_field_of_the_aggregate_whose_name_is_a_net",
            "module top; wire w; C #(struct packed {w a; int b;}) s; initial $display(s.x.b); endmodule\n",
            &["Expecting a data type: 'w', found: VAR 'w'"],
            &["`w` is a net, not a type"],
        ),
        (
            "a_member_of_a_value_of_a_built_in_type",
            "module top; C #(bit [7:0]) a; initial $display(a.x.m); endmodule\n",
            &["Unsupported: Member call on object"],
            &["`x` is a variable and has no member `m` (a.x.m)"],
        ),
        (
            "a_member_read_through_a_type_parameter_of_a_module",
            "module leaf #(type T = int); C #(T) c; initial $display(c.x.a); endmodule\n\
             module top; typedef struct packed {int a;} S; leaf #(S) u(); endmodule\n",
            &[],
            &[],
        ),
        // Read in each instance of the module (§6.20.3): the instance whose
        // parameter keeps the default lacks the member, and it alone.
        (
            "a_member_read_through_a_type_parameter_in_the_instance_lacking_it_alone",
            "module leaf #(type T = int); C #(T) c; initial $display(c.x.a); endmodule\n\
             module top; typedef struct packed {int a;} S; leaf #(S) u(); leaf v(); endmodule\n",
            &["In instance 'top.v'"],
            &["`x` is a variable and has no member `a` (c.x.a in the instance `top.v`)"],
        ),
        (
            "a_class_field_read_through_this_in_each_enclosing_module_instance",
            "module leaf #(type T = int); class Local; T v;\n\
               function int f(); return this.v.x + (this.v).x; endfunction endclass\n\
               Local c; initial begin c = new; $display(c.f()); end endmodule\n\
             module top; typedef struct packed {int x;} S; leaf #(S) good(); leaf bad(); endmodule\n",
            &["In instance 'top.bad'"],
            &[
                "(this.v.x in the instance `top.bad`)",
                "((this.v).x) in the instance `top.bad`",
            ],
        ),
    ];
    check_with_verilator_by(
        "aggregate-type-parameters",
        programs
            .iter()
            .map(|&(name, body, errors, ours)| (name, format!("{classes}{body}"), errors, ours)),
        verilator,
    );
}

/// A struct, a union or an enum that a typedef of a specialization gives a
/// type parameter declares its members where it is written (IEEE 1800 §7.2,
/// §6.19), whether the typedef is the type of a variable or the base of one
/// class or of two (§8.26). Verilator 5.054 is the one reference, Icarus
/// Verilog 13.0 reading no class. In each of the three it refuses a field
/// or an enum name declared twice at the second declaration, where the
/// resolver reports it once, and both read a field of a struct whose fields
/// differ. Both accept the ranged literals in `enum {Z[2]}` (§6.19.2).
#[test]
fn aggregates_a_base_typedef_gives_a_type_parameter_agree_with_verilator() {
    type Verdicts = (&'static [&'static str], &'static [&'static str]);
    let readers = [
        ("no_class_extends_the_typedef", "", "td_t"),
        (
            "one_class_extends_the_typedef",
            "class D extends td_t; endclass\n",
            "D",
        ),
        (
            "two_classes_extend_the_typedef",
            "class D extends td_t; endclass\nclass E extends td_t; endclass\n",
            "D",
        ),
    ];
    let arguments: [(&str, &str, &str, Verdicts); 5] = [
        (
            "a_struct_field_declared_twice",
            "struct packed {int z; int z;}",
            "d.f.z",
            (
                &[
                    ":2:38: Duplicate declaration of MEMBERDTYPE 'z'",
                    ":2:31: ... Location of original declaration",
                ],
                &["top.sv:2:38: error: `z` is already declared in this scope as a variable; the first declaration is at 2:31"],
            ),
        ),
        (
            "a_union_member_declared_twice",
            "union packed {int z; int z;}",
            "d.f.z",
            (
                &[
                    ":2:37: Duplicate declaration of MEMBERDTYPE 'z'",
                    ":2:30: ... Location of original declaration",
                ],
                &["top.sv:2:37: error: `z` is already declared in this scope as a variable; the first declaration is at 2:30"],
            ),
        ),
        (
            "an_enum_name_declared_twice",
            "enum {Z, Z}",
            "d.f",
            (
                &[
                    ":2:21: Duplicate declaration of enum value: Z",
                    ":2:18: ... Location of original declaration",
                ],
                &["top.sv:2:21: error: `Z` is already declared in this scope as an enum literal; the first declaration is at 2:18"],
            ),
        ),
        ("an_enum_name_with_a_range", "enum {Z[2]}", "d.f", (&[], &[])),
        (
            "a_struct_whose_fields_differ",
            "struct packed {int z; int w;}",
            "d.f.z",
            (&[], &[]),
        ),
    ];
    let mut programs = Vec::new();
    for (argument_name, argument, read, verdicts) in arguments {
        for (reader, classes, handle) in readers {
            programs.push((
                format!("{argument_name}_where_{reader}"),
                format!(
                    "class C #(type X = int); X f; endclass\n\
                     typedef C#({argument}) td_t;\n\
                     {classes}module top; {handle} d; int y; initial y = {read}; endmodule\n"
                ),
                verdicts,
            ));
        }
    }
    let programs: Vec<_> = programs
        .iter()
        .map(|(name, program, (errors, ours))| (name.as_str(), program.as_str(), *errors, *ours))
        .collect();
    check_with_verilator("aggregates-through-a-base-typedef", &programs);
}

/// The out-of-block declaration of a parameterized class method may name
/// a type of the class without a specialization before `::` (§8.24, §8.25.1).
/// Treat Verilator's NONSTD warning as an error to verify the exemption.
#[test]
fn parameterized_external_method_return_types_agree_with_verilator() {
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let program = concat!(
        "class C #(int p = 1); typedef int T; class D; endclass\n",
        "  extern function T f(); extern function D g(); endclass\n",
        "function C::T C::f(); return 1; endfunction\n",
        "function C::D C::g(); C::D d; return d; endfunction\n",
        "module top; initial $display(1); endmodule\n",
    );
    let work = Scratch::new("iapyx-names", "parameterized-method-return-types");
    let source = work.path().join("top.sv");
    fs::write(&source, program).expect("the source");
    if let Err(error) = verilator_strict(&source) {
        panic!("Verilator {version}: {error}");
    }
    assert_eq!(ours(program), Ok(Vec::new()));
}

/// What `::` reaches after the name of a class (IEEE 1800 §8.7, §8.10,
/// §8.25.1). Icarus Verilog 13.0 reads no class, so Verilator 5.054 is the
/// one reference. It reports the unadorned name of a parameterized class
/// before `::` as a `NONSTD` warning and passes the program, so each
/// program is linted with `-Werror-NONSTD`, which makes that warning an
/// error: it then refuses the name wherever it is written outside the
/// class, by a first name, after a package, after `$unit` and after the
/// class that declares a nested one, and it accepts a specialization, a
/// typedef and the name inside the class. It refuses a function or a task
/// that is not static, called after `::` outside the class and the classes
/// derived from it, and it accepts a static property, function or task, a
/// class parameter, a typedef and a nested class. It passes a property
/// that is not static, read after `::` outside the class, which belongs to
/// an object (§8.7): the resolver reports it, so that program holds each
/// to its own verdict.
#[test]
fn the_scope_operator_after_a_class_name_agrees_with_verilator() {
    let classes = concat!(
        "class C #(int p = 1); int a = C::p; extern function int h(); endclass\n",
        "function int C::h(); return C::p; endfunction\n",
        "package pk; class C #(int p = 1); endclass typedef C C_t; endpackage\n",
        "class Outer; class Inner #(int q = 2); int b = Inner::q; endclass\n",
        "  class M; function int f(); return 6; endfunction endclass\n",
        "  class N; static int s = 5; endclass\n",
        "endclass\n",
        "class D; static int s = 1; int x = 2; static function int g(); return 3; endfunction\n",
        "  function int f(); return 4; endfunction task t(); $display(\"t\"); endtask\n",
        "  typedef int T; class N; endclass\n",
        "  function int own(); return D::f(); endfunction endclass\n",
        "class SC #(int p = 1); static int s = p; static function int g(); return 3; endfunction\n",
        "  function int f(); return 4; endfunction endclass\n",
        "class E extends D; endclass\n",
    );
    let top = |body: &str| format!("{classes}module top;\n  {body}\nendmodule\n");
    let bare = ["Reference to parameterized class without #()"];
    let reported = ["is a parameterized class; outside the class, `::` needs a specialization"];
    let nested_call = |qualifier: &str| {
        format!(
            "class O; {qualifier}function int f(); return 1; endfunction
           class I; function int g(); return O::f(); endfunction endclass
         endclass
         module top; O::I i = new; initial $display(i.g()); endmodule"
        )
    };
    let specialized_call = |qualifier: &str, n: i32| {
        format!(
            "class G #(int N = 1); function int f(); return N; endfunction
           function int g(); return {qualifier}::f(); endfunction
         endclass
         module top; G#({n}) g = new; initial $display(g.g()); endmodule"
        )
    };
    let programs: Vec<(&str, String, &[&str], &[&str])> = vec![
        (
            "bare_name_outside_the_class",
            top("int v = C::p;"),
            &bare,
            &reported,
        ),
        (
            "bare_name_after_a_package",
            top("int v = pk::C::p;"),
            &bare,
            &reported,
        ),
        (
            "bare_name_after_the_unit",
            top("int v = $unit::C::p;"),
            &bare,
            &reported,
        ),
        (
            "bare_nested_class",
            top("int v = Outer::Inner::q;"),
            &bare,
            &["`Inner` is a parameterized class"],
        ),
        (
            "bare_nested_class_named_by_the_class_that_declares_it",
            concat!(
                "class Outer; class Inner #(int q = 2); endclass\n",
                "  function int f(); return Inner::q; endfunction\n",
                "endclass\n",
                "module top; initial $display(1); endmodule\n",
            )
            .to_owned(),
            &bare,
            &["`Inner` is a parameterized class"],
        ),
        (
            "specialization",
            top("int v = C#(3)::p + pk::C#()::p + Outer#()::Inner#()::q;"),
            &[],
            &[],
        ),
        (
            "typedef",
            top("typedef C C_t; int v = C_t::p + pk::C_t::p;"),
            &[],
            &[],
        ),
        (
            "bare_nested_class_named_inside_itself",
            concat!(
                "class Outer; class Inner #(int q = 2);\n",
                "  function int f(); return Inner::q; endfunction\n",
                "endclass endclass\n",
                "module top; initial $display(1); endmodule\n",
            )
            .to_owned(),
            &[],
            &[],
        ),
        (
            "static_members",
            top("int v = D::s + E::s + Outer::N::s + D::g() + E::g();"),
            &[],
            &[],
        ),
        (
            "static_members_through_a_typedef",
            top("typedef D D_t; int v = D_t::s + D_t::g();"),
            &[],
            &[],
        ),
        (
            "static_members_of_a_specialization",
            top("int v = SC#()::s + SC#()::g() + SC#()::p;"),
            &[],
            &[],
        ),
        (
            "typedef_and_nested_class",
            top("D::T v; D::N n; Outer::M m;"),
            &[],
            &[],
        ),
        (
            "explicitly_scoped_constructor",
            "class B; function new(int n); endfunction endclass
             module top; B b = B::new(5); endmodule"
                .to_owned(),
            &[],
            &[],
        ),
        ("static_outer_method", nested_call("static "), &[], &[]),
        (
            "outer_method_without_outer_object",
            nested_call(""),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `O` that is not static"],
        ),
        (
            "current_specialization",
            specialized_call("G#(N)", 2),
            &[],
            &[],
        ),
        (
            "matching_concrete_specialization",
            specialized_call("G#(3)", 3),
            &[],
            &[],
        ),
        (
            "different_specialization",
            specialized_call("G#(3)", 2),
            &["Cannot call non-static member function 'f' without object"],
            &["different specialization of class `G`"],
        ),
        (
            "function_outside_the_class",
            top("int v = D::f();"),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `D` that is not static"],
        ),
        (
            "task_outside_the_class",
            top("initial D::t();"),
            &["Cannot call non-static member function 't' without object"],
            &["`t` is a method of the class `D` that is not static"],
        ),
        (
            "function_of_a_specialization",
            top("int v = SC#()::f();"),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `SC` that is not static"],
        ),
        (
            "function_through_a_typedef",
            top("typedef D D_t; int v = D_t::f();"),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `D` that is not static"],
        ),
        (
            "inherited_function",
            top("int v = E::f();"),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `D` that is not static"],
        ),
        (
            "function_of_a_nested_class",
            top("int v = Outer::M::f();"),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `M` that is not static"],
        ),
        (
            "function_of_a_nested_class_called_by_the_class_that_declares_it",
            concat!(
                "class Outer; class Inner; function int f(); return 2; endfunction endclass\n",
                "  function int g(); return Inner::f(); endfunction\n",
                "endclass\n",
                "module top; initial $display(1); endmodule\n",
            )
            .to_owned(),
            &["Cannot call non-static member function 'f' without object"],
            &["`f` is a method of the class `Inner` that is not static"],
        ),
        (
            "property_outside_the_class",
            top("int v = D::x;"),
            &[],
            &["`x` is a property of the class `D` that is not static"],
        ),
    ];
    check_with_verilator_by(
        "scope-operator",
        programs
            .iter()
            .map(|(name, program, errors, ours)| (*name, program, *errors, *ours)),
        verilator_strict,
    );
}

/// Where a class member is read (IEEE 1800 §8.10, §8.18). Verilator 5.054
/// refuses a member that is `local` outside the class that declares it and
/// one that is `protected` outside that class and the classes derived from
/// it, after `::`, through a handle, after `super` and by name, a
/// constructor included. It refuses a property or a method that is not
/// static, read or called by a static method by name, after `::` and after
/// `this` or `super`. The resolver refuses and accepts the same programs.
/// They differ where a name is written in a class nested in the class that
/// declares the member: the resolver reads it there at any depth of
/// nesting, and lets a class nested in a derived class read what the
/// derived class reads, where Verilator 5.054 refuses beyond the first
/// level; and where a member that is `local` is read through a value whose
/// type a type parameter gives, which Verilator 5.054 passes and the
/// resolver refuses (§8.18), including a protected property of a different
/// base specialization; this test holds each tool to its own verdict. A `new`
/// that calls a constructor declared `local` or `protected` is in
/// `constructors_declared_local_or_protected_agree_with_verilator`.
#[test]
fn class_member_access_agrees_with_verilator() {
    let hidden = |member: &str, qualifier: &str| {
        format!("'{member}' is hidden as '{qualifier}' within this context")
    };
    let reads = |member: &str, method: &str| {
        format!("Cannot access non-static member variable '{member}' from a static method '{method}' without object")
    };
    let calls =
        |member: &str| format!("Cannot call non-static member function '{member}' without object");
    let ours_hidden = |member: &str, qualifier: &str, owner: &str| {
        format!("`{member}` is `{qualifier}` in the class `{owner}`")
    };
    let ours_static_init = |member: &str, what: &str, verb: &str, text: &str| {
        format!(
            "`{member}` is a {what} of the class `C` that is not static, so the initializer of the static property `y` does not {verb} it without an object ({text})"
        )
    };
    let ours_reads = |member: &str, owner: &str, method: &str| {
        format!(
            "`{member}` is a property of the class `{owner}` that is not static, so the static method `{method}` does not read it without an object"
        )
    };
    let ours_calls = |member: &str, owner: &str, method: &str| {
        format!(
            "`{member}` is a method of the class `{owner}` that is not static, so the static method `{method}` does not call it without an object"
        )
    };
    /// What Verilator says of a program and what the resolver says: the
    /// fragments of each diagnostic, none for a program that is accepted.
    type Verdicts = (Vec<String>, Vec<String>);
    let refused = |verilator: String, ours: String| (vec![verilator], vec![ours]);
    let accepted: Verdicts = (Vec::new(), Vec::new());
    let statics = concat!(
        "class C #(int p = 1); local static int s = 1; endclass\n",
        "class D; local static int s = 1; protected static int t = 2;\n",
        "  local static function int f(); return 5; endfunction\n",
        "  protected static function int g(); return 6; endfunction\n",
        "endclass\n",
        "class E extends D; endclass\n",
        "class F extends E;\n",
        "  function int read(); return D::t + E::t + F::t + D::g() + E::g(); endfunction\n",
        "endclass\n",
        "typedef D D_t;\n",
        "package pk; class P; local static int s = 1; endclass endpackage\n",
    );
    let in_top = |body: &str| format!("{statics}module top;\n  {body}\nendmodule\n");
    let declared = |class: &str| format!("{class}module top; endmodule\n");
    let in_static = |members: &str, method: &str, tail: &str| {
        format!(
            "class C;\n{members}\n  static function int {method}(); {tail} endfunction\nendclass\nmodule top;\n  initial $display(C::{method}());\nendmodule\n"
        )
    };
    let in_derived_static = |members: &str, tail: &str| {
        format!(
            "class B; {members} endclass\nclass C extends B;\n  static function int g(); {tail} endfunction\nendclass\nmodule top;\n  initial $display(C::g());\nendmodule\n"
        )
    };
    let mut programs: Vec<(&str, String, Verdicts)> = vec![
        (
            "local_static_property_outside",
            in_top("int v = D::s;"),
            refused(hidden("s", "local"), ours_hidden("s", "local", "D")),
        ),
        (
            "local_static_property_inside",
            declared(concat!(
                "class D; local static int s = 1;\n",
                "  function int f(); return D::s; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "local_static_property_in_derived",
            declared(concat!(
                "class D; local static int s = 1; endclass\n",
                "class E extends D;\n  function int f(); return D::s; endfunction\nendclass\n",
            )),
            refused(hidden("s", "local"), ours_hidden("s", "local", "D")),
        ),
        (
            "protected_static_property_outside",
            in_top("int v = D::t;"),
            refused(hidden("t", "protected"), ours_hidden("t", "protected", "D")),
        ),
        (
            "protected_static_property_inside",
            declared(concat!(
                "class D; protected static int t = 2;\n",
                "  function int f(); return D::t; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "protected_static_property_in_derived",
            declared(concat!(
                "class D; protected static int t = 2; endclass\n",
                "class E extends D;\n  function int f(); return D::t; endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "protected_static_members_in_a_grandchild",
            format!("{statics}module top; endmodule\n"),
            accepted.clone(),
        ),
        (
            "local_static_property_of_derived_in_derived",
            declared(concat!(
                "class D; local static int s = 1; endclass\n",
                "class E extends D;\n  function int f(); return E::s; endfunction\nendclass\n",
            )),
            refused(hidden("s", "local"), ours_hidden("s", "local", "D")),
        ),
        (
            "local_static_function_outside",
            in_top("int v = D::f();"),
            refused(hidden("f", "local"), ours_hidden("f", "local", "D")),
        ),
        (
            "local_static_function_inside",
            declared(concat!(
                "class D;\n  local static function int f(); return 5; endfunction\n",
                "  function int g(); return D::f(); endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "local_static_function_in_derived",
            declared(concat!(
                "class D; local static function int f(); return 5; endfunction endclass\n",
                "class E extends D;\n  function int g(); return D::f(); endfunction\nendclass\n",
            )),
            refused(hidden("f", "local"), ours_hidden("f", "local", "D")),
        ),
        (
            "protected_static_function_outside",
            in_top("int v = D::g();"),
            refused(hidden("g", "protected"), ours_hidden("g", "protected", "D")),
        ),
        (
            "local_property_after_scope_outside",
            concat!(
                "class D; local int x = 3; endclass\n",
                "module top;\n  int v = D::x;\nendmodule\n",
            )
            .to_owned(),
            refused(
                hidden("x", "local"),
                "`x` is a property of the class `D` that is not static".to_owned(),
            ),
        ),
        (
            "protected_property_after_scope_outside",
            concat!(
                "class D; protected int x = 3; endclass\n",
                "module top;\n  int v = D::x;\nendmodule\n",
            )
            .to_owned(),
            refused(
                hidden("x", "protected"),
                "`x` is a property of the class `D` that is not static".to_owned(),
            ),
        ),
        (
            "local_property_through_handle_outside",
            concat!(
                "class D; local int x = 3; endclass\n",
                "module top;\n  D d = new;\n  int v = d.x;\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("x", "local"), ours_hidden("x", "local", "D")),
        ),
        (
            "protected_property_through_handle_outside",
            concat!(
                "class D; protected int x = 3; endclass\n",
                "module top;\n  D d = new;\n  int v = d.x;\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("x", "protected"), ours_hidden("x", "protected", "D")),
        ),
        (
            "local_method_through_handle_outside",
            concat!(
                "class D; local function int f(); return 5; endfunction endclass\n",
                "module top;\n  D d = new;\n  int v = d.f();\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("f", "local"), ours_hidden("f", "local", "D")),
        ),
        (
            "local_static_property_through_typedef_outside",
            in_top("int v = D_t::s;"),
            refused(hidden("s", "local"), ours_hidden("s", "local", "D")),
        ),
        (
            "local_static_property_through_package_outside",
            in_top("int v = pk::P::s;"),
            refused(hidden("s", "local"), ours_hidden("s", "local", "P")),
        ),
        (
            "local_static_property_of_specialization_outside",
            in_top("int v = C#(2)::s;"),
            refused(hidden("s", "local"), ours_hidden("s", "local", "C")),
        ),
        (
            "local_constructor_outside",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "module top;\n  D d = D::new();\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("new", "local"), ours_hidden("new", "local", "D")),
        ),
        (
            "protected_constructor_outside",
            concat!(
                "class D; protected function new(); endfunction endclass\n",
                "module top;\n  D d = D::new();\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("new", "protected"), ours_hidden("new", "protected", "D")),
        ),
        (
            "protected_constructor_in_derived",
            declared(concat!(
                "class D; protected function new(); endfunction endclass\n",
                "class E extends D;\n",
                "  function new();\n    D d = D::new();\n  endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "local_constructor_inside",
            declared(concat!(
                "class D; local function new(); endfunction\n",
                "  function D make(); D d = D::new(); return d; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "new_calls_a_local_constructor_outside",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "module top;\n  D d = new;\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("new", "local"), ours_hidden("new", "local", "D")),
        ),
        (
            "new_parenthesized_calls_a_protected_constructor_outside",
            concat!(
                "class D; protected function new(); endfunction endclass\n",
                "module top;\n  initial begin D d; d = new(); end\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("new", "protected"), ours_hidden("new", "protected", "D")),
        ),
        (
            "local_static_property_read_by_nested_class",
            declared(concat!(
                "class O; local static int s = 1;\n",
                "  class N; function int f(); return O::s; endfunction endclass\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "protected_static_property_read_by_nested_class",
            declared(concat!(
                "class O; protected static int s = 1;\n",
                "  class N; function int f(); return O::s; endfunction endclass\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "local_static_property_of_nested_read_by_outer",
            declared(concat!(
                "class O;\n",
                "  class N; local static int s = 1; endclass\n",
                "  function int f(); return N::s; endfunction\n",
                "endclass\n",
            )),
            refused(hidden("s", "local"), ours_hidden("s", "local", "N")),
        ),
        (
            "local_static_property_in_property_initializer",
            declared("class D; local static int s = 1; int y = D::s; endclass\n"),
            accepted.clone(),
        ),
        (
            "local_static_property_in_static_method",
            declared(concat!(
                "class D; local static int s = 1;\n",
                "  static function int g(); return D::s; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "local_static_property_in_external_method",
            declared(concat!(
                "class D; local static int s = 1; extern function int f(); endclass\n",
                "function int D::f(); return D::s; endfunction\n",
            )),
            accepted.clone(),
        ),
        (
            "base_local_property_by_name_in_derived",
            declared(concat!(
                "class I; local int x = 2; endclass\n",
                "class J extends I;\n  function int f(); return x; endfunction\nendclass\n",
            )),
            refused(hidden("x", "local"), ours_hidden("x", "local", "I")),
        ),
        (
            "base_protected_property_by_name_in_derived",
            declared(concat!(
                "class I; protected int x = 2; endclass\n",
                "class J extends I;\n  function int f(); return x; endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "base_local_method_by_name_in_derived",
            declared(concat!(
                "class I; local function int f(); return 4; endfunction endclass\n",
                "class J extends I;\n  function int g(); return f(); endfunction\nendclass\n",
            )),
            refused(hidden("f", "local"), ours_hidden("f", "local", "I")),
        ),
        (
            "base_local_property_through_super_in_derived",
            declared(concat!(
                "class I; local int x = 2; endclass\n",
                "class J extends I;\n  function int f(); return super.x; endfunction\nendclass\n",
            )),
            refused(hidden("x", "local"), ours_hidden("x", "local", "I")),
        ),
        (
            "base_protected_property_through_super_in_derived",
            declared(concat!(
                "class I; protected int x = 2; endclass\n",
                "class J extends I;\n  function int f(); return super.x; endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "own_local_through_this",
            declared(concat!(
                "class I; local int x = 2;\n",
                "  function int f(); return this.x; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "nested_reads_outer_local_static_by_name",
            declared(concat!(
                "class O; local static int s = 1;\n",
                "  class N; function int f(); return s; endfunction endclass\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "protected_through_base_handle_in_derived",
            declared(concat!(
                "class I; protected int x = 2; endclass\n",
                "class J extends I;\n  function int f(I c); return c.x; endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "base_local_method_on_handle_in_derived",
            declared(concat!(
                "class I; local function int f(); return 4; endfunction endclass\n",
                "class J extends I;\n  function int g(I c); return c.f(); endfunction\nendclass\n",
            )),
            refused(hidden("f", "local"), ours_hidden("f", "local", "I")),
        ),
        (
            "extern_local_called_by_name_in_class",
            declared(concat!(
                "class I; extern local function int f();\n",
                "  function int g(); return f(); endfunction\n",
                "endclass\n",
                "function int I::f(); return 4; endfunction\n",
            )),
            accepted.clone(),
        ),
        (
            "own_local_property_in_property_initializer",
            declared("class I; local int x = 2; int y = x + 1; endclass\n"),
            accepted.clone(),
        ),
        (
            "grandchild_reads_base_local_by_name",
            declared(concat!(
                "class I; local int x = 2; endclass\n",
                "class J extends I; endclass\n",
                "class K extends J;\n  function int f(); return x; endfunction\nendclass\n",
            )),
            refused(hidden("x", "local"), ours_hidden("x", "local", "I")),
        ),
        (
            "derived_declares_same_name_local",
            declared(concat!(
                "class I; local int x = 2; endclass\n",
                "class J extends I; local int x = 3;\n  function int f(); return x; endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "handle_member_of_unrelated_class_local",
            declared(concat!(
                "class I; local int x = 2; endclass\n",
                "class U;\n  function int f(I c); return c.x; endfunction\nendclass\n",
            )),
            refused(hidden("x", "local"), ours_hidden("x", "local", "I")),
        ),
        (
            "nested_of_nested_reads_outermost_local",
            declared(concat!(
                "class O; local static int s = 1;\n",
                "  class N;\n    class M;\n      function int f(); return O::s; endfunction\n    endclass\n  endclass\n",
                "endclass\n",
            )),
            (vec![hidden("s", "local")], Vec::new()),
        ),
        (
            "nested_of_nested_reads_outermost_local_by_name",
            declared(concat!(
                "class O; local static int s = 1;\n",
                "  class N;\n    class M;\n      function int f(); return s; endfunction\n    endclass\n  endclass\n",
                "endclass\n",
            )),
            (vec![hidden("s", "local")], Vec::new()),
        ),
        (
            "nested_class_of_derived_reads_protected_base",
            declared(concat!(
                "class C; protected static int s = 1; endclass\n",
                "class D extends C;\n",
                "  class N;\n    function int f(); return C::s; endfunction\n  endclass\n",
                "endclass\n",
            )),
            (vec![hidden("s", "protected")], Vec::new()),
        ),
        (
            "nested_class_of_derived_reads_protected_base_by_name",
            declared(concat!(
                "class C; protected static int s = 1; endclass\n",
                "class D extends C;\n",
                "  class N;\n    function int f(); return s; endfunction\n  endclass\n",
                "endclass\n",
            )),
            (vec![hidden("s", "protected")], Vec::new()),
        ),
        (
            "static_method_reads_nonstatic_property",
            in_static("  int x = 2;", "g", "return x;"),
            refused(reads("x", "g"), ours_reads("x", "C", "g")),
        ),
        (
            "static_method_reads_static_property",
            in_static("  static int s = 2;", "g", "return s;"),
            accepted.clone(),
        ),
        (
            "static_method_calls_nonstatic_method",
            in_static("  function int f(); return 1; endfunction", "g", "return f();"),
            refused(calls("f"), ours_calls("f", "C", "g")),
        ),
        (
            "static_method_calls_static_method",
            in_static("  static function int f(); return 1; endfunction", "g", "return f();"),
            accepted.clone(),
        ),
        (
            "static_method_of_derived_reads_nonstatic_base_property",
            in_derived_static("int x = 2;", "return x;"),
            refused(reads("x", "g"), ours_reads("x", "B", "g")),
        ),
        (
            "static_method_of_derived_reads_static_base_property",
            in_derived_static("static int s = 2;", "return s;"),
            accepted.clone(),
        ),
        (
            "static_method_reads_through_handle",
            concat!(
                "class C; int x = 2;\n",
                "  static function int g(C c); return c.x; endfunction\n",
                "endclass\n",
                "module top;\n  C c = new;\n  initial $display(C::g(c));\nendmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "this_in_static_method",
            in_static("  int x = 2;", "g", "return this.x;"),
            refused(reads("x", "g"), ours_reads("x", "C", "g")),
        ),
        (
            "this_calls_a_nonstatic_method_in_static_method",
            in_static(
                "  function int f(); return 1; endfunction",
                "g",
                "return this.f();",
            ),
            refused(calls("f"), ours_calls("f", "C", "g")),
        ),
        (
            "super_in_static_method_of_derived",
            in_derived_static("int x = 2;", "return super.x;"),
            refused(reads("x", "g"), ours_reads("x", "B", "g")),
        ),
        (
            "static_task_reads_nonstatic_property",
            concat!(
                "class C; int x = 2;\n",
                "  static task t(); $display(x); endtask\n",
                "endclass\n",
                "module top;\n  initial C::t();\nendmodule\n",
            )
            .to_owned(),
            refused(reads("x", "t"), ours_reads("x", "C", "t")),
        ),
        (
            "external_static_method_reads_nonstatic_property",
            declared(concat!(
                "class C; int x = 1; extern static function int g();\nendclass\n",
                "function int C::g(); return x; endfunction\n",
            )),
            refused(reads("x", "g"), ours_reads("x", "C", "g")),
        ),
        (
            "static_method_scopes_a_nonstatic_property",
            in_static("  int x = 2;", "g", "return C::x;"),
            refused(reads("x", "g"), ours_reads("x", "C", "g")),
        ),
        (
            "static_method_of_derived_scopes_a_nonstatic_base_property",
            in_derived_static("int x = 2;", "return C::x;"),
            refused(reads("x", "g"), ours_reads("x", "B", "g")),
        ),
        (
            "static_method_of_nested_reads_outer_static_property",
            declared(concat!(
                "class O; static int s = 2;\n",
                "  class N; static function int g(); return s; endfunction endclass\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "static_method_of_nested_reads_outer_nonstatic_property",
            declared(concat!(
                "class O; int x = 2;\n",
                "  class N; static function int g(); return x; endfunction endclass\n",
                "endclass\n",
            )),
            refused(
                reads("x", "g"),
                "which a nested class reads through an object".to_owned(),
            ),
        ),
        (
            "static_method_reads_nonstatic_property_in_a_block",
            declared(concat!(
                "class C; int x = 1; static function int g();\n",
                "  int m = 0;\n",
                "  begin : b m = x; end\n",
                "  return m;\n",
                "endfunction\nendclass\n",
            )),
            refused(reads("x", "g"), ours_reads("x", "C", "g")),
        ),
        (
            "method_reads_nonstatic_property",
            declared(concat!(
                "class C; int x = 2;\n",
                "  function int g(); return x; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "static_method_reads_a_local",
            in_static("", "g", "int x = 5; return x;"),
            accepted.clone(),
        ),
        (
            "static_method_reads_an_argument_named_as_a_property",
            declared(concat!(
                "class C; int x;\n",
                "  static function int g(int x); return x; endfunction\n",
                "endclass\n",
            )),
            accepted.clone(),
        ),
        (
            "static_method_assigns_nonstatic_property",
            declared(concat!(
                "class C; int x;\n",
                "  static function void g(); x = 1; endfunction\n",
                "endclass\n",
            )),
            refused(reads("x", "g"), ours_reads("x", "C", "g")),
        ),
        (
            "static_method_calls_nonstatic_task",
            in_static(
                "  task t(); $display(\"t\"); endtask",
                "g",
                "t(); return 1;",
            ),
            refused(calls("t"), ours_calls("t", "C", "g")),
        ),
        (
            "property_initializer_reads_nonstatic_property",
            declared("class C; int x = 2; int y = x + 1; endclass\n"),
            accepted.clone(),
        ),
        (
            "static_property_initializer_reads_nonstatic_property",
            declared("class C; int x = 2; static int y = x + 1; endclass\n"),
            // Verilator accepts the read; no object holds `x` there (§8.9).
            (Vec::new(), vec![ours_static_init("x", "property", "read", "x")]),
        ),
        (
            "static_property_initializer_reads_this",
            declared("class C; int x = 2; static int y = this.x; endclass\n"),
            (Vec::new(), vec![ours_static_init("x", "property", "read", "this.x")]),
        ),
        (
            "static_property_initializer_calls_nonstatic_method",
            declared("class C; function int f(); return 1; endfunction static int y = f(); endclass\n"),
            refused(calls("f"), ours_static_init("f", "method", "call", "f")),
        ),
        (
            "static_property_initializer_calls_this_method",
            declared("class C; function int f(); return 1; endfunction static int y = this.f(); endclass\n"),
            refused(calls("f"), ours_static_init("f", "method", "call", "this.f")),
        ),
        (
            "static_property_initializer_reads_static_members",
            declared("class C; static int s = 2; static function int g(); return 1; endfunction static int y = s + g() + this.s; endclass\n"),
            accepted.clone(),
        ),
        (
            "static_method_reads_protected_base_static_property",
            declared(concat!(
                "class B; protected static int s = 2; endclass\n",
                "class C extends B;\n  static function int g(); return s; endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
        (
            "static_method_calls_its_method_after_the_class",
            in_static(
                "  static function int f(); return 1; endfunction",
                "g",
                "return C::f();",
            ),
            accepted.clone(),
        ),
        (
            "static_method_of_derived_calls_nonstatic_base_method",
            in_derived_static(
                "function int f(); return 1; endfunction",
                "return f();",
            ),
            refused(calls("f"), ours_calls("f", "B", "g")),
        ),
        (
            "static_method_reads_a_local_named_as_a_property",
            declared(concat!(
                "class C; int x = 2; static function int g();\n",
                "  int x = 7;\n",
                "  return x;\n",
                "endfunction\nendclass\n",
            )),
            accepted.clone(),
        ),
    ];
    for (label, access, visibility, arg, allowed) in [
        ("same_scope", "C#(P)::s", "local", "P", true),
        ("other_scope", "C#(2)::s", "local", "P", false),
        ("same_handle", "other.s", "protected", "P", true),
        ("other_handle", "other.s", "protected", "2", false),
    ] {
        let program = format!(
            "class C #(int P); {visibility} static int s = P;\n  static function int f(); C#({arg}) other; return {access}; endfunction\nendclass\nmodule top; initial $display(C#(1)::f()); endmodule"
        );
        let verdict = if allowed {
            accepted.clone()
        } else {
            refused(hidden("s", visibility), ours_hidden("s", visibility, "C"))
        };
        programs.push((label, program, verdict));
    }
    for (label, arg, verdict) in [
        ("protected_in_own_base", 1, accepted.clone()),
        (
            "protected_in_other_base",
            2,
            refused(hidden("x", "protected"), ours_hidden("x", "protected", "B")),
        ),
    ] {
        let program = format!(
            "class B #(int P); protected static int x = P; endclass\nclass D extends B#(1); static function int f(); return B#({arg})::x; endfunction endclass\nmodule top; initial $display(D::f()); endmodule"
        );
        programs.push((label, program, verdict));
    }
    for (label, qualifier, arg, verdict) in [
        ("same_chained_handle", "", "P", accepted.clone()),
        (
            "other_chained_static",
            "static",
            "int",
            refused(hidden("s", "local"), ours_hidden("s", "local", "C")),
        ),
        // Verilator accepts the cross-specialization read of an instance
        // property through this chain. §8.18 also covers instance properties.
        (
            "other_chained_instance",
            "",
            "int",
            (Vec::new(), vec![ours_hidden("s", "local", "C")]),
        ),
    ] {
        let program = format!(
            "class Box #(type Item = int); Item item; endclass
class C #(type P = int); local {qualifier} int s;
  function int f(); Box#(C#({arg})) box; return box.item.s; endfunction
endclass
module top; C#(bit) c = new; initial $display(c.f()); endmodule"
        );
        programs.push((label, program, verdict));
    }
    let forward =
        "class Forward #(int Q); static function int go(); return C#(Q)::f(); endfunction endclass";
    let leaf = "module leaf #(int Q=2); initial $display(C#(Q)::f()); endmodule";
    for (label, caller, top, allowed) in [
        (
            "class_forwards_same",
            forward,
            "initial $display(Forward#(2)::go());",
            true,
        ),
        (
            "class_forwards_other",
            forward,
            "initial $display(Forward#(1)::go());",
            false,
        ),
        ("module_forwards_same", leaf, "leaf #(2) u();", true),
        ("module_forwards_other", leaf, "leaf #(1) u();", false),
        (
            "module_forwards_escaped_parameter",
            r"module leaf #(int \W+ = 1); initial $display(C#(\W+ )::f()); endmodule",
            "leaf #(3) u();",
            false,
        ),
    ] {
        let program = format!(
            "class C #(int P); local static int s; static function int f(); return C#(2)::s; endfunction endclass\n{caller}\nmodule top; {top} endmodule"
        );
        let verdict = if allowed {
            accepted.clone()
        } else {
            refused(hidden("s", "local"), ours_hidden("s", "local", "C"))
        };
        programs.push((label, program, verdict));
    }
    // Verilator 5.054 passes a hidden member read through a value whose
    // type a type parameter gives. §8.18 holds there as through a handle of
    // the class named directly.
    programs.push((
        "hidden_member_through_a_type_parameter",
        concat!(
            "class Closed; local int x; endclass\n",
            "class Box #(type T = Closed); T item; function void f(); item.x = 1; endfunction endclass\n",
            "module top; Box b = new; initial b.f(); endmodule\n",
        )
        .to_owned(),
        (Vec::new(), vec![ours_hidden("x", "local", "Closed")]),
    ));
    for (label, actual, allowed) in [
        ("protected_member_through_default_type", "B", false),
        (
            "protected_member_through_empty_specialization",
            "B#()",
            false,
        ),
        ("protected_member_through_explicit_default", "B#(0)", false),
        ("protected_member_through_own_base", "B#(1)", true),
    ] {
        let program = format!(
            "class B #(int P=0); protected int x; endclass\nclass D #(type T=B#(1)) extends B#(1); T item; function void f(); item.x = 1; endfunction endclass\nmodule top; D#({actual}) d = new; endmodule"
        );
        let verdict = if allowed {
            accepted.clone()
        } else {
            // Verilator 5.054 passes all four spellings; §8.18 holds
            // for the selected specialization's protected property.
            (Vec::new(), vec![ours_hidden("x", "protected", "B")])
        };
        programs.push((label, program, verdict));
    }
    check_with_verilator_by(
        "member-access",
        programs
            .iter()
            .map(|(name, program, (verilator_expected, ours_expected))| {
                (*name, program, verilator_expected, ours_expected)
            }),
        verilator,
    );
}

/// A constructor declared `local` is called in its class alone, and one
/// declared `protected` there and in a class derived from it (IEEE 1800
/// §8.18). `new` and `new(...)` without a class name construct an object of
/// the class its context names: the variable whose declaration it
/// initializes, or the value it is assigned to (§8.7). Verilator 5.054 is
/// the one reference, Icarus Verilog 13.0 reading no class. It refuses each
/// `new` written outside the classes that call the constructor, wherever
/// the class is named: by its name, through a typedef, in a constructor
/// declared outside the class, at the compilation unit, in a task, in a
/// method of another class, through a member of a handle and through an
/// element of an array of handles; and it accepts one written in the class,
/// in a class derived from a class whose constructor is `protected`, a
/// derived class whose own constructor is implicit, a class that declares
/// no constructor and one whose constructor anyone calls. Both tools accept
/// a shallow copy in a declaration or an assignment, which calls no
/// constructor (§8.12). In a generic class, the class a `new` constructs
/// and the member a read finds are those of each specialization the design
/// uses (§8.25): both accept a `new` and a member read that the default
/// specialization would refuse, refuse them in a specialization that
/// cannot construct the class or lacks the member, and say nothing of a
/// class no specialization of which is used. The resolver agrees on all
/// fifty-eight programs.
#[test]
fn constructors_declared_local_or_protected_agree_with_verilator() {
    let hidden = |qualifier: &str| format!("'new' is hidden as '{qualifier}' within this context");
    let ours_hidden =
        |qualifier: &str, owner: &str| format!("`new` is `{qualifier}` in the class `{owner}`");
    type Verdicts = (Vec<String>, Vec<String>);
    let refused = |verilator: String, ours: String| (vec![verilator], vec![ours]);
    let accepted: Verdicts = (Vec::new(), Vec::new());
    let mut programs: Vec<(&str, String, Verdicts)> = vec![
        (
            "local_in_a_declaration",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "module top;\n  D d = new;\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "protected_assigned_in_a_block",
            concat!(
                "class D; protected function new(); endfunction endclass\n",
                "module top;\n  initial begin D d; d = new(); end\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("protected"), ours_hidden("protected", "D")),
        ),
        (
            "local_with_arguments",
            concat!(
                "class D; local function new(int a); endfunction endclass\n",
                "module top; D d = new(1); endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_through_a_typedef",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "typedef D T;\n",
                "module top; T t = new; endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_declared_outside_the_class",
            concat!(
                "class D; extern local function new(); endclass\n",
                "function D::new(); endfunction\n",
                "module top; D d = new; endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_at_the_compilation_unit",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "D g = new;\n",
                "module top; endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_in_a_task",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "module top; task t(D d); d = new; endtask endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_in_a_method_of_another_class",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "class U; D d; function void f(); d = new; endfunction endclass\n",
                "module top; endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_through_a_member_of_a_handle",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "class H; D h; endclass\n",
                "module top;\n  initial begin H hh = new; hh.h = new; end\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_through_an_element_of_an_array",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "module top; D d[2]; initial d[0] = new; endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "D")),
        ),
        (
            "local_inside_the_class",
            concat!(
                "class D; local function new(); endfunction\n",
                "  static function D make(); D d = new; return d; endfunction\n",
                "endclass\n",
                "module top; initial begin D d = D::make(); end endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "protected_in_a_derived_class",
            concat!(
                "class D; protected function new(); endfunction endclass\n",
                "class E extends D; function E make(); E e = new; return e; endfunction endclass\n",
                "module top; initial begin E e = new; end endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "derived_class_with_an_implicit_constructor",
            concat!(
                "class D; protected function new(); endfunction endclass\n",
                "class E extends D; endclass\n",
                "module top; initial begin E e = new; end endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "class_with_no_constructor",
            "class D; endclass\nmodule top; D d = new; endmodule\n".to_owned(),
            accepted.clone(),
        ),
        (
            "constructor_anyone_calls",
            "class D; function new(); endfunction endclass\nmodule top; D d = new; endmodule\n"
                .to_owned(),
            accepted.clone(),
        ),
        (
            "local_shallow_copy",
            concat!(
                "class D; local function new(); endfunction endclass\n",
                "module top; D a; D b = new a; initial b = new a; endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "protected_shallow_copy",
            concat!(
                "class D; protected function new(int a); endfunction endclass\n",
                "module top; D a; D b = new a; initial b = new a; endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "member_type_from_the_handles_arguments_accepted",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Hidden); T item; endclass\n",
                "module top;\n  Box#(Public) box = new;\n  initial box.item = new;\nendmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "member_type_from_the_handles_arguments_refused",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Box #(type T=int); T item; endclass\n",
                "module top;\n  Box#(Hidden) box = new;\n  initial box.item = new;\nendmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "Hidden")),
        ),
        (
            "protected_in_the_extended_specialization",
            concat!(
                "class B #(int P=0); protected function new(); endfunction endclass\n",
                "class D extends B#(1);\n  static function void f(); B#(1) b = new; endfunction\nendclass\n",
                "module top; initial D::f(); endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "protected_in_another_specialization",
            concat!(
                "class B #(int P=0); protected function new(); endfunction endclass\n",
                "class D extends B#(1);\n  static function void f(); B#(2) b = new; endfunction\nendclass\n",
                "module top; initial D::f(); endmodule\n",
            )
            .to_owned(),
            (
                vec![hidden("protected")],
                vec!["different specialization".to_owned()],
            ),
        ),
        // The class a `new` in a generic class constructs is the one each
        // specialization the design uses gives the type parameter (§8.25).
        (
            "new_in_a_generic_class_whose_default_cannot_be_constructed",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Hidden);\n  T item = new;\nendclass\n",
                "module top; Box#(Public) b = new; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "new_in_a_generic_class_whose_used_specialization_cannot_be_constructed",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Public);\n  T item = new;\nendclass\n",
                "module top; Box#(Hidden) b = new; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "Hidden")),
        ),
        (
            "new_in_a_generic_class_whose_used_specialization_is_protected",
            concat!(
                "class Hidden; protected function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Public);\n  T item = new;\nendclass\n",
                "module top; Box#(Hidden) b = new; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            refused(hidden("protected"), ours_hidden("protected", "Hidden")),
        ),
        (
            "new_in_a_generic_class_read_in_the_default_specialization",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Hidden);\n  T item = new;\nendclass\n",
                "module top; Box b = new; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "Hidden")),
        ),
        (
            "new_in_a_generic_class_among_several_specializations",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Public);\n  T item = new;\nendclass\n",
                "module top; Box#(Public) a = new; Box#(Hidden) b = new; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "Hidden")),
        ),
        (
            "new_in_a_generic_class_with_several_legal_specializations",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Other; endclass\n",
                "class Box #(type T=Hidden);\n  T item = new;\nendclass\n",
                "module top; Box#(Public) a = new; Box#(Other) b = new; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "new_assigned_by_name_in_a_method_of_a_generic_class_accepted",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Hidden);\n  T item;\n  function void f(); item = new; endfunction\nendclass\n",
                "module top; Box#(Public) b = new; initial b.f(); endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "new_assigned_by_name_in_a_method_of_a_generic_class_refused",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class Public; endclass\n",
                "class Box #(type T=Public);\n  T item;\n  function void f(); item = new; endfunction\nendclass\n",
                "module top; Box#(Hidden) b = new; initial b.f(); endmodule\n",
            )
            .to_owned(),
            refused(hidden("local"), ours_hidden("local", "Hidden")),
        ),
        // A member read through a value whose type the parameter gives is
        // read in each specialization the design uses too.
        (
            "member_read_in_a_generic_class_whose_default_lacks_it",
            concat!(
                "class Hidden; int only_hidden; endclass\n",
                "class Public; int only_public; endclass\n",
                "class Box #(type T=Hidden);\n  T item;\n  function void g(); item.only_public = 1; endfunction\nendclass\n",
                "module top; Box#(Public) b = new; initial b.g(); endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "member_read_in_a_generic_class_whose_used_specialization_lacks_it",
            concat!(
                "class Hidden; int only_hidden; endclass\n",
                "class Public; int only_public; endclass\n",
                "class Box #(type T=Public);\n  T item;\n  function void g(); item.only_public = 1; endfunction\nendclass\n",
                "module top; Box#(Hidden) b = new; initial b.g(); endmodule\n",
            )
            .to_owned(),
            refused(
                "Member 'only_public' not found in class 'Hidden'".to_owned(),
                "`item` is a variable and has no member `only_public`".to_owned(),
            ),
        ),
        (
            "generic_class_no_specialization_of_which_is_used_is_not_read",
            concat!(
                "class Hidden; local function new(); int only_hidden; endfunction endclass\n",
                "class Public; int only_public; endclass\n",
                "class Box #(type T=Hidden);\n  T item = new;\n  function void g(); item.only_public = 1; endfunction\nendclass\n",
                "module top; initial $display(\"x\"); endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
    ];
    for (constructor_case, member_case, use_of_box) in [
        (
            "new_in_return_type",
            "member_in_return_type",
            "module top; function automatic Box#(Hidden) f(); return null; endfunction initial $display(f()); endmodule",
        ),
        (
            "new_in_nested_type_actual",
            "member_in_nested_type_actual",
            "class Outer #(type U=int); endclass\nmodule top; Outer#(Box#(Hidden)) o = new; endmodule",
        ),
        (
            "new_in_typename_operand",
            "member_in_typename_operand",
            "module top; initial $display($typename(Box#(Hidden))); endmodule",
        ),
        (
            "new_in_bits_operand",
            "member_in_bits_operand",
            "module top; initial $display($bits(Box#(Hidden))); endmodule",
        ),
        (
            "new_in_concrete_base",
            "member_in_concrete_base",
            "class Derived extends Box#(Hidden); endclass\nmodule top; endmodule",
        ),
        (
            "new_in_module_type_actual",
            "member_in_module_type_actual",
            "module leaf #(type U=int); endmodule\nmodule top; leaf#(Box#(Hidden)) u(); endmodule",
        ),
    ] {
        programs.push((
            constructor_case,
            format!("class Hidden; local function new(); endfunction endclass\nclass Box #(type T=Hidden); T item=new; endclass\n{use_of_box}"),
            refused(hidden("local"), ours_hidden("local", "Hidden")),
        ));
        programs.push((
            member_case,
            format!("class Hidden; endclass\nclass Public; int x; endclass\nclass Box #(type T=Public); T item; function void f(); item.x = 1; endfunction endclass\n{use_of_box}"),
            refused("Member 'x' not found in class 'Hidden'".to_owned(), "has no member `x` where `T` is `Hidden`".to_owned()),
        ));
    }
    for (named_case, member_case, constructor_case, default, actual, allowed) in [
        (
            "named_formal_in_used_class",
            "module_forwards_public_member",
            "module_forwards_public_constructor",
            "Hidden",
            "Public",
            true,
        ),
        (
            "named_formal_only_in_default",
            "module_forwards_missing_member",
            "module_forwards_hidden_constructor",
            "Public",
            "Hidden",
            false,
        ),
    ] {
        programs.push((
            named_case,
            format!("class Hidden; function void f(int other); endfunction endclass\nclass Public; function void f(int x); endfunction endclass\nclass Box #(type T={default}); T item; function void g(); item.f(.x(1)); endfunction endclass\nmodule top; Box#({actual}) b = new; initial b.g(); endmodule"),
            if allowed { accepted.clone() } else { refused("No such argument 'x'".to_owned(), "argument `x` is not declared by `f`".to_owned()) },
        ));
        programs.push((
            member_case,
            format!("class Hidden; endclass\nclass Public; int x; endclass\nclass Box #(type T={default}); T item; function void f(); item.x = 1; endfunction endclass\nmodule leaf #(type U={default}); Box#(U) b = new; initial b.f(); endmodule\nmodule top; leaf#({actual}) u(); endmodule"),
            if allowed { accepted.clone() } else { refused("Member 'x' not found in class 'Hidden'".to_owned(), "has no member `x` where `T` is `Hidden`".to_owned()) },
        ));
        programs.push((
            constructor_case,
            format!("class Hidden; local function new(); endfunction endclass\nclass Public; endclass\nclass Box #(type T={default}); T item=new; endclass\nmodule leaf #(type U={default}); Box#(U) b = new; endmodule\nmodule top; leaf#(.U({actual})) u(); endmodule"),
            if allowed { accepted.clone() } else { refused(hidden("local"), ours_hidden("local", "Hidden")) },
        ));
    }
    for (constructor_case, member_case, default, actual, allowed) in [
        (
            "inherited_public_constructor",
            "inherited_public_member",
            "Hidden",
            "Public",
            true,
        ),
        (
            "inherited_local_constructor",
            "inherited_missing_member",
            "Public",
            "Hidden",
            false,
        ),
    ] {
        let inherited = |base_item: &str, derived_body: &str| {
            format!(
                "class Hidden; local function new(); endfunction endclass\n\
                 class Public; int x; endclass\n\
                 class Base #(type T={default}); {base_item} endclass\n\
                 class Box #(type U={default}) extends Base#(U); {derived_body} endclass\n\
                 module top; Box#({actual}) b = new; initial b.g(); endmodule"
            )
        };
        programs.push((
            constructor_case,
            inherited("", "T item = new; function void g(); endfunction"),
            if allowed {
                accepted.clone()
            } else {
                refused(hidden("local"), ours_hidden("local", "Hidden"))
            },
        ));
        programs.push((
            member_case,
            inherited("T item;", "function void g(); item.x = 1; endfunction"),
            if allowed {
                accepted.clone()
            } else {
                refused(
                    "Member 'x' not found in class 'Hidden'".to_owned(),
                    "has no member `x` where `T` is `Hidden`".to_owned(),
                )
            },
        ));
    }
    for (label, actual, allowed) in [
        ("protected_new_in_default_type", "B", false),
        ("protected_new_in_empty_specialization", "B#()", false),
        ("protected_new_in_explicit_default", "B#(0)", false),
        ("protected_new_in_own_base", "B#(1)", true),
    ] {
        programs.push((
            label,
            format!("class B #(int P=0); protected function new(); endfunction endclass\nclass D #(type T=B#(1)) extends B#(1); T item=new; endclass\nmodule top; D#({actual}) d = new; endmodule"),
            if allowed { accepted.clone() } else { refused(hidden("protected"), ours_hidden("protected", "B")) },
        ));
    }
    check_with_verilator_by(
        "constructors",
        programs
            .iter()
            .map(|(name, program, (verilator_expected, ours_expected))| {
                (*name, program, verilator_expected, ours_expected)
            }),
        verilator,
    );
}

/// Annex A of IEEE 1800-2017 requires expressions in return statements and
/// call arguments. A class allocation in a blocking assignment may supply
/// the handle used in both expressions. Both references agree.
#[test]
fn a_new_as_a_return_value_or_an_argument_is_refused_at_syntax_by_the_references() {
    let work = Scratch::new("iapyx-names", "new-context");
    let references = references();
    let public = "class C; endclass\n";
    let local = "class C; local function new(); endfunction endclass\n";
    let protected = "class C; protected function new(int a); endfunction endclass\n";
    let programs = [
        (
            "return_public_new",
            public,
            "module top; function C gen(); return new; endfunction endmodule\n",
            false,
        ),
        (
            "return_protected_new_with_arguments",
            protected,
            "module top; function C gen(); return new(1); endfunction endmodule\n",
            false,
        ),
        (
            "return_local_new_inside_its_class",
            "class C; local function new(); endfunction\n",
            "function C gen(); return new; endfunction endclass\nmodule top; endmodule\n",
            false,
        ),
        (
            "argument_by_position",
            public,
            "module top; function void take(C c); endfunction initial take(new); endmodule\n",
            false,
        ),
        (
            "argument_by_name",
            local,
            "module top; function void take(C c); endfunction initial take(.c(new)); endmodule\n",
            false,
        ),
        (
            "argument_of_a_method",
            local,
            "class E; function void m(C c); endfunction endclass\n\
             module top; E e; initial e.m(new); endmodule\n",
            false,
        ),
        (
            "argument_past_the_formals",
            public,
            "module top; function void take(int a); endfunction initial take(1, new); endmodule\n",
            false,
        ),
        (
            "pass_and_return_a_handle",
            public,
            concat!(
                "module top;\n",
                "  function void take(C c); endfunction\n",
                "  function C gen(); C c; c = new; take(c); return c; endfunction\n",
                "endmodule\n",
            ),
            true,
        ),
    ];
    let mut failures = Vec::new();
    for (index, (name, class, body, accepted)) in programs.into_iter().enumerate() {
        let program = format!("{class}{body}");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        if accepted {
            let ours = ours(&program);
            if !ours_as_expected(&ours, &[] as &[&str]) {
                failures.push(format!("{name}: iapyx {ours:?}"));
            }
        } else {
            let parsed = Language::SystemVerilog.parse(&program);
            let start = class.len() + body.find("new").unwrap();
            if !matches!(parsed.diagnostics(), [error]
                if error.range.as_usize() == (start, start + "new".len())
                    && error.message.contains("a class `new` cannot appear"))
            {
                failures.push(format!("{name}: iapyx {}", parsed.render("top.sv")));
            }
        }
        let expected: &[&str] = if accepted { &[] } else { &["syntax error"] };
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            if !verdict_as_expected(&reference, expected) {
                failures.push(format!("{name}: {simulator} {version} {reference:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A typed constructor call is a `class_new` (IEEE 1800-2017 A.2.4), which
/// is no `primary` (A.8.4) and no `method_call_root` (A.8.2), so no member,
/// method or select follows it. Both references agree.
#[test]
fn a_suffix_after_a_class_new_is_refused_at_syntax_by_the_references() {
    let work = Scratch::new("iapyx-names", "new-suffix");
    let references = references();
    let classes = "class B; function new(); endfunction endclass\n\
         class C extends B; int a; int q[4]; function int f(); return 1; endfunction endclass\n";
    let programs = [
        ("property", "int i; initial i = C::new().a;", Some('.')),
        ("method", "int i; initial i = C::new().f();", Some('.')),
        ("method_statement", "initial C::new().f();", Some('.')),
        ("write", "initial C::new().a = 1;", Some('.')),
        ("select", "int i; initial i = C::new()[0];", Some('[')),
        (
            "base_constructor",
            "class D extends C; function new(); super.new().a = 1; endfunction endclass",
            Some('.'),
        ),
        (
            "type_parameter",
            "class G #(type T = C); function int g(); return T::new().a; endfunction endclass G g;",
            Some('.'),
        ),
        (
            "no_suffix",
            "C c; initial begin c = C::new; c = C::new(); end",
            None,
        ),
    ];
    let mut failures = Vec::new();
    for (index, (name, body, suffix)) in programs.into_iter().enumerate() {
        let program = format!("{classes}module top; {body} endmodule\n");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        let parsed = Language::SystemVerilog.parse(&program);
        let agrees = match suffix {
            Some(token) => matches!(parsed.diagnostics(), [error]
                if parsed.syntax().text_at(error.range) == token.to_string()
                    && error.message.contains("cannot follow a class `new`")),
            None => parsed.is_ok(),
        };
        if !agrees {
            failures.push(format!("{name}: iapyx {}", parsed.render("top.sv")));
        }
        let expected: &[&str] = if suffix.is_some() {
            &["syntax error"]
        } else {
            &[]
        };
        for (simulator, _path, version) in &references {
            // Icarus Verilog 13.0 aborts in code generation on the class
            // handle of the accepted program, so Verilator judges it alone.
            let reference = match *simulator {
                "iverilog" if suffix.is_none() => continue,
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            if !verdict_as_expected(&reference, expected) {
                failures.push(format!("{name}: {simulator} {version} {reference:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A member is read through `.` after an instance or a value (IEEE 1800
/// §6.18, §6.19, §7.2, §8.7, §23.6), never after a name that denotes a
/// type or a class. Verilator 5.054 is the one reference: Icarus Verilog
/// 13.0 refuses a typedef or a class written before `.` at parsing, and
/// reads no class. It refuses `.` after a typedef of a struct, of a union
/// or of an enum, after the name of a class and after the name of a
/// covergroup type, in a module, after `$unit::`, through an import, in a
/// method of a class, after a scope qualifier that names the type or the
/// class; and it accepts a member read through a value, through an
/// instance, through an object of a class, after `this` and after `::`.
/// It accepts a name of an enum read after a scope qualifier that names
/// the type, `C::E.RED`, where the standard reads the qualifier as the
/// type it names; the same test holds that program to its own verdict.
#[test]
fn members_after_a_type_or_a_class_name_agree_with_verilator() {
    type Verdicts = (Vec<String>, Vec<String>);
    let refused = |verilator: &str, ours: String| (vec![verilator.to_owned()], vec![ours]);
    let accepted: Verdicts = (Vec::new(), Vec::new());
    let dot = "Not expecting REFDTYPE under a DOT in dotted expression";
    let method = "Can't find definition of variable/method";
    let type_dot = |prefix: &str, member: &str, path: &str| {
        format!(
            "`{member}` is not read after `{prefix}`, which names a type and no object: a member is read through a value of the type ({path})"
        )
    };
    let class_dot = |prefix: &str, member: &str, path: &str| {
        format!(
            "`{member}` is not read after `{prefix}`, which names a class and no object: a member is read through an object of the class, or after `::` for a member that is static ({path})"
        )
    };
    let programs: Vec<(&str, String, Verdicts)> = vec![
        (
            "member_after_a_struct_typedef",
            "module top; typedef struct packed {int a;} T; int r = T.a; endmodule\n".to_owned(),
            refused("as a TYPEDEF but expected a scope/variable", type_dot("T", "a", "T.a")),
        ),
        (
            "member_after_a_union_typedef",
            "module top; typedef union packed {int a; bit [7:0] b;} U; int r = U.b; endmodule\n"
                .to_owned(),
            refused("as a TYPEDEF but expected a scope/variable", type_dot("U", "b", "U.b")),
        ),
        (
            "name_after_an_enum_typedef",
            "module top; typedef enum {RED, GREEN} E; int r = E.RED; endmodule\n".to_owned(),
            refused("as a TYPEDEF but expected a scope/variable", "use `RED` from its declaring scope (E.RED)".to_owned()),
        ),
        (
            "member_after_a_typedef_at_the_unit",
            concat!(
                "typedef struct packed {int a;} T;\n",
                "module top; int r = $unit::T.a; endmodule\n",
            )
            .to_owned(),
            refused(method, type_dot("T", "a", "$unit::T.a")),
        ),
        (
            "member_after_an_imported_typedef",
            concat!(
                "package p; typedef struct packed {int a;} T; endpackage\n",
                "module top; import p::T; int r = T.a; endmodule\n",
            )
            .to_owned(),
            refused("as a TYPEDEF but expected a scope/variable", type_dot("T", "a", "T.a")),
        ),
        (
            "member_after_a_typedef_of_a_typedef",
            concat!(
                "module top;\n",
                "  typedef struct packed {int a;} T;\n",
                "  typedef T T2;\n",
                "  int r = T2.a;\n",
                "endmodule\n",
            )
            .to_owned(),
            refused("as a TYPEDEF but expected a scope/variable", type_dot("T2", "a", "T2.a")),
        ),
        (
            "member_after_a_typedef_in_a_class_method",
            concat!(
                "typedef struct packed {int a;} T;\n",
                "class D; static function int f(); return T.a; endfunction endclass\n",
                "module top; initial $display(D::f()); endmodule\n",
            )
            .to_owned(),
            refused("as a TYPEDEF but expected a scope/variable", type_dot("T", "a", "T.a")),
        ),
        (
            "member_after_a_scoped_struct_typedef",
            concat!(
                "class C; typedef struct packed {int a;} S; endclass\n",
                "module top; int r = C::S.a; endmodule\n",
            )
            .to_owned(),
            refused(method, type_dot("S", "a", "C::S.a")),
        ),
        (
            "name_after_a_scoped_enum_typedef",
            concat!(
                "class C; typedef enum {RED} E; endclass\n",
                "module top; int r = C::E.RED; endmodule\n",
            )
            .to_owned(),
            (Vec::new(), vec!["read the enum literal in its declaring class `C` (C::E.RED)".to_owned()]),
        ),
        (
            "member_after_a_covergroup_type",
            concat!(
                "covergroup cg; cp: coverpoint 1; endgroup\n",
                "module top; int r = cg.cp; endmodule\n",
            )
            .to_owned(),
            refused(
                dot,
                "`cp` is not read after `cg`, which names a covergroup type and no object: a member is read through an instance of the covergroup (cg.cp)".to_owned(),
            ),
        ),
        (
            "property_after_a_class_name",
            concat!(
                "class C; int x; endclass\n",
                "module top; int r = C.x; endmodule\n",
            )
            .to_owned(),
            refused(dot, class_dot("C", "x", "C.x")),
        ),
        (
            "static_property_after_a_class_name",
            concat!(
                "class C; static int s; endclass\n",
                "module top; int r = C.s; endmodule\n",
            )
            .to_owned(),
            refused(dot, class_dot("C", "s", "C.s")),
        ),
        (
            "static_method_after_a_class_name",
            concat!(
                "class C; static function int f(); return 1; endfunction endclass\n",
                "module top; int r = C.f(); endmodule\n",
            )
            .to_owned(),
            refused(dot, class_dot("C", "f", "C.f")),
        ),
        (
            "class_name_in_a_method_of_another_class",
            concat!(
                "class C; static int s; endclass\n",
                "class D; static function int f(); return C.s; endfunction endclass\n",
                "module top; initial $display(D::f()); endmodule\n",
            )
            .to_owned(),
            refused(dot, class_dot("C", "s", "C.s")),
        ),
        (
            "class_name_after_a_package",
            concat!(
                "package p; class C; static int s; endclass endpackage\n",
                "module top; int r = p::C.s; endmodule\n",
            )
            .to_owned(),
            refused(method, class_dot("C", "s", "p::C.s")),
        ),
        (
            "nested_class_name_after_its_outer_class",
            concat!(
                "class C; class D; static int s; endclass endclass\n",
                "module top; int r = C::D.s; endmodule\n",
            )
            .to_owned(),
            refused(method, class_dot("D", "s", "C::D.s")),
        ),
        (
            "nested_class_after_a_handle",
            "class C; class D; static int x; endclass endclass\nmodule top; C h; int r = h.D.x; endmodule\n".to_owned(),
            refused("Member 'D' not found in class 'C'", class_dot("D", "x", "h.D.x")),
        ),
        (
            "field_after_a_type_parameter",
            concat!(
                "typedef struct packed {int x;} S;\n",
                "class C #(type T=S); function int f(); return T.x; endfunction endclass\n",
                "module top; C c; endmodule\n",
            ).to_owned(),
            refused("as a PARAMTYPEDTYPE but expected a scope/variable", "which names a type parameter and no object".to_owned()),
        ),
        (
            "members_through_values_and_objects",
            concat!(
                "typedef struct packed {int a;} T;\n",
                "class B; int y; endclass\n",
                "class C extends B;\n",
                "  T t;\n",
                "  static int s;\n",
                "  function int own(); return this.t.a + this.s + super.y; endfunction\n",
                "endclass\n",
                "module top;\n",
                "  initial begin\n",
                "    T v;\n",
                "    C c = new;\n",
                "    $display(v.a, c.t.a, c.s, c.own(), C::s);\n",
                "  end\n",
                "endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
        (
            "an_object_qualifies_the_enum_names_of_its_class",
            concat!(
                "class C; typedef enum {RED, GREEN} color_t; color_t c; endclass\n",
                "module top; initial begin C k = new; $display(k.RED); end endmodule\n",
            )
            .to_owned(),
            accepted.clone(),
        ),
    ];
    check_with_verilator_by(
        "type-dots",
        programs
            .iter()
            .map(|(name, program, (verilator_expected, ours_expected))| {
                (*name, program, verilator_expected, ours_expected)
            }),
        verilator,
    );
}

/// Where Verilator 5.054 differs from IEEE 1800-2017 on a method of a nested
/// class, the resolver follows the standard. §8.24: the definition of `D::m`
/// is in the scope that declares `D`, so `function int C::D::m()` after both
/// classes, or inside the module that declares them, is outside that scope;
/// Verilator lints both. §8.23: a nested class has no handle to an instance
/// of its outer class, so a bare name of a non-static property of the outer
/// class does not name it; Verilator's lint passes it, and building it fails
/// on the access to a non-static member. §8.24: the type before the name of
/// the method is read in the scope of the declaration, so a type the class
/// declares is written `C::T`; Verilator accepts `T`.
#[test]
fn nested_class_disagreements_with_verilator_follow_the_standard() {
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let programs: &[(&str, &str, &str)] = &[
        (
            "body_of_a_nested_class_method_after_both_classes",
            concat!(
                "class C; static int q = 1; class D; int r = 2; extern function int m(); endclass endclass\n",
                "function int C::D::m(); return q + r; endfunction\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            "`C::D::m` is declared in another scope than the class `D`",
        ),
        (
            "body_of_a_nested_class_method_inside_the_module_of_the_class",
            concat!(
                "module top; class C; class D; extern function int m(); endclass endclass\n",
                "function int C::D::m(); return 5; endfunction\n",
                "initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            "`C::D::m` is declared in another scope than the class `D`",
        ),
        (
            "instance_property_of_the_outer_class_read_by_name",
            concat!(
                "class C; int q = 1; class D; function int f(); return q; endfunction endclass endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.f()); end endmodule\n",
            ),
            "`q` is a property of the class `C`, which a nested class reads through an object",
        ),
        (
            "return_type_written_without_the_scope_of_the_class",
            concat!(
                "class C; typedef int T; extern function T g(int i); endclass\n",
                "function T C::g(int i); return i + 2; endfunction\n",
                "module top; initial begin automatic C c = new; $display(c.g(1)); end endmodule\n",
            ),
            "`T`",
        ),
        (
            "return_type_of_a_nested_class_written_without_the_scope_of_the_class",
            concat!(
                "class C; class D; typedef int T; extern function T m(); endclass\n",
                "  function T D::m(); return 5; endfunction endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.m()); end endmodule\n",
            ),
            "`T`",
        ),
    ];
    let work = Scratch::new("iapyx-names", "nested-class-differs");
    let mut failures = Vec::new();
    for (index, &(name, program, message)) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        let ours = ours(program);
        eprintln!("case {index} ({name}): {ours:?}");
        match &ours {
            Ok(diagnostics) if diagnostics.len() == 1 && diagnostics[0].contains(message) => {}
            _ => failures.push(format!("case {index} ({name}): iapyx {ours:?}")),
        }
        if let Err(error) = verilator(&source) {
            failures.push(format!(
                "case {index} ({name}): Verilator {version}: {error}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A program with a class method or a class property, and the verdict of
/// each reference against name resolution's: a fragment of the diagnostic of
/// each, or nothing when it elaborates the program.
struct StaticMember<'a> {
    name: &'a str,
    program: &'a str,
    verilator: &'a str,
    iverilog: &'a str,
    ours: &'a [&'a str],
}

/// A constant class property can carry the `static` qualifier after `const`
/// (A.1.9, §8.9). After `var`, `function` or `task`, `static` gives the
/// lifetime (§6.21, A.2.1.1, A.1.4).
/// Verilator 5.054 and Icarus Verilog 13.0 each refuse a method of a
/// class with that lifetime, `function static` or `task static`, and each
/// accepts a static method, a static task and an `automatic` lifetime. A
/// nested class reading a member of its outer class by name (§8.23) has
/// Verilator for its one reference, since Icarus Verilog 13.0 reads no
/// nested class: Verilator refuses a non-static method called by name, as
/// the resolver does, and it accepts a property declared `var static` read
/// by name, where the resolver follows A.2.1.1 and reports the name.
#[test]
fn static_members_match_the_references_or_the_standard() {
    let references = references();
    let work = Scratch::new("iapyx-names", "static-members");
    let mut failures = Vec::new();
    let nested = |member: &str, body: &str| {
        format!(
            concat!(
                "class C; {member} class D; function int f(); {body} endfunction endclass endclass\n",
                "module top; initial begin automatic C::D d = new; $display(d.f()); end endmodule\n",
            ),
            member = member,
            body = body,
        )
    };
    let lifetime = "`g` is a method of the class `C`, which cannot have a static lifetime";
    let method = "`g` is a method of the class `C`, which a nested class reads through an object";
    let property =
        "`q` is a property of the class `C`, which a nested class reads through an object";
    let programs = [
        StaticMember {
            name: "static_method",
            program: concat!(
                "class C; static function int g(); return 1; endfunction endclass\n",
                "module top; initial begin C c = new; $display(c.g()); end endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        StaticMember {
            name: "static_task",
            program: concat!(
                "class C; static task g(); $display(\"g\"); endtask endclass\n",
                "module top; initial begin C c = new; c.g(); end endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        StaticMember {
            name: "automatic_method",
            program: concat!(
                "class C; function automatic int g(); return 1; endfunction endclass\n",
                "module top; initial begin C c = new; $display(c.g()); end endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        StaticMember {
            name: "method_with_a_static_lifetime",
            program: concat!(
                "class C; function static int g(); return 1; endfunction endclass\n",
                "module top; initial begin C c = new; $display(c.g()); end endmodule\n",
            ),
            verilator: "Class function/task cannot be static lifetime ('function static')",
            iverilog: "Lifetime of method",
            ours: &[lifetime],
        },
        StaticMember {
            name: "task_with_a_static_lifetime",
            program: concat!(
                "class C; task static g(); $display(\"g\"); endtask endclass\n",
                "module top; initial begin C c = new; c.g(); end endmodule\n",
            ),
            verilator: "Class function/task cannot be static lifetime ('task static')",
            iverilog: "Lifetime of method",
            ours: &[lifetime],
        },
        StaticMember {
            name: "static_method_of_the_outer_class_called_by_name",
            program: &nested(
                "static function int g(); return 1; endfunction",
                "return g();",
            ),
            verilator: "",
            iverilog: "Invalid class item",
            ours: &[],
        },
        StaticMember {
            name: "method_of_the_outer_class_called_by_name",
            program: &nested("function int g(); return 1; endfunction", "return g();"),
            verilator: "Cannot call non-static member function 'g' without object",
            iverilog: "Invalid class item",
            ours: &[method],
        },
        StaticMember {
            name: "static_constant_of_the_outer_class_read_by_name",
            program: &nested("const static int q = 1;", "return q;"),
            verilator: "",
            iverilog: "Invalid class item",
            ours: &[],
        },
        StaticMember {
            name: "property_declared_var_static_of_the_outer_class_read_by_name",
            program: &nested("var static int q = 1;", "return q;"),
            verilator: "",
            iverilog: "Invalid class item",
            ours: &[property],
        },
        StaticMember {
            name: "method_with_a_static_lifetime_of_the_outer_class_called_by_name",
            program: &nested(
                "function static int g(); return 1; endfunction",
                "return g();",
            ),
            verilator: "Class function/task cannot be static lifetime ('function static')",
            iverilog: "Invalid class item",
            ours: &[lifetime, method],
        },
    ];
    for (index, probe) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, probe.program).expect("the source");
        let ours = ours(probe.program);
        eprintln!("case {index} ({}): {ours:?}", probe.name);
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({}): iapyx: {error}", probe.name));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            let expected = match *simulator {
                "iverilog" => probe.iverilog,
                _ => probe.verilator,
            };
            let as_expected = match (&reference, expected.is_empty()) {
                (Ok(()), true) => true,
                (Err(error), false) => error.contains(expected),
                _ => false,
            };
            if !as_expected {
                failures.push(format!(
                    "case {index} ({}): {simulator} {version} {reference:?}",
                    probe.name
                ));
            }
        }
        let Ok(diagnostics) = &ours else {
            continue;
        };
        let as_expected = diagnostics.len() == probe.ours.len()
            && probe
                .ours
                .iter()
                .all(|fragment| diagnostics.iter().any(|line| line.contains(fragment)));
        if !as_expected {
            failures.push(format!(
                "case {index} ({}): iapyx {diagnostics:?}",
                probe.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Where Verilator 5.054 differs from IEEE 1800-2017 on a generic interface
/// port, the resolver follows the standard. §25.3.3: "An implicit port
/// cannot be used to reference a generic interface. A named port shall be
/// used"; Verilator accepts `.ib` and `.*`. §23.8 and §25.3.3: an upward name
/// reaches a generic interface port of an enclosing instance, and §25.3
/// lets the actual of an interface port be a hierarchical reference to an
/// interface instance; Verilator refuses both. §25.3: a hierarchical
/// reference connected to an interface port "shall not resolve through an
/// arrayed instance or a generate block"; Verilator accepts it for a port
/// that declares its interface. §25.5.3 connects a modport to a generic
/// interface port, by name as by position, to restrict the members the port
/// reaches; Verilator accepts a member outside the modport. §25.3 lets the
/// actual of an interface port be an interface port of the instantiating
/// element; Verilator reads no array of generic interface ports forwarded
/// through a port.
#[test]
fn interface_port_disagreements_with_verilator_follow_the_standard() {
    check_ports(
        "interface-ports-differ",
        &[
        // A connection and its formal must name the same modport (§25.5).
        // Verilator accepts a different modport named directly on the instance.
        Port {
            name: "mismatched_modport_named_on_the_interface_instance",
            program: concat!(
                "interface bus; logic x, y; modport m(input x); modport n(input y); endinterface\n",
                "module leaf(bus.m p); wire w = p.x; endmodule\n",
                "module top; bus a(); leaf u(.p(a.n)); endmodule\n",
            ),
            verilator: "",
            ours: &["`a.n` specifies modport `n` of interface `bus`; the port `p` of `leaf` specifies modport `m`"],
        },
        Port {
            name: "implicit_dot_name_connection",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); assign ib.x = 1; endmodule\n",
                "module top; bus_a ib(); leaf u(.ib); endmodule\n",
            ),
            verilator: "",
            ours: &["an implicit connection cannot give the generic interface port `ib` of `leaf` an interface; connect it by name, `.ib(expr)` (.ib)"],
        },
        Port {
            name: "wildcard_connection",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib, input logic c); assign ib.x = c; endmodule\n",
                "module top; logic c; bus_a ib(); leaf u(.*); endmodule\n",
            ),
            verilator: "",
            ours: &["an implicit connection cannot give the generic interface port `ib` of `leaf` an interface; connect it by name, `.ib(expr)` (.*)"],
        },
        Port {
            name: "upward_reference_to_a_generic_port",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module mid(interface ib); child c(); endmodule\n",
                "module child; wire z; assign z = ib.x; endmodule\n",
                "module top; bus_a a(); mid m(.ib(a)); endmodule\n",
            ),
            verilator: "Can't find definition of scope/variable: 'ib'",
            ours: &[],
        },
        Port {
            name: "hierarchical_reference_to_an_interface_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(interface ib); wire w = ib.x; endmodule\n",
                "module top; bus_a a(); leaf u(.ib(top.a)); endmodule\n",
            ),
            verilator: "Expected an interface but 'a' is not an interface",
            ours: &[],
        },
        // §25.3: a hierarchical reference connected to an interface port
        // "shall not resolve through an arrayed instance or a generate
        // block". Verilator 5.054 accepts the reference for a port that
        // declares its interface; the resolver refuses it as for a generic
        // port.
        Port {
            name: "typed_port_through_an_arrayed_instance",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(.p(h[0].a)); endmodule\n",
            ),
            verilator: "",
            ours: &["`h[0].a` resolves through the arrayed instance `h`; the actual of the interface port `p` of `leaf`"],
        },
        Port {
            name: "typed_port_through_an_arrayed_instance_by_position",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u(h[0].a); endmodule\n",
            ),
            verilator: "",
            ours: &["`h[0].a` resolves through the arrayed instance `h`; the actual of the interface port `p` of `leaf`"],
        },
        // The same at an array of instances: taking one element of an
        // interface array to each instance does not let the actual resolve
        // through an arrayed instance (§25.3, §23.3.3.5).
        Port {
            name: "typed_port_through_an_arrayed_instance_at_an_instance_array",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module holder; bus_a a(); endmodule\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; holder h[2](); leaf u[4](.p(h[0].a)); endmodule\n",
            ),
            verilator: "",
            ours: &["`h[0].a` resolves through the arrayed instance `h`; the actual of the interface port `p` of `leaf`"],
        },
        Port {
            name: "typed_port_through_a_generate_block",
            program: concat!(
                "interface bus_a; logic x; endinterface\n",
                "module leaf(bus_a p); assign p.x = 1; endmodule\n",
                "module top; if (1) begin : g bus_a a(); end\n",
                "leaf u(.p(g.a)); endmodule\n",
            ),
            verilator: "",
            ours: &["`g.a` resolves through the generate block `g`; the actual of the interface port `p` of `leaf`"],
        },
        Port {
            name: "member_outside_the_modport_a_positional_connection_names",
            program: concat!(
                "interface bus_a; logic x; logic y; modport m (input x); endinterface\n",
                "module leaf(interface ib); wire w = ib.y; endmodule\n",
                "module top; bus_a a(); leaf u(a.m); endmodule\n",
            ),
            verilator: "",
            ours: &["`y` is not declared in modport `m` of interface `bus_a`, the port `ib` names (ib.y)"],
        },
        Port {
            name: "modport_forwarded_from_a_generic_interface_port",
            program: concat!(
                "interface bus_a; wire x; modport m(input x); endinterface\n",
                "module leaf(interface q); wire w = q.x; endmodule\n",
                "module mid(interface p); leaf u(p.m); endmodule\n",
                "module top; bus_a a(); mid first(a); endmodule\n",
            ),
            verilator: "Expected an interface but '' is not an interface",
            ours: &[],
        },
        Port {
            name: "modport_forwarded_from_a_local_holders_port",
            program: concat!(
                "interface good; wire x; modport m(input x); endinterface\n",
                "module holder(interface p); endmodule\n",
                "module leaf(interface q); wire w=q.x; endmodule\n",
                "module mid(interface p); holder h(p); leaf u(h.p.m); endmodule\n",
                "module top; good a(); mid first(a); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &[],
        },
        Port {
            name: "interface_actual_forwarded_through_an_interfaces_own_port",
            program: concat!(
                "interface inner; wire x; endinterface\n",
                "interface outer(interface pp); endinterface\n",
                "module leaf(interface q); wire w=q.x; endmodule\n",
                "module mid(interface p); leaf u(p.pp); endmodule\n",
                "module top; inner a(); outer b(a); mid m(b); endmodule\n",
            ),
            verilator: "Expected an interface",
            ours: &[],
        },
        Port {
            name: "renamed_non_ansi_interface_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(.external(p)); bus p; wire y=p.x; endmodule\n",
                "module top; bus b(); leaf u(b); endmodule\n",
            ),
            verilator: "Unsupported: complex ports",
            ours: &[],
        },
        Port {
            name: "modport_alias_forwarded_through_a_typed_port",
            program: concat!(
                "interface bus; wire x; modport m(input .sense(x)); endinterface\n",
                "module leaf(interface q); wire w=q.sense; endmodule\n",
                "module mid(bus p); leaf u(p); endmodule\n",
                "module top; bus a(); mid child(a.m); endmodule\n",
            ),
            verilator: "internal fault",
            ours: &[],
        },
        // §25.3: the actual of an interface port can be an interface port
        // of the instantiating element, an array of them included, which
        // has the dimensions its declaration gives it. Verilator 5.054
        // reads no array of generic interface ports forwarded through a
        // port, with the dimensions matched or not; the resolver reads it.
        Port {
            name: "generic_array_port_forwarded_from_a_generic_array_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p[2]); wire y = p[0].x; endmodule\n",
                "module mid(interface q[2]); leaf u(.p(q)); endmodule\n",
                "module top; bus a[2](); mid v(.q(a)); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface and 'q' is of type 'BRACKETARRAYDTYPE'",
            ours: &[],
        },
        Port {
            name: "element_of_a_generic_array_port_forwarded_to_a_generic_port",
            program: concat!(
                "interface bus; wire x; endinterface\n",
                "module leaf(interface p); wire y = p.x; endmodule\n",
                "module mid(interface q[2]); leaf u(q[0]); endmodule\n",
                "module top; bus a[2](); mid v(a); endmodule\n",
            ),
            verilator: "Generic interfaces can only connect to an interface and 'q' is of type 'BRACKETARRAYDTYPE'",
            ours: &[],
        },
    ]);
}

/// Verilator 5.054 reads a checker declared in the compilation unit: the
/// formals of its instances are connected as a module's ports are, by
/// position, by name, by an implicit `.name` and by `.*` (§17.3, §23.3.2),
/// and a name used in the checker is resolved in the checker, then in the
/// scope the checker is declared in (§17.2). It refuses a connection to a
/// formal the checker does not declare, an ordered connection past the last
/// formal, positional and named connections in one instantiation, a formal
/// connected twice, a name the checker and its scope do not declare, a
/// `.*` with no name in scope and an instantiation that names no checker.
/// Icarus Verilog 13.0 reads no checker: `checker` is a syntax error to it,
/// so it is no oracle for these programs and only that refusal is checked.
/// Verilator refuses a checker declared below the compilation unit,
/// `Unsupported: 'checker' below unit-level`, a module instantiated in a
/// checker and a checker instantiated in procedural code, each as a syntax
/// error, and a default on a formal, `Unsupported: checker port variable
/// default value`; those the rule tests of `name_resolution.rs` cover.
#[test]
fn checkers_agree_with_verilator() {
    check_ports(
        "checkers-agree",
        &[
            Port {
                name: "connected_by_position",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(x, y); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "connected_by_name",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(.b(y), .a(x)); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "connected_by_implicit_name_and_wildcard",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic a, b); c ck(.a, .b), ck2(.*); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "fewer_connections_than_formals_and_a_blank_one",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(x), ck2(x, ); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "an_output_formal_left_unconnected",
                program: concat!(
                    "checker c(input logic a, output bit f); assign f = a; endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "two_formals_with_explicit_struct_types",
                program: concat!(
                    "typedef struct packed { logic [3:0] hi; logic [3:0] lo; } pair_t;\n",
                    "checker c(pair_t p, pair_t q); a1: assert #0 (p.hi == 0 || q.lo == 0); endchecker\n",
                    "module top(input pair_t x, y); c ck(x, y); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "two_formals_with_explicit_output_directions",
                program: concat!(
                    "checker c(input logic a, output bit f, output bit g); assign f = a; assign g = ~a; endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_clocking_event_a_function_and_a_property_declared_in_the_checker",
                program: concat!(
                    "checker c(logic a, event clock);\n",
                    "  default clocking @clock; endclocking\n",
                    "  function automatic logic f(logic x); return ~x; endfunction\n",
                    "  property p(logic sig); sig |-> f(sig); endproperty\n",
                    "  a1: assert property (@clock a |-> f(a));\n",
                    "endchecker\n",
                    "module top(input logic x, clk); c ck(x, clk); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_variable_of_the_compilation_unit_read_in_the_checker",
                program: concat!(
                    "int u = 1;\n",
                    "checker c(logic a); initial $display(u, a); endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_name_declared_in_no_scope",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || q == 0); endchecker\n",
                    "module top(input logic x, y); c ck(x, y); endmodule\n",
                ),
                verilator: "Can't find definition of variable: 'q'",
                ours: &["`q` is not declared"],
            },
            Port {
                name: "a_formal_the_checker_does_not_declare",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(.a(x), .nosuch(y)); endmodule\n",
                ),
                verilator: "Pin not found: 'nosuch'",
                ours: &["port `nosuch` is not declared by `c`"],
            },
            Port {
                name: "an_ordered_connection_past_the_last_formal",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(x, y, x); endmodule\n",
                ),
                verilator: "Pin not found: '__pinNumber3'",
                ours: &["`c` declares 2 ports; ordered connection 3 (`x`) has no port"],
            },
            Port {
                name: "positional_and_named_connections_in_one_instantiation",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(.a(x), y); endmodule\n",
                ),
                verilator: "Mixing positional and .*/named instantiation connection",
                ours: &[
                    "positional and named port connections shall not be mixed in one instantiation of `c`",
                ],
            },
            Port {
                name: "a_formal_connected_twice",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(.a(x), .a(y)); endmodule\n",
                ),
                verilator: "Duplicate pin connection: 'a'",
                ours: &["port `a` is connected more than once"],
            },
            Port {
                name: "a_wildcard_connection_with_no_name_in_scope",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x); c ck(.*); endmodule\n",
                ),
                verilator: "Can't find definition of variable: 'a'",
                ours: &[
                    "`.*` finds no `a` in scope for the port of `c`",
                    "`.*` finds no `b` in scope for the port of `c`",
                ],
            },
            Port {
                name: "an_instantiation_naming_no_checker",
                program: concat!(
                    "checker c(logic a, b); a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); nosuch ck(x, y); endmodule\n",
                ),
                verilator: "Cannot find file containing module: 'nosuch'",
                ours: &["unknown module type `nosuch`"],
            },
        ],
    );
}

/// "Hierarchical references into checkers ... shall not be permitted"
/// (IEEE 1800 §23.6). Verilator 5.054 elaborates a reference into an
/// instance of a checker; the resolver reports the name. §17.2: "Variables
/// used in a checker that are neither formal arguments to the checker nor
/// internal variables of the checker are resolved according to the scoping
/// rules from the scope in which the checker is declared." A checker of the
/// compilation unit has no enclosing instance, so an upward name written in
/// it finds none (§23.8); Verilator 5.054 resolves the name in the module
/// that instantiates the checker and accepts the program. §17.2 also
/// specifies inheritance of an omitted formal direction and of the type
/// when both direction and type are omitted. Verilator 5.054 treats `q`
/// as `logic` and `g` as an input in the corresponding probes.
#[test]
fn checker_disagreements_with_verilator_follow_the_standard() {
    check_ports(
        "checkers-differ",
        &[
            Port {
                name: "a_member_of_a_checker_instance",
                program: concat!(
                    "checker c(logic a, b); int v; a1: assert #0 (a == 0 || b == 0); endchecker\n",
                    "module top(input logic x, y); c ck(x, y); initial $display(ck.v); endmodule\n",
                ),
                verilator: "",
                ours: &[
                    "`ck` is an instance of checker `c`; a hierarchical name does not reach into a checker (ck.v)",
                ],
            },
            Port {
                name: "an_upward_name_in_a_checker_of_the_compilation_unit",
                program: concat!(
                    "checker c(logic a); initial $display(u.q); endchecker\n",
                    "module leaf; int q; endmodule\n",
                    "module top; leaf u(); c ck(1); endmodule\n",
                ),
                verilator: "",
                ours: &["`u` is not declared"],
            },
            Port {
                name: "a_formal_inheriting_a_struct_type",
                program: concat!(
                    "typedef struct packed { logic [3:0] hi; logic [3:0] lo; } pair_t;\n",
                    "checker c(pair_t p, q); a1: assert #0 (p.hi == 0 || q.lo == 0); endchecker\n",
                    "module top(input pair_t x, y); c ck(x, y); endmodule\n",
                ),
                verilator: "Member call on object 'VARREF 'q'' which is a 'BASICDTYPE 'logic''",
                ours: &[],
            },
            Port {
                name: "a_formal_inheriting_the_output_direction",
                program: concat!(
                    "checker c(input logic a, output bit f, g); assign f = a; assign g = ~a; endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "Assigning to input/const variable: 'g'",
                ours: &[],
            },
        ],
    );
}

/// "An input checker formal argument shall not be modified by a checker"
/// (IEEE 1800 §17.2). A declaration that hides the formal is written in its
/// place.
#[test]
fn a_checker_that_modifies_an_input_formal_is_reported_as_verilator_does() {
    check_ports(
        "checker-input-writes",
        &[
            Port {
                name: "a_procedural_assignment_to_an_input_formal",
                program: concat!(
                    "checker c(logic a); initial a = 1; endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "Assigning to input/const variable: 'a'",
                ours: &["`a` is an input formal argument of a checker"],
            },
            Port {
                name: "a_continuous_assignment_to_an_input_formal",
                program: concat!(
                    "checker c(input logic a); assign a = 1; endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "Assigning to input/const variable: 'a'",
                ours: &["`a` is an input formal argument of a checker"],
            },
            Port {
                name: "an_increment_of_an_input_formal",
                program: concat!(
                    "checker c(int a); initial a++; endchecker\n",
                    "module top(input int x); c ck(x); endmodule\n",
                ),
                verilator: "Assigning to input/const variable: 'a'",
                ours: &["`a` is an input formal argument of a checker"],
            },
            Port {
                name: "a_select_of_an_input_formal_in_a_concatenation",
                program: concat!(
                    "checker c(logic [1:0] a, output bit f); initial {f, a[0]} = 0; endchecker\n",
                    "module top(input logic [1:0] x); c ck(x); endmodule\n",
                ),
                verilator: "Assigning to input/const variable: 'a'",
                ours: &["`a` is an input formal argument of a checker"],
            },
            Port {
                name: "a_member_of_an_input_formal",
                program: concat!(
                    "typedef struct packed { logic b; } s_t;\n",
                    "checker c(s_t a); assign a.b = 1; endchecker\n",
                    "module top(input s_t x); c ck(x); endmodule\n",
                ),
                verilator: "Assigning to input/const variable: 'a'",
                ours: &["`a` is an input formal argument of a checker"],
            },
            Port {
                name: "writes_of_an_output_formal_and_of_a_variable_that_hides_an_input",
                program: concat!(
                    "checker c(logic a, output bit f); initial begin : n int a; a = 1; f = 1; end endchecker\n",
                    "module top(input logic x); c ck(x); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_property_local_variable_that_hides_an_input_formal",
                program: concat!(
                    "checker c(logic a, logic clock); property p; int a; @(posedge clock) (1, a = 1) |-> a == 1; endproperty endchecker\n",
                    "module top(input logic x, clk); c ck(x, clk); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
        ],
    );
}

/// §17.2 forbids writing an input, including by copying out a task or
/// function argument (§13.5.1). Verilator diagnoses these writes. It stops
/// at syntax for a checker instantiated inside another checker (§17.3).
#[test]
fn checker_outputs_and_copy_out_arguments_resolve_their_destinations() {
    macro_rules! in_checker {
        ($decl:literal, $body:literal) => {
            concat!(
                $decl,
                "\nchecker c(input bit a, output bit b); ",
                $body,
                " endchecker\n",
                "module top(input bit x, output bit y); c ck(x, y); endmodule\n"
            )
        };
    }
    check_ports("checker-indirect-writes", &[
        Port {
            name: "named_inout",
            program: in_checker!("task automatic change(input bit i, inout bit q); q = i; endtask", "initial change(.q(a), .i(b));"),
            verilator: "ASSIGNIN",
            ours: &["`a` is an input formal argument"],
        },
        Port {
            name: "qualified_function",
            program: in_checker!("package p; function automatic void put(output bit q); q = 1; endfunction endpackage", "initial p::put(a);"),
            verilator: "ASSIGNIN",
            ours: &["`a` is an input formal argument"],
        },
        Port {
            name: "method",
            program: in_checker!("class C; function void put(output bit q); q = 1; endfunction endclass", "C h; initial h.put(a);"),
            verilator: "ASSIGNIN",
            ours: &["`a` is an input formal argument"],
        },
        Port {
            name: "constructor",
            program: in_checker!("class C; function new(output bit q); q = 1; endfunction endclass", "C h; initial h = new(a);"),
            verilator: "ASSIGNIN",
            ours: &["`a` is an input formal argument"],
        },
        Port {
            name: "nested_call_in_index",
            program: in_checker!("function automatic bit idx(output bit q); q = 1; return 0; endfunction", "bit [1:0] tmp; initial tmp[idx(a)] = b;"),
            verilator: "ASSIGNIN",
            ours: &["`a` is an input formal argument"],
        },
        Port {
            name: "read_only_index",
            program: in_checker!("task automatic put(output bit q); q = 1; endtask", "bit [1:0] tmp; initial put(tmp[a]);"),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "hidden_input",
            program: in_checker!("task automatic put(output bit q); q = 1; endtask", "initial begin : n bit a; put(a); end"),
            verilator: "",
            ours: &[],
        },
        Port {
            name: "child_output_drives_input",
            program: in_checker!("checker child(output bit q); assign q = 1; endchecker", "child u(.q(a));"),
            verilator: "syntax error",
            ours: &["`a` is an input formal argument"],
        },
        Port {
            name: "child_output_drives_output",
            program: in_checker!("checker child(output bit q); assign q = 1; endchecker", "child u(.q(b));"),
            verilator: "syntax error",
            ours: &[],
        },
    ]);
}

/// A checker input can supply a value or a const reference. Using it where
/// a built-in or user subprogram takes writable storage violates §17.2.
#[test]
fn checker_inputs_passed_as_writable_arguments_match_verilator() {
    let cases = [
        ("change(a);", true),
        ("inspect(a);", false),
        ("change(local_words[a]);", false),
        ("b = $random(a);", true),
        ("b = $dist_normal(a, 0, 4);", true),
        ("b = $dist_uniform(b, 0, a);", false),
        ("b = $urandom(a);", false),
        ("$cast(a, b);", true),
        ("b = $cast(b, a);", false),
        ("b = $fgets(a, b);", true),
        ("b = $fread(a, b);", true),
        ("b = $ferror(b, a);", true),
        ("$sformat(a, \"%d\", b);", true),
        ("$swrite(a, b);", true),
        ("$swriteb(a, b);", true),
        ("$swriteh(a, b);", true),
        ("$swriteo(a, b);", true),
        ("b = $sformatf(\"%d\", a);", false),
        ("b = $fscanf(b, \"%d\", a);", true),
        ("b = $sscanf(\"12 13\", \"%d%d\", b, a);", true),
        ("b = $sscanf(a, \"%d\", b);", false),
        ("$readmemb(\"bits\", words);", true),
        ("$readmemh(\"hex\", words);", true),
        ("$readmemh(\"hex\", local_words, a);", false),
        ("$writememh(\"hex\", words);", false),
        ("b = $value$plusargs(\"v=%d\", a);", true),
        ("b = $value$plusargs(\"v=%d\", local_words[a]);", false),
    ];
    let programs = cases.map(|(statement, writes_input)| {
        let program = format!(
            "task automatic change(ref int n); n++; endtask\n\
             task automatic inspect(const ref int n); $display(n); endtask\n\
             checker c(input int a, input int words[4], output int b);\n\
             int local_words[4]; initial {statement} endchecker\n\
             module top(input int x, input int mem[4], output int y); c ck(x, mem, y); endmodule\n"
        );
        (statement, program, writes_input)
    });
    let probes = programs
        .each_ref()
        .map(|(statement, program, writes_input)| Port {
            name: statement,
            program,
            verilator: if *writes_input { "ASSIGNIN" } else { "" },
            ours: if *writes_input {
                &["is an input formal argument"]
            } else {
                &[]
            },
        });
    check_ports("checker-writable-arguments", &probes);
}

/// A default that stands for an omitted actual is written by the call
/// (§13.5.3), so an input checker formal it names is modified (§17.2).
/// Verilator 5.054 accepts the `inout` and `ref` defaults, and refuses the
/// call that omits an `output` one as missing an argument.
#[test]
fn checker_inputs_written_through_default_arguments_differ_from_verilator() {
    let cases = [
        ("inout", ""),
        ("ref", ""),
        ("output", "Missing argument on non-defaulted argument"),
    ];
    let programs = cases.map(|(direction, verilator)| {
        let program = format!(
            "checker c(input int a);\n\
             function automatic void change({direction} int n = a); n = 1; endfunction\n\
             initial change(); endchecker\n\
             module top(input int x); c ck(x); endmodule\n"
        );
        (direction, program, verilator)
    });
    let probes = programs
        .each_ref()
        .map(|(direction, program, verilator)| Port {
            name: direction,
            program,
            verilator,
            ours: &["is an input formal argument"],
        });
    check_ports("checker-default-arguments", &probes);
}

/// A checker name in the compilation unit is a lexical declaration
/// (§3.12.1, §17.3). Verilator accepts a forward reference by simple name,
/// rejects the explicit unit qualifier and stops at package-local checkers.
#[test]
fn checker_lookup_in_source_order_matches_the_standard() {
    check_ports("checker-lookup-order", &[
        Port {
            name: "declared_checker",
            program: "checker ck(input logic x); endchecker module top; ck u(.x(1)); endmodule",
            verilator: "",
            ours: &[],
        },
        Port {
            name: "later_checker",
            program: "module top; ck u(.x(1)); endmodule checker ck(input logic x); endchecker",
            verilator: "",
            ours: &["`ck` is used before its declaration"],
        },
        Port {
            name: "unit_checker",
            program: "checker ck(input logic x); endchecker module top; $unit::ck u(.x(1)); endmodule",
            verilator: "syntax error",
            ours: &[],
        },
        Port {
            name: "checker_selected_before_second_import",
            program: concat!(
                "package a; checker ck(input logic x); endchecker endpackage\n",
                "package b; checker ck(input logic y); endchecker endpackage\n",
                "module top; import a::*; ck one(1); import b::*; ck two(.x(1)); endmodule",
            ),
            verilator: "'checker' below unit-level",
            ours: &[],
        },
    ]);
}

/// Icarus Verilog 13.0 reads no `bind`: it is a syntax error to the
/// compiler. Verilator 5.054 reads `bind scope instantiation ;` (IEEE 1800
/// §23.11): the ports and the parameters of the instantiation refer to
/// objects from the viewpoint of the target, so a name of the scope the
/// directive is written in is not seen and a hierarchical name is read
/// from the target; a package is named before `::` there, as the package
/// name space is apart from that of the compilation unit (§3.13), and a
/// value, a type and a port connection are read through it (§26.3); a
/// hierarchical name reads the type the directive gives a type parameter
/// of the instance it binds, written before the directive as after it
/// (§23.6); the connections are checked as those of any instantiation; and
/// an instance name that clashes with a name of the target is refused.
#[test]
fn bind_directives_agree_with_verilator() {
    check_ports(
        "bind-agree",
        &[
            Port {
                name: "a_program_bound_into_a_module",
                program: concat!(
                    "program fpu_props(input a, b, c); initial $display(\"hi\"); endprogram\n",
                    "module cpu; logic a, b, c; endmodule\n",
                    "module top; cpu cpu1(); endmodule\n",
                    "bind cpu fpu_props fpu_rules_1(a, b, c);\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "an_actual_read_in_the_target",
                program: concat!(
                    "module sub(input int x); endmodule\n",
                    "module cpu; struct {int m;} a; endmodule\n",
                    "module top; int a; cpu c(); endmodule\n",
                    "bind cpu sub s(a.m);\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "an_actual_of_the_scope_of_the_directive",
                program: concat!(
                    "module sub(input int x); endmodule\n",
                    "module cpu; int a; endmodule\n",
                    "module top; struct {int m;} a; cpu c(); endmodule\n",
                    "bind cpu sub s(a.m);\n",
                ),
                verilator: "Member call on object 'VARREF 'a'' which is a 'BASICDTYPE 'int''",
                ours: &["`a` is a variable and has no member `m` (a.m)"],
            },
            Port {
                name: "a_hierarchical_actual_from_the_target",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; logic z; cpu c(); endmodule\n",
                    "bind cpu sub s(top.z);\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_hierarchical_actual_the_target_does_not_reach",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(top.z);\n",
                ),
                verilator: "Can't find definition of 'z' in dotted variable/method: 'top.z'",
                ours: &["`z` is not declared in `top` (top.z)"],
            },
            Port {
                name: "the_parameter_of_the_target_and_its_wildcard_import",
                program: concat!(
                    "module sub #(parameter W = 1)(input x); endmodule\n",
                    "package p; logic V; endpackage\n",
                    "module cpu; parameter P = 4; import p::*; endmodule\n",
                    "module top; parameter P = 8; cpu c(); endmodule\n",
                    "bind cpu sub #(.W(P)) s(V);\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_value_read_through_a_package",
                program: concat!(
                    "package p; parameter int N = 3; endpackage\n",
                    "module child #(int W = 1); logic [W-1:0] v; endmodule\n",
                    "module m; endmodule\n",
                    "module top; m a(); endmodule\n",
                    "bind m child #(.W(p::N)) u();\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_type_read_through_a_package",
                program: concat!(
                    "package p; typedef struct packed {int c; int d;} t_t; endpackage\n",
                    "module child #(type U = int); U v; endmodule\n",
                    "module m; endmodule\n",
                    "module top; m a(); initial $display(a.u.v.c); endmodule\n",
                    "bind m child #(.U(p::t_t)) u();\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_port_connection_read_through_a_package",
                program: concat!(
                    "package p; logic sig; endpackage\n",
                    "module child(input logic i); endmodule\n",
                    "module m; endmodule\n",
                    "module top; m a(); endmodule\n",
                    "bind m child u(.i(p::sig));\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_bound_instance_read_before_its_directive",
                program: concat!(
                    "package p; typedef struct packed {int c; int d;} t_t; endpackage\n",
                    "module child #(type U = int); U v; endmodule\n",
                    "module m; endmodule\n",
                    "module top; m a(); initial $display(a.u.v.c);\n",
                    "bind m child #(.U(p::t_t)) u(); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_bound_instance_read_after_its_directive",
                program: concat!(
                    "package p; typedef struct packed {int c; int d;} t_t; endpackage\n",
                    "module child #(type U = int); U v; endmodule\n",
                    "module m; endmodule\n",
                    "module top; m a(); bind m child #(.U(p::t_t)) u();\n",
                    "initial $display(a.u.v.c); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_checker_bound_into_every_instance",
                program: concat!(
                    "checker c(logic a); a1: assert #0 (a == 0); endchecker\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c0(); endmodule\n",
                    "bind cpu c ck(a);\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "an_interface_bound_into_an_interface",
                program: concat!(
                    "interface sub(input x); logic y; endinterface\n",
                    "interface bus; logic a; endinterface\n",
                    "module top; bus b(); endmodule\n",
                    "bind bus sub s(a);\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_program_bound_into_one_instance",
                program: concat!(
                    "program fpu_props(input a, b, c); initial $display(\"hi\"); endprogram\n",
                    "module cpu; logic a, b, c; endmodule\n",
                    "module top; cpu cpu1(), cpu2();\n",
                    "  bind cpu1 fpu_props fpu_rules_1(a, b, c);\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_checker_bound_into_one_instance",
                program: concat!(
                    "checker c(logic a); a1: assert #0 (a == 0); endchecker\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c0(), c1(); bind c0 c ck(a); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "two_instances_and_a_directive_before_its_target",
                program: concat!(
                    "bind cpu sub s1(a), s2(a);\n",
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_directive_in_a_module",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); bind cpu sub s(a); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_port_the_bound_element_does_not_declare",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(.y(a));\n",
                ),
                verilator: "Pin not found: 'y'",
                ours: &["port `y` is not declared by `sub`"],
            },
            Port {
                name: "an_ordered_connection_past_the_last_port",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(a, a);\n",
                ),
                verilator: "Pin not found: '__pinNumber2'",
                ours: &["ordered connection 2 (`a`) has no port"],
            },
            Port {
                name: "positional_and_named_connections_in_one_bind",
                program: concat!(
                    "module sub(input x, input y); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(a, .y(a));\n",
                ),
                verilator: "Mixing positional and .*/named instantiation connection",
                ours: &["positional and named port connections shall not be mixed in one instantiation of `sub`"],
            },
            Port {
                name: "a_parameter_the_bound_element_does_not_declare",
                program: concat!(
                    "module sub #(parameter W = 1)(); endmodule\n",
                    "module cpu; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub #(.Z(1)) s();\n",
                ),
                verilator: "Parameter not found: 'Z'",
                ours: &["parameter `Z` is not declared by `sub`"],
            },
            Port {
                name: "an_element_that_is_not_declared",
                program: concat!(
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu nosuch s(a);\n",
                ),
                verilator: "Cannot find file containing module: 'nosuch'",
                ours: &["unknown module type `nosuch`"],
            },
            Port {
                name: "an_instance_name_that_clashes_with_a_variable_of_the_target",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; logic s; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(a);\n",
                ),
                verilator: "Instance has the same name as variable: 's'",
                ours: &["`s` clashes with a variable in the module name space of `cpu`"],
            },
            Port {
                name: "an_instance_name_two_directives_introduce",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(a);\n",
                    "bind cpu sub s(a);\n",
                ),
                verilator: "Duplicate declaration of instance: 's'",
                ours: &["`s` clashes with an instance in the module name space of `cpu`"],
            },
        ],
    );
}

/// IEEE 1800 §23.11: "Declarations present or imported into $unit are not
/// visible in the bind statement"; "A bind target scope shall be a module
/// or an interface"; and a bind into an interface instantiates an interface
/// or a checker (Syntax 23-9). Verilator 5.054 reads a declaration of
/// `$unit` in a bind, a program and a package as a target scope, a module
/// bound into an interface, and says nothing of a target scope that is not
/// declared or that names a variable; the resolver reports each. A
/// directive that names target instances, "the bind_instantiation is only
/// inserted into the specified instances of the target scope" and "all
/// actual ports and parameters in the bind_instantiation refer to objects
/// from the viewpoint of the bind_target_instance"; Verilator 5.054 refuses
/// the list with `Unsupported: Bind with instance list` and a hierarchical
/// identifier with a syntax error, and of the second form, `bind c1 sub
/// s(a)`, it reads nothing at all: it accepts a target instance that is
/// not declared or that names a variable, a name of the instantiation the
/// instance does not declare, and an instance name that clashes there. The
/// resolver follows the standard.
#[test]
fn bind_disagreements_with_verilator_follow_the_standard() {
    check_ports(
        "bind-differ",
        &[
            Port {
                name: "a_declaration_of_the_compilation_unit",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "logic q;\n",
                    "module cpu; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub s(q);\n",
                ),
                verilator: "",
                ours: &["`q` is declared in the compilation unit"],
            },
            Port {
                name: "a_typedef_of_the_compilation_unit",
                program: concat!(
                    "typedef struct packed {int c; int d;} t_t;\n",
                    "module sub #(type U = int); U v; endmodule\n",
                    "module cpu; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind cpu sub #(.U(t_t)) s();\n",
                ),
                verilator: "",
                ours: &["`t_t` is declared in the compilation unit"],
            },
            Port {
                name: "a_program_as_the_target_scope",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "program prog; logic a; endprogram\n",
                    "module top; prog p(); endmodule\n",
                    "bind prog sub s(a);\n",
                ),
                verilator: "",
                ours: &["`prog` is a program: a bind target scope shall be a module or an interface"],
            },
            Port {
                name: "a_package_as_the_target_scope",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; endmodule\n",
                    "package pk; endpackage\n",
                    "module top; cpu c(); endmodule\n",
                    "bind pk sub s(a);\n",
                ),
                verilator: "",
                ours: &["`pk` is a package, not a module or an interface"],
            },
            Port {
                name: "a_target_scope_that_is_not_declared",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c(); endmodule\n",
                    "bind nosuch sub s(a);\n",
                ),
                verilator: "",
                ours: &[
                    "`nosuch` is not declared: a bind shall name a target scope, a module or an interface, or a target instance",
                ],
            },
            Port {
                name: "a_variable_of_the_compilation_unit_named_as_the_target",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "logic v;\n",
                    "module top; endmodule\n",
                    "bind v sub s(1);\n",
                ),
                verilator: "",
                ours: &["`v` is a variable, not an instance of a module or an interface"],
            },
            Port {
                name: "a_module_bound_into_an_interface",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "interface bus; logic a; endinterface\n",
                    "module top; bus b(); endmodule\n",
                    "bind bus sub s(a);\n",
                ),
                verilator: "",
                ours: &["`sub` is a module: a bind into an interface shall instantiate an interface or a checker"],
            },
            Port {
                name: "a_list_of_target_instances",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c1(), c2(); bind cpu: c1, c2 sub s(a); endmodule\n",
                ),
                verilator: "Unsupported: Bind with instance list",
                ours: &[],
            },
            Port {
                name: "a_target_instance_named_by_a_hierarchical_identifier",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c1(), c2(); endmodule\n",
                    "bind $root.top.c1 sub s(a);\n",
                ),
                verilator: "syntax error",
                ours: &[],
            },
            Port {
                name: "a_target_instance_that_is_not_declared",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c1(), c2(); bind c9 sub s(a); endmodule\n",
                ),
                verilator: "",
                ours: &["`c9` is not declared: a bind shall name a target scope, a module or an interface, or a target instance"],
            },
            Port {
                name: "a_target_instance_that_names_a_variable",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c1(), c2(); logic q; bind q sub s(a); endmodule\n",
                ),
                verilator: "",
                ours: &["`q` is a variable, not an instance of a module or an interface"],
            },
            Port {
                name: "a_name_of_the_scope_of_the_directive_in_a_bind_into_one_instance",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; endmodule\n",
                    "module top; cpu c1(), c2(); logic q; bind c1 sub s(q); endmodule\n",
                ),
                verilator: "",
                ours: &["`q` is not declared: a `bind` directive reads its names in its target scope"],
            },
            Port {
                name: "an_instance_name_that_clashes_in_the_target_of_one_instance",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; logic s; endmodule\n",
                    "module top; cpu c1(), c2(); bind c1 sub s(a); endmodule\n",
                ),
                verilator: "",
                ours: &["`s` clashes with a variable in the module name space of `cpu`"],
            },
            Port {
                name: "a_port_the_bound_element_does_not_declare_into_one_instance",
                program: concat!(
                    "module sub(input x); endmodule\n",
                    "module cpu; logic a; endmodule\n",
                    "module top; cpu c1(), c2(); bind c1 sub s(.y(a)); endmodule\n",
                ),
                verilator: "",
                ours: &["port `y` is not declared by `sub`"],
            },
        ],
    );
}

/// Icarus Verilog 13.0 reads no covergroup: `covergroup cg; endgroup` is a
/// syntax error to it, so Verilator 5.054 is the one reference for them. It
/// reads a covergroup (IEEE 1800 §19.3) as a scope: its formal arguments,
/// the clocking event, the expressions of its coverpoints and of their
/// bins, its options and its crosses are resolved in the covergroup, then
/// in the scope the covergroup is declared in, a class included for an
/// embedded covergroup (§19.4). It refuses an `output` formal, a formal
/// named in both argument lists, a coverpoint label declared twice, a name
/// no scope declares, a `binsof` of a coverpoint the cross does not list
/// and of a bin a coverpoint does not declare, a bin filter naming another
/// coverpoint, an option that is none and a member a covergroup instance
/// does not have.
#[test]
fn covergroups_agree_with_verilator() {
    check_ports(
        "covergroups-agree",
        &[
            Port {
                name: "formals_an_event_coverpoints_and_options",
                program: concat!(
                    "module top;\n",
                    "  logic [3:0] a; logic clk; localparam L = 3;\n",
                    "  covergroup cg (ref logic [3:0] v, input int lim) @(posedge clk);\n",
                    "    option.goal = lim;\n",
                    "    type_option.strobe = 1;\n",
                    "    cp: coverpoint v iff (lim > 0) { bins low = {[0:L]}; bins high[] = {[4:15]}; ignore_bins ig = {9}; }\n",
                    "  endgroup\n",
                    "  cg c = new(a, L);\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "crosses_bins_and_filters",
                program: concat!(
                    "module top;\n",
                    "  logic [7:0] a, b; parameter [7:0] mask = 8'h0f;\n",
                    "  covergroup cg;\n",
                    "    coverpoint a { bins low[] = {[0:127]}; bins high = {[128:255]}; }\n",
                    "    coverpoint b { bins two[] = b with (item % 2 == 0); bins three[] = b with (item % 3 == 0); }\n",
                    "    X: cross a, b\n",
                    "    {\n",
                    "      bins apple = X with (a + b < 257) matches 127;\n",
                    "      bins plum = binsof(b.two) with (b > 12) || binsof(a.low) with (a & b & mask);\n",
                    "      ignore_bins ign = binsof(a.high);\n",
                    "    }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "binsof_with_a_comment_inside_its_parentheses",
                program: concat!(
                    "module top;\n",
                    "  int a, b;\n",
                    "  covergroup cg;\n",
                    "    pa: coverpoint a { bins lo = {1}; } pb: coverpoint b;\n",
                    "    X: cross pa, pb {\n",
                    "      bins q = binsof(pa /* here */);\n",
                    "      bins r = binsof(/* c */ pa) || binsof(pa // c\n",
                    "      );\n",
                    "      ignore_bins i = binsof(pa /* c */ . lo);\n",
                    "    }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_cross_of_variables_and_a_coverpoint_declared_after_it",
                program: concat!(
                    "module top;\n",
                    "  int x, y, z;\n",
                    "  covergroup cg;\n",
                    "    xr: cross x, py;\n",
                    "    py: coverpoint y;\n",
                    "  endgroup\n",
                  "  cg c = new();\n",
                  "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_label_that_is_the_name_of_a_formal",
                program: concat!(
                    "module top;\n",
                    "  covergroup cg(int a);\n",
                    "    a: coverpoint a;\n",
                    "    b: coverpoint a;\n",
                    "  endgroup\n",
                    "  cg c = new(1);\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "an_embedded_covergroup",
                program: concat!(
                    "class xyz;\n",
                    "  bit [3:0] m_x;\n",
                    "  int m_y;\n",
                    "  bit m_z;\n",
                    "  covergroup cov1 @m_z;\n",
                    "    coverpoint m_x;\n",
                    "    cp_y: coverpoint this.m_y;\n",
                    "    option.comment = \"c\";\n",
                    "  endgroup\n",
                    "  function new(); cov1 = new; endfunction\n",
                    "endclass\n",
                    "module top; xyz o = new(); initial o.cov1.sample(); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "covergroups_of_a_package_and_of_a_checker",
                program: concat!(
                    "package p; parameter W = 2; covergroup pg; option.weight = W; coverpoint W; endgroup endpackage\n",
                    "checker ck(logic clk, int v);\n",
                    "  covergroup cg @(posedge clk);\n",
                    "    option.weight = 1;\n",
                    "    cp: coverpoint v;\n",
                    "  endgroup\n",
                    "  cg c = new();\n",
                    "endchecker\n",
                    "module top; logic clk; int v; import p::*; ck ck1(clk, v); pg g = new(); endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "the_methods_and_options_of_an_instance",
                program: concat!(
                    "module top;\n",
                    "  int a, w;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a;\n",
                    "  endgroup\n",
                    "  cg c = new();\n",
                    "  initial begin\n",
                    "    c.sample();\n",
                    "    c.set_inst_name(\"n\");\n",
                    "    c.start();\n",
                    "    c.stop();\n",
                    "    w = c.get_coverage();\n",
                    "    w = c.cp.get_inst_coverage();\n",
                    "    c.option.comment = \"x\";\n",
                    "    cg::type_option.comment = \"y\";\n",
                    "  end\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &[],
            },
            Port {
                name: "a_coverpoint_of_a_name_no_scope_declares",
                program: concat!(
                    "module top;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint b;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Can't find definition of variable: 'b'",
                ours: &["`b` is not declared"],
            },
            Port {
                name: "a_bin_range_of_a_name_no_scope_declares",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a { bins lo = {x}; }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Can't find definition of variable: 'x'",
                ours: &["`x` is not declared"],
            },
            Port {
                name: "binsof_of_a_coverpoint_the_cross_does_not_list",
                program: concat!(
                    "module top;\n",
                    "  int a, b, c;\n",
                    "  covergroup cg;\n",
                    "    coverpoint a;\n",
                    "    coverpoint b;\n",
                    "    coverpoint c;\n",
                    "    X: cross a, b { bins one = binsof(c); }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "is not an item of cross",
                ours: &["`c` is not a coverpoint cross `X` lists"],
            },
            Port {
                name: "binsof_of_a_bin_the_coverpoint_does_not_declare",
                program: concat!(
                    "module top;\n",
                    "  int a, b;\n",
                    "  covergroup cg;\n",
                    "    coverpoint a { bins low[] = {[0:1]}; }\n",
                    "    coverpoint b;\n",
                    "    X: cross a, b { bins one = binsof(a.nosuch); }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Cannot find bin 'nosuch' in coverpoint",
                ours: &["`nosuch` is not a bin of coverpoint `a` of covergroup `cg`"],
            },
            Port {
                name: "a_coverpoint_label_declared_twice",
                program: concat!(
                    "module top;\n",
                    "  int a, b;\n",
                    "  covergroup cg;\n",
                    "    a: coverpoint a;\n",
                    "    a: coverpoint b;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Duplicate declaration of member name",
                ours: &["`a` is already a coverpoint of this covergroup"],
            },
            Port {
                name: "a_bin_filter_naming_another_coverpoint",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a;\n",
                    "    cp2: coverpoint a { bins f[] = cp with (item % 2 == 0); }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "A bin 'with' filter may name only its own coverpoint",
                ours: &["`cp` is not the coverpoint this bin is declared in"],
            },
            Port {
                name: "an_output_formal",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg(output int a);\n",
                    "    cp: coverpoint a;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Covergroup formal arguments cannot be output or inout",
                ours: &["`output` is written before a formal argument of a covergroup"],
            },
            Port {
                name: "a_formal_named_in_both_argument_lists",
                program: concat!(
                    "module top;\n",
                    "  covergroup C1 (int v) with function sample (int v, bit b);\n",
                    "    coverpoint v;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Duplicate declaration of signal: 'v'",
                ours: &["`v` is already declared in this scope as a variable"],
            },
            Port {
                name: "an_option_that_is_none",
                program: concat!(
                    "module top;\n",
                    "  covergroup cg;\n",
                    "    option.foo = 1;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Unknown coverage option name 'option.foo'",
                ours: &["`option.foo` names no coverage option"],
            },
            Port {
                name: "item_misspelt_in_a_bin_filter",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a { bins m[] = {[0:255]} with (itm % 3 == 0); }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "Can't find definition of variable: 'itm'",
                ours: &["`itm` is not declared"],
            },
            Port {
                name: "a_member_a_covergroup_instance_does_not_have",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a;\n",
                    "  endgroup\n",
                    "  cg c = new();\n",
                    "  initial c.zz.option.weight = 2;\n",
                    "endmodule\n",
                ),
                verilator: "Member 'zz' not found in covergroup",
                ours: &["`c` is a variable and has no member `zz`"],
            },
        ],
    );
}

/// Where Verilator 5.054 differs from IEEE 1800-2017 on a covergroup, the
/// resolver follows the standard. §19.3: "The formal arguments of a
/// covergroup cannot be accessed using a hierarchical name." §19.6: a
/// cross lists coverpoints of its own covergroup and variables, and
/// "Attempts to cross items from different coverage groups shall result in
/// a compiler error." §19.5, §19.6: a coverpoint and a cross are named
/// "following `::`, where the left operand of the scope resolution
/// operator refers to a covergroup", `covtype :: cp :: type_option.weight`
/// among others. §19.7: "Specifying a value for the same option more than
/// once within the same covergroup definition shall be an error", and
/// Tables 19-2 and 19-4 list the level each option may be written at.
/// §19.7.1: `g1.a.option.weight = 3;` sets the weight of a coverpoint of
/// an instance. Verilator reads none of `cg::cp::...`, refuses the option
/// of a coverpoint, and accepts the rest, the cross of a coverpoint of
/// another covergroup with `COVERIGN`.
#[test]
fn covergroup_disagreements_with_verilator_follow_the_standard() {
    check_ports(
        "covergroups-differ",
        &[
            Port {
                name: "an_option_specified_twice",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    option.weight = 1;\n",
                    "    option.weight = 2;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &["`option.weight` is specified twice for this covergroup"],
            },
            Port {
                name: "a_formal_reached_through_the_instance",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg(ref int r);\n",
                    "    cp: coverpoint r;\n",
                    "  endgroup\n",
                    "  cg c = new(a);\n",
                    "  initial $display(c.r);\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &["`c` is a variable and has no member `r` (c.r)"],
            },
            Port {
                name: "a_coverpoint_of_another_covergroup_crossed",
                program: concat!(
                    "module top;\n",
                    "  int x, y;\n",
                    "  covergroup cg1; p1: coverpoint x; endgroup\n",
                    "  covergroup cg2; p2: coverpoint y; xr: cross p1, p2; endgroup\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &["`p1` is neither a coverpoint of covergroup `cg2`"],
            },
            Port {
                name: "a_cross_item_no_scope_declares",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a;\n",
                    "    xr: cross cp, nowhere;\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &["`nowhere` is neither a coverpoint of covergroup `cg`"],
            },
            Port {
                name: "an_option_at_a_level_it_is_not_written_at",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a { option.name = \"b\"; }\n",
                    "  endgroup\n",
                    "endmodule\n",
                ),
                verilator: "",
                ours: &["`option.name` is an option of a covergroup, not of a coverpoint"],
            },
            Port {
                name: "a_coverpoint_read_after_the_scope_resolution_of_its_type",
                program: concat!(
                    "module top;\n",
                    "  int a, w;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a;\n",
                    "  endgroup\n",
                    "  initial begin\n",
                    "    w = cg::cp::get_coverage();\n",
                    "    cg::cp::type_option.weight = 3;\n",
                    "  end\n",
                    "endmodule\n",
                ),
                verilator: "Package/class for ':: reference' not found: 'cp'",
                ours: &[],
            },
            Port {
                name: "the_option_of_a_coverpoint_of_an_instance",
                program: concat!(
                    "module top;\n",
                    "  int a;\n",
                    "  covergroup cg;\n",
                    "    cp: coverpoint a;\n",
                    "  endgroup\n",
                    "  cg c = new();\n",
                    "  initial c.cp.option.weight = 2;\n",
                    "endmodule\n",
                ),
                verilator: "Unsupported: 'option' of coverpoint or cross",
                ours: &[],
            },
        ],
    );
}

/// Expected diagnostics for a configuration (IEEE 1800 §33.4). An empty
/// simulator diagnostic means the pinned simulator accepts the program.
struct Config<'a> {
    name: &'a str,
    program: &'a str,
    iverilog: &'a str,
    verilator: &'a str,
    ours: &'a [&'a str],
}

/// Runs each program, followed by the design `cells`, through name
/// resolution and both references, and holds each to what the program says
/// of it. Icarus Verilog 13.0 reads no configuration: it skips one and
/// accepts the program, so it is held to accepting it or to refusing it at
/// syntax, and is no oracle for the names.
fn check_configs(scratch: &str, cells: &str, programs: &[Config<'_>]) {
    let references = references();
    let work = Scratch::new("iapyx-names", scratch);
    let mut failures = Vec::new();
    for (index, config) in programs.iter().enumerate() {
        let program = format!("{}{cells}", config.program);
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, &program).expect("the source");
        let ours = ours(&program);
        eprintln!("case {index} ({}): {ours:?}", config.name);
        match &ours {
            Err(error) => {
                failures.push(format!("case {index} ({}): iapyx: {error}", config.name));
            }
            Ok(diagnostics) => {
                let as_expected = diagnostics.len() == config.ours.len()
                    && config
                        .ours
                        .iter()
                        .all(|fragment| diagnostics.iter().any(|line| line.contains(fragment)));
                if !as_expected {
                    failures.push(format!(
                        "case {index} ({}): iapyx {diagnostics:?}",
                        config.name
                    ));
                }
            }
        }
        for (simulator, _path, version) in &references {
            let (reference, expected) = match *simulator {
                "iverilog" => (iverilog(&source, work.path(), index), config.iverilog),
                _ => (verilator(&source), config.verilator),
            };
            let as_expected = match &reference {
                Ok(()) => expected.is_empty(),
                Err(error) => !expected.is_empty() && error.contains(expected),
            };
            if !as_expected {
                failures.push(format!(
                    "case {index} ({}): {simulator} {version} {reference:?}",
                    config.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Icarus Verilog 13.0 reads no configuration and Verilator 5.054 reads one
/// without checking what it names, but for the first name of an instance
/// path (IEEE 1800 §33.4.1.3), `Can't find top-level module for instance
/// path`. Both parsers refuse a second design statement, a design statement
/// after a config rule (§33.4.1.1) and `*` in an instance path (A.1.5), and
/// Verilator refuses a `use` clause with `:config` as unsupported. These
/// are the programs all three elaborate and the programs all three refuse.
#[test]
fn configurations_agree_with_the_references() {
    check_configs(
        "config-agree",
        "module top; child a(); endmodule\nmodule child; endmodule\n",
        &[
            Config {
                name: "a_configuration_naming_cells_libraries_and_instances",
                program: concat!(
                    "config cfg;\n",
                    "  design work.top;\n",
                    "  default liblist work;\n",
                    "  instance top.a liblist work;\n",
                    "  instance top.a use work.child;\n",
                    "  cell child use work.child;\n",
                    "endconfig\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Config {
                name: "a_configuration_named_as_a_module",
                program: "config top;\n  design top;\n  default liblist work;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Config {
                name: "a_second_design_statement",
                program: "config cfg;\n  design top;\n  design top;\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected design",
                ours: &["configuration `cfg` has a second design statement"],
            },
            Config {
                name: "a_design_statement_after_a_config_rule",
                program: "config cfg;\n  default liblist work;\n  design top;\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected default, expecting design",
                ours: &["the design statement shall appear before any config rule statement"],
            },
            Config {
                name: "an_instance_path_through_every_instance",
                program:
                    "config cfg;\n  design top;\n  instance top.*.a liblist work;\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected .*",
                ours: &["`*` names no instance"],
            },
            Config {
                name: "an_instance_clause_starting_at_a_cell_the_design_statement_does_not_name",
                program:
                    "config cfg;\n  design top;\n  instance nosuchtop.a liblist work;\nendconfig\n",
                iverilog: "",
                verilator: "Can't find top-level module for instance path: 'nosuchtop.a'",
                ours: &[
                    "`nosuchtop` is not a cell the design statement of configuration `cfg` names",
                ],
            },
            Config {
                name: "config_after_a_module",
                program:
                    "config cfg;\n  design top;\n  instance top.a use top:config;\nendconfig\n",
                iverilog: "",
                verilator: "Unsupported: hierarchical config rule",
                ours: &["`top` is a module: `:config` names a configuration"],
            },
            // `endconfig [ : config_identifier ]` (A.1.5): the label is the
            // name of the configuration it closes.
            Config {
                name: "a_configuration_named_after_endconfig",
                program: "config cfg;\n  design top;\nendconfig : cfg\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Config {
                name: "a_label_after_endconfig_that_is_not_the_name_of_the_configuration",
                program: "config cfg;\n  design top;\nendconfig : other\n",
                iverilog: "syntax error",
                verilator: "End label 'other' does not match begin label 'cfg'",
                ours: &["`other` does not name the configuration `cfg` it closes"],
            },
        ],
    );
}

/// IEEE 1800-2017 §33.4.3 and A.1.5: a configuration declares local
/// parameters before its design statement, and each named parameter
/// assignment of its use clauses names a parameter of the cell the clause
/// binds to, its value being read in the configuration. Neither reference
/// reads a parameter override, and Verilator 5.054 reads a local parameter
/// only to refuse it as unsupported; Icarus Verilog 13.0 refuses each of
/// these programs at syntax. The resolver follows the standard.
#[test]
fn configuration_parameters_follow_ieee_1800() {
    check_configs(
        "config-params",
        concat!(
            "module top; child a(); endmodule\n",
            "module child #(parameter W = 1); localparam L = 2; endmodule\n",
        ),
        &[
            Config {
                name: "a_local_parameter_read_in_an_override",
                program: concat!(
                    "config cfg;\n",
                    "  localparam P = 4;\n",
                    "  design top;\n",
                    "  instance top.a use child.W(P);\n",
                    "endconfig\n",
                ),
                iverilog: "syntax error",
                verilator: "Unsupported: config localparam declaration",
                ours: &[],
            },
            Config {
                name: "a_use_clause_overriding_a_parameter",
                program:
                    "config cfg;\n  design top;\n  instance top.a use child.W(4);\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected '('",
                ours: &[],
            },
            Config {
                name: "an_override_naming_no_parameter_of_the_cell",
                program:
                    "config cfg;\n  design top;\n  instance top.a use child.NOSUCH(4);\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected '('",
                ours: &["parameter `NOSUCH` is not declared by `child`"],
            },
            Config {
                name: "an_override_naming_a_local_parameter_of_the_cell",
                program:
                    "config cfg;\n  design top;\n  instance top.a use child.L(4);\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected '('",
                ours: &["local parameter `L` of `child` cannot be overridden"],
            },
            Config {
                name: "an_override_whose_value_names_nothing",
                program:
                    "config cfg;\n  design top;\n  instance top.a use child.W(NOSUCH);\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected '('",
                ours: &["`NOSUCH` is not declared"],
            },
        ],
    );
}

/// IEEE 1800-2017 §33.4.3: a cell clause overrides each instance of its
/// cell, and a parameter identifier in the value is resolved starting in the
/// parent scope of each instance. With the cell instantiated in two modules,
/// a name one of them declares is reported at the value, naming the module
/// where it is not declared. Neither reference reads a parameter override of
/// a cell clause either: both refuse the program at syntax, as they refuse
/// an instance clause's.
#[test]
fn a_cell_clause_override_for_a_cell_in_two_parents_is_read_by_neither_reference() {
    check_configs(
        "config-cell-parents",
        concat!(
            "module top; child a(); mid m(); endmodule\n",
            "module mid; parameter SIZE = 3; child b(); endmodule\n",
            "module child #(parameter W = 1); endmodule\n",
        ),
        &[Config {
            name: "a_cell_clause_override_naming_a_parameter_of_one_parent",
            program: concat!(
                "config cfg;\n",
                "  design top;\n",
                "  cell child use child.W(SIZE);\n",
                "endconfig\n",
            ),
            iverilog: "syntax error",
            verilator: "syntax error, unexpected '('",
            ours: &["`SIZE` is not declared in module `top`"],
        }],
    );
}

/// IEEE 1800-2017 A.1.5: the local parameters of a configuration come
/// before its design statement. All three refuse one after it.
#[test]
fn a_local_parameter_after_the_design_statement_is_refused_by_all_three() {
    let program =
        "config cfg;\n  design top;\n  localparam P = 4;\nendconfig\nmodule top; endmodule\n";
    assert!(ours(program)
        .unwrap_err()
        .contains("expected a configuration clause, found `localparam`"));
    let work = Scratch::new("iapyx-names", "config-after-design");
    let source = work.path().join("top.sv");
    fs::write(&source, program).expect("the source");
    for (simulator, _path, version) in references() {
        let reference = match simulator {
            "iverilog" => iverilog(&source, work.path(), 0),
            _ => verilator(&source),
        };
        let error = reference.expect_err("the configuration is refused");
        let expected = if simulator == "iverilog" {
            "syntax error"
        } else {
            "unexpected localparam"
        };
        assert!(error.contains(expected), "{simulator} {version}: {error}");
    }
}

/// The label after the keyword that closes a declaration, and after the
/// `end` of a generate block, is the name of what the construct declares
/// (IEEE 1800 A.1.2, A.2.3, A.2.4, A.4.2). Icarus Verilog 13.0 and
/// Verilator 5.054 refuse a label of another name after `endmodule`,
/// `endprogram`, `endpackage`, `endclass`, `endfunction`, `endtask` and the
/// `end` of a generate block of each construct, and accept one that names
/// the declaration. These are the programs all three refuse and the
/// programs all three elaborate.
#[test]
fn end_labels_match_the_references() {
    check_typed(
        "end-labels",
        &[
            Typed {
                name: "a_module",
                program: "module top; endmodule : other\n",
                iverilog: "module end label `other` doesn't match module name `top`",
                verilator: "End label 'other' does not match begin label 'top'",
                ours: &["`other` does not name the module `top` it closes"],
            },
            Typed {
                name: "an_instantiated_module",
                program: "module leaf; endmodule : other\nmodule top; leaf u(); endmodule\n",
                iverilog: "module end label `other` doesn't match module name `leaf`",
                verilator: "End label 'other' does not match begin label 'leaf'",
                ours: &["`other` does not name the module `leaf` it closes"],
            },
            Typed {
                name: "a_program",
                program: "program p; endprogram : other\nmodule top; endmodule\n",
                iverilog: "program end label `other` doesn't match program name `p`",
                verilator: "End label 'other' does not match begin label 'p'",
                ours: &["`other` does not name the program `p` it closes"],
            },
            Typed {
                name: "a_package",
                program: "package p; int x; endpackage : other\nmodule top; import p::*; int y = x; endmodule\n",
                iverilog: "package end label `other` doesn't match package name `p`",
                verilator: "End label 'other' does not match begin label 'p'",
                ours: &["`other` does not name the package `p` it closes"],
            },
            Typed {
                name: "a_class",
                program: "class c; endclass : other\nmodule top; endmodule\n",
                iverilog: "class end label `other` doesn't match class name `c`",
                verilator: "End label 'other' does not match begin label 'c'",
                ours: &["`other` does not name the class `c` it closes"],
            },
            Typed {
                name: "a_function",
                program: "module top; function void f(); endfunction : other endmodule\n",
                iverilog: "function end label `other` doesn't match function name `f`",
                verilator: "End label 'other' does not match begin label 'f'",
                ours: &["`other` does not name the function `f` it closes"],
            },
            Typed {
                name: "a_task",
                program: "module top; task t(); endtask : other endmodule\n",
                iverilog: "task end label `other` doesn't match task name `t`",
                verilator: "End label 'other' does not match begin label 't'",
                ours: &["`other` does not name the task `t` it closes"],
            },
            Typed {
                name: "a_method_of_a_class",
                program: "class c; task t(); endtask : other endclass\nmodule top; endmodule\n",
                iverilog: "task end label `other` doesn't match task name `t`",
                verilator: "End label 'other' does not match begin label 't'",
                ours: &["`other` does not name the task `t` it closes"],
            },
            Typed {
                name: "a_generate_block_of_a_conditional",
                program: "module top; if (1) begin : g end : other endmodule\n",
                iverilog: "block end label `other` doesn't match block name `g`",
                verilator: "End label 'other' does not match begin label 'g'",
                ours: &["`other` does not name the generate block `g` it closes"],
            },
            Typed {
                name: "a_generate_block_of_a_case",
                program: "module top; case (1) default: begin : g end : other endcase endmodule\n",
                iverilog: "block end label `other` doesn't match block name `g`",
                verilator: "End label 'other' does not match begin label 'g'",
                ours: &["`other` does not name the generate block `g` it closes"],
            },
            Typed {
                name: "a_generate_block_of_a_loop",
                program: "module top; for (genvar i = 0; i < 2; i++) begin : g end : other endmodule\n",
                iverilog: "block end label `other` doesn't match block name `g`",
                verilator: "End label 'other' does not match begin label 'g'",
                ours: &["`other` does not name the generate block `g` it closes"],
            },
            Typed {
                name: "a_nested_generate_block",
                program: "module top; if (1) begin : outer if (1) begin : inner end end : other endmodule\n",
                iverilog: "block end label `other` doesn't match block name `outer`",
                verilator: "End label 'other' does not match begin label 'outer'",
                ours: &["`other` does not name the generate block `outer` it closes"],
            },
            Typed {
                name: "a_module_named_by_its_label",
                program: "module top; endmodule : top\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_class_named_by_its_label",
                program: "class c; endclass : c\nmodule top; endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_function_and_a_task_named_by_their_labels",
                program: "module top; function void f(); endfunction : f task t(); endtask : t endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "generate_blocks_named_by_their_labels",
                program: "module top; if (1) begin : g wire w; end : g else begin : g wire w; end : g case (1) default: begin : k wire w; end : k endcase endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
        ],
    );
}

/// A reference that reads no construct says nothing of its label: Verilator
/// 5.054 reads no label after `endinterface`, and Icarus Verilog 13.0 reads
/// no checker and no method declared outside its class. The standard
/// decides, and the resolver follows it.
#[test]
fn end_labels_a_reference_does_not_read_follow_the_standard() {
    check_typed(
        "end-labels-differ",
        &[
            Typed {
                name: "an_interface",
                program: "interface i; endinterface : other\nmodule top; endmodule\n",
                iverilog: "interface end label `other` doesn't match interface name `i`",
                verilator: "",
                ours: &["`other` does not name the interface `i` it closes"],
            },
            Typed {
                name: "a_checker",
                program: "checker c; endchecker : other\nmodule top; endmodule\n",
                iverilog: "syntax error",
                verilator: "End label 'other' does not match begin label 'c'",
                ours: &["`other` does not name the checker `c` it closes"],
            },
            Typed {
                name: "a_method_declared_outside_its_class",
                program: "class c; extern function void f(); endclass\nfunction void c::f(); endfunction : other\nmodule top; endmodule\n",
                iverilog: "External methods are not yet supported",
                verilator: "End label 'other' does not match begin label 'f'",
                ours: &["`other` does not name the function `f` it closes"],
            },
            Typed {
                name: "an_interface_named_by_its_label",
                program: "interface i; endinterface : i\nmodule top; endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
        ],
    );
}

/// Before its definition a forward type is incomplete, and only a typedef
/// declaration may select a type through it with `::` (IEEE 1800 §6.18).
/// Verilator 5.054 accepts the selection anywhere, and Icarus Verilog 13.0
/// reads none of these programs. The standard decides, and the resolver
/// follows it.
#[test]
fn a_type_selected_through_an_incomplete_forward_type_follows_the_standard() {
    let program = |body: &str| {
        format!("module top; typedef class C; {body}\nclass C; typedef int T; endclass endmodule\n")
    };
    check_typed(
        "incomplete-forward-type",
        &[
            Typed {
                name: "a_variable",
                program: &program("C::T x;"),
                iverilog: "syntax error",
                verilator: "",
                ours: &["`C` is an incomplete forward type before its definition"],
            },
            Typed {
                name: "a_typedef",
                program: &program("typedef C::T c_t; c_t y;"),
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "an_alias_of_a_complete_class",
                program: "class C; typedef int T; endclass typedef class A;\n\
                          module top; A::T x; endmodule typedef C A;\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &["`A` is an incomplete forward type before its definition"],
            },
        ],
    );
}

/// `endgroup`, `endsequence`, `endproperty` (IEEE 1800 A.2.10, A.2.11) and
/// `endclocking` (A.6.11) take the name of what they close. Verilator 5.054
/// refuses a label of another name after the first three and accepts one
/// after `endclocking`; Icarus Verilog 13.0 reads none of the four
/// constructs. The standard decides, and the resolver follows it.
#[test]
fn end_labels_of_verification_constructs_follow_the_standard() {
    let clocking = |sequence_label: &str, property_label: &str| {
        format!(
            "module top; logic c; clocking ck @(posedge c);\n\
             sequence s; 1; endsequence : {sequence_label}\n\
             property p; 1; endproperty : {property_label}\n\
             endclocking : ck endmodule\n"
        )
    };
    check_typed(
        "end-labels-verification",
        &[
            Typed {
                name: "a_covergroup",
                program: "module top; covergroup cg; endgroup : other endmodule\n",
                iverilog: "syntax error",
                verilator: "End label 'other' does not match begin label 'cg'",
                ours: &["`other` does not name the covergroup `cg` it closes"],
            },
            Typed {
                name: "a_covergroup_named_by_its_label",
                program: "module top; covergroup cg; endgroup : cg endmodule\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_sequence",
                program: "module top; sequence s; 1; endsequence : other endmodule\n",
                iverilog: "syntax error",
                verilator: "End label 'other' does not match begin label 's'",
                ours: &["`other` does not name the sequence `s` it closes"],
            },
            Typed {
                name: "a_sequence_named_by_its_label",
                program: "module top; sequence s; 1; endsequence : s endmodule\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_property",
                program: "module top; property p; 1; endproperty : other endmodule\n",
                iverilog: "syntax error",
                verilator: "End label 'other' does not match begin label 'p'",
                ours: &["`other` does not name the property `p` it closes"],
            },
            Typed {
                name: "a_property_named_by_its_label",
                program: "module top; property p; 1; endproperty : p endmodule\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "an_embedded_covergroup",
                program:
                    "class c; covergroup cg; endgroup : other endclass\nmodule top; endmodule\n",
                iverilog: "syntax error",
                verilator: "End label 'other' does not match begin label 'cg'",
                ours: &["`other` does not name the covergroup `cg` it closes"],
            },
            Typed {
                name: "a_clocking_block",
                program:
                    "module top; logic c; clocking ck @(posedge c); endclocking : other endmodule\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &["`other` does not name the clocking block `ck` it closes"],
            },
            Typed {
                name: "a_clocking_block_named_by_its_label",
                program:
                    "module top; logic c; clocking ck @(posedge c); endclocking : ck endmodule\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_mislabeled_sequence_in_a_clocking_block",
                program: &clocking("wrong_s", "p"),
                iverilog: "syntax error",
                verilator: "End label 'wrong_s' does not match begin label 's'",
                ours: &["`wrong_s` does not name the sequence `s` it closes"],
            },
            Typed {
                name: "a_mislabeled_property_in_a_clocking_block",
                program: &clocking("s", "wrong_p"),
                iverilog: "syntax error",
                verilator: "End label 'wrong_p' does not match begin label 'p'",
                ours: &["`wrong_p` does not name the property `p` it closes"],
            },
            Typed {
                name: "matched_assertion_labels_in_a_clocking_block",
                program: &clocking("s", "p"),
                iverilog: "syntax error",
                verilator: "Unsupported: assertion items in clocking blocks",
                ours: &[],
            },
        ],
    );
}

/// A generate block and a clocking block written without a name have none for
/// a closing label to repeat (IEEE 1800 A.4.2, A.6.11), which the parser
/// reports. Verilator 5.054 refuses the label of a generate block and accepts
/// that of a clocking block.
#[test]
fn end_labels_of_unnamed_blocks_follow_the_standard() {
    let references = references();
    let work = Scratch::new("iapyx-names", "unnamed-end-labels");
    let clocking = |qualifier: &str| {
        format!(
            "module top; logic c; {qualifier} clocking @(posedge c); endclocking : other endmodule\n"
        )
    };
    let probes = [
        (
            "module top; if (1) begin end : other endmodule\n".to_owned(),
            "Unnamed block must not have end label",
            "syntax error, unexpected ':'",
            "a closing label requires a named generate block",
        ),
        (
            clocking("default"),
            "syntax error",
            "",
            "a closing label requires a named clocking block",
        ),
        (
            clocking("global"),
            "syntax error",
            "",
            "a closing label requires a named clocking block",
        ),
    ];
    for (index, (program, from_iverilog, from_verilator, from_us)) in probes.iter().enumerate() {
        let parsed = Language::SystemVerilog.parse(program);
        assert!(parsed.render("top.sv").contains(from_us), "{program}");
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program).expect("the source");
        for (simulator, _path, version) in &references {
            let (verdict, expected) = match *simulator {
                "iverilog" => (iverilog(&source, work.path(), index), from_iverilog),
                _ => (verilator(&source), from_verilator),
            };
            let as_expected = match &verdict {
                Ok(()) => expected.is_empty(),
                Err(error) => !expected.is_empty() && error.contains(expected),
            };
            assert!(as_expected, "{program}: {simulator} {version} {verdict:?}");
        }
    }
}

/// `default clocking name;` selects a clocking block (IEEE 1800 §14.11).
/// Verilator 5.054 agrees; Icarus Verilog 13.0 reads no such selection.
#[test]
fn a_default_clocking_selection_follows_the_standard() {
    check_typed(
        "default-clocking-selection",
        &[
            Typed {
                name: "a_block_declared_later",
                program: "module top; logic c; default clocking cb; clocking cb @(posedge c); endclocking endmodule\n",
                iverilog: "syntax error",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_variable",
                program: "module top; logic c; default clocking c; endmodule\n",
                iverilog: "syntax error",
                verilator: "'c' is not a clocking identifier",
                ours: &["`c` is a variable, not a clocking block"],
            },
            Typed {
                name: "an_undeclared_name",
                program: "module top; default clocking missing; endmodule\n",
                iverilog: "syntax error",
                verilator: "Can't find definition of clocking: 'missing'",
                ours: &["`missing` is not declared"],
            },
        ],
    );
}

/// IEEE 1800 §33.4: a design statement names "the library and cell of the
/// top-level module or modules", which "cannot be configurations
/// themselves" (§33.4.1.1); "there cannot be more than one default clause
/// that specifies the expansion clause" (§33.4.1.2); "It is an error if a
/// library name is included in a cell selection clause and the
/// corresponding expansion clause is a library list expansion clause"
/// (§33.4.1.4). Icarus Verilog 13.0 and Verilator 5.054 accept each of
/// these programs; both parsers also refuse several top-level cells in a
/// design statement, which §33.4.1.1 allows, "multiple top-level modules
/// can be listed in the design statement", and Verilator refuses an
/// instance bound to a configuration (§33.4.2) as unsupported. The
/// resolver follows the standard.
#[test]
fn configuration_disagreements_with_the_references_follow_the_standard() {
    check_configs(
        "config-differ",
        concat!(
            "module top; child a(); wire w; endmodule\nmodule child; endmodule\n",
            "package pk; endpackage\n",
        ),
        &[
            Config {
                name: "a_design_statement_naming_no_cell",
                program: "config cfg;\n  design nosuchtop;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &["`nosuchtop` is not a cell of the compilation"],
            },
            Config {
                name: "a_design_statement_naming_a_configuration",
                program: concat!(
                    "config other; design top; endconfig\n",
                    "config cfg;\n  design other;\nendconfig\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[
                    "`other` is a configuration: the cells a design statement names cannot be configurations",
                ],
            },
            Config {
                name: "a_design_statement_naming_a_package",
                program: "config cfg;\n  design pk;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &["`pk` is a package: the design statement names a top-level module"],
            },
            Config {
                name: "a_cell_clause_naming_no_cell",
                program: "config cfg;\n  design top;\n  cell nosuch liblist work;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &["`nosuch` is not a cell of the compilation"],
            },
            Config {
                name: "a_cell_clause_naming_a_configuration",
                program: concat!(
                    "config other; design top; endconfig\n",
                    "config cfg;\n  design top;\n  cell other liblist work;\nendconfig\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &[
                    "`other` is a configuration: a cell clause selects instances of a module, a primitive, an interface or a program",
                ],
            },
            Config {
                name: "a_cell_clause_with_a_library_name_and_a_liblist",
                program: "config cfg;\n  design top;\n  cell lib1.top liblist work;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &[
                    "a cell clause that names a library shall not have a liblist clause",
                    "library `lib1` is not `work`",
                ],
            },
            Config {
                name: "a_second_default_clause_for_a_liblist",
                program: concat!(
                    "config cfg;\n  design top;\n",
                    "  default liblist work;\n  default liblist work;\nendconfig\n",
                ),
                iverilog: "",
                verilator: "",
                ours: &["a second default clause for a liblist in configuration `cfg`"],
            },
            Config {
                name: "an_instance_path_naming_a_net",
                program: "config cfg;\n  design top;\n  instance top.w liblist work;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &["`w` is a net, not an instance"],
            },
            Config {
                name: "an_instance_path_naming_what_the_element_does_not_declare",
                program: "config cfg;\n  design top;\n  instance top.nosuch liblist work;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &["`nosuch` is not declared in module `top`"],
            },
            Config {
                name: "a_use_clause_naming_a_library_other_than_work",
                program: "config cfg;\n  design top;\n  instance top.a use rtlLib.child;\nendconfig\n",
                iverilog: "",
                verilator: "",
                ours: &["library `rtlLib` is not `work`"],
            },
            Config {
                name: "several_top_level_cells_in_the_design_statement",
                program: "config cfg;\n  design top, child;\n  instance child liblist work;\nendconfig\n",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected ','",
                ours: &[],
            },
            Config {
                name: "an_instance_bound_to_a_configuration",
                program: concat!(
                    "config other; design child; endconfig\n",
                    "config cfg;\n  design top;\n  instance top.a use work.other:config;\nendconfig\n",
                ),
                iverilog: "",
                verilator: "Unsupported: hierarchical config rule",
                ours: &[],
            },
        ],
    );
}

/// Icarus Verilog 13.0 reads no class, so Verilator 5.054 is the one
/// reference for a class that extends itself (IEEE 1800 §8.13). It refuses
/// the class at the name in its `extends` clause, as the resolver does. A
/// chain of base classes that is no cycle, both accept.
#[test]
fn a_class_that_extends_itself_agrees_with_verilator() {
    let itself = "Attempting to extend class 'A' from itself";
    let reported = "`A` extends itself: a class cannot be its own base class";
    let at_class = format!("top.sv:1:17: error: {reported}");
    let at_interface = format!("top.sv:1:27: error: {reported}");
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "class_extends_itself",
            "class A extends A;\nendclass\nmodule top; endmodule\n",
            &[itself],
            &[at_class.as_str()],
        ),
        (
            "interface_class_extends_itself",
            "interface class A extends A; endclass\nmodule top; endmodule\n",
            &[itself],
            &[at_interface.as_str()],
        ),
        (
            "a_chain_of_base_classes",
            concat!(
                "class C0; int m; endclass\n",
                "class C1 extends C0; endclass\nclass C2 extends C1; endclass\n",
                "module top; C2 v; initial $display(v.m); endmodule\n",
            ),
            &[],
            &[],
        ),
    ];
    check_with_verilator("self-extending-class", programs);
}

/// An `extends` and an `implements` clause take a class type (IEEE 1800
/// §8.13, §8.26.2, A.1.2). A typedef that declares a dimension names an
/// array of class handles (§6.18, §7.4), which is none, and so does a
/// typedef of that typedef; the scalar typedef names the class. Verilator
/// 5.054 separates the two in every row: it refuses the array at the name in
/// the clause and elaborates the scalar. It reads a second typedef of the
/// array as unsupported, where the standard has no rule against the form.
///
/// Icarus Verilog 13.0 separates them where it reads the program: by the
/// simple name of the typedef, for a fixed-size array and for a second
/// typedef. It reads no queue, dynamic array or associative array of a
/// class, and reports that beside the clause. It refuses a typedef named
/// through a class, a specialization and an interface class at syntax, and
/// does not find a typedef named through a package, for the scalar as for
/// the array, so it does not separate the two in those rows.
#[test]
fn a_typedef_of_an_array_of_a_class_in_extends_or_implements_matches_the_references() {
    use array_base::{DIMENSIONS, FORMS};

    let not_found = "Class for 'extends' not found: 'Via'";
    let no_base = "Base type of D is not a class";
    let syntax = "syntax error";
    // The name of a probe, its program, the fragment of what Verilator and
    // Icarus Verilog say of it, and the diagnostics of the resolver.
    let mut probes: Vec<(String, String, String, &str, Vec<String>)> = Vec::new();
    for form in &FORMS {
        // What Verilator says of the array, and Icarus Verilog of the array
        // and of the scalar, which Verilator elaborates in every form.
        let (verilator, iverilog, iverilog_scalar) = match form.name {
            "simple_name" => (not_found, no_base, ""),
            "in_a_package" => (not_found, no_base, no_base),
            "implements" => ("Class for 'implements' not found: 'Via'", syntax, syntax),
            _ => (not_found, syntax, syntax),
        };
        // Verilator reports the array at the typedef in the clause.
        let array = |name: String, program: String, verilator: &str, iverilog| {
            let refused = format!(".sv:{}: {verilator}", form.typedef_at(&program));
            let reported = form.reported("top.sv", &program);
            (name, program, refused, iverilog, reported)
        };
        // Each kind of array by the simple name of the typedef, and a
        // fixed-size array in the other forms.
        let simple = form.name == "simple_name";
        for dimension in &DIMENSIONS[..if simple { DIMENSIONS.len() } else { 1 }] {
            let name = format!("{}{dimension}", form.name);
            probes.push(array(name, form.typedef(dimension), verilator, iverilog));
        }
        let scalar = format!("{}_scalar", form.name);
        probes.push((
            scalar,
            form.typedef(""),
            String::new(),
            iverilog_scalar,
            Vec::new(),
        ));
        if simple {
            probes.push(array(
                "second_typedef".to_owned(),
                form.second_typedef(DIMENSIONS[0]),
                "Unsupported: TYPEDEF 'Via' in 'class extends'",
                no_base,
            ));
            probes.push((
                "second_typedef_scalar".to_owned(),
                form.second_typedef(""),
                String::new(),
                "",
                Vec::new(),
            ));
        }
    }
    let reported: Vec<Vec<&str>> = probes
        .iter()
        .map(|(.., reported)| reported.iter().map(String::as_str).collect())
        .collect();
    let programs: Vec<Typed<'_>> = probes
        .iter()
        .zip(&reported)
        .map(|((name, program, verilator, iverilog, _), ours)| Typed {
            name,
            program,
            verilator,
            iverilog,
            ours,
        })
        .collect();
    check_typed("array-typedef-base", &programs);
}

/// The `extends` clause of a class may name a type parameter of its own
/// header, `class D #(type T = Via) extends T`, and takes the class a
/// specialization gives that parameter (IEEE 1800 §8.25); the clause takes a
/// class type (§8.13, §8.26.2, A.1.2). A specialization that gives the
/// parameter a typedef of an array of class handles (§6.18, §7.4), or a
/// built-in type, is refused by Verilator 5.054, `Attempting to extend using
/// non-class`, at the argument that gives the type: the default in the class
/// header or the assignment at a use, where the resolver reports the name of
/// the parameter in the clause. A specialization that gives a class
/// elaborates.
///
/// Icarus Verilog 13.0 stops with a syntax error at the parameterized class
/// header of every row, the legal ones included, so it does not separate the
/// rows and only Verilator holds them.
#[test]
fn a_base_that_is_a_header_type_parameter_given_no_class_matches_the_references() {
    use array_base::PARAMETER_FORMS;

    let not_a_class = "Attempting to extend using non-class";
    let syntax = "syntax error";
    // The name of a probe, its program, the fragment of what Verilator and
    // Icarus Verilog say of it, and the diagnostics of the resolver.
    let mut probes: Vec<(String, String, String, &str, Vec<String>)> = Vec::new();
    for form in &PARAMETER_FORMS {
        let program = form.no_class();
        let refused = format!(".sv:{}: {not_a_class}", form.verilator_at(&program));
        let reported = form.reported("top.sv", &program);
        probes.push((
            format!("{}_no_class", form.name),
            program,
            refused,
            syntax,
            reported,
        ));
        let program = form.a_class();
        let reported = form.scalar_reported("top.sv", &program);
        probes.push((
            format!("{}_a_class", form.name),
            program,
            String::new(),
            syntax,
            reported,
        ));
    }
    let reported: Vec<Vec<&str>> = probes
        .iter()
        .map(|(.., reported)| reported.iter().map(String::as_str).collect())
        .collect();
    let programs: Vec<Typed<'_>> = probes
        .iter()
        .zip(&reported)
        .map(|((name, program, verilator, iverilog, _), ours)| Typed {
            name,
            program,
            verilator,
            iverilog,
            ours,
        })
        .collect();
    check_typed("type-parameter-base", &programs);
}

/// Verilator 5.054 locates an interface-class base at the parameter in
/// `extends T` (§8.26.2). For a package-qualified default it instead
/// fails lookup for either kind of class. Icarus Verilog 13.0 stops at
/// syntax for every program in these pairs.
#[test]
fn a_header_type_parameter_given_an_interface_class_matches_the_references() {
    for case in array_base::interface_base_cases() {
        let (refused, control) = if case.name == "qualified" {
            (
                ".sv:2:35: Class for 'extends' not found: 'T'".to_owned(),
                ".sv:2:34: Class for 'extends' not found: 'T'",
            )
        } else {
            (
                format!(".sv:{}: Attempting to extend from interface class", case.at),
                "",
            )
        };
        let reported = format!(
            "top.sv:{}: error: `T` is given interface class `IC`",
            case.at
        );
        check_typed(
            &format!("interface-base-{}", case.name),
            &[
                Typed {
                    name: "interface class",
                    program: &case.interface,
                    verilator: &refused,
                    iverilog: "syntax error",
                    ours: &[&reported],
                },
                Typed {
                    name: "ordinary class",
                    program: &case.ordinary,
                    verilator: control,
                    iverilog: "syntax error",
                    ours: &[],
                },
            ],
        );
    }
}

/// The built-ins a receiver does have are read where the references
/// disagree (IEEE 1800 §18.13.3): every class has `srandom()`, which
/// Verilator 5.054 accepts and Icarus Verilog 13.0 reports as no task of
/// the class; the resolver follows the standard. A class whose base is a
/// type parameter of its header has members lookup does not follow (§8.25),
/// so a string method called on an object of it is still read by name:
/// Verilator accepts the call in the default, in a written specialization
/// and in a class derived from it, and Icarus Verilog 13.0 reads no
/// parameterized class and stops at syntax. A base that is a type parameter
/// of the module is reported at the `extends` clause, where both references
/// accept it, and the call adds nothing. `strlen` and `puts` are methods a
/// class can declare, so they are read on a value whose type `type(v)`
/// writes (§6.23), which Verilator accepts and Icarus Verilog 13.0 does not
/// parse;
/// `builtin_methods_a_receiver_does_have_match_the_references` holds each
/// to its own verdict.
#[test]
fn builtin_methods_a_receiver_does_have_match_the_references() {
    check_typed(
        "builtin-methods-of-a-receiver",
        &[
            Typed {
                name: "srandom on a class object",
                program: concat!(
                    "class C; int x; endclass\n",
                    "module top; C c = new; initial c.srandom(1); endmodule\n",
                ),
                verilator: "",
                iverilog: "Can't find task srandom in class C",
                ours: &[],
            },
            Typed {
                name: "a string method through a type-parameter base",
                program: concat!(
                    "class A; int y; function int compare(A other); return 0; endfunction endclass\n",
                    "class D #(type T = A) extends T; endclass\n",
                    "module top; D d = new; A a; initial $display(d.compare(a)); endmodule\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "a string method through a written specialization",
                program: concat!(
                    "class A; int y; function int compare(A other); return 0; endfunction endclass\n",
                    "class D #(type T = int) extends T; endclass\n",
                    "module top; D#(A) d = new; A a; initial $display(d.compare(a)); endmodule\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "a string method through a type-parameter base of an ancestor",
                program: concat!(
                    "class A; int y; function int compare(A other); return 0; endfunction endclass\n",
                    "class D #(type T = A) extends T; endclass\n",
                    "class E extends D; endclass\n",
                    "module top; E e = new; A a; initial $display(e.compare(a)); endmodule\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "a string method through a type parameter of the module as the base",
                program: concat!(
                    "class C; function int len(); return 1; endfunction endclass\n",
                    "module top #(parameter type T = C); class D extends T; endclass\n",
                    "  D d; initial begin d = new; $display(d.len()); end endmodule\n",
                ),
                verilator: "",
                iverilog: "",
                ours: &["`T` is not a class and cannot be extended"],
            },
            Typed {
                name: "strlen and puts of a class on a variable of type(v)",
                program: concat!(
                    "class C; function int strlen(); return 1; endfunction\n",
                    "  function void puts(string s); endfunction endclass\n",
                    "module top; C v; type(v) x;\n",
                    "  initial begin x = new; $display(x.strlen()); x.puts(\"x\"); end endmodule\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "strlen and puts of a class on a variable of a typedef of type(v)",
                program: concat!(
                    "class C; function int strlen(); return 1; endfunction\n",
                    "  function void puts(string s); endfunction endclass\n",
                    "module top; C v; typedef type(v) T; T x;\n",
                    "  initial begin x = new; $display(x.strlen()); x.puts(\"x\"); end endmodule\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
        ],
    );
}

/// The methods built into every object, called by a class on its own
/// object in a method of the class that is not static, are read after
/// `this`, after `super` and by name, as they are on a handle (IEEE 1800
/// §8.10, §18.7, §18.13.3). Verilator 5.054 accepts each call. Icarus
/// Verilog 13.0 finds the method in no class, reads no nested class and no
/// method declared outside its class and supports no constraint, so it
/// refuses each program; the resolver follows the standard. A static
/// method has no object (§8.10), and `this.bogus()`, `C::srandom(1)` and a
/// call outside a class name no object: both references refuse those and
/// the resolver reports them.
#[test]
fn builtin_methods_a_class_calls_on_its_own_object_match_the_references() {
    let class = concat!(
        "class C;\n",
        "  rand int x;\n",
        "  string s;\n",
        "  function void f();\n",
        "    CALLS\n",
        "  endfunction\n",
        "endclass\n",
        "module top; C c = new; initial c.f(); endmodule\n",
    );
    let derived = class.replace("class C;\n", "class B; endclass\nclass C extends B;\n");
    let constrained = |program: &str| {
        program.replace("  string s;\n", "  constraint k { x > 0; }\n  string s;\n")
    };
    let after_this = concat!(
        "void'(this.randomize()); this.srandom(1); s = this.get_randstate();\n",
        "    this.set_randstate(s); this.rand_mode(0);\n",
    );
    let by_name = concat!(
        "void'(randomize()); srandom(1); s = get_randstate();\n",
        "    set_randstate(s); rand_mode(0);\n",
    );
    let after_super = concat!(
        "void'(super.randomize()); super.srandom(1); s = super.get_randstate();\n",
        "    super.set_randstate(s); super.rand_mode(0);\n",
    );
    let nested = concat!(
        "class Outer;\n",
        "  class Inner;\n",
        "    function void f();\n",
        "      void'(this.randomize()); void'(randomize()); this.srandom(1); srandom(2);\n",
        "    endfunction\n",
        "  endclass\n",
        "endclass\n",
        "module top; Outer o = new; endmodule\n",
    );
    let outside = concat!(
        "class C;\n",
        "  extern function void f();\n",
        "endclass\n",
        "function void C::f();\n",
        "  void'(this.randomize()); void'(randomize()); this.srandom(1); srandom(2);\n",
        "endfunction\n",
        "module top; C c = new; initial c.f(); endmodule\n",
    );
    check_typed(
        "builtin-methods-called-on-its-own-object",
        &[
            Typed {
                name: "randomize, srandom, get_randstate, set_randstate and rand_mode after this",
                program: &class.replace("CALLS", after_this),
                verilator: "",
                iverilog: "Can't find task randomize in class C",
                ours: &[],
            },
            Typed {
                name: "the same by name",
                program: &class.replace("CALLS", by_name),
                verilator: "",
                iverilog: "Enable of unknown task ``randomize''",
                ours: &[],
            },
            Typed {
                name: "the same after super, in a derived class",
                program: &derived.replace("CALLS", after_super),
                verilator: "",
                iverilog: "Can't find task randomize in class B",
                ours: &[],
            },
            Typed {
                name: "constraint_mode after this",
                program: &constrained(&class.replace("CALLS", "this.constraint_mode(0);\n")),
                verilator: "",
                iverilog: "sorry: Constraint declarations not supported",
                ours: &[],
            },
            Typed {
                name: "constraint_mode by name",
                program: &constrained(&class.replace("CALLS", "constraint_mode(0);\n")),
                verilator: "",
                iverilog: "sorry: Constraint declarations not supported",
                ours: &[],
            },
            Typed {
                name: "constraint_mode after super",
                program: &constrained(&derived.replace("CALLS", "super.constraint_mode(0);\n")),
                verilator: "",
                iverilog: "sorry: Constraint declarations not supported",
                ours: &[],
            },
            Typed {
                name: "randomize with an inline constraint after this and by name",
                program: concat!(
                    "class C;\n",
                    "  rand int x;\n",
                    "  function void f();\n",
                    "    if (this.randomize() with { x > 3; }) x = 1;\n",
                    "    if (randomize() with { x > 3; }) x = 2;\n",
                    "  endfunction\n",
                    "endclass\n",
                    "module top; C c = new; initial c.f(); endmodule\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "in a nested class",
                program: nested,
                verilator: "",
                iverilog: "Invalid class item",
                ours: &[],
            },
            Typed {
                name: "in a method declared outside the class",
                program: outside,
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "after this in parentheses",
                program: &class.replace(
                    "CALLS",
                    "void'( (this).randomize() ); (this).srandom(1);\n",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "by name in a static method",
                program: concat!(
                    "class C;\n",
                    "  static function void f(); void'(randomize()); endfunction\n",
                    "endclass\n",
                    "module top; C c = new; initial c.f(); endmodule\n",
                ),
                verilator: "Cannot call non-static member function 'randomize' without object",
                iverilog: "Enable of unknown task ``randomize''",
                ours: &[
                    "`randomize` is a method of an object of the class `C`, so the static method `f` does not call it without an object (randomize)",
                ],
            },
            Typed {
                name: "after this in a static method",
                program: concat!(
                    "class C;\n",
                    "  static function void f(); this.srandom(1); endfunction\n",
                    "endclass\n",
                    "module top; C c = new; initial c.f(); endmodule\n",
                ),
                verilator: "Cannot call non-static member function 'srandom' without object",
                iverilog: "Can't find task srandom in class C",
                ours: &[
                    "`srandom` is a method of an object of the class `C`, so the static method `f` does not call it without an object (this.srandom)",
                ],
            },
            Typed {
                name: "a method the class does not declare after this",
                program: &class.replace("CALLS", "this.bogus();\n"),
                verilator: "Can't find definition of task/function: 'bogus'",
                iverilog: "Can't find task bogus in class C",
                ours: &["`bogus` is not declared in class `C` (this.bogus)"],
            },
            Typed {
                name: "after the name of the class, outside the class",
                program: "class C; endclass\nmodule top; string s; initial C::srandom(1); endmodule\n",
                verilator: "Calling implicit class method 'srandom' without being under class",
                iverilog: "syntax error",
                ours: &["`srandom` is not declared in class `C` (C::srandom)"],
            },
            Typed {
                name: "outside a class",
                program: "module top; initial begin srandom(1); rand_mode(0); end endmodule\n",
                verilator: "Calling implicit class method 'srandom' without being under class",
                iverilog: "Enable of unknown task ``srandom''",
                ours: &["`srandom` is not declared", "`rand_mode` is not declared"],
            },
        ],
    );
}

/// Where else in a class the methods built into every object are read, and
/// how they are read without parentheses (IEEE 1800 §8.7, §8.11, §8.17,
/// §13.5.5, §18.5.12), each program with the verdict of each reference. Icarus
/// Verilog 13.0 has none of the methods and reads neither a constraint nor
/// a covergroup, so it refuses every program. Verilator 5.054 agrees with
/// the resolver on the initializer of a property, a constraint and a
/// covergroup, except that it reads `get_randstate()` in the initializer
/// of a static property, which has no object (§8.9). After it reports a
/// mode method in a constraint it stops on an internal fault. It reads a
/// method without parentheses as a statement only, and `randomize` on a
/// handle too, where §13.5.5 makes them optional in any call.
///
/// In the arguments the header gives the base class, Verilator 5.054 stops
/// on an internal fault at `this.randomize()` and `super.randomize()`. That
/// is a fault and not a refusal of `this` or `super`: it accepts
/// `randomize()` by name there, and `get_randstate()` after both.
#[test]
fn builtin_methods_in_the_body_of_a_class_match_the_references() {
    struct Row {
        name: String,
        item: String,
        verilator: &'static str,
        iverilog: &'static str,
        ours: Option<String>,
    }
    let mut rows = Vec::new();
    let mut row = |name: &str, item: String, verilator, iverilog, ours: Option<String>| {
        rows.push(Row {
            name: name.to_owned(),
            item,
            verilator,
            iverilog,
            ours,
        });
    };
    let method = |statement: String| format!("function void f(); {statement}; endfunction");
    let no_object = |method: &str, owner: &str, place: &str, written: &str| {
        Some(format!(
            "`{method}` is a method of an object of the class `{owner}`, so {place} does not call it without an object ({written})"
        ))
    };
    let without_object = "Cannot call non-static member function 'randomize' without object";
    let no_constraint = "sorry: Constraint declarations not supported";
    let property = "the initializer of the static property `y`";
    for (prefix, owner) in [("this.", "C"), ("", "C"), ("super.", "B")] {
        let written = format!("{prefix}randomize");
        row(
            "the initializer of a property",
            format!("int y = {prefix}randomize();"),
            "",
            match prefix {
                "this." => "randomize is not a method of class C",
                "super." => "randomize is not a method of class B",
                _ => "No function named `randomize'",
            },
            None,
        );
        row(
            "the initializer of a static property",
            format!("static int y = {prefix}randomize();"),
            without_object,
            "No function named",
            no_object("randomize", owner, property, &written),
        );
        row(
            "a dimension",
            format!("int a[{prefix}randomize()];"),
            without_object,
            "No function named",
            no_object("randomize", owner, "a constant expression", &written),
        );
        row(
            "a constraint",
            format!("constraint k {{ x > {prefix}randomize(); }}"),
            "",
            no_constraint,
            None,
        );
        for (mode, refused) in [
            (
                "rand_mode",
                "'rand_mode()' with arguments cannot be called as a function",
            ),
            (
                "constraint_mode",
                "'constraint_mode()' with arguments cannot be called as a function",
            ),
        ] {
            row(
                "a mode method in a constraint",
                format!("constraint k {{ {prefix}{mode}(0) > 0; }}"),
                refused,
                no_constraint,
                Some(format!(
                    "`{mode}` changes how an object is randomized, so a constraint does not call it ({prefix}{mode})"
                )),
            );
        }
        row(
            "a mode method in an inline constraint",
            method(format!(
                "void'(randomize() with {{ x > {prefix}rand_mode(0); }})"
            )),
            "'rand_mode()' with arguments cannot be called as a function",
            "syntax error",
            Some(format!(
                "`rand_mode` changes how an object is randomized, so a constraint does not call it ({prefix}rand_mode)"
            )),
        );
        row(
            "a covergroup",
            format!(
                "covergroup g; coverpoint {prefix}randomize(); endgroup function new(); g = new; endfunction"
            ),
            if prefix == "super." {
                "'super' used on non-extended class"
            } else {
                ""
            },
            "syntax error",
            None,
        );
        for statement in [
            format!("{prefix}randomize"),
            format!("void'({prefix}randomize)"),
        ] {
            row(
                "a statement without parentheses",
                method(statement),
                "",
                "Enable of unknown task",
                None,
            );
        }
        for (value, verilator) in [
            (
                format!("s = {prefix}get_randstate"),
                "Can't find definition of variable",
            ),
            (
                format!("x = {prefix}randomize"),
                "Can't find definition of variable",
            ),
            (
                format!("if (!{prefix}randomize) x = 1"),
                "Can't find definition of variable",
            ),
            (
                format!("x = {prefix}get_randstate.len()"),
                "Can't find definition of scope/variable",
            ),
        ] {
            row(
                "a value without parentheses",
                method(value),
                verilator,
                "Unable to elaborate",
                None,
            );
        }
        row(
            "a method that needs an argument, without parentheses",
            method(format!("x = {prefix}srandom")),
            "Can't find definition of variable",
            "Unable to elaborate",
            Some("`srandom` is not declared".to_owned()),
        );
    }
    for (value, verilator) in [
        ("x = h.randomize", ""),
        (
            "s = h.get_randstate",
            "Member 'get_randstate' not found in class 'C'",
        ),
        (
            "x = h.get_randstate.len()",
            "Member 'get_randstate' not found in class 'C'",
        ),
    ] {
        row(
            "a value without parentheses on a handle",
            format!("C h; {}", method(value.to_owned())),
            verilator,
            "Unable to elaborate",
            None,
        );
    }
    row(
        "get_randstate() in the initializer of a static property",
        "static string y = this.get_randstate();".to_owned(),
        "",
        "No function named",
        no_object("get_randstate", "C", property, "this.get_randstate"),
    );
    row(
        "a value without parentheses in a static method",
        "static string t; static function void f(); t = get_randstate; endfunction".to_owned(),
        "Can't find definition of variable",
        "Unable to elaborate",
        no_object(
            "get_randstate",
            "C",
            "the static method `f`",
            "get_randstate",
        ),
    );
    row(
        "a static property of a nested class",
        "class Inner; static int y = this.randomize(); endclass".to_owned(),
        without_object,
        "syntax error",
        no_object("randomize", "Inner", property, "this.randomize"),
    );
    row(
        "a declaration of the name",
        "string get_randstate; function void f(); s = get_randstate; x = get_randstate.len(); endfunction"
            .to_owned(),
        "",
        "sorry: Method name nesting is not supported yet",
        None,
    );
    let programs: Vec<(String, String)> = rows
        .iter()
        .map(|row| {
            (
                format!("{}: {}", row.name, row.item),
                format!(
                    "class B; endclass\nclass C extends B;\n  rand int x;\n  string s;\n  {}\nendclass\nmodule top; C c = new; endmodule\n",
                    row.item
                ),
            )
        })
        .collect();
    let ours: Vec<Vec<&str>> = rows
        .iter()
        .map(|row| row.ours.as_deref().into_iter().collect())
        .collect();
    let fault = "Internal Error";
    let headers = [
        ("int", "randomize()", "", "No function named `randomize'"),
        (
            "int",
            "this.randomize()",
            fault,
            "randomize is not a method of class C",
        ),
        (
            "int",
            "super.randomize()",
            fault,
            "randomize is not a method of class B",
        ),
        (
            "string",
            "this.get_randstate()",
            "",
            "get_randstate is not a method of class C",
        ),
        (
            "string",
            "super.get_randstate()",
            "",
            "get_randstate is not a method of class B",
        ),
    ]
    .map(|(formal, argument, verilator, iverilog)| {
        let name = format!("the arguments the header gives the base class: {argument}");
        let program = format!(
            "class B; function new({formal} a); endfunction endclass\nclass C extends B({argument}); endclass\nmodule top; C c = new; endmodule\n"
        );
        (name, program, verilator, iverilog)
    });
    let mut typed: Vec<Typed<'_>> = rows
        .iter()
        .zip(&programs)
        .zip(&ours)
        .map(|((row, (name, program)), ours)| Typed {
            name,
            program,
            verilator: row.verilator,
            iverilog: row.iverilog,
            ours,
        })
        .collect();
    typed.push(Typed {
        name: "a value without parentheses outside a class",
        program: "module top; string s; initial s = get_randstate; endmodule\n",
        verilator: "Can't find definition of variable",
        iverilog: "Unable to bind wire/reg/memory `get_randstate' in `top'",
        ours: &["`get_randstate` is not declared"],
    });
    typed.extend(
        headers
            .iter()
            .map(|(name, program, verilator, iverilog)| Typed {
                name,
                program,
                verilator,
                iverilog,
                ours: &[],
            }),
    );
    check_typed("builtin-methods-in-the-body-of-a-class", &typed);
}

/// The names of an inline constraint of `randomize()` are searched in the
/// class of the object being randomized first, then where the call is
/// written (IEEE 1800 §18.7); an identifier list limits the first search to
/// the names it lists (§18.7.1), `this` and `super` name the object and its
/// base class, and `local::` skips the class for the scope of the call.
/// Icarus Verilog 13.0 refuses `randomize() with` at syntax, so Verilator
/// 5.054 is the one reference. It accepts the call on a handle, on an
/// element of an array, in parentheses, as a statement, with a property a
/// base class declares, an enum literal, a method, a member read through a
/// property, a property a parameterized base class declares, a handle whose
/// type a type parameter gives and `local::`, and it refuses the name of a
/// class that is not in the identifier list, a list naming no member of the
/// class, a name declared nowhere, a member the class hides and `local::`
/// outside a call of `randomize()`; the resolver agrees on each, which
/// `inline_constraints_match_verilator_or_the_standard` holds both to.
/// Verilator refuses three forms the standard allows: the call on a complex
/// expression, `make().randomize() with`, `super` on a handle and
/// `local::this`; there the resolver follows the standard, and the same
/// test holds each to its verdict.
#[test]
fn inline_constraints_match_verilator_or_the_standard() {
    let class = "class D; rand int d; endclass\n";
    let call = |declarations: &str, call: &str| {
        format!(
            "{class}module top;\n  D q = new;\n  {declarations}int lim = 3;\n  initial void'({call});\nendmodule\n"
        )
    };
    let syntax = "syntax error";
    let undeclared = "`d` is not declared";
    check_typed(
        "inline-constraints",
        &[
            Typed {
                name: "a name of the class and a name of the caller",
                program: &call("", "q.randomize() with { d > lim; }"),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "this in the constraint",
                program: &call("", "q.randomize() with { this.d > lim; }"),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "an identifier list",
                program: &call("", "q.randomize() with (d) { d > lim; }"),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "on an element of an array",
                program: &call("D arr[2];\n  ", "arr[0].randomize() with { d > lim; }"),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "on a handle in parentheses",
                program: &call("", "(q).randomize() with { d > lim; }"),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "as a statement",
                program: &format!(
                    "{class}module top;\n  D q = new;\n  int lim = 3;\n  initial q.randomize() with {{ d > lim; }};\nendmodule\n"
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "on the result of a call, which Verilator does not read",
                program: concat!(
                    "class D; rand int d; endclass\n",
                    "module top;\n",
                    "  int lim = 3;\n",
                    "  function D make();\n",
                    "    D r = new;\n",
                    "    return r;\n",
                    "  endfunction\n",
                    "  initial void'(make().randomize() with { d > lim; });\n",
                    "endmodule\n",
                ),
                verilator: "Unsupported: 'randomize() with' on complex expressions",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "a property of a base class, an enum literal, a method and a member through a property",
                program: concat!(
                    "class B; int b; endclass\n",
                    "class H; int e; endclass\n",
                    "class D extends B;\n",
                    "  typedef enum { RED, BLUE } color_t;\n",
                    "  rand int d;\n",
                    "  H h = new;\n",
                    "  function int f(int a); return a; endfunction\n",
                    "endclass\n",
                    "module top;\n",
                    "  D q = new;\n",
                    "  int lim = 3;\n",
                    "  initial void'(q.randomize() with { b + RED + f(1) + h.e > lim; });\n",
                    "endmodule\n",
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "a property a parameterized base class declares",
                program: concat!(
                    "class txn; rand int addr; endclass\n",
                    "class seq #(type T = txn);\n",
                    "  T req;\n",
                    "endclass\n",
                    "class driver extends seq #(txn);\n",
                    "  int lim;\n",
                    "  function void run();\n",
                    "    void'(req.randomize() with { addr > lim; });\n",
                    "  endfunction\n",
                    "endclass\n",
                    "module top; driver d = new; initial d.run(); endmodule\n",
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "a handle whose type a type parameter gives",
                program: concat!(
                    "class Z; rand int z; endclass\n",
                    "class Box #(type T = Z);\n",
                    "  T u;\n",
                    "  function void g();\n",
                    "    void'(u.randomize() with { z > 0; });\n",
                    "  endfunction\n",
                    "endclass\n",
                    "module top; Box#(Z) b = new; initial b.g(); endmodule\n",
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "local:: in an enclosing scope of the call",
                program: concat!(
                    "class D; rand int d; endclass\n",
                    "module top;\n",
                    "  D q = new;\n",
                    "  int lim = 3;\n",
                    "  initial begin\n",
                    "    void'(q.randomize() with { d > local::lim; });\n",
                    "  end\n",
                    "endmodule\n",
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "local:: through a wildcard import",
                program: concat!(
                    "package p;\n",
                    "  int lim = 5;\n",
                    "endpackage\n",
                    "class D; rand int d; endclass\n",
                    "module top;\n",
                    "  import p::*;\n",
                    "  D q = new;\n",
                    "  initial void'(q.randomize() with { d > local::lim; });\n",
                    "endmodule\n",
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "local:: naming what the caller does not declare",
                program: &call("", "q.randomize() with { d > local::d; }"),
                verilator: "Can't find definition of scope/variable/func: 'd'",
                iverilog: syntax,
                ours: &[undeclared],
            },
            Typed {
                name: "a name of the class the caller does not declare",
                program: &call("", "q.randomize() with { nosuch > lim; }"),
                verilator: "Can't find definition of variable: 'nosuch'",
                iverilog: syntax,
                ours: &["`nosuch` is not declared"],
            },
            Typed {
                name: "this naming a member the class of the object lacks",
                program: concat!(
                    "class D; rand int d; endclass\n",
                    "class C;\n",
                    "  int lim;\n",
                    "  D f = new;\n",
                    "  function void g();\n",
                    "    void'(f.randomize() with { 1 > this.lim; });\n",
                    "  endfunction\n",
                    "endclass\n",
                    "module top; C c = new; initial c.g(); endmodule\n",
                ),
                verilator: "Can't find definition of variable/method: 'lim'",
                iverilog: syntax,
                ours: &["`lim` is not declared in class `D` (this.lim)"],
            },
            Typed {
                name: "an identifier list that leaves the name of the class out",
                program: concat!(
                    "class D; rand int d; int both; endclass\n",
                    "module top;\n",
                    "  D q = new;\n",
                    "  int lim = 3;\n",
                    "  int both = 4;\n",
                    "  initial void'(q.randomize() with (both) { d > lim; });\n",
                    "endmodule\n",
                ),
                verilator: "Can't find definition of variable: 'd'",
                iverilog: syntax,
                ours: &[undeclared],
            },
            Typed {
                name: "an empty identifier list",
                program: &call("", "q.randomize() with () { d > lim; }"),
                verilator: "Can't find definition of variable: 'd'",
                iverilog: syntax,
                ours: &[undeclared],
            },
            Typed {
                name: "an identifier list does not apply to this",
                program: concat!(
                    "class D; rand int d; int both; endclass\n",
                    "module top;\n",
                    "  D q = new;\n",
                    "  int lim = 3;\n",
                    "  int both = 4;\n",
                    "  initial void'(q.randomize() with (both) { this.d > lim + both; });\n",
                    "endmodule\n",
                ),
                verilator: "",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "an identifier list naming no member of the class",
                program: &call("", "q.randomize() with (nosuch) { this.d > lim; }"),
                verilator: "is not a member of the randomize() target class",
                iverilog: syntax,
                ours: &["`nosuch` is not declared in class `D`"],
            },
            Typed {
                name: "a local member of the class, from outside",
                program: &call("", "q.randomize() with { d > lim; }")
                    .replace("class D; rand int d;", "class D; local rand int d;"),
                verilator: "'d' is hidden as 'local' within this context",
                iverilog: syntax,
                ours: &["`d` is `local` in the class `D`"],
            },
            Typed {
                name: "a protected member of the class, from outside",
                program: &call("", "q.randomize() with { d > lim; }")
                    .replace("class D; rand int d;", "class D; protected rand int d;"),
                verilator: "'d' is hidden as 'protected' within this context",
                iverilog: syntax,
                ours: &["`d` is `protected` in the class `D`"],
            },
            Typed {
                name: "local:: outside a call of randomize()",
                program: "module top;\n  int x;\n  int r;\n  initial r = local::x;\nendmodule\n",
                verilator: "Illegal 'local::' outside 'randomize() with'",
                iverilog: syntax,
                ours: &["`local::` is used outside an inline constraint of `randomize()`"],
            },
            // A function in a constraint does not change the constraints
            // (§18.5.12).
            Typed {
                name: "rand_mode by name in the constraint",
                program: &call("", "q.randomize() with { d > rand_mode(0); }"),
                verilator: "Calling implicit class method 'rand_mode' without being under class",
                iverilog: syntax,
                ours: &[
                    "`rand_mode` changes how an object is randomized, so a constraint does not call it (rand_mode)",
                ],
            },
            Typed {
                name: "rand_mode on the object in its constraint",
                program: &call("", "q.randomize() with { d > q.rand_mode(0); }"),
                verilator: "'rand_mode()' with arguments cannot be called as a function",
                iverilog: syntax,
                ours: &[
                    "`rand_mode` changes how an object is randomized, so a constraint does not call it (q.rand_mode)",
                ],
            },
            Typed {
                name: "rand_mode after this in the constraint",
                program: &call("", "q.randomize() with { d > this.rand_mode(0); }"),
                verilator: "Calling implicit class method 'rand_mode' without being under class",
                iverilog: syntax,
                ours: &[
                    "`rand_mode` changes how an object is randomized, so a constraint does not call it (this.rand_mode)",
                ],
            },
            // The standard allows the three forms Verilator refuses here.
            Typed {
                name: "super on a handle",
                program: concat!(
                    "class B; int b; endclass\n",
                    "class D extends B; rand int d; endclass\n",
                    "module top;\n",
                    "  D q = new;\n",
                    "  initial void'(q.randomize() with { super.b > 1; });\n",
                    "endmodule\n",
                ),
                verilator: "'super' used outside class",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "local::this",
                program: concat!(
                    "class D; rand int d; endclass\n",
                    "class C;\n",
                    "  int lim;\n",
                    "  D f = new;\n",
                    "  function void g();\n",
                    "    void'(f.randomize() with { d > local::this.lim; });\n",
                    "  endfunction\n",
                    "endclass\n",
                    "module top; C c = new; initial c.g(); endmodule\n",
                ),
                verilator: "syntax error",
                iverilog: syntax,
                ours: &[],
            },
            Typed {
                name: "local:: in a call on the object of its own class",
                program: concat!(
                    "class C;\n",
                    "  rand int x;\n",
                    "  function void f(int x);\n",
                    "    if (randomize() with { x > local::x; }) x = 1;\n",
                    "  endfunction\n",
                    "endclass\n",
                    "module top; C c = new; initial c.f(1); endmodule\n",
                ),
                verilator: "Illegal 'local::' outside 'randomize() with'",
                iverilog: syntax,
                ours: &[],
            },
        ],
    );
}

/// Icarus Verilog 13.0 refuses a member after the argument list of a call
/// at syntax, `make().x` included, so Verilator 5.054 is the one reference
/// for it (IEEE 1800 A.8.1). The result of a function has the type its
/// header declares (§13.4.1), and Verilator reads the member in that type:
/// a property of a class returned, a method called on the result and on the
/// result of a method, a field of a struct and of a struct written in place
/// as the return type, and a select of a result. It refuses a member the
/// type lacks, a member of a built-in type, a member of a member of a
/// built-in type, a member that is `local` (§8.18) and a member of the
/// result of a task, which returns no value (§13.3); the resolver refuses
/// the same programs, which `members_after_a_call_agree_with_verilator`
/// holds both to.
#[test]
fn members_after_a_call_agree_with_verilator() {
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_property_of_a_class_returned",
            concat!(
                "class C; int x; endclass\n",
                "function C make(); make = new; endfunction\n",
                "module top; initial $display(make().x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_method_called_on_the_result",
            concat!(
                "class C; int x; function int m(); return x; endfunction endclass\n",
                "function C make(); make = new; endfunction\n",
                "module top; initial $display(make().m()); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_parameterless_method_of_the_result",
            concat!(
                "class D; int x; endclass\n",
                "class C; function D child(); child = new; endfunction endclass\n",
                "function C make(); make = new; endfunction\n",
                "module top; initial $display(make().child.x, make().child().x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "string_methods_of_the_result",
            concat!(
                "function string word(); return \"Ab\"; endfunction\n",
                "module top; initial $display(word().toupper(), word().tolower(), word().len, word().toupper, word().tolower); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "function_returning_a_module_type_parameter",
            concat!(
                "typedef struct packed { int x; } Item;\n",
                "module box #(parameter type T = int) (); T v;\n",
                "  function automatic T get(); return v; endfunction\n",
                "  initial $display(get().x); endmodule\n",
                "module top; box#(Item) b(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "module_instance_return_type_missing_a_member",
            concat!(
                "typedef struct packed { int x; } Item; typedef struct packed { int y; } Other;\n",
                "module box #(parameter type T = Item) (); T v;\n",
                "  function automatic T get(); return v; endfunction\n",
                "  initial $display(get().x); endmodule\n",
                "module top; box good(); box#(Other) bad(); endmodule\n",
            ),
            &["Member 'x' not found in structure", "top.bad"],
            &["has no member `x` (get().x) in the instance `top.bad`"],
        ),
        (
            "module_type_parameter_followed_by_a_value_parameter",
            concat!(
                "typedef struct packed { int x; } Item;\n",
                "module box #(parameter type T = int, parameter int N = 1) (); T v;\n",
                "  function automatic T get(); return v; endfunction\n",
                "  initial $display(get().x); endmodule\n",
                "module top; box#(.T(Item)) b(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "mixed_module_parameters_return_type_missing_a_member",
            concat!(
                "typedef struct packed { int x; } Item; typedef struct packed { int y; } Other;\n",
                "module box #(parameter type T = Item, parameter int N = 1) (); T v;\n",
                "  function automatic T get(); return v; endfunction\n",
                "  initial $display(get().x); endmodule\n",
                "module top; box good(); box#(.T(Other)) bad(); endmodule\n",
            ),
            &["Member 'x' not found in structure", "top.bad"],
            &["has no member `x` (get().x) in the instance `top.bad`"],
        ),
        (
            "class_method_reading_a_module_function_result",
            concat!(
                "typedef struct packed { int x; } Item;\n",
                "module box #(parameter type T = int) (); T v;\n",
                "  function automatic T get(); return v; endfunction\n",
                "  class Reader; function int read(); return get().x; endfunction endclass\n",
                "  Reader reader; initial begin reader = new; $display(reader.read()); end\n",
                "endmodule\n",
                "module top; box#(Item) b(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "class_method_reading_a_module_function_result_missing_a_member",
            concat!(
                "typedef struct packed { int x; } Item; typedef struct packed { int y; } Other;\n",
                "module box #(parameter type T = Item) (); T v;\n",
                "  function automatic T get(); return v; endfunction\n",
                "  class Reader; function int read(); return get().x; endfunction endclass\n",
                "  Reader reader; initial begin reader = new; $display(reader.read()); end\n",
                "endmodule\n",
                "module top; box good(); box#(Other) bad(); endmodule\n",
            ),
            &["Member 'x' not found in structure", "top.bad"],
            &["has no member `x` (get().x) in the instance `top.bad`"],
        ),
        (
            "module_local_class_in_a_result_chain",
            concat!(
                "typedef struct packed { int x; } Item;\n",
                "class Wrapper #(type R = int); R r; function R get(); return r; endfunction endclass\n",
                "module box #(parameter type T = int) ();\n",
                "  class Reader; T v; function T get(); return v; endfunction endclass\n",
                "  Reader r; function automatic Reader make(); return r; endfunction\n",
                "  Wrapper#(Reader) w; function automatic Wrapper#(Reader) wrap(); return w; endfunction\n",
                "  initial begin r = new; $display(make().get().x, make().get.x, make().v.x); end\n",
                "  initial $display(wrap().get().v.x);\n",
                "endmodule\n",
                "module top; box#(Item) b(); initial $display(b.make().get().x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "module_local_class_in_a_result_chain_missing_a_member",
            concat!(
                "typedef struct packed { int x; } Item; typedef struct packed { int y; } Other;\n",
                "module box #(parameter type T = Item) ();\n",
                "  class Reader; T v; function T get(); return v; endfunction endclass\n",
                "  Reader r; function automatic Reader make(); return r; endfunction\n",
                "  initial begin r = new; $display(make().get().x); end\n",
                "endmodule\n",
                "module top; box good(); box#(Other) bad(); endmodule\n",
            ),
            &["Member 'x' not found in structure", "top.bad"],
            &["has no member `x` (make().get().x) in the instance `top.bad`"],
        ),
        (
            "a_field_of_a_struct_returned",
            concat!(
                "typedef struct packed {int a; int b;} S;\n",
                "function S make(); make = 0; endfunction\n",
                "module top; initial $display(make().a); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_struct_written_in_place_as_the_return_type",
            concat!(
                "function struct packed {int a; int b;} make(); make = 0; endfunction\n",
                "module top; initial $display(make().a); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_method_called_on_the_result_of_a_method",
            concat!(
                "class D; function int g(); return 1; endfunction endclass\n",
                "class C; D d; function D f(int a); return d; endfunction endclass\n",
                "module top; C u; initial $display(u.f(1).g()); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_select_of_a_result",
            concat!(
                "function [7:0] f(); f = 8'h12; endfunction\n",
                "module top; wire [3:0] w = f()[3:0]; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_the_type_returned_lacks",
            concat!(
                "class C; int x; endclass\n",
                "function C make(); make = new; endfunction\n",
                "module top; initial $display(make().y); endmodule\n",
            ),
            &["Member 'y' not found in class 'C'"],
            &["top.sv:3:37: error: `make()` returns `C`, which has no member `y` (make().y)"],
        ),
        (
            "a_member_of_a_built_in_type_returned",
            concat!(
                "function int make(); return 1; endfunction\n",
                "module top; initial $display(make().x); endmodule\n",
            ),
            &["Unsupported: Member call on object"],
            &["top.sv:2:37: error: `make()` returns `int`, which has no member `x` (make().x)"],
        ),
        (
            "a_member_of_a_member_of_a_built_in_type",
            concat!(
                "class C; int x; endclass\n",
                "function C make(); make = new; endfunction\n",
                "module top; initial $display(make().x.y); endmodule\n",
            ),
            &["Unsupported: Member call on object"],
            &["top.sv:3:39: error: `x` is a variable and has no member `y` (make().x.y)"],
        ),
        (
            "a_local_member_read_through_the_result",
            concat!(
                "class C; local int s; endclass\n",
                "function C make(); make = new; endfunction\n",
                "module top; initial $display(make().s); endmodule\n",
            ),
            &["'s' is hidden as 'local' within this context"],
            &["top.sv:3:37: error: `s` is `local` in the class `C`"],
        ),
        (
            "a_member_of_the_result_of_a_task",
            concat!(
                "task t(); $display(\"t\"); endtask\n",
                "module top; initial $display(t().x); endmodule\n",
            ),
            &["Cannot call a task/void-function as a function: 't'"],
            &["top.sv:2:34: error: `t()` is a call of a task, which returns no value, so it has no member `x` (t().x)"],
        ),
        (
            "type_parameter_of_the_method_receiver",
            concat!(
                "class Item; int x; endclass\n",
                "class G #(type T = int); function T get(); endfunction endclass\n",
                "module top; G#(Item) g; initial $display(g.get().x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_formal_is_not_a_member_of_the_result",
            concat!(
                "class C; function int value(int argument); return argument; endfunction endclass\n",
                "function C make(); endfunction\n",
                "module top; initial $display(make().value(3).argument); endmodule\n",
            ),
            &["BASICDTYPE 'int'"],
            &["`value()` returns `int`, which has no member `argument`"],
        ),
        (
            "a_local_property_of_a_different_specialization",
            concat!(
                "class C #(int N = 1); local int s; function C#(2) other(); endfunction\n",
                "  function int f(); return other().s; endfunction endclass\n",
                "module top; C#(1) c; endmodule\n",
            ),
            &["'s' is hidden as 'local'"],
            &["this access selects a different specialization"],
        ),
        (
            "unknown_covergroup_option_after_a_call",
            concat!(
                "covergroup cg; endgroup\n",
                "function cg make(); endfunction\n",
                "module top; initial $display(make().option.no_such_field); endmodule\n",
            ),
            &["Member 'no_such_field' not found in structure"],
            &["`option.no_such_field` names no coverage option"],
        ),
        (
            "call_with_a_value_parameter_expression",
            concat!(
                "class C; int x; endclass\n",
                "class G #(int P = 1); static function C make(); endfunction endclass\n",
                "module top; localparam N = 2; initial $display(G#(N)::make().missing); endmodule\n",
            ),
            &["Member 'missing' not found in class 'C'"],
            &["`make()` returns `C`, which has no member `missing`"],
        ),
        (
            "member_of_each_upward_callees_result",
            concat!(
                "module leaf1; function struct packed {int x;} f(); endfunction endmodule\n",
                "module leaf2; function struct packed {int y;} f(); endfunction endmodule\n",
                "module p1; leaf1 l(); child c(); endmodule\n",
                "module p2; leaf2 l(); child c(); endmodule\n",
                "module child; int z; initial z = l.f().x; endmodule\n",
                "module top; p1 a(); p2 b(); endmodule\n",
            ),
            &["Member 'x' not found in structure", "top.b.c"],
            &["in the instance `top.b.c`"],
        ),
        (
            "parameterless_array_and_coverage_methods_without_parentheses",
            concat!(
                "typedef int Q[$];\n",
                "typedef int A[3];\n",
                "covergroup cg; cp: coverpoint 1; endgroup\n",
                "function Q makeq(); return {1, 2}; endfunction\n",
                "function A makea(); endfunction\n",
                "function cg makec(); endfunction\n",
                "module top; initial $display(makeq().size, makeq().size(), makea().sum, makea().sum(),",
                " makec().get_inst_coverage, makec().get_inst_coverage()); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "parameterless_array_methods_on_aggregate_elements",
            concat!(
                "class D; int x; endclass\n",
                "typedef D DQ[$];\n",
                "typedef struct packed { int x; } S;\n",
                "typedef S SA[4];\n",
                "typedef SA Alias;\n",
                "class C; D d[$]; endclass\n",
                "function DQ makeq(); endfunction\n",
                "function Alias makea(); endfunction\n",
                "function C makec(); endfunction\n",
                "module top; initial $display(makeq().size, makeq().size(), makea().sum, makea().sum(),",
                " makec().d.size, makec().d.size()); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "packed_result_requires_an_index",
            concat!(
                "typedef struct packed { int x; } S; typedef S [1:0] Pair;\n",
                "function Pair make(); return '0; endfunction\n",
                "module top; initial $display(make().x); endmodule\n",
            ),
            &["Member selection of non-struct/union object"],
            &["has no member `x`"],
        ),
        (
            "indexed_packed_result_has_an_element_field",
            concat!(
                "typedef struct packed { int x; } S; typedef S [1:0] Pair;\n",
                "function Pair make(); return '0; endfunction\n",
                "class H; Pair pair; endclass function H makeh(); endfunction\n",
                "module top; initial $display(make()[0].x, makeh().pair[0].x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_packed_struct_bit_has_no_fields",
            concat!(
                "typedef struct packed { logic [7:0] x; } S;\n",
                "function S make(); return '0; endfunction\n",
                "module top; initial $display(make()[0].x); endmodule\n",
            ),
            &["BASICDTYPE 'logic'"],
            &["has no member `x`"],
        ),
        (
            "local_member_across_packed_widths",
            concat!(
                "typedef logic E; typedef E [3:0] Nibble; typedef E [7:0] ByteT;\n",
                "class G #(type T = E); local int hidden; function G#(ByteT) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#(Nibble) g; endmodule\n",
            ),
            &["'hidden' is hidden as 'local'"],
            &["different specialization"],
        ),
        (
            "local_member_across_equal_width_packed_shapes",
            concat!(
                "typedef logic E; typedef E [3:0] Nibble; typedef E [1:0][1:0] Grid;\n",
                "class G #(type T = E); local int hidden; function G#(Grid) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#(Nibble) g; endmodule\n",
            ),
            &["'hidden' is hidden as 'local'"],
            &["different specialization"],
        ),
        (
            "local_member_of_equal_packed_specializations",
            concat!(
                "typedef logic E; typedef E [3:0] Nibble;\n",
                "class G #(type T = E); local int hidden; function G#(Nibble) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#(Nibble) g; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "locator_iterator_member",
            concat!(
                "typedef struct { int x; } S; typedef S Q[$];\n",
                "function automatic Q makeq(Q q); return q; endfunction\n",
                "module top; Q q, filtered; initial begin\n",
                "  filtered = makeq(q).find with (item.x > 0);\n",
                "  filtered = makeq(q).find(n) with (n.x > 0);\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "locator_iterators_shadow_wildcard_candidates",
            concat!(
                "package p; parameter int item = 1, n = 1, limit = 1; endpackage\n",
                "typedef int Q[$]; function automatic Q make(Q q); return q; endfunction\n",
                "module top; import p::*; Q q; initial begin\n",
                "  q = make(q).find with (item > limit);\n",
                "  q = make(q).find(n) with (n > limit);\n",
                "end int item, n; endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "nested_array_predicates",
            concat!(
                "typedef struct packed { int x; } A; typedef A As[$];\n",
                "typedef struct packed { int y; } B; typedef B Bs[$];\n",
                "function automatic As make(As a); return a; endfunction\n",
                "module top; As a, q; Bs b; initial begin\n",
                "  q = make(a).find with ((item.x + b.sum with (item.y)) > 0);\n",
                "  q = make(a).find(u) with ((u.x + b.sum(v) with (v.y)) > 0);\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "wrong_field_of_inner_iterator",
            concat!(
                "typedef struct packed { int x; } A; typedef A As[$];\n",
                "typedef struct packed { int y; } B; typedef B Bs[$];\n",
                "function automatic As make(As a); return a; endfunction\n",
                "module top; As a, q; Bs b; initial q = make(a).find with ((item.x + b.sum with (item.x)) > 0); endmodule\n",
            ),
            &["Member 'x' not found in structure"],
            &["has no member `x`"],
        ),
        (
            "inline_associative_key_field",
            concat!(
                "typedef int M[struct packed { int x; }]; function automatic M make(M m); return m; endfunction\n",
                "class H; int a[union packed { int y; }]; endclass function automatic H holder(H h); return h; endfunction\n",
                "module top; M m; H h; int q[$]; initial begin\n",
                "  q = make(m).find with (item.index.x > 0);\n",
                "  q = holder(h).a.find(k) with (k.index.y > 0);\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "missing_inline_associative_key_field",
            concat!(
                "typedef int M[struct packed { int x; }]; function automatic M make(M m); return m; endfunction\n",
                "module top; M m; int q[$]; initial q = make(m).find with (item.index.missing > 0); endmodule\n",
            ),
            &["Member 'missing' not found in structure"],
            &["has no member `missing`"],
        ),
        (
            "randomization_methods_of_returned_objects",
            concat!(
                "class C; rand int x; constraint con { x > 0; } endclass\n",
                "function automatic C make(C c); return c; endfunction\n",
                "module top; C c; int r; initial begin\n",
                "  if (make(c).randomize) r = 1; r = make(c).randomize();\n",
                "  make(c).constraint_mode(0); make(c).con.constraint_mode(0);\n",
                "  make(c).x.rand_mode(0); r = make(c).x.rand_mode();\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "locator_index_field",
            concat!(
                "typedef struct packed { int x; } Key; typedef int Map[Key];\n",
                "function automatic Map make(Map m); return m; endfunction\n",
                "module top; Map m; int q[$]; initial begin\n",
                "  q = make(m).find with (item.index.x > 0);\n",
                "  q = make(m).find(n) with (n.index.x > 0);\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "unknown_locator_index_field",
            concat!(
                "typedef struct packed { int x; } Key; typedef int Map[Key];\n",
                "function automatic Map make(Map m); return m; endfunction\n",
                "module top; Map m; int q[$]; initial q = make(m).find with (item.index.missing > 0); endmodule\n",
            ),
            &["Member 'missing' not found in structure"],
            &["has no member `missing`"],
        ),
        (
            "random_state_of_a_returned_object",
            concat!(
                "class C; endclass function automatic C make(C c); return c; endfunction\n",
                "module top; C c; string s; initial begin\n",
                "  s = make(c).get_randstate(); make(c).set_randstate(s); make(c).srandom(1);\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "locator_index_and_package_qualifier",
            concat!(
                "package n; parameter int limit = 0; endpackage\n",
                "typedef struct { int x; } S; typedef S Q[$];\n",
                "function automatic Q make(Q q); return q; endfunction\n",
                "module top; Q q; initial begin\n",
                "  q = make(q).find with (item.index > 0);\n",
                "  q = make(q).find(n) with (n.index > 0 && n.x > n::limit);\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "local_member_across_named_associative_key_types",
            concat!(
                "typedef int I; typedef string J; typedef int A[I]; typedef int B[J];\n",
                "class G #(type T = int); local int hidden; function G#(A) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#(B) g; endmodule\n",
            ),
            &["'hidden' is hidden as 'local'"],
            &["different specialization"],
        ),
        (
            "unknown_locator_iterator_member",
            concat!(
                "typedef struct { int x; } S; typedef S Q[$];\n",
                "function automatic Q makeq(Q q); return q; endfunction\n",
                "module top; Q q, filtered; initial filtered = makeq(q).find with (item.missing > 0); endmodule\n",
            ),
            &["Member 'missing' not found in structure"],
            &["has no member `missing`"],
        ),
        (
            "unknown_explicit_locator_iterator_member",
            concat!(
                "typedef struct { int x; } S; typedef S Q[$];\n",
                "function automatic Q makeq(Q q); return q; endfunction\n",
                "module top; Q q, filtered; initial filtered = makeq(q).find(n) with (n.missing > 0); endmodule\n",
            ),
            &["Member 'missing' not found in structure"],
            &["has no member `missing`"],
        ),
        (
            "local_member_across_array_specializations",
            concat!(
                "class Item; endclass typedef Item Q[$]; typedef Item A[2];\n",
                "class G #(type T = Item); local int hidden; function G#(A) other(); endfunction\n",
                "  function int f(); return other().hidden; endfunction endclass\n",
                "module top; G#(Q) g; endmodule\n",
            ),
            &["'hidden' is hidden as 'local'"],
            &["different specialization"],
        ),
        (
            "partially_indexed_result_has_no_element_field",
            concat!(
                "class Item; int x; endclass\n",
                "typedef Item Grid[2][2]; function automatic Grid makeg(Grid g); return g; endfunction\n",
                "module top; Grid g; initial $display(makeg(g)[0].x); endmodule\n",
            ),
            &["Unknown built-in array method 'x'"],
            &["has no member `x`"],
        ),
        (
            "fully_indexed_result_has_its_element_field",
            concat!(
                "class Item; int x; endclass\n",
                "typedef Item Grid[2][2]; function automatic Grid makeg(Grid g); return g; endfunction\n",
                "module top; Grid g; initial $display(makeg(g)[0][0].x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "queue_methods_shadow_element_members",
            concat!(
                "class Item; local int size; endclass\n",
                "typedef Item Q[$]; function Q makeq(); endfunction\n",
                "class Holder; Q q; endclass function Holder makeh(); endfunction\n",
                "module top; initial $display(makeq().size, makeq().size(), makeh().q.size, makeh().q.size()); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "indexed_queue_result_reads_element_visibility",
            concat!(
                "class Item; local int size; endclass\n",
                "typedef Item Q[$]; function Q makeq(); endfunction\n",
                "module top; initial $display(makeq()[0].size); endmodule\n",
            ),
            &["'size' is hidden as 'local'"],
            &["`size` is `local` in the class `Item`"],
        ),
        (
            "generic_return_type_is_an_array_alias",
            concat!(
                "class Item; int x; endclass\n",
                "typedef Item Q[$]; typedef Q Alias;\n",
                "class G #(type T = int); function T get(); endfunction endclass\n",
                "module top; G#(Alias) g; initial $display(g.get().size, g.get().size(), g.get()[0].x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "associative_num_filter_and_covergroup_sample_without_parentheses",
            concat!(
                "class Item; int x; endclass\n",
                "typedef Item A[int]; function A makea(); endfunction\n",
                "typedef int Q[$]; function Q makeq(); endfunction\n",
                "covergroup cg; cp: coverpoint 1; endgroup\n",
                "function cg makec(); endfunction\n",
                "module top; Q filtered; initial begin\n",
                "  $display(makea().num, makea().num());\n",
                "  filtered = makeq().find with (item > 0);\n",
                "  filtered = makeq().find(n) with (n > 0);\n",
                "  makec().sample; makec().sample();\n",
                "end endmodule\n",
            ),
            &[],
            &[],
        ),
    ];
    check_with_verilator("member-after-call", programs);
}

/// A range select of a packed value selects bits of it, which have no
/// member (IEEE 1800 §11.5.1). Icarus Verilog 13.0 aborts with an assertion
/// on `v[7:4].a`, so Verilator 5.054 is the one reference: it refuses a
/// range select written before a dot at parsing, `Range ':', '+:' etc are
/// not allowed in the instance part of a dotted reference`, and reads a
/// range select of a member as a select of `logic`, on which a member is
/// unsupported. It reads a range select that no member follows and a member
/// of a whole value. The resolver reports the member after a range select
/// of a variable, of an indexed range, of an element, of a member, of the
/// result of a call, through an instance and of an enum, and reads the
/// rest, which `members_after_a_range_select_agree_with_verilator` holds
/// both to.
#[test]
fn members_after_a_range_select_agree_with_verilator() {
    const RANGE: &str = "are not allowed in the instance part of a dotted reference";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_member_after_a_range_select",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module top; s_t v; initial $display(v[7:4].a); endmodule\n",
            ),
            &[RANGE],
            &["top.sv:2:44: error: `v[7:4]` is a range select of `s_t` and has no member `a`: a range select selects bits, not members (v[7:4].a)"],
        ),
        (
            "a_member_after_a_range_select_of_the_whole_value",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module top; s_t v; initial $display(v[7:0].b); endmodule\n",
            ),
            &[RANGE],
            &["`v[7:0]` is a range select of `s_t` and has no member `b`"],
        ),
        (
            "a_member_after_an_indexed_range_select",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module top; int i; s_t v; initial $display(v[i+:4].a); endmodule\n",
            ),
            &[RANGE],
            &["`v[i+:4]` is a range select of `s_t` and has no member `a`"],
        ),
        (
            "a_member_after_a_range_select_of_an_element",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module top; s_t arr[2]; initial $display(arr[0][7:4].a); endmodule\n",
            ),
            &[RANGE],
            &["`arr[0][7:4]` is a range select of `s_t` and has no member `a`"],
        ),
        (
            "a_member_after_a_range_select_of_a_member",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "typedef struct packed {s_t s; logic [3:0] c;} t_t;\n",
                "module top; t_t v; initial $display(v.s[7:0].a); endmodule\n",
            ),
            &["Member call on object 'SEL'"],
            &["top.sv:3:46: error: `s[7:0]` is a range select of `s_t` and has no member `a`"],
        ),
        (
            "a_member_after_a_range_select_of_the_result_of_a_call",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "function s_t f(); return s_t'(0); endfunction\n",
                "module top; initial $display(f()[7:4].a); endmodule\n",
            ),
            &[RANGE],
            &["top.sv:3:39: error: `f()[7:4]` is a range select of `s_t` and has no member `a`"],
        ),
        (
            "a_member_after_a_range_select_through_an_instance",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module child; s_t v; endmodule\n",
                "module top; child u(); initial $display(u.v[7:4].a); endmodule\n",
            ),
            &[RANGE],
            &["top.sv:3:50: error: `v[7:4]` is a range select of `s_t` and has no member `a`"],
        ),
        (
            "an_enum_method_after_a_range_select",
            concat!(
                "typedef enum logic [3:0] {E0, E1} e_t;\n",
                "module top; e_t e; initial $display(e[3:0].name()); endmodule\n",
            ),
            &[RANGE],
            &["top.sv:2:44: error: `e[3:0]` is a range select of the enum type `e_t` and has no member `name`"],
        ),
        (
            "a_member_after_a_bit_select_of_an_iterator_key",
            concat!(
                "typedef struct packed { int x; } Key;\n",
                "module top; int m[Key]; int q[$]; initial q = m.find with (item.index[0].x > 0); endmodule\n",
            ),
            &["Member call on object 'SEL'"],
            &["the iterator index has no member `x` (item.index[0].x)"],
        ),
        (
            "a_member_after_a_range_select_of_an_iterator_key",
            concat!(
                "typedef struct packed { int x; } Key;\n",
                "module top; int m[Key]; int q[$]; initial q = m.find with (item.index[7:4].x > 0); endmodule\n",
            ),
            &["Member call on object 'SEL'"],
            &["the iterator index has no member `x` (item.index[7:4].x)"],
        ),
        (
            "a_field_of_an_element_of_a_packed_iterator_key",
            concat!(
                "typedef struct packed { int x; } Key; typedef Key [1:0] Keys;\n",
                "module top; int m[Keys]; int q[$]; initial q = m.find with (item.index[0].x > 0); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_range_select_that_no_member_follows",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module top; s_t v; wire [3:0] w = v[7:4]; initial $display(v[3:0], w); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "the_member_of_a_whole_element",
            concat!(
                "typedef struct packed {logic [3:0] a; logic [3:0] b;} s_t;\n",
                "module top; s_t v; initial $display(v.a); endmodule\n",
            ),
            &[],
            &[],
        ),
    ];
    check_with_verilator("member-after-range-select", programs);
}

/// The constant cast gives the operand its own type (IEEE 1800 §6.24.2), so
/// a member after it is read as one after the operand in parentheses is
/// (A.8.1). Icarus Verilog 13.0 refuses `const'` at syntax, so Verilator
/// 5.054 is the one reference: it reads the member in the type of a
/// variable, of a parameter, of an element of an array, of a value read
/// through an instance, of the result of a call, of the type another cast
/// names, of a class handle and of an unpacked struct, the cast in
/// parentheses too, and refuses a member the type lacks and a member of a
/// value of a built-in type. It refuses a range select written after the
/// cast, `const'(v)[3:0].a`, at parsing, so no rule test reads it (the rule
/// test selects the range inside the cast, `const'(v[7:4]).a`); an enum name
/// read through the cast of a value of the enum type, `const'(e).E0`, makes
/// it fault, so that diagnostic has a rule test only.
#[test]
fn members_after_a_constant_cast_agree_with_verilator() {
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_member_of_a_variable",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display(const'(v).a); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_of_a_parameter",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; localparam s_t P = s_t'(3); initial $display(const'(P).b); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_of_an_element",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t arr[2]; initial $display(const'(arr[1]).b); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_the_type_lacks",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display(const'(v).c); endmodule\n",
            ),
            &["Member 'c' not found in structure"],
            &["`v` is a variable and has no member `c` (const'(v).c)"],
        ),
        (
            "a_member_of_a_built_in_type",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; int y; initial $display(const'(y).a); endmodule\n",
            ),
            &["Unsupported: Member call on object"],
            &["`y` is a variable and has no member `a` (const'(y).a)"],
        ),
        (
            "the_result_of_a_call",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "function s_t f(); return s_t'(0); endfunction\n",
                "module top; initial $display(const'(f()).a); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_value_read_through_an_instance",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module leaf; s_t v; endmodule\n",
                "module top; leaf u1(); initial $display(const'(u1.v).b); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "the_type_another_cast_names",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display(const'(s_t'(v)).a); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "the_cast_in_parentheses",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display((const'(v)).b, const'((v)).a); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_class_handle",
            concat!(
                "class C; int x; endclass\n",
                "module top; C c; initial $display(const'(c).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "an_unpacked_struct",
            concat!(
                "typedef struct {int a; int b;} u_t;\n",
                "module top; u_t u; initial $display(const'(u).a); endmodule\n",
            ),
            &[],
            &[],
        ),
    ];
    check_with_verilator("member-after-constant-cast", programs);
}

/// Parentheses and constant casts around a chain change only its spelling
/// (IEEE 1800 §6.24.2, A.8.1), so `(const'(make().p)).x` starts from
/// `make().p`, as `const'(make().p).x` and `(make().p).x` do. Icarus
/// Verilog 13.0 refuses `const'` at syntax, so Verilator 5.054 is the one
/// reference: it reads the member after a chain in parentheses within the
/// cast, the chain itself in parentheses, two casts and a select of a
/// result, and refuses a member the type lacks and a member of a member
/// that is an `int`.
#[test]
fn members_after_a_constant_cast_of_a_chain_in_parentheses_agree_with_verilator() {
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_chain_in_parentheses_within_the_cast",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'(make().p)).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "the_chain_in_parentheses_within_the_cast",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display(const'((make().p)).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "parentheses_within_and_around_the_cast",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'((make().p))).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "two_casts_in_parentheses",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'(const'(make().p))).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_select_of_a_result_in_parentheses",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'(rows()[0])).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_of_a_class_handle_in_parentheses",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; C c; initial $display((const'(c.p)).x, ((const'(c.p))).x); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_a_chain_in_parentheses_lacks",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'(make().p)).bad); endmodule\n",
            ),
            &["Member 'bad' not found in structure"],
            &["`p` is a variable and has no member `bad` ((const'(make().p)).bad)"],
        ),
        (
            "a_member_a_selected_result_in_parentheses_lacks",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'(rows()[0])).bad); endmodule\n",
            ),
            &["Member 'bad' not found in structure"],
            &["`rows()` returns `rows_t`, which has no member `bad` ((const'(rows()[0])).bad)"],
        ),
        (
            "a_member_of_a_member_in_parentheses",
            concat!(
                "typedef struct packed {int x;} S; typedef S rows_t[2];\n",
                "class C; S p; endclass\n",
                "function C make(); make = new; endfunction function rows_t rows(); endfunction\n",
                "module top; initial $display((const'(make().p)).x.q); endmodule\n",
            ),
            &["Unsupported: Member call on object"],
            &["`x` is a variable and has no member `q` ((const'(make().p)).x.q)"],
        ),
    ];
    check_with_verilator("member-after-constant-cast-in-parentheses", programs);
}

#[test]
fn members_of_a_dotted_path_a_generic_class_holds_agree_with_verilator() {
    // A member read through a member of a value whose type a type parameter
    // of a generic class gives, and one read through a handle declared with
    // a specialization written with that parameter, is read in each
    // specialization the design uses (§8.25): a member the type of one
    // lacks is reported for it alone, and one every used type declares is
    // read. So are a method called there, its named arguments (§13.5.2.1),
    // a member after the call (§13.4.1), a `new` assigned through the path
    // (§8.7, §8.18) and the iterator of a locator (§7.12.1). Icarus
    // Verilog 13.0 reads no class. Before, the names after the held member
    // were read once, in the type the default gives.
    let classes = "class I1; int x; int z; endclass\nclass I2; int x; int y; endclass\nclass D; I1 inner; endclass\nclass C; I2 inner; endclass\n";
    let program = |read: &str, uses: &str| {
        format!(
            "{classes}class G #(type T = D);\n  T item;\n  function void f(); $display({read}); endfunction\nendclass\nmodule top; {uses} endmodule\n"
        )
    };
    let used = program("item.inner.y", "G #(C) g; initial g.f();");
    let lacking = program("item.inner.z", "G #(C) g; initial g.f();");
    let both = program(
        "item.inner.z",
        "G g; G #(C) c; initial g.f(); initial c.f();",
    );
    let default = program("item.inner.y", "G g; initial g.f();");
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_member_through_a_member_the_used_type_declares",
            &used,
            &[],
            &[],
        ),
        (
            "a_member_through_a_member_the_used_type_lacks",
            &lacking,
            &["Member 'z' not found in class 'I2'"],
            &["`inner` is a variable and has no member `z` (item.inner.z)"],
        ),
        (
            "two_specializations_the_one_lacking_it_alone_is_reported",
            &both,
            &["Member 'z' not found in class 'I2'"],
            &["`inner` is a variable and has no member `z` (item.inner.z)"],
        ),
        (
            "a_member_through_a_member_the_default_lacks",
            &default,
            &["Member 'y' not found in class 'I1'"],
            &["`inner` is a variable and has no member `y` (item.inner.y)"],
        ),
        (
            "a_member_through_a_handle_the_used_type_declares",
            concat!(
                "class C; int x; endclass\n",
                "class Box #(type U = int); U item; endclass\n",
                "class G #(type T = int);\n",
                "  Box #(T) b;\n",
                "  function void f(); $display(b.item.x); endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.f(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_member_through_a_handle_the_default_lacks",
            concat!(
                "class C; int x; endclass\n",
                "class Box #(type U = int); U item; endclass\n",
                "class G #(type T = int);\n",
                "  Box #(T) b;\n",
                "  function void f(); $display(b.item.x); endfunction\n",
                "endclass\n",
                "module top; G g; initial g.f(); endmodule\n",
            ),
            &["Unsupported: Member call on object"],
            &["`item` is a variable and has no member `x` where `U` is `int` (b.item.x)"],
        ),
        (
            "a_member_through_a_member_of_a_handle",
            concat!(
                "class X; int q; endclass\n",
                "class I2; int y; endclass\n",
                "class C; X inner; endclass\n",
                "class D; I2 inner; endclass\n",
                "class Box #(type U = int); U item; endclass\n",
                "class G #(type T = int);\n",
                "  Box #(T) b;\n",
                "  function void f(); $display(b.item.inner.q, b.item.inner.nosuch); endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.f(); endmodule\n",
            ),
            &["Member 'nosuch' not found in class 'X'"],
            &["`inner` is a variable and has no member `nosuch` (b.item.inner.nosuch)"],
        ),
        (
            "a_class_derived_from_the_generic_one",
            concat!(
                "class I1; int x; int z; endclass\n",
                "class I2; int x; int y; endclass\n",
                "class D; I1 inner; endclass\n",
                "class C; I2 inner; endclass\n",
                "class G #(type T = D); T item; endclass\n",
                "class H extends G #(C);\n",
                "  function void f(); $display(item.inner.y, item.inner.z); endfunction\n",
                "endclass\n",
                "module top; H h; initial h.f(); endmodule\n",
            ),
            &["Member 'z' not found in class 'I2'"],
            &["`inner` is a variable and has no member `z` (item.inner.z)"],
        ),
        (
            "a_handle_written_with_an_inherited_parameter",
            concat!(
                "class C; int x; endclass\n",
                "class Box #(type U = int); U item; endclass\n",
                "class G #(type T = int);\n",
                "  Box #(T) b;\n",
                "endclass\n",
                "class H extends G #(C);\n",
                "  function void f(); $display(b.item.x, b.item.nosuch); endfunction\n",
                "endclass\n",
                "module top; H h; initial h.f(); endmodule\n",
            ),
            &["Member 'nosuch' not found in class 'C'"],
            &["`item` is a variable and has no member `nosuch` where `U` is `C` (b.item.nosuch)"],
        ),
        (
            "an_element_of_an_array_the_type_declares",
            concat!(
                "class X; int a; endclass\n",
                "typedef X arr_t[2];\n",
                "class D; int inner; endclass\n",
                "class C; arr_t inner; endclass\n",
                "class G #(type T = D);\n",
                "  typedef T TT;\n",
                "  TT item;\n",
                "  function void f(); $display(item.inner[0].a, item.inner[0].nosuch); endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.f(); endmodule\n",
            ),
            &["Member 'nosuch' not found in class 'X'"],
            &["`inner` is a variable and has no member `nosuch` (item.inner[0].nosuch)"],
        ),
        (
            "a_method_called_through_the_member",
            concat!(
                "class I1; int x; endclass\n",
                "class I2; function void f(int a); endfunction endclass\n",
                "class D; I1 inner; endclass\n",
                "class C; I2 inner; endclass\n",
                "class G #(type T = D);\n",
                "  T item;\n",
                "  function void g(); item.inner.f(1); endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.g(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "a_named_argument_of_a_method_called_through_the_member",
            concat!(
                "class I1; int x; endclass\n",
                "class I2; function void f(int a); endfunction endclass\n",
                "class D; I1 inner; endclass\n",
                "class C; I2 inner; endclass\n",
                "class G #(type T = D);\n",
                "  T item;\n",
                "  function void g(); item.inner.f(.a(1), .b(2)); endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.g(); endmodule\n",
            ),
            &["No such argument 'b' in call to task 'f'"],
            &["argument `b` is not declared by `f`"],
        ),
        (
            "a_member_after_a_call_through_the_member",
            concat!(
                "class K; function void g(); endfunction endclass\n",
                "class I1; int x; endclass\n",
                "class I2; function K f(int a); endfunction endclass\n",
                "class D; I1 inner; endclass\n",
                "class C; I2 inner; endclass\n",
                "class G #(type T = D);\n",
                "  T item;\n",
                "  function void h(); item.inner.f(1).g(); item.inner.f(1).nosuch(); endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.h(); endmodule\n",
            ),
            &["Class method 'nosuch' not found in class 'K'"],
            &["`f()` returns `K`, which has no member `nosuch` (item.inner.f(1).nosuch())"],
        ),
        (
            "a_new_assigned_through_the_path",
            concat!(
                "class Hidden; local function new(); endfunction endclass\n",
                "class I1; int x; endclass\n",
                "class I2; Hidden handle; endclass\n",
                "class D; I1 inner; endclass\n",
                "class C; I2 inner; endclass\n",
                "class G #(type T = D);\n",
                "  T item;\n",
                "  function void g(); item.inner.handle = new; endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.g(); endmodule\n",
            ),
            &["'new' is hidden as 'local' within this context"],
            &["`new` is `local` in the class `Hidden`"],
        ),
        (
            "a_new_assigned_through_the_path_to_a_public_constructor",
            concat!(
                "class Public; function new(); endfunction endclass\n",
                "class I1; int x; endclass\n",
                "class I2; Public handle; endclass\n",
                "class D; I1 inner; endclass\n",
                "class C; I2 inner; endclass\n",
                "class G #(type T = D);\n",
                "  T item;\n",
                "  function void g(); item.inner.handle = new; endfunction\n",
                "endclass\n",
                "module top; G #(C) g; initial g.g(); endmodule\n",
            ),
            &[],
            &[],
        ),
        (
            "the_iterator_of_a_locator_called_through_the_member",
            concat!(
                "class E; int b; endclass\n",
                "class D; E inner[]; endclass\n",
                "class G #(type T = int);\n",
                "  T item;\n",
                "  function void g(); item.inner = item.inner.find(x) with (x.a > 0); endfunction\n",
                "endclass\n",
                "module top; G #(D) g; initial g.g(); endmodule\n",
            ),
            &["Member 'a' not found in class 'E'"],
            &["`inner` is a variable and has no member `a` (x.a)"],
        ),
    ];
    check_with_verilator("members-of-a-held-dotted-path", programs);
}

/// A signing cast gives the value of its operand the signedness written and
/// keeps its size; IEEE 1800 §6.24.1 says no more of the result than that, so
/// it is read as a cast to a vector of the bits of the operand, and a member
/// after it is reported. Neither reference reads the form: Verilator 5.054
/// refuses a signing cast written before a dot at parsing, and Icarus
/// Verilog 13.0 at syntax, so each is held to its refusal and the resolver to
/// its report. The shape Verilator 5.054 gives the cast is what it prints for
/// `$dimensions(signed'(V))`, `$size(signed'(V))` and `$left(signed'(V))`
/// with `V` an array of two 4-bit packed structs: 1, 8 and 7, a vector,
/// where it prints 2, 2 and 3 for the array. Icarus Verilog 13.0 misreads the
/// array itself, `$size` 8 and `$dimensions` 0, so it does not say.
#[test]
fn members_after_a_signing_cast_are_refused_as_the_references_refuse_the_form() {
    let (signed_form, unsigned_form) = (
        "Not expecting SIGNED under a DOT in dotted expression",
        "Not expecting UNSIGNED under a DOT in dotted expression",
    );
    let programs = [
        Typed {
            name: "a_member_the_operand_type_declares",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display(signed'(v).a); endmodule\n",
            ),
            verilator: signed_form,
            iverilog: "syntax error",
            ours: &[
                "`signed'(v)` casts to a vector of `$bits(v)` bits, which has no member `a` (signed'(v).a)",
            ],
        },
        Typed {
            name: "the_other_signing_in_parentheses",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display((unsigned'(v)).b); endmodule\n",
            ),
            verilator: unsigned_form,
            iverilog: "syntax error",
            ours: &[
                "`unsigned'(v)` casts to a vector of `$bits(v)` bits, which has no member `b` ((unsigned'(v)).b)",
            ],
        },
        Typed {
            name: "a_signing_cast_no_member_follows",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; int r; initial r = unsigned'(v); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
    ];
    check_typed("member-after-signing-cast", &programs);
}

/// `$signed` and `$unsigned` return a one-dimensional packed array (IEEE
/// 1800 §11.7), so a member after either is reported. Neither reference reads
/// a member after the call, so each is held to its refusal.
#[test]
fn members_after_a_signing_function_are_refused_as_the_references_refuse_the_form() {
    let programs = [
        Typed {
            name: "a_member_the_argument_type_declares",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display($signed(v).a); endmodule\n",
            ),
            verilator: "Not expecting SIGNED under a DOT in dotted expression",
            iverilog: "syntax error",
            ours: &[
                "`$signed(v)` casts to a vector of `$bits(v)` bits, which has no member `a` ($signed(v).a)",
            ],
        },
        Typed {
            name: "the_other_function_in_parentheses",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; initial $display(($unsigned(v)).b); endmodule\n",
            ),
            verilator: "Not expecting UNSIGNED under a DOT in dotted expression",
            iverilog: "syntax error",
            ours: &[
                "`$unsigned(v)` casts to a vector of `$bits(v)` bits, which has no member `b` (($unsigned(v)).b)",
            ],
        },
        Typed {
            name: "a_signing_function_no_member_follows",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module top; s_t v; int r; initial r = $unsigned(v); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
    ];
    check_typed("member-after-signing-function", &programs);
}

/// Runs each program through name resolution and Verilator, the latter by
/// `lint`, and collects what is not as expected of them: name resolution
/// reports one diagnostic per fragment expected of it, and Verilator
/// elaborates a program nothing is expected of or refuses one with every
/// fragment expected in its diagnostics. The program and the fragments may
/// be borrowed or owned. Without Verilator on `PATH` nothing is compared.
fn check_with_verilator_by<'a, I, P, V, E, O, F>(
    tag: &str,
    programs: I,
    lint: fn(&Path) -> Result<(), String>,
) where
    I: IntoIterator<Item = (&'a str, P, V, O)>,
    P: AsRef<str>,
    V: AsRef<[E]>,
    E: AsRef<str>,
    O: AsRef<[F]>,
    F: AsRef<str>,
{
    let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    else {
        return;
    };
    let work = Scratch::new("iapyx-names", tag);
    let mut failures = Vec::new();
    for (index, (name, program, errors, ours_expected)) in programs.into_iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, program.as_ref()).expect("the source");
        let ours = ours(program.as_ref());
        eprintln!("case {index} ({name}): {ours:?}");
        if !ours_as_expected(&ours, ours_expected.as_ref()) {
            failures.push(format!("case {index} ({name}): iapyx {ours:?}"));
        }
        let verdict = lint(&source);
        if !verdict_as_expected(&verdict, errors.as_ref()) {
            failures.push(format!(
                "case {index} ({name}): Verilator {version} {verdict:?}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn check_with_verilator(tag: &str, programs: &[(&str, &str, &[&str], &[&str])]) {
    check_with_verilator_by(tag, programs.iter().copied(), verilator);
}

/// A program a hierarchical name reads through an instance of, beside the
/// fragment of the diagnostic of each reference, or nothing when it
/// elaborates the program, and the fragments of the resolver's diagnostics.
struct Typed<'a> {
    name: &'a str,
    program: &'a str,
    verilator: &'a str,
    iverilog: &'a str,
    ours: &'a [&'a str],
}

/// A packed struct, and a module whose value `v` has the type its type
/// parameter is given.
const TYPED_LEAF: &str = concat!(
    "typedef struct packed {int a; int b;} s_t;\n",
    "module leaf #(type T = int); T v; endmodule\n",
);

/// What the references and the resolver say of each program.
fn check_typed(scratch: &str, programs: &[Typed<'_>]) {
    let references = references();
    let work = Scratch::new("iapyx-names", scratch);
    let mut failures = Vec::new();
    for (index, probe) in programs.iter().enumerate() {
        let source = work.path().join(format!("case{index}.sv"));
        fs::write(&source, probe.program).expect("the source");
        let ours = ours(probe.program);
        eprintln!("case {index} ({}): {ours:?}", probe.name);
        if let Err(error) = &ours {
            failures.push(format!("case {index} ({}): iapyx: {error}", probe.name));
        }
        for (simulator, _path, version) in &references {
            let reference = match *simulator {
                "iverilog" => iverilog(&source, work.path(), index),
                _ => verilator(&source),
            };
            let expected = match *simulator {
                "iverilog" => probe.iverilog,
                _ => probe.verilator,
            };
            let as_expected = match (&reference, expected.is_empty()) {
                (Ok(()), true) => true,
                (Err(error), false) => error.contains(expected),
                _ => false,
            };
            if !as_expected {
                failures.push(format!(
                    "case {index} ({}): {simulator} {version} {reference:?}",
                    probe.name
                ));
            }
        }
        let Ok(diagnostics) = &ours else {
            continue;
        };
        let as_expected = diagnostics.len() == probe.ours.len()
            && probe
                .ours
                .iter()
                .all(|fragment| diagnostics.iter().any(|line| line.contains(fragment)));
        if !as_expected {
            failures.push(format!(
                "case {index} ({}): iapyx {diagnostics:?}",
                probe.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A value of an instance of an element with a type parameter is declared
/// against the parameters of the element, and each instance reads the
/// declaration with the arguments its own instantiation gives (IEEE 1800
/// §6.20.3, §23.3.2.1): a hierarchical name that enters the instance (§23.6)
/// reads a member of the value in the type the instance gives the parameter.
/// Before, the resolver read the member in the default of the parameter,
/// whatever the instantiation gave, so it refused the programs both
/// references accept. Where the instantiation gives `int`, or nothing, both
/// references refuse the member and so does the resolver; Verilator 5.054
/// says the read is unsupported there, and does not read a member of a value
/// of an interface port at all.
#[test]
fn members_through_instances_with_type_arguments_match_the_references() {
    let missing = "`v` is a variable and has no member `a`";
    let read = |body: &str| format!("{TYPED_LEAF}module top; {body} endmodule\n");
    let forwarded = |instances: &str, read: &str| {
        format!(
            "{TYPED_LEAF}module middle #(type U = int); leaf #(U) u(); endmodule\nmodule top; {instances} int y = {read}; endmodule\n"
        )
    };
    let (u, w, m, n, c) = (
        format!("{missing} (u.v.a)"),
        format!("{missing} (w.v.a)"),
        format!("{missing} (m.u.v.a)"),
        format!("{missing} (n.u.v.a)"),
        "`v` is a variable and has no member `c` (u.g[0].v.c)".to_owned(),
    );
    let (unsupported, icarus, verilator) = (
        "Unsupported: Member call on object",
        "does not have a field named: a",
        "Member 'c' not found in structure",
    );
    let programs = [
        Typed {
            name: "by_position",
            program: &read("leaf #(s_t) u(); int y = u.v.a + u.v.b;"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "by_name",
            program: &read("leaf #(.T(s_t)) u(); int y = u.v.a;"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "through_a_typedef",
            program: &format!(
                "{TYPED_LEAF}typedef s_t alias_t;\nmodule top; leaf #(alias_t) u(); int y = u.v.a; endmodule\n"
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "through_an_import",
            program: concat!(
                "package pk; typedef struct packed {int a; int b;} s_t; endpackage\n",
                "import pk::*;\n",
                "module leaf #(type T = int); T v; endmodule\n",
                "module top; leaf #(s_t) u(); int y = u.v.a; endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "beside_a_value_parameter",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module leaf #(W = 3, type T = int); T v; wire [W-1:0] w; endmodule\n",
                "module top; leaf #(.T(s_t), .W(2)) u(); int y = u.v.a; int z = u.w[1]; endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "the_default",
            program: &read("leaf u(); int y = u.v.a;"),
            verilator: unsupported,
            iverilog: icarus,
            ours: &[&u],
        },
        Typed {
            name: "each_instance_with_its_own_arguments",
            program: &read("leaf #(s_t) u(); leaf #(int) w(); int x = u.v.a; int y = w.v.a;"),
            verilator: unsupported,
            iverilog: icarus,
            ours: &[&w],
        },
        Typed {
            name: "a_member_the_type_lacks",
            program: &read("leaf #(s_t) u(); int y = u.v.c;"),
            verilator,
            iverilog: "Member c is not a member of struct type of v",
            ours: &["`v` is a variable and has no member `c` (u.v.c)"],
        },
        Typed {
            name: "an_instance_array",
            program: &read("leaf #(s_t) u[2](); int y = u[1].v.a; initial $display(u[0].v.b);"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "forwarded_through_another_element",
            program: &forwarded("middle #(s_t) m();", "m.u.v.a"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "forwarded_with_the_default",
            program: &forwarded("middle m();", "m.u.v.a"),
            verilator: unsupported,
            iverilog: icarus,
            ours: &[&m],
        },
        Typed {
            name: "each_outer_instance_with_its_own_arguments",
            program: &forwarded("middle #(s_t) m(); middle n();", "n.u.v.a"),
            verilator: unsupported,
            iverilog: icarus,
            ours: &[&n],
        },
        Typed {
            name: "an_instance_a_loop_generate_block_repeats",
            program: &format!(
                "{TYPED_LEAF}module top;\n  for (genvar i = 0; i < 2; i++) begin : g leaf #(s_t) u(); end\n  int y = g[1].u.v.a;\nendmodule\n"
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_generate_block_of_the_instance",
            program: &format!(
                "{TYPED_LEAF}module leaf2 #(type T = int);\n  if (1) begin : g T v; end\nendmodule\nmodule top; leaf2 #(s_t) u(); int y = u.g.v.a; endmodule\n"
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_loop_generate_block_of_the_instance",
            program: &format!(
                "{TYPED_LEAF}module leaf2 #(type T = int);\n  for (genvar i = 0; i < 2; i++) begin : g T v; end\nendmodule\nmodule top; leaf2 #(s_t) u();\n  int y = u.g[0].v.a; int z = u.g[1].v.b;\nendmodule\n"
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_member_a_loop_block_of_the_instance_lacks",
            program: &format!(
                "{TYPED_LEAF}module leaf2 #(type T = int);\n  for (genvar i = 0; i < 2; i++) begin : g T v; end\nendmodule\nmodule top; leaf2 #(s_t) u(); int y = u.g[0].v.c; endmodule\n"
            ),
            verilator,
            iverilog: "Member c is not a member of struct type of v",
            ours: &[&c],
        },
        Typed {
            name: "an_interface",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "interface ib #(type T = int); T v; endinterface\n",
                "module top; ib #(s_t) i(); int y = i.v.a; endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_program",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "program pg #(type T = int); T v; endprogram\n",
                "module top; pg #(s_t) u(); int y = u.v.a; endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "from_a_sibling_module",
            program: &format!(
                "{TYPED_LEAF}module peek; int y = u.v.a; endmodule\nmodule top; leaf #(s_t) u(); peek p(); endmodule\n"
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "an_enum_and_its_methods",
            program: concat!(
                "typedef enum {RED, BLUE} e_t;\n",
                "module leaf #(type T = int); T v; endmodule\n",
                "module top; leaf #(e_t) u(); initial $display(u.v.name(), u.v.next(), u.v.first()); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
    ];
    check_typed("instance-type-arguments", &programs);
}

/// A class handle of an instance, a class given to the type parameter and an
/// interface port are read with the type arguments of the instance as a
/// value is (IEEE 1800 §8.25, §8.7, §8.18, §25.3.3). Icarus Verilog 13.0
/// reads no class and no interface port, so Verilator 5.054 is the one
/// reference. It rejects a call to a local constructor through either field
/// declaration. It accepts a local field reached through a type parameter
/// and a protected field in a different specialization selected by a generate
/// index. The resolver diagnoses both accesses (§8.18, §8.25).
#[test]
fn members_through_instances_of_classes_agree_with_verilator() {
    const UNSUPPORTED: &str = "Unsupported: Member call on object";
    const HIDDEN: &str = "is hidden as 'local' within this context";
    let handle = |declarations: &str, instances: &str, reads: &str| {
        format!(
            concat!(
                "class C #(type T = int); {declarations} endclass\n",
                "typedef struct packed {{int a; int b;}} s_t;\n",
                "module leaf #(type T = int); C #(T) c; endmodule\n",
                "module top; {instances} initial $display({reads}); endmodule\n",
            ),
            declarations = declarations,
            instances = instances,
            reads = reads,
        )
    };
    let open = "class Open; int x = 1; function new(); endfunction endclass";
    let hidden = "class Hidden; int x = 1; local function new(); endfunction endclass";
    let given = |class: &str, name: &str, statement: &str| {
        format!(
            concat!(
                "{class}\n",
                "module leaf #(type T = int); T d; endmodule\n",
                "module top; leaf #({name}) u(); initial {statement} endmodule\n",
            ),
            class = class,
            name = name,
            statement = statement,
        )
    };
    let generated = |index| {
        format!(
            "module leaf #(type T = int); T v; endmodule\n\
         module top; localparam int IDX = 1 - {index};\n\
           class C #(int P); protected int x; endclass\n\
           class D extends C#(1); localparam int IDX = {index};\n\
             function int f(); return $root.top.g[IDX].u.v.x; endfunction endclass\n\
           for (genvar i=0; i<2; i++) begin : g leaf #(C#(i)) u(); end\n\
           D d; initial $display(d.f()); endmodule\n"
        )
    };
    let programs: Vec<(&str, String, &[&str], &[&str])> = vec![
        (
            "a_member_of_a_class_handle",
            handle("T x;", "leaf #(s_t) u();", "u.c.x.a"),
            &[],
            &[],
        ),
        (
            "a_method_of_a_class_handle",
            handle(
                "T x; function int f(int i = 0); return i; endfunction",
                "leaf #(s_t) u();",
                "u.c.f(.i(1))",
            ),
            &[],
            &[],
        ),
        (
            "a_member_the_handle_lacks",
            handle("T x;", "leaf #(s_t) u();", "u.c.x.nope"),
            &["Member 'nope' not found in structure"],
            &["`x` is a variable and has no member `nope` (u.c.x.nope)"],
        ),
        (
            "a_named_argument_not_declared",
            handle(
                "T x; function int f(int i = 0); return i; endfunction",
                "leaf #(s_t) u();",
                "u.c.f(.nope(1))",
            ),
            &["No such argument 'nope' in call to function 'f'"],
            &["argument `nope` is not declared by `f`"],
        ),
        (
            "a_local_member_through_the_instance",
            handle("T x; local int secret = 1;", "leaf #(s_t) u();", "u.c.secret"),
            &[HIDDEN],
            &["`secret` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (u.c.secret)"],
        ),
        (
            "a_class_handle_with_the_default",
            handle("T x;", "leaf u();", "u.c.x.a"),
            &[UNSUPPORTED],
            &["`x` is a variable and has no member `a` (u.c.x.a)"],
        ),
        (
            "a_class_given_to_the_parameter",
            given(open, "Open", "$display(u.d.x);"),
            &[],
            &[],
        ),
        (
            "a_new_through_the_instance_calling_a_public_constructor",
            given(open, "Open", "u.d = new;"),
            &[],
            &[],
        ),
        (
            "a_new_through_the_instance_calling_a_local_constructor",
            given(hidden, "Hidden", "u.d = new;"),
            &[HIDDEN],
            &["`new` is `local` in the class `Hidden`, so it is called in that class alone, and this `new` is written in module `top` (u.d = new)"],
        ),
        (
            "new_selects_different_field_declarations",
            format!("{open}\n{hidden}\nclass A; Open d; endclass\nclass B; Hidden d; endclass\n\
                module leaf #(type T=A); T v; endmodule\n\
                module parent #(type U=A); leaf #(U) u(); initial u.v.d = new; endmodule\n\
                module top; parent #(A) a(); parent #(B) b(); endmodule\n"),
            &[HIDDEN],
            &["`new` is `local` in the class `Hidden`"],
        ),
        (
            "new_selects_different_interface_declarations",
            format!("{open}\n{hidden}\ninterface ia; Open d; endinterface\ninterface ib; Hidden d; endinterface\n\
                module leaf(interface p); initial p.d = new; endmodule\n\
                module top; ia i(); ib j(); leaf a(i); leaf b(j); endmodule\n"),
            &[HIDDEN],
            &["`new` is `local` in the class `Hidden`"],
        ),
        ("index_names_the_base_specialization", generated(1), &[], &[]),
        (
            "index_names_another_specialization",
            generated(0),
            &[],
            &["this access selects a different specialization"],
        ),
        // Verilator 5.054 passes a member that is `local` read through a
        // value whose type a type parameter gives; the resolver follows
        // §8.18 and reports it, as it does for a handle of a class type.
        (
            "a_local_member_of_a_class_given_to_the_parameter",
            given("class Hidden; local int x = 1; endclass", "Hidden", "$display(u.d.x);"),
            &[],
            &["`x` is `local` in the class `Hidden`, so it is read in that class alone, and this name is written in module `top` (u.d.x)"],
        ),
        (
            "a_class_declared_in_the_element",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module leaf #(type T = int);\n",
                "  class C; T v; function T f(); return v; endfunction endclass\n",
                "  C c;\n",
                "endmodule\n",
                "module top; leaf #(s_t) u(); initial $display(u.c.v.a, u.c.f().b); endmodule\n",
            )
            .to_owned(),
            &[],
            &[],
        ),
        (
            "a_generic_interface_port",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "interface ib #(type T = int); T v; endinterface\n",
                "module leaf(ib p); int y = p.v.a; endmodule\n",
                "module top; ib #(s_t) i(); leaf u(.p(i)); endmodule\n",
            )
            .to_owned(),
            &[],
            &[],
        ),
        (
            "a_port_naming_a_modport",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "interface ib #(type T = int); T v; modport m(output v); endinterface\n",
                "module leaf(ib.m p); int y = p.v.a; endmodule\n",
                "module top; ib #(s_t) i(); leaf u(.p(i)); endmodule\n",
            )
            .to_owned(),
            &[],
            &[],
        ),
        (
            "a_generic_interface_port_with_the_default",
            concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "interface ib #(type T = int); T v; endinterface\n",
                "module leaf(ib p); int y = p.v.a; endmodule\n",
                "module top; ib i(); leaf u(.p(i)); endmodule\n",
            )
            .to_owned(),
            &[UNSUPPORTED],
            &["`v` is a variable and has no member `a` (p.v.a)"],
        ),
    ];
    check_with_verilator_by(
        "instance-type-arguments-classes",
        programs
            .iter()
            .map(|(name, program, errors, ours)| (*name, program, *errors, *ours)),
        verilator,
    );
}

/// A type parameter may be given any data type (IEEE 1800 §6.20.3), and a
/// named type with packed dimensions after it is one (§7.4.1): an element
/// of a value of the parameter is a value of the named type, and a member is
/// read in it as it is where the value is declared with the type in place.
/// Both references read the member through the instance the override is
/// written for, by name and by position, with two dimensions, with a bound
/// the instantiating scope declares, through an element that forwards the
/// parameter and in the body of the element, and both report a member the
/// struct lacks. Before, the resolver did not keep the dimensions an
/// override writes after the name, so it read the element as a bit of the
/// struct and refused the programs both references accept.
#[test]
fn members_of_an_element_of_a_type_parameter_given_packed_dimensions_match_the_references() {
    let read = |declarations: &str, body: &str| {
        format!("{TYPED_LEAF}{declarations}module top; {body} endmodule\n")
    };
    let through = "module m; leaf #(.T(s_t [1:0])) u(); endmodule\n";
    let programs = [
        Typed {
            name: "by_name_through_another_instance",
            program: &read(through, "m a(); int x = a.u.v[0].a;"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "by_position",
            program: &read("", "leaf #(s_t [1:0]) u(); int x = u.v[1].b;"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "the_type_declared_in_place",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module leaf; s_t [1:0] v; endmodule\n",
                "module m; leaf u(); endmodule\n",
                "module top; m a(); int x = a.u.v[0].a; endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "ascending_indexed_part_select",
            program: &read("", "leaf #(.T(s_t [0+:2])) u();"),
            verilator: "Data type used where a non-data type is expected",
            iverilog: "syntax error",
            ours: &["a packed dimension requires a range"],
        },
        Typed {
            name: "descending_indexed_part_select",
            program: &read("", "leaf #(s_t [1-:2]) u();"),
            verilator: "Data type used where a non-data type is expected",
            iverilog: "syntax error",
            ours: &["a packed dimension requires a range"],
        },
        Typed {
            name: "single_index_as_a_dimension",
            program: &read("", "leaf #(.T(s_t [1])) u();"),
            verilator: "Data type used where a non-data type is expected",
            iverilog: "",
            ours: &["a packed dimension requires a range"],
        },
        Typed {
            name: "two_dimensions",
            program: &read("", "leaf #(s_t [1:0][2:0]) u(); int x = u.v[0][1].a;"),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_bound_the_instantiating_scope_declares",
            program: &read(
                "",
                "parameter N = 2; leaf #(.T(s_t [N-1:0])) u(); int x = u.v[1].a;",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "forwarded_through_another_element",
            program: &read(
                "module middle #(type U = int); leaf #(U) u(); endmodule\n",
                "middle #(s_t [1:0]) m(); int x = m.u.v[0].a;",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "dimensions_after_a_forwarded_parameter",
            program: &read(
                "module middle #(type U = int); leaf #(U [1:0]) u(); endmodule\n",
                "middle #(s_t) m(); int x = m.u.v[0].a;",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "in_the_body_of_the_element",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module leaf #(type T = int); T v; int y = v[0].a; endmodule\n",
                "module top; leaf #(s_t [1:0]) u(); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_member_the_element_lacks",
            program: &read(through, "m a(); int x = a.u.v[0].missing;"),
            verilator: "Member 'missing' not found in structure",
            iverilog: "Member missing is not a member of struct type of v",
            ours: &["`v` is a variable and has no member `missing` (a.u.v[0].missing)"],
        },
    ];
    check_typed("type-parameter-packed-dimensions", &programs);
}

/// A bit-select of a variable is a value. Both references reject it at
/// the type parameter override (§6.20.3).
#[test]
fn a_variable_select_as_a_type_override_is_rejected_by_both_references() {
    check_typed(
        "value-as-type-override",
        &[Typed {
            name: "variable_select",
            program: concat!(
                "typedef struct packed {int fallback;} other;\n",
                "module leaf #(type T = other [1:0]); T v; endmodule\n",
                "module top; int q; leaf #(.T(q[1])) u(); leaf d();\n",
                "int bad = u.v[0].fallback; int good = d.v[0].fallback; endmodule\n",
            ),
            verilator: "Parameter type pin value isn't a type: Param 'T' of 'u'",
            iverilog: "Type parameter `T` value `q['sd1]` is not a type",
            ours: &[
                "`q[1]` is a variable, not a type",
                "`v` is a variable and has no member `fallback` (u.v[0].fallback)",
            ],
        }],
    );
}

/// The instance gives U the class C, so U::TD names s_t (§6.20.3).
/// Verilator 5.054 rejects the type override when a packed range follows it.
#[test]
fn a_deferred_type_given_packed_dimensions_follows_the_standard() {
    let program = format!(
        "{TYPED_LEAF}class C; typedef s_t TD; endclass\n\
         module m #(type U = C); leaf #(.T(U::TD [1:0])) u(); endmodule\n\
         module top; m a(); int x = a.u.v[0].a; endmodule"
    );
    check_with_verilator(
        "deferred-type-packed-dimensions",
        &[(
            "range_after_a_deferred_type",
            &program,
            &["Parameter type pin value isn't a type"],
            &[],
        )],
    );
}

/// The same rule where Verilator 5.054 is the one reference. A type named
/// through a class, `C::TD [1:0]`, is given with packed dimensions as a type
/// of the compilation unit is, and a class is given one as an element is
/// (IEEE 1800 §6.20.3, §8.25); Icarus Verilog 13.0 reads no class. A packed
/// array of structs is not a struct (§7.4.1), so a member read before each
/// dimension the override writes is indexed is refused, in the whole value
/// and in an element of the outer dimension alone, and each instance keeps
/// the dimensions of its own instantiation; Icarus Verilog 13.0 fails an
/// internal assertion on each of those three, so it does not say.
#[test]
fn members_of_an_element_of_a_class_scoped_type_given_packed_dimensions_agree_with_verilator() {
    let read = |declarations: &str, body: &str| {
        format!("{TYPED_LEAF}{declarations}module top; {body} endmodule\n")
    };
    let scoped = "class C; typedef s_t TD; endclass\n";
    let through =
        "class C; typedef s_t TD; endclass\nmodule m; leaf #(.T(C::TD [1:0])) u(); endmodule\n";
    let not_a_struct = "Member selection of non-struct/union object";
    let (through_another, by_position, lacking, whole, outer, each) = (
        read(through, "m a(); int x = a.u.v[0].a;"),
        read(scoped, "leaf #(C::TD [1:0]) u(); int x = u.v[1].b;"),
        read(through, "m a(); int x = a.u.v[0].missing;"),
        read("", "leaf #(s_t [1:0]) u(); int x = u.v.a;"),
        read("", "leaf #(s_t [1:0][2:0]) u(); int x = u.v[0].a;"),
        read(
            "",
            "leaf #(s_t [1:0]) u(); leaf #(s_t) w(); int x = u.v[0].a; int y = w.v[0].a;",
        ),
    );
    check_with_verilator(
        "type-parameter-packed-dimensions-verilator",
        &[
            (
                "a_class_scoped_type_through_another_instance",
                &through_another,
                &[],
                &[],
            ),
            ("a_class_scoped_type_by_position", &by_position, &[], &[]),
            (
                "a_member_the_class_scoped_type_lacks",
                &lacking,
                &["Member 'missing' not found in structure"],
                &["`v` is a variable and has no member `missing` (a.u.v[0].missing)"],
            ),
            (
                "a_class_given_the_type",
                concat!(
                    "typedef struct packed {int a; int b;} s_t;\n",
                    "class K #(type U = int); U v;\n",
                    "  function int f(); return v[0].a; endfunction\n",
                    "endclass\n",
                    "module top; K #(s_t [1:0]) k = new; int x = k.v[1].b; endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "the_whole_value",
                &whole,
                &[not_a_struct],
                &["`v` is a variable and has no member `a` (u.v.a)"],
            ),
            (
                "an_element_of_the_outer_dimension_alone",
                &outer,
                &[not_a_struct],
                &["`v` is a variable and has no member `a` (u.v[0].a)"],
            ),
            (
                "each_instance_with_its_own_dimensions",
                &each,
                &["Unsupported: Member call on object"],
                &["`v` is a variable and has no member `a` (w.v[0].a)"],
            ),
        ],
    );
}

/// An element with the type parameter `T` whose value `v` has that type,
/// whose function `f` returns `read`.
fn body_leaf(read: &str) -> String {
    format!(
        "typedef struct packed {{int a; int b;}} s_t;\nmodule leaf #(type T = int);\n  T v;\n  function int f; return {read}; endfunction\nendmodule\n"
    )
}

/// A member read in the body of an element with a type parameter is read in
/// the type each instantiation gives the parameter (IEEE 1800 §6.20.3,
/// §23.3.2.1): each instance elaborates the body with the arguments of its
/// own instantiation. Both references read the member of the struct in the
/// instance given the struct, in a function, in a task and in a procedure of
/// the body, for an instance array and for an instance a loop generate block
/// repeats, and refuse it in an instance given `int` or nothing; Verilator
/// 5.054 says the read is unsupported there, and Icarus Verilog 13.0 reports
/// the member once. A member of a member, `v.a.b` for `a` an `int`, the
/// resolver reads `a` in the struct the instance gives and reports at `b`
/// that `int` has no member; there Verilator 5.054 refuses the read as
/// unsupported and Icarus Verilog 13.0 accepts the program, and each is held
/// to its own verdict. Before, the resolver read the body once, in the
/// default of the parameter, and refused the programs both references accept.
#[test]
fn members_read_in_the_body_of_an_element_with_a_type_parameter_match_the_references() {
    let missing = "`v` is a variable and has no member `a` where `T` is `int` (v.a)";
    let (unsupported, icarus) = (
        "Unsupported: Member call on object",
        "does not have a field named: a",
    );
    let top = |instantiations: &str| format!("module top; {instantiations} endmodule\n");
    let programs = [
        Typed {
            name: "one_instance",
            program: &format!(
                "{}{}",
                body_leaf("v.a"),
                top("leaf #(s_t) u(); int y = u.f();")
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "by_name",
            program: &format!(
                "{}{}",
                body_leaf("v.a"),
                top("leaf #(.T(s_t)) u(); int y = u.f();")
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "beside_a_value_parameter",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "module leaf #(W = 3, type T = int);\n  T v; wire [W-1:0] w;\n",
                "  function int f; return v.a; endfunction\nendmodule\n",
                "module top; leaf #(.T(s_t), .W(2)) u(); int y = u.f(); int z = u.w[1]; endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "through_a_typedef",
            program: &format!(
                "{}typedef s_t alias_t;\n{}",
                body_leaf("v.a"),
                top("leaf #(alias_t) u(); int y = u.f();")
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "in_a_task_and_a_procedure_of_the_body",
            program: &(body_leaf("v.b")
                .replace(
                    "function int f; return v.b; endfunction",
                    "task automatic t; int y; y = v.b; endtask\n  initial begin t(); $display(v.a, v.b); end",
                )
                + top("leaf #(s_t) u();").as_str()),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "an_instance_array",
            program: &format!(
                "{}{}",
                body_leaf("v.a"),
                top("leaf #(s_t) u[2](); int y = u[1].f();")
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_loop_generate_block",
            program: &format!(
                "{}{}",
                body_leaf("v.a"),
                top("for (genvar i = 0; i < 2; i++) begin : g leaf #(s_t) u(); end\n  int y = g[1].u.f();")
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "an_interface",
            program: concat!(
                "typedef struct packed {int a; int b;} s_t;\n",
                "interface ib #(type T = int);\n  T v;\n  function int f; return v.a; endfunction\nendinterface\n",
                "module top; ib #(s_t) i(); int y = i.f(); endmodule\n",
            ),
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "the_default",
            program: &format!(
                "{}{}",
                body_leaf("v.a"),
                top("leaf u(); int y = u.f();")
            ),
            verilator: unsupported,
            iverilog: icarus,
            ours: &[missing],
        },
        Typed {
            name: "each_instance_with_its_own_arguments",
            program: &format!(
                "{}{}",
                body_leaf("v.a"),
                top("leaf #(s_t) u(); leaf #(int) w(); int x = u.f(); int y = w.f();")
            ),
            verilator: unsupported,
            iverilog: icarus,
            ours: &[missing],
        },
        Typed {
            name: "a_member_the_type_lacks",
            program: &format!(
                "{}{}",
                body_leaf("v.c"),
                top("leaf #(s_t) u(); int y = u.f();")
            ),
            verilator: "Member 'c' not found in structure",
            iverilog: "Member c is not a member of struct type",
            ours: &["`v` is a variable and has no member `c` where `T` is `s_t` (v.c)"],
        },
        Typed {
            name: "a_member_of_a_member",
            program: &format!(
                "{}{}",
                body_leaf("v.a.b"),
                top("leaf #(s_t) l(); int y = l.f();")
            ),
            verilator: unsupported,
            iverilog: "",
            ours: &["top.sv:4:30: error: `a` is a variable and has no member `b` (v.a.b)"],
        },
    ];
    check_typed("members-in-bodies", &programs);
}

/// A `new` initializing a value whose type a type parameter of the element
/// gives constructs the class each instantiation gives it, and calls its
/// constructor as the body of the element calls it (IEEE 1800 §8.7, §8.18):
/// one that is `local` in that class is reported at the `new`. Verilator
/// 5.054 is the one reference, Icarus Verilog 13.0 reading no class; before,
/// the resolver read the `new` in the default of the parameter and accepted
/// the program Verilator refuses.
#[test]
fn a_new_in_the_body_of_an_element_with_a_type_parameter_agrees_with_verilator() {
    let classes =
        "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\n";
    let leaf = |default: &str, top: &str| {
        format!(
            "{classes}module leaf #(type T = {default});\n  T v = new;\nendmodule\nmodule top; {top} endmodule\n"
        )
    };
    check_with_verilator(
        "new-in-bodies",
        &[
            (
                "the_default_may_be_constructed",
                &leaf("Public", "initial $display(1);"),
                &[],
                &[],
            ),
            (
                "an_instance_may_not_be_constructed",
                &leaf("Public", "leaf #(Hidden) w();"),
                &["'new' is hidden as 'local' within this context"],
                &["`new` is `local` in the class `Hidden`"],
            ),
            (
                "the_default_may_not_be_constructed",
                &leaf("Hidden", "leaf w();"),
                &["'new' is hidden as 'local' within this context"],
                &["`new` is `local` in the class `Hidden`"],
            ),
            (
                "an_instance_given_another_class",
                &leaf("Hidden", "leaf #(Public) u();"),
                &[],
                &[],
            ),
        ],
    );
}

/// Verilator supports bind (§23.11), including parameters read in the
/// target instance. Icarus 13.0 rejects the directive at parse time.
#[test]
fn parameter_dependent_reads_in_the_body_of_a_bound_instance_agree_with_verilator() {
    let members = |actual: &str| {
        format!(
            "{}module holder #(type U = s_t); endmodule\n\
         module top; holder h(); endmodule\nbind holder leaf {actual} probe();",
            body_leaf("v.a")
        )
    };
    let constructor = |actual: &str| {
        format!(
        "class Hidden; local function new(); endfunction endclass\nclass Public; endclass\n\
         module leaf #(type T = Hidden); T v = new; endmodule\n\
         module holder #(type U = Public); endmodule\n\
         module top; leaf #(Public) good(); holder h(); endmodule\nbind holder leaf {actual} probe();"
    )
    };
    check_with_verilator(
        "bound-instance-bodies",
        &[
            (
                "missing_member",
                &members(""),
                &["Unsupported: Member call on object"],
                &["has no member `a` where `T` is `int`"],
            ),
            ("forwarded_struct", &members("#(.T(U))"), &[], &[]),
            (
                "local_constructor",
                &constructor(""),
                &["'new' is hidden as 'local'"],
                &["`new` is `local` in the class `Hidden`"],
            ),
            ("forwarded_class", &constructor("#(U)"), &[], &[]),
        ],
    );
}

/// A parameterless array method written on an array variable of classes
/// with or without parentheses (IEEE 1800 A.8.2) has Verilator 5.054 for
/// its one automated reference; the Icarus Verilog 13.0 verdicts on these
/// shapes (a queue, a dynamic array or an associative array of classes
/// refused, a fixed array reading `reverse` as a task of the element class)
/// are manual probes in `docs/name-resolution-coverage.md`. Verilator
/// reads the method as the array's on a queue, a dynamic array, an
/// associative array and a fixed array, through a typedef of the array and
/// before a member of an element named like the method; it reads a member
/// through an element index, with the visibility of that member (§8.18),
/// and refuses a name that is neither an array method nor a member; the
/// resolver agrees on each, which
/// `array_methods_of_class_arrays_agree_with_verilator` holds both to.
#[test]
fn array_methods_of_class_arrays_agree_with_verilator() {
    check_with_verilator(
        "class-array-methods",
        &[
            (
                "queue_of_classes",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C q[$]; initial $display(q.size, q.size()); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "dynamic_array_of_classes",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C d[]; initial $display(d.size, d.size()); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "associative_array_of_classes",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C a[int]; initial $display(a.num, a.num()); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "fixed_array_of_classes",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C f[2]; initial begin f.reverse; f.reverse(); end endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "typedefs_of_arrays_of_a_class",
                concat!(
                    "class C; int x; endclass\n",
                    "typedef C Q[$]; typedef C A[2];\n",
                    "module top; Q q; A a; initial begin $display(q.size, q.size()); a.reverse; a.reverse(); end endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "queue_methods_before_element_members",
                concat!(
                    "class Item; local int size; endclass\n",
                    "module top; Item q[$]; initial $display(q.size, q.size()); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "indexed_queue_element_reads_its_member",
                concat!(
                    "class Item; int x; endclass\n",
                    "module top; Item q[$]; initial $display(q[0].x); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "indexed_queue_element_reads_element_visibility",
                concat!(
                    "class Item; local int size; endclass\n",
                    "module top; Item q[$]; initial $display(q[0].size); endmodule\n",
                ),
                &["'size' is hidden as 'local'"],
                &["`size` is `local` in the class `Item`"],
            ),
            (
                "misspelled_method_of_a_queue_of_classes_without_parentheses",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C q[$]; initial $display(q.sizee); endmodule\n",
                ),
                &["Unsupported/unknown built-in queue method 'sizee'"],
                &["has no member `sizee`"],
            ),
            (
                "misspelled_method_of_a_queue_of_classes_with_parentheses",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C q[$]; initial $display(q.sizee()); endmodule\n",
                ),
                &["Unsupported/unknown built-in queue method 'sizee'"],
                &["has no member `sizee`"],
            ),
            (
                "misspelled_method_of_a_fixed_array_of_classes_without_parentheses",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C f[2]; initial $display(f.summ); endmodule\n",
                ),
                &["Unknown built-in array method 'summ'"],
                &["has no member `summ`"],
            ),
            (
                "misspelled_method_of_a_fixed_array_of_classes_with_parentheses",
                concat!(
                    "class C; int x; endclass\n",
                    "module top; C f[2]; initial $display(f.summ()); endmodule\n",
                ),
                &["Unknown built-in array method 'summ'"],
                &["has no member `summ`"],
            ),
        ],
    );
}

/// Each statement is compiled on its own with the same declarations. Icarus
/// rejects each one with the paired diagnostic. Verilator and the resolver
/// accept all statements in a group or report the indicated diagnostics.
struct ArrayMethodProbes<'a> {
    declarations: &'a str,
    statements: &'a [(&'a str, &'a [&'a str])],
    verilator: &'a [&'a str],
    ours: &'a [&'a str],
}

/// A parameterless array method may omit its parentheses (IEEE 1800 A.8.2,
/// §7.12). Icarus Verilog 13.0 rejects the queue, dynamic and associative
/// array declarations. On a fixed packed-struct array it reports a missing
/// field for a bare reduction, a missing method for a parenthesized call,
/// and an unknown task for either spelling of an ordering statement.
#[test]
fn array_methods_of_struct_arrays_follow_the_standard_where_icarus_disagrees() {
    let fixed = "typedef struct packed { int x; } S;\nmodule top; S f[2];";
    let queue_error: &[&str] = &["Queue of type", "is not yet supported"];
    let dynamic_error: &[&str] = &["Dynamic array of type", "is not yet supported"];
    let index_error: &[&str] = &["Type names are not valid expressions here"];
    let unknown_task: &[&str] = &["Enable of unknown task ``f.reverse''"];
    let probes = [
        ArrayMethodProbes {
            declarations: "typedef struct packed { int x; } S;\nmodule top; S q[$];",
            statements: &[
                ("$display(q.size);", queue_error),
                ("$display(q.size());", queue_error),
                ("$display(q.sum);", queue_error),
                ("$display(q.sum());", queue_error),
            ],
            verilator: &[],
            ours: &[],
        },
        ArrayMethodProbes {
            declarations: "typedef struct packed { int x; } S;\nmodule top; S d[];",
            statements: &[
                ("$display(d.size);", dynamic_error),
                ("$display(d.size());", dynamic_error),
            ],
            verilator: &[],
            ours: &[],
        },
        ArrayMethodProbes {
            declarations: "typedef struct packed { int x; } S;\nmodule top; S a[int];",
            statements: &[
                ("$display(a.num);", index_error),
                ("$display(a.num());", index_error),
            ],
            verilator: &[],
            ours: &[],
        },
        ArrayMethodProbes {
            declarations: fixed,
            statements: &[
                (
                    "$display(f.sum);",
                    &["Member sum is not a member of struct type"],
                ),
                (
                    "$display(f.sum());",
                    &[r#"Object top.f has no method "sum(...)""#],
                ),
                ("f.reverse;", unknown_task),
                ("f.reverse();", unknown_task),
            ],
            verilator: &[],
            ours: &[],
        },
        ArrayMethodProbes {
            declarations:
                "typedef struct packed { int x; } S;\ntypedef S A[2];\nmodule top; A a; int r;",
            statements: &[("r = a.sum;", &["Member sum is not a member of struct type"])],
            verilator: &[],
            ours: &[],
        },
        ArrayMethodProbes {
            declarations: fixed,
            statements: &[
                (
                    "$display(f.summ);",
                    &["Member summ is not a member of struct type"],
                ),
                (
                    "$display(f.summ());",
                    &[r#"Object top.f has no method "summ(...)""#],
                ),
            ],
            verilator: &["Unknown built-in array method 'summ'"],
            ours: &["has no member `summ`"],
        },
        ArrayMethodProbes {
            declarations: "module top; int f[2]; int r;",
            statements: &[
                ("r = f.sum;", &["does not have a field named: sum"]),
                (
                    "r = f.sum();",
                    &[r#"Object top.f has no method "sum(...)""#],
                ),
            ],
            verilator: &[],
            ours: &[],
        },
    ];
    let references = references();
    let work = Scratch::new("iapyx-names", "struct-array-methods");
    let mut failures = Vec::new();
    for (index, probe) in probes.iter().enumerate() {
        for &(statement, icarus_errors) in probe.statements {
            let program = format!("{} initial {statement} endmodule\n", probe.declarations);
            let source = work.path().join(format!("case{index}.sv"));
            fs::write(&source, &program).expect("the source");
            let ours = ours(&program);
            if !ours_as_expected(&ours, probe.ours) {
                failures.push(format!("{program}iapyx {ours:?}"));
            }
            for (simulator, _path, version) in &references {
                let (reference, expected) = match *simulator {
                    "iverilog" => (iverilog(&source, work.path(), index), icarus_errors),
                    _ => (verilator(&source), probe.verilator),
                };
                if !verdict_as_expected(&reference, expected) {
                    failures.push(format!(
                        "{program}{simulator} {version} expected {expected:?}, got {reference:?}"
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// An interface with the signals `x` and `y` and a modport `m` that reaches
/// `x` alone.
const VIRTUAL_BUS: &str = "interface bus; logic x, y; modport m(input x); endinterface\n";

#[test]
fn virtual_interfaces_agree_with_verilator() {
    // A virtual interface is a variable that represents an interface
    // instance (§25.9): the components of the interface are reached through
    // it by name, and the modport its type selects is part of its type, so
    // a member outside it is refused (§25.5) as one the interface lacks. A
    // modport the interface does not declare, a virtual interface
    // connected to an interface port (§25.3) and a type naming a module, a
    // class or a typedef are refused. A port of a virtual interface type is
    // refused by Verilator as unsupported, whatever its type.
    let class = |body: &str| {
        format!(
            "{VIRTUAL_BUS}class C;\n  virtual bus.m h;\n  task run(); {body} endtask\nendclass\nmodule top; bus b(); C c; initial begin c = new(); c.run(); end endmodule\n"
        )
    };
    let task = |read: &str| {
        format!(
            "{VIRTUAL_BUS}module top; bus b(); task automatic t(virtual bus.m v); {read} endtask initial t(b); endmodule\n"
        )
    };
    let result = |read: &str| {
        format!(
            "{VIRTUAL_BUS}module top; bus b(); function virtual bus.m f(); return b; endfunction initial $display({read}); endmodule\n"
        )
    };
    let packages = |read: &str| {
        format!(
            "{VIRTUAL_BUS}package p; virtual bus.m v; function void f(); {read} endfunction endpackage\nmodule top; import p::*; initial p::f(); endmodule\n"
        )
    };
    let elements = |read: &str| {
        format!(
            "{VIRTUAL_BUS}module top; bus b[2](); virtual bus.m v[2]; initial begin v[0] = b[0]; {read} end endmodule\n"
        )
    };
    let outside = "found in interface 'bus' but not in modport 'm' (IEEE 1800-2023 25.5)";
    let ports: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_member_through_a_virtual_interface",
            &format!("{VIRTUAL_BUS}module top; virtual bus vif; initial $display(vif.x, vif.y); endmodule\n"),
            &[],
            &[],
        ),
        (
            "the_interface_keyword_is_written",
            &format!("{VIRTUAL_BUS}module top; virtual interface bus vif; initial $display(vif.x); endmodule\n"),
            &[],
            &[],
        ),
        (
            "a_component_written_in_always_comb",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; always_comb vif.x = c; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_component_written_in_always_latch",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; always_latch if (c) vif.x <= c; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_component_a_called_function_writes_and_always_comb_reads",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; function void s(); vif.x = 0; endfunction always_comb begin s(); y = vif.x; end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_component_an_output_argument_writes_and_always_comb_reads",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; function void s(output logic o); o = 0; endfunction always_comb begin s(vif.x); y = vif.x; end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_component_written_and_then_read_in_always_comb",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; always_comb begin vif.x = c; y = vif.x; end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_component_read_and_then_written_in_always_latch",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; always_latch if (c) begin y = vif.x; vif.x = c; end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_member_the_interface_lacks",
            &format!("{VIRTUAL_BUS}module top; virtual bus vif; initial $display(vif.zz); endmodule\n"),
            &["Member 'zz' not found in interface 'bus'"],
            &["`zz` is not declared in interface `bus`, of which `vif` is a virtual interface (vif.zz)"],
        ),
        (
            "a_member_the_modport_reaches",
            &format!("{VIRTUAL_BUS}module top; virtual bus.m vif; initial $display(vif.x); endmodule\n"),
            &[],
            &[],
        ),
        (
            "a_member_outside_the_modport",
            &format!("{VIRTUAL_BUS}module top; virtual bus.m vif; initial $display(vif.y); endmodule\n"),
            &[&format!("Member 'y' {outside}")],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `vif` names (vif.y)"],
        ),
        (
            "a_modport_the_interface_does_not_declare",
            "interface bus; logic x; endinterface\nmodule top; virtual bus.nobody vif; initial $display(vif.x); endmodule\n",
            &["Modport not found under interface 'bus': 'nobody'"],
            &["interface `bus` has no modport `nobody`"],
        ),
        (
            "a_task_and_a_function_the_modport_imports",
            "interface bus; logic x; function void f(); endfunction task t(); endtask modport m(import task t, import f); endinterface\nmodule top; virtual bus.m vif; initial begin vif.t(); vif.f(); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_signal_outside_a_modport_of_subprograms",
            "interface bus; logic x; function void f(); endfunction task t(); endtask modport m(import task t, import f); endinterface\nmodule top; virtual bus.m vif; initial $display(vif.x); endmodule\n",
            &["Member 'x' found in interface 'bus' but not in modport 'm'"],
            &["`x` is not declared in modport `m` of interface `bus`, the type of `vif` names (vif.x)"],
        ),
        (
            "a_clocking_block_the_modport_names",
            "interface bus; logic clk; logic x; clocking cb @(posedge clk); input x; endclocking modport m(clocking cb); endinterface\nmodule top; virtual bus.m vif; initial $display(vif.cb); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_property",
            &class("$display(h.x);"),
            &[],
            &[],
        ),
        (
            "a_class_property_outside_the_modport",
            &class("$display(h.y);"),
            &[&format!("Member 'y' {outside}")],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `h` names (h.y)"],
        ),
        (
            "a_subprogram_argument",
            &task("$display(v.x);"),
            &[],
            &[],
        ),
        (
            "a_subprogram_argument_outside_the_modport",
            &task("$display(v.y);"),
            &[&format!("Member 'y' {outside}")],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `v` names (v.y)"],
        ),
        (
            "a_constructor_argument",
            "interface bus; logic x; modport m(input x); endinterface\nclass C; virtual bus.m h; function new(virtual bus.m b); h = b; endfunction endclass\nmodule top; bus b(); C c = new(b); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_function_returning_a_virtual_interface",
            &result("f().x"),
            &[],
            &[],
        ),
        (
            "a_function_result_outside_the_modport",
            &result("f().y"),
            &[&format!("Member 'y' {outside}")],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `f()` names (f().y)"],
        ),
        (
            "a_function_result_member_the_interface_lacks",
            &result("f().zz"),
            &["Member 'zz' not found in interface 'bus'"],
            &["`zz` is not declared in interface `bus`, of which `f()` is a virtual interface (f().zz)"],
        ),
        (
            "a_typedef_without_a_modport",
            "interface bus; logic x, y; endinterface\ntypedef virtual bus v1_t;\nmodule top; v1_t v; initial $display(v.x); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_typedef_of_a_member_the_interface_lacks",
            "interface bus; logic x, y; endinterface\ntypedef virtual bus v1_t;\nmodule top; v1_t v; initial $display(v.zz); endmodule\n",
            &["Member 'zz' not found in interface 'bus'"],
            &["`zz` is not declared in interface `bus`, of which `v` is a virtual interface (v.zz)"],
        ),
        (
            "an_array_of_virtual_interfaces",
            &elements("$display(v[1].x);"),
            &[],
            &[],
        ),
        (
            "an_element_outside_the_modport",
            &elements("$display(v[1].y);"),
            &[&format!("Member 'y' {outside}")],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `v` names (v[1].y)"],
        ),
        (
            "a_variable_of_a_package",
            &packages("$display(v.x);"),
            &[],
            &[],
        ),
        (
            "a_variable_of_a_package_outside_the_modport",
            &packages("$display(v.y);"),
            &[&format!("Member 'y' {outside}")],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `v` names (v.y)"],
        ),
        (
            "a_parameter_of_the_interface",
            "interface bus #(parameter W = 2); logic x; modport m(input x); endinterface\nmodule top; virtual bus.m vif; initial $display(vif.W); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_generate_block",
            &format!("{VIRTUAL_BUS}module top; if (1) begin : g virtual bus.m v; initial $display(v.x); end endmodule\n"),
            &[],
            &[],
        ),
        (
            "an_instance_the_interface_declares",
            "interface inner; logic x; endinterface\ninterface outer; inner sub(); endinterface\nmodule top; virtual outer vo; initial $display(vo.sub.x); endmodule\n",
            &[],
            &[],
        ),
        (
            "an_instance_member_the_definition_lacks",
            "interface inner; logic x; endinterface\ninterface outer; inner sub(); endinterface\nmodule top; virtual outer vo; initial $display(vo.sub.zz); endmodule\n",
            &["Member 'zz' not found in interface 'inner'"],
            &["`zz` is not declared in interface `inner` (vo.sub.zz)"],
        ),
        (
            "a_member_of_a_struct",
            &format!("{VIRTUAL_BUS}module top; typedef struct {{ virtual bus.m v; int i; }} s_t; s_t s; initial $display(s.v.x); endmodule\n"),
            &[],
            &[],
        ),
        (
            "a_virtual_interface_connected_to_an_interface_port",
            "interface bus; logic x; endinterface\nmodule leaf(bus p); wire w = p.x; endmodule\nmodule top; virtual bus vif; leaf u(.p(vif)); endmodule\n",
            &["Illegal port connection 'p', interface port connected to a virtual interface"],
            &["`vif` is a variable; the port `p` of `leaf` is an interface port (vif)"],
        ),
        (
            "a_virtual_interface_as_a_port",
            "interface bus; logic x; endinterface\nmodule top(virtual bus vif); endmodule\n",
            &["Unsupported: Cannot detect changes on expression of complex type 'virtual interface bus'"],
            &["`vif` is a virtual interface of `bus`; a virtual interface shall not be used as a port (§25.9)"],
        ),
        (
            "a_virtual_interface_as_a_port_with_a_direction",
            "interface bus; logic x; endinterface\nmodule top(input virtual bus vif); endmodule\n",
            &["Unsupported: Cannot detect changes on expression of complex type 'virtual interface bus'"],
            &["`vif` is a virtual interface of `bus`; a virtual interface shall not be used as a port (§25.9)"],
        ),
        (
            "a_virtual_interface_as_a_port_with_a_modport",
            "interface bus; logic x; modport m(input x); endinterface\nmodule top(virtual bus.m vif); endmodule\n",
            &["Unsupported: Cannot detect changes on expression of complex type 'virtual interface bus.m'"],
            &["`vif` is a virtual interface of `bus`; a virtual interface shall not be used as a port (§25.9)"],
        ),
        (
            "a_virtual_interface_names_a_module",
            "module m; endmodule\nmodule top; virtual m vm; endmodule\n",
            &["Non-interface used as an interface: 'm'"],
            &["`m` is a module, not an interface; a virtual interface names an interface (§25.9)"],
        ),
        (
            "a_virtual_interface_names_a_class",
            "class C; endclass\nmodule top; virtual C vc; endmodule\n",
            &["Cannot find file containing interface: 'C'"],
            &["`C` is a class, not an interface; a virtual interface names an interface (§25.9)"],
        ),
        (
            "a_virtual_interface_names_a_typedef",
            "typedef int T;\nmodule top; virtual T v; endmodule\n",
            &["Cannot find file containing interface: 'T'"],
            &["`T` is a typedef, not an interface; a virtual interface names an interface (§25.9)"],
        ),
    ];
    check_with_verilator("virtual-interfaces", ports);
}

#[test]
fn wildcard_controls_exclude_procedural_destinations() {
    let top = |control: &str, input: &str| {
        format!(
            "interface bus; logic data, ready; endinterface\n\
             module top; bus b(); virtual bus vif = b; logic d;\n\
             task transfer(output logic dst, input logic src); dst = src; endtask\n\
             {control} @* begin transfer(.src({input}), .dst(vif.data));\n\
               release vif.data; deassign vif.data; end\nendmodule\n"
        )
    };
    check_typed(
        "wildcard-destinations",
        &[
            Typed {
                name: "only_the_input_is_read",
                program: &top("initial", "vif.ready"),
                verilator: "Unsupported: Event control with implicit sensitivity (@*) in this context",
                iverilog: "syntax error",
                ours: &["`ready` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.ready)"],
            },
            Typed {
                name: "all_virtual_components_are_destinations",
                program: &top("always", "d"),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
        ],
    );
}

#[test]
fn wildcard_controls_read_no_constructor_output_and_no_fixed_size_query() {
    let constructed = |control: &str| {
        format!(
            "interface bus; logic data; logic [3:0] payload; logic ready; endinterface\n\
             class Box; function new(output logic dst, input logic src); dst = src; endfunction endclass\n\
             module top; bus b(); virtual bus vif = b; Box obj; int width;\n\
             {control} @* begin obj = new(vif.data, vif.ready); width = $bits(vif.payload); end\n\
             endmodule\n"
        )
    };
    let instances = "interface bus; logic data; endinterface\n\
        module writer; bus backing(); virtual bus h = backing; task t(output logic x); x = 1; endtask endmodule\n\
        module reader; bus h(); task t(input logic x); endtask endmodule\n\
        module child; initial @* s.t(s.h.data); endmodule\n\
        module a; writer s(); child c(); endmodule\n\
        module b; reader s(); child c(); endmodule\n\
        module top; a u(); b v(); endmodule\n";
    let constructors = "interface bus; logic data; endinterface\n\
        class Put; function new(output logic x); x = 1; endfunction endclass\n\
        class Get; function new(input logic x); endfunction endclass\n\
        module writer; bus backing(); virtual bus h = backing; Put obj; endmodule\n\
        module reader; bus h(); Get obj; endmodule\n\
        module child; initial @* s.obj = new(s.h.data); endmodule\n\
        module a; writer s(); child c(); endmodule\n\
        module b; reader s(); child c(); endmodule\n\
        module top; a u(); b v(); endmodule\n";
    let queries = "interface bus; int words[3]; int queue[$]; endinterface\n\
        module top; bus b(); virtual bus vif = b; int n, m;\n\
        always @* n = $size(vif.words.find() with (item > 0));\n\
        initial @* m = $dimensions(vif.queue);\n\
        endmodule\n";
    check_typed(
        "wildcard-constructor-query",
        &[
            Typed {
                name: "only_the_constructor_input_is_read",
                program: &constructed("initial"),
                verilator: "Unsupported: Event control with implicit sensitivity (@*) in this context",
                iverilog: "syntax error",
                ours: &["`ready` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.ready)"],
            },
            Typed {
                name: "each_instance_calls_its_own_task",
                program: instances,
                verilator: "Can't find varpin scope of 'data' in dotted signal: 's.h.data'",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "each_instance_calls_its_own_constructor",
                program: constructors,
                verilator: "Can't find varpin scope of 'data' in dotted signal: 's.h.data'",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "a_method_result_is_read_and_a_rank_is_not",
                program: queries,
                verilator: "Unsupported: Event control with implicit sensitivity (@*) in this context",
                iverilog: "syntax error",
                ours: &["`words` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.words.find)"],
            },
        ],
    );
}

#[test]
fn virtual_interface_disagreements_with_verilator_follow_the_standard() {
    // A virtual interface shall not be used as an interface item or as a
    // member of a union (§25.9), which Verilator 5.054 accepts. An alias of
    // the modport is a name the modport declares (§25.5.4), which Verilator
    // does not read through a virtual interface. A typedef names the type
    // a virtual interface declaration selects, the modport included
    // (§6.18, §25.9), which Verilator loses.
    // The components reached through a virtual interface are used in
    // procedural statements alone (§25.9), and Verilator reads one in a
    // continuous assignment, a procedural one (§10.6) included, in a
    // sensitivity list, the implicit one of `always @*` and the inferred one
    // of `always_comb` and `always_latch` (§9.2.2.2.1, §9.2.2.3) included,
    // what a function they call reads with it, and in a port or gate terminal connection (§23.3.3). An element of an
    // instance array the interface declares is reached through it as an
    // instance the interface declares is (§23.6), and Verilator finds no
    // such member.
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "an_element_of_an_instance_array_the_interface_declares",
            "interface inner; logic x; endinterface\ninterface outer; inner sub[2](); endinterface\nmodule top; outer o(); virtual outer vo; initial begin vo = o; $display(vo.sub[0].x); end endmodule\n",
            &["Member 'sub' not found in interface 'outer'"],
            &[],
        ),
        (
            "a_component_in_a_continuous_assignment",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; wire w; assign w = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a continuous assignment (§25.9) (vif.x)"],
        ),
        (
            "a_component_in_a_net_declaration_assignment",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; wire w = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a continuous assignment (§25.9) (vif.x)"],
        ),
        (
            "a_component_in_a_sensitivity_list",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; always @(vif.x) y = 1; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        (
            "a_component_in_a_procedural_continuous_assignment",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; initial assign y = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a procedural continuous assignment (§25.9) (vif.x)"],
        ),
        (
            "a_component_in_a_force",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; initial force y = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a procedural continuous assignment (§25.9) (vif.x)"],
        ),
        (
            "a_component_in_an_implicit_sensitivity_list",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; always @* y = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        // Verilator rejects the event control itself, including when its
        // controlled statement only writes the virtual interface component.
        (
            "an_initial_implicit_list_reads_a_virtual_interface",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; initial @* y = vif.x; endmodule\n",
            &["Unsupported: Event control with implicit sensitivity (@*) in this context"],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        (
            "a_nested_implicit_list_only_writes_a_virtual_interface",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; initial begin @(*) vif.x = c; y = vif.x; end endmodule\n",
            &["Unsupported: Event control with implicit sensitivity (@*) in this context"],
            &[],
        ),
        (
            "an_implicit_list_counts_reads_in_the_wait_body",
            "interface bus; logic ready, data; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; initial @* wait (c ? vif.ready : y) y = vif.data; endmodule\n",
            &["Unsupported: Event control with implicit sensitivity (@*) in this context"],
            &["`data` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.data)"],
        ),
        (
            "a_component_read_in_always_comb",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; logic [3:0] z; always_comb y = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        (
            "a_component_a_called_task_writes_and_always_comb_reads",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; task s; vif.x = 0; endtask always_comb begin s(); y = vif.x; end endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        (
            "a_component_a_called_function_reads_for_always_comb",
            "interface bus; logic x; endinterface\nmodule top; bus b(); virtual bus vif = b; logic y; function logic f(); return vif.x; endfunction always_comb y = f(); endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        (
            "a_component_read_in_always_latch",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; logic [3:0] z; always_latch if (c) y = vif.x; endmodule\n",
            &[],
            &["`x` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.x)"],
        ),
        (
            "a_component_in_a_target_index_in_always_comb",
            "interface bus; logic x; logic [3:0] d; endinterface\nmodule top; bus b(); virtual bus vif = b; logic c, y; logic [3:0] z; always_comb z[vif.d] = c; endmodule\n",
            &[],
            &["`d` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.d)"],
        ),
        (
            "a_component_connected_to_a_port",
            concat!(
                "interface bus; logic a, b; endinterface\n",
                "module sub(input logic i, output logic o); assign o = i; endmodule\n",
                "primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive\n",
                "module top; virtual bus vif; logic c; wire w; sub s(.i(vif.a), .o(w)); endmodule\n",
            ),
            &[],
            &["`a` is reached through a virtual interface, whose components shall not be used in a port connection (§25.9) (vif.a)"],
        ),
        (
            "a_component_an_output_port_drives",
            concat!(
                "interface bus; logic a, b; endinterface\n",
                "module sub(input logic i, output logic o); assign o = i; endmodule\n",
                "primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive\n",
                "module top; virtual bus vif; logic c; wire w; sub s(.i(c), .o(vif.b)); endmodule\n",
            ),
            &[],
            &["`b` is reached through a virtual interface, whose components shall not be used in a port connection (§25.9) (vif.b)"],
        ),
        (
            "a_component_connected_to_a_primitive",
            concat!(
                "interface bus; logic a, b; endinterface\n",
                "module sub(input logic i, output logic o); assign o = i; endmodule\n",
                "primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive\n",
                "module top; virtual bus vif; logic c; wire w; inv g(w, vif.a); endmodule\n",
            ),
            &[],
            &["`a` is reached through a virtual interface, whose components shall not be used in a port connection (§25.9) (vif.a)"],
        ),
        (
            "a_component_connected_to_a_gate_terminal",
            concat!(
                "interface bus; logic a, b; endinterface\n",
                "module sub(input logic i, output logic o); assign o = i; endmodule\n",
                "primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive\n",
                "module top; virtual bus vif; logic c; wire w; and g(w, vif.a, c); endmodule\n",
            ),
            &[],
            &["`a` is reached through a virtual interface, whose components shall not be used in a gate terminal connection (§25.9) (vif.a)"],
        ),
        (
            "a_component_a_gate_drives",
            concat!(
                "interface bus; logic a, b; endinterface\n",
                "module sub(input logic i, output logic o); assign o = i; endmodule\n",
                "primitive inv(o, i); output o; input i; table 0 : 1; 1 : 0; endtable endprimitive\n",
                "module top; virtual bus vif; logic c; wire w; not (vif.b, c); endmodule\n",
            ),
            &[],
            &["`b` is reached through a virtual interface, whose components shall not be used in a gate terminal connection (§25.9) (vif.b)"],
        ),
        (
            "a_virtual_interface_as_an_interface_item",
            "interface bus; logic x; endinterface\ninterface other; virtual bus vif; logic y; initial y = vif.x; endinterface\nmodule top; other o(); initial $display(o.y); endmodule\n",
            &[],
            &["`vif` is a virtual interface of `bus`; a virtual interface shall not be used as an item of an interface (§25.9)"],
        ),
        (
            "a_virtual_interface_as_a_member_of_an_unpacked_union",
            "interface bus; logic x; endinterface\nmodule top; typedef union { virtual bus v; int i; } u_t; u_t u; initial $display(u.i); endmodule\n",
            &[],
            &["`v` is a virtual interface of `bus`; a virtual interface shall not be used as a member of a union (§25.9)"],
        ),
        (
            "an_alias_of_the_modport",
            "interface bus; logic x, y; modport m(input .v(x)); endinterface\nmodule top; virtual bus.m vif; initial $display(vif.v); endmodule\n",
            &["Member 'v' not found in interface 'bus'"],
            &[],
        ),
        (
            "a_modport_kept_through_a_typedef",
            &format!("{VIRTUAL_BUS}typedef virtual bus.m v1_t;\nmodule top; v1_t v; initial $display(v.x, v.y); endmodule\n"),
            &[],
            &["`y` is not declared in modport `m` of interface `bus`, the type of `v` names (v.y)"],
        ),
    ];
    check_with_verilator("virtual-interface-disagreements", programs);
}

#[test]
fn interface_classes_agree_with_verilator() {
    // An interface class shall only contain pure virtual methods, type
    // declarations and parameter declarations (§8.26, Syntax 8-3). A class
    // or a virtual class may not extend an interface class and implements
    // interface classes only (§8.26.2). An event is a property (§6.17), a
    // net and a process are items of no class, and a method is `pure
    // virtual method_prototype ;`, which `pure` alone, a constructor and a
    // `static` method are not. Verilator 5.054 gives the same verdicts, the
    // forms its grammar does not read as syntax errors; Icarus Verilog 13.0
    // reads no class.
    let only = "an interface class shall only contain pure virtual methods, type declarations and parameter declarations (§8.26)";
    let method =
        "a method of an interface class is `pure virtual method_prototype ;` (§8.26, Syntax 8-3)";
    let no_item =
        format!("an item of interface class `A` that an interface class may not contain; {only}");
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "the_items_an_interface_class_may_contain",
            "interface class A; typedef int T; parameter P = 3; localparam int L = 2; pure virtual function int get(); pure virtual task set(T v); endclass\nmodule top; A a; initial $display(A::P, A::L); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_property",
            "interface class A; int prop; endclass\nmodule top; A a; endmodule\n",
            &["Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'prop'"],
            &[&format!("a property of interface class `A`; {only}")],
        ),
        (
            "a_method_that_is_not_virtual",
            "interface class A; function int f(); return 1; endfunction endclass\nmodule top; A a; endmodule\n",
            &["Interface class functions must be pure virtual (IEEE 1800-2023 8.26): 'f'"],
            &[&format!("`f` is a method of interface class `A` that is not pure virtual; {only}")],
        ),
        (
            "a_method_that_is_virtual_and_not_pure",
            "interface class A; virtual function int g(); return 2; endfunction endclass\nmodule top; A a; endmodule\n",
            &["Interface class functions must be pure virtual (IEEE 1800-2023 8.26): 'g'"],
            &[&format!("`g` is a method of interface class `A` that is not pure virtual; {only}")],
        ),
        (
            "a_constraint_block",
            "interface class A; constraint c { 1; } endclass\nmodule top; A a; endmodule\n",
            &["Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'constraint'"],
            &["`c` is a constraint block of interface class `A`; a constraint block shall not be declared in an interface class (§8.26)"],
        ),
        (
            "a_covergroup",
            "interface class A; covergroup cg; endgroup endclass\nmodule top; A a; endmodule\n",
            &["Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'cg'"],
            &["`cg` is a covergroup of interface class `A`; a covergroup shall not be declared in an interface class (§8.26)"],
        ),
        (
            "a_class_extending_an_interface_class",
            "interface class A; endclass\nclass F extends A; endclass\nmodule top; F f; endmodule\n",
            &["Attempting to extend from interface class 'A'"],
            &["`A` is an interface class; a class or a virtual class may not extend an interface class, and implements it (§8.26.2)"],
        ),
        (
            "a_class_implementing_a_class",
            "class D; int d; endclass\nclass G implements D; endclass\nmodule top; G g; endmodule\n",
            &["Attempting to implement from non-interface class 'D'"],
            &["`D` is a class, not an interface class; a class or a virtual class implements interface classes only (§8.26.2)"],
        ),
        (
            "an_implemented_type_inherited_from_the_base",
            "interface class I; endclass\nclass Base; typedef I Iface; endclass\nclass Derived extends Base implements Iface; endclass\nmodule top; Derived d; endmodule\n",
            &[],
            &[],
        ),
        (
            "an_inherited_class_alias_shadowing_an_outer_interface_class",
            "interface class Iface; endclass\nclass Plain; endclass\nclass Base; typedef Plain Iface; endclass\nclass Derived extends Base implements Iface; endclass\nmodule top; Derived d; endmodule\n",
            &["Attempting to implement from non-interface class 'Plain'"],
            &["`Iface` is a class, not an interface class; a class or a virtual class implements interface classes only (§8.26.2)"],
        ),
        (
            "a_class_implementing_an_interface_class",
            "interface class A; pure virtual function int a(); endclass\nclass D implements A; virtual function int a(); return 1; endfunction endclass\nmodule top; D d; int y; initial y = d.a(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_type_of_an_implemented_interface_class_names_its_class",
            "interface class A; typedef int t1_t; pure virtual function t1_t a(); endclass\nclass D implements A; virtual function A::t1_t a(); return 1; endfunction endclass\nmodule top; D d; int y; initial y = d.a(); endmodule\n",
            &[],
            &[],
        ),
        (
            "an_interface_class_extending_a_base_of_its_base",
            "interface class A; pure virtual function int a(); endclass\ninterface class B extends A; pure virtual function int b(); endclass\ninterface class C extends B; endclass\nmodule top; C v; int y; initial y = v.a() + v.b(); endmodule\n",
            &[],
            &[],
        ),
        (
            "the_empty_item",
            "interface class A; ; pure virtual function int get(); ; endclass\nmodule top; A a; endmodule\n",
            &[],
            &[],
        ),
        (
            "an_event_property",
            "interface class A; event ev; endclass\nmodule top; A a; endmodule\n",
            &["Interface class cannot contain non-parameter members (IEEE 1800-2023 8.26): 'ev'"],
            &[&format!("a property of interface class `A`; {only}")],
        ),
        (
            "a_net",
            "interface class A; wire w; endclass\nmodule top; A a; endmodule\n",
            &["syntax error, unexpected wire"],
            &[&no_item],
        ),
        (
            "a_process",
            "interface class A; initial ; endclass\nmodule top; A a; endmodule\n",
            &["syntax error, unexpected initial"],
            &[&no_item],
        ),
        (
            "a_pure_function_that_is_not_virtual",
            "interface class A; pure function int f(); endclass\nmodule top; A a; endmodule\n",
            &["syntax error, unexpected function, expecting constraint"],
            &[&format!("`f` is a method of interface class `A` that is not pure virtual; {only}")],
        ),
        (
            "a_pure_task_that_is_not_virtual",
            "interface class A; pure task t(); endclass\nmodule top; A a; endmodule\n",
            &["syntax error, unexpected task, expecting constraint"],
            &[&format!("`t` is a method of interface class `A` that is not pure virtual; {only}")],
        ),
        (
            "a_pure_virtual_constructor",
            "interface class A; pure virtual function new(); endclass\nmodule top; A a; endmodule\n",
            &["syntax error, unexpected new-then-paren"],
            &[&format!("`new` is a constructor of interface class `A`; a constructor is not the prototype of a function or a task, and {method}")],
        ),
        (
            "a_pure_virtual_static_method",
            "interface class A; pure virtual static function int s(); endclass\nmodule top; A a; endmodule\n",
            &["Static methods cannot be virtual"],
            &[&format!("`s` is a method of interface class `A` written `pure virtual static`; {method}")],
        ),
    ];
    check_with_verilator("interface-classes", programs);
}

#[test]
fn concrete_classes_with_pure_virtual_methods_follow_section_8_21() {
    let base = "virtual class Base; pure virtual function int measure(); endclass\n";
    let worker = |body: &str| {
        format!("{base}class Worker extends Base; {body} endclass\nmodule top; endmodule\n")
    };
    let missing =
        "concrete class `Worker` does not implement pure virtual method `Base::measure` (§8.21)";
    let cases: &[(&str, &str, &str, &[&str])] = &[
        (
            "pure task declared in a concrete class",
            "class Worker; pure virtual task run(); endclass\nmodule top; endmodule\n",
            "Illegal to have 'pure virtual' in non-virtual class",
            &["concrete class `Worker` declares pure virtual method `run` (§8.21)"],
        ),
        (
            "inherited through an abstract intermediate class",
            &format!("{base}virtual class Middle extends Base; endclass\nclass Worker extends Middle; endclass\nmodule top; endmodule\n"),
            "missing implementation for 'measure'",
            &[missing],
        ),
        (
            "override without repeating the virtual qualifier",
            &worker("function int measure(); return 1; endfunction"),
            "",
            &[],
        ),
        (
            "implementation inherited from an abstract intermediate class",
            &format!("{base}virtual class Middle extends Base; function int measure(); return 1; endfunction endclass\nclass Worker extends Middle; endclass\nmodule top; endmodule\n"),
            "",
            &[],
        ),
        ("property hiding a function", &worker("int measure;"), "", &[missing]),
        ("task hiding a function", &worker("task measure(); endtask"), "", &[missing]),
        (
            "static method hiding a virtual function",
            &worker("static function int measure(); return 0; endfunction"),
            "Static methods cannot be virtual",
            &[missing],
        ),
        (
            "prototype inherited from a parameterized class",
            "virtual class Base #(type T = int); pure virtual function T measure(); endclass\nclass Worker extends Base#(int); endclass\nmodule top; endmodule\n",
            "",
            &[missing],
        ),
    ];
    // Icarus 13.0 rejects the prototype at parse time, including in legal designs.
    let programs: Vec<_> = cases
        .iter()
        .map(|&(name, program, verilator, ours)| Typed {
            name,
            program,
            verilator,
            ours,
            iverilog: "syntax error",
        })
        .collect();
    check_typed("concrete-pure-methods", &programs);
}

#[test]
fn implemented_interface_methods_agree_with_verilator() {
    // "Each pure virtual method from an interface class shall have a
    // virtual method implementation in order to be implemented by a
    // non-abstract class. When an interface class is implemented by a
    // class, the required implementations of interface class methods may
    // be provided by inherited virtual method implementations" (§8.26).
    // "An inherited non-virtual method does not provide an implementation
    // for a method of an implemented interface class" (§8.26.2), a virtual
    // class may implement an interface class in part (§8.26.7), and "A
    // subclass implicitly implements all of the interface classes
    // implemented by its superclass" (§8.26). Verilator 5.054 gives the
    // same verdicts, its report at the class where the resolver's is at
    // the interface class in the clause. Icarus Verilog 13.0 reads no
    // class.
    let missing = |class: &str, interface: &str, name: &str| {
        format!("Class '{class}' implements '{interface}' but is missing implementation for '{name}' (IEEE 1800-2023 8.26)")
    };
    let extended = |class: &str, base: &str, name: &str| {
        format!("Class '{class}' extends '{base}' but is missing implementation for '{name}' (IEEE 1800-2023 8.26)")
    };
    let no_method = |class: &str, interface: &str, name: &str| {
        format!("`{class}` implements `{interface}` and has no method `{name}`; each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it (§8.26)")
    };
    let not_virtual = |class: &str, interface: &str| {
        format!("`{class}` implements `{interface}` and `f` is not a virtual method in it; each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it, and the keyword `virtual` shall be used unless the virtual method is inherited (§8.26)")
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_class_without_the_method",
            "interface class I; pure virtual function bit f(); endclass\nclass C implements I; endclass\nmodule top; endmodule\n",
            &[&missing("C", "I", "f")],
            &[&no_method("C", "I", "f")],
        ),
        (
            "a_class_without_the_task",
            "interface class I; pure virtual task t(int a); endclass\nclass C implements I; endclass\nmodule top; endmodule\n",
            &[&missing("C", "I", "t")],
            &[&no_method("C", "I", "t")],
        ),
        (
            "each_method_reported_once",
            "interface class I; pure virtual function bit f(); pure virtual task t(); endclass\nclass C implements I; endclass\nmodule top; endmodule\n",
            &[&missing("C", "I", "f"), &missing("C", "I", "t")],
            &[&no_method("C", "I", "f"), &no_method("C", "I", "t")],
        ),
        (
            "a_class_inheriting_a_method_that_is_not_virtual",
            "interface class IntfClass; pure virtual function void f(); endclass\nclass BaseClass; function void f(); $display(\"Called BaseClass::f()\"); endfunction endclass\nclass ExtClass extends BaseClass implements IntfClass; endclass\nmodule top; ExtClass e; endmodule\n",
            &[&missing("ExtClass", "IntfClass", "f")],
            &[&not_virtual("ExtClass", "IntfClass")],
        ),
        (
            "the_example_of_the_clause",
            "interface class IntfClass;\n  pure virtual function bit funcA();\n  pure virtual function bit funcB();\nendclass\nvirtual class ClassA implements IntfClass;\n  virtual function bit funcA();\n    return (1);\n  endfunction\n  pure virtual function bit funcB();\nendclass\nclass ClassB extends ClassA;\n  virtual function bit funcB();\n    return (1);\n  endfunction\nendclass\nmodule top; ClassB b; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_inheriting_the_implementation",
            "interface class IntfClass; pure virtual function bit funcBase(); pure virtual function bit funcExt(); endclass\nclass BaseClass; virtual function bit funcBase(); return (1); endfunction endclass\nclass ExtClass extends BaseClass implements IntfClass; virtual function bit funcExt(); return (0); endfunction endclass\nmodule top; ExtClass e; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_subclass_of_a_class_that_implements",
            "interface class A; pure virtual function bit f(); endclass\nclass B implements A; virtual function bit f(); return (1); endfunction endclass\nclass C extends B; endclass\nmodule top; C c; endmodule\n",
            &[],
            &[],
        ),
        (
            "an_implementation_through_an_extern_prototype",
            "interface class I; pure virtual function bit f(); endclass\nclass C implements I; extern virtual function bit f(); endclass\nfunction bit C::f(); return (1); endfunction\nmodule top; endmodule\n",
            &[],
            &[],
        ),
        (
            "the_methods_an_interface_class_inherits",
            "interface class I1; pure virtual function bit f(); endclass\ninterface class I2 extends I1; pure virtual function bit g(); endclass\nclass C implements I2; virtual function bit f(); return (1); endfunction endclass\nmodule top; endmodule\n",
            &[&missing("C", "I2", "g")],
            &[&no_method("C", "I2", "g")],
        ),
        (
            "each_interface_class_of_the_clause",
            "interface class I1; pure virtual function bit f(); endclass\ninterface class I2; pure virtual function bit g(); endclass\nclass C implements I1, I2; virtual function bit f(); return (1); endfunction endclass\nmodule top; endmodule\n",
            &[&missing("C", "I2", "g")],
            &[&no_method("C", "I2", "g")],
        ),
        (
            "an_interface_class_named_through_a_typedef",
            "interface class I; pure virtual function bit f(); endclass\ntypedef I Alias;\nclass C implements Alias; endclass\nmodule top; endmodule\n",
            &[&missing("C", "I", "f")],
            &[&no_method("C", "I", "f")],
        ),
        (
            "a_class_that_extends_a_virtual_class_holding_the_prototype",
            "interface class I; pure virtual function bit f(); endclass\nvirtual class B implements I; pure virtual function bit f(); endclass\nclass C extends B; endclass\nmodule top; endmodule\n",
            &[&extended("C", "B", "f")],
            &["`C` implements `I` through the base class `B` and is not virtual, and `f` is a pure virtual method prototype in it; each pure virtual method of an interface class shall have a virtual method implementation in order to be implemented by a non-abstract class (§8.26)"],
        ),
        (
            "a_class_whose_base_class_lacks_the_method",
            "interface class I; pure virtual function bit f(); endclass\nclass B implements I; endclass\nclass C extends B; endclass\nmodule top; endmodule\n",
            &[&missing("B", "I", "f")],
            &[&no_method("B", "I", "f")],
        ),
        (
            "a_class_that_names_the_interface_class_again",
            "interface class I; pure virtual function bit f(); endclass\nclass B implements I; endclass\nclass C extends B implements I; endclass\nmodule top; endmodule\n",
            &[&missing("B", "I", "f"), &missing("C", "I", "f")],
            &[&no_method("B", "I", "f"), &no_method("C", "I", "f")],
        ),
        (
            "a_virtual_class_then_an_explicit_clause",
            "interface class I; pure virtual function bit f(); endclass\nvirtual class B implements I; pure virtual function bit f(); endclass\nclass C extends B implements I; endclass\nmodule top; endmodule\n",
            &[&extended("C", "B", "f"), &missing("C", "I", "f")],
            &["`C` implements `I` and is not virtual, and `f` is a pure virtual method prototype in it; each pure virtual method of an interface class shall have a virtual method implementation in order to be implemented by a non-abstract class (§8.26)"],
        ),
        (
            "a_pure_prototype_in_a_class_that_is_not_virtual",
            "interface class I; pure virtual function bit f(); endclass\nclass C implements I; pure virtual function bit f(); endclass\nmodule top; endmodule\n",
            &["Illegal to have 'pure virtual' in non-virtual class (IEEE 1800-2023 8.21)"],
            &["`C` implements `I` and is not virtual, and `f` is a pure virtual method prototype in it; each pure virtual method of an interface class shall have a virtual method implementation in order to be implemented by a non-abstract class (§8.26)"],
        ),
        (
            "a_method_that_overrides_an_inherited_virtual_one_without_the_keyword",
            "interface class I; pure virtual function bit f(); endclass\nclass B; virtual function bit f(); return (1); endfunction endclass\nclass C extends B implements I; function bit f(); return (0); endfunction endclass\nmodule top; endmodule\n",
            &[],
            &[],
        ),
        (
            "one_method_of_two_interface_classes",
            "interface class IntfBase1; pure virtual function bit funcBase(); endclass\ninterface class IntfBase2; pure virtual function bit funcBase(); endclass\nvirtual class ClassBase; pure virtual function bit funcBase(); endclass\nclass ClassExt extends ClassBase implements IntfBase1, IntfBase2;\n  virtual function bit funcBase();\n    return (0);\n  endfunction\nendclass\nmodule top; ClassExt e; endmodule\n",
            &[],
            &[],
        ),
        (
            // Verilator reports the collision of the name (§8.26.6.2) and
            // not what the virtual class lacks (§8.26.7).
            "a_virtual_class_of_two_interface_classes_declaring_one_method",
            "interface class I1; pure virtual function bit f(); endclass\ninterface class I2; pure virtual function bit f(); endclass\nvirtual class V implements I1, I2; endclass\nmodule top; endmodule\n",
            &["Class 'V' implements 'I2' but missing inheritance conflict resolution for 'f' (IEEE 1800-2023 8.26.6.2)"],
            &[
                "`V` implements `I1` and has neither a virtual method implementation of `f` nor a pure virtual method prototype of it; a virtual class shall define or inherit a pure virtual method prototype or a virtual method implementation for each pure virtual method of each interface class it implements (§8.26, §8.26.7)",
                "`V` implements `I2` and has neither a virtual method implementation of `f` nor a pure virtual method prototype of it; a virtual class shall define or inherit a pure virtual method prototype or a virtual method implementation for each pure virtual method of each interface class it implements (§8.26, §8.26.7)",
            ],
        ),
    ];
    check_with_verilator("implemented-interface-methods", programs);
}

#[test]
fn implemented_interface_methods_follow_the_standard_where_verilator_differs() {
    // "The keyword virtual shall be used unless the virtual method is
    // inherited" (§8.26), so an implementation written without it provides
    // none, and a property of the name is no method. "When an interface
    // class is implemented by a virtual class, the virtual class must do
    // one of the following for each interface class method prototype:
    // Provide a method implementation; Re-declare the method prototype
    // with the pure qualifier" (§8.26.7). Verilator 5.054 reads each of
    // these programs, and reads no parameterized interface class for its
    // methods. Icarus Verilog 13.0 reads no class.
    let neither = |class: &str, interface: &str| {
        format!("`{class}` implements `{interface}` and has neither a virtual method implementation of `f` nor a pure virtual method prototype of it; a virtual class shall define or inherit a pure virtual method prototype or a virtual method implementation for each pure virtual method of each interface class it implements (§8.26, §8.26.7)")
    };
    let not_virtual = |class: &str, interface: &str, name: &str| {
        format!("`{class}` implements `{interface}` and `{name}` is not a virtual method in it; each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it, and the keyword `virtual` shall be used unless the virtual method is inherited (§8.26)")
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "an_implementation_that_is_not_virtual",
            "interface class I; pure virtual function bit f(); endclass\nclass C implements I; function bit f(); return (1); endfunction endclass\nmodule top; endmodule\n",
            &[],
            &[&not_virtual("C", "I", "f")],
        ),
        (
            "an_implementation_whose_return_type_is_a_type_of_the_interface_class",
            "interface class A; typedef int t1_t; pure virtual function t1_t a(); endclass\nclass D implements A; function A::t1_t a(); return 1; endfunction endclass\nmodule top; D d; int y; initial y = d.a(); endmodule\n",
            &[],
            &[&not_virtual("D", "A", "a")],
        ),
        (
            "a_property_of_the_name",
            "interface class I; pure virtual function bit f(); endclass\nclass C implements I; int f; endclass\nmodule top; endmodule\n",
            &[],
            &["`C` implements `I` and has no method `f`; each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it (§8.26)"],
        ),
        (
            "a_parameterized_interface_class",
            "interface class PutImp #(type PUT_T = logic); pure virtual function void put(PUT_T a); endclass\nclass Fifo #(type T = logic) implements PutImp #(T); endclass\nmodule top; endmodule\n",
            &[],
            &["`Fifo` implements `PutImp` and has no method `put`; each pure virtual method of an interface class shall have a virtual method implementation in a class that implements it (§8.26)"],
        ),
        (
            "a_virtual_class_that_neither_implements_nor_redeclares",
            "interface class I; pure virtual function bit f(); endclass\nvirtual class V implements I; endclass\nmodule top; endmodule\n",
            &[],
            &[&neither("V", "I")],
        ),
        (
            "a_virtual_class_with_a_method_that_is_not_virtual",
            "interface class I; pure virtual function bit f(); endclass\nvirtual class V implements I; function bit f(); return (1); endfunction endclass\nmodule top; endmodule\n",
            &[],
            &[&neither("V", "I")],
        ),
        (
            "a_virtual_class_completed_by_the_class_derived_from_it",
            "interface class I; pure virtual function bit f(); endclass\nvirtual class V implements I; endclass\nclass C extends V; virtual function bit f(); return (1); endfunction endclass\nmodule top; C c; endmodule\n",
            &[],
            &[&neither("V", "I")],
        ),
    ];
    check_with_verilator("implemented-interface-standard", programs);
}

#[test]
fn inherited_interface_class_names_that_collide_follow_the_standard_where_verilator_differs() {
    // "The subclass shall provide parameter and/or type declarations that
    // override all such name collisions" (§8.26.6.2), and there is no
    // diamond between specializations (§8.26.6.3). Verilator 5.054 lints
    // each of these programs, the ones the standard refuses too. Icarus
    // Verilog 13.0 reads no class.
    const PUT_GET: &str = concat!(
        "interface class PutImp #(type T = logic); pure virtual function void put(T a); endclass\n",
        "interface class GetImp #(type T = logic); pure virtual function T get(); endclass\n",
    );
    let overridden = format!(
        "{PUT_GET}interface class PutGet #(type TYPE = logic) extends PutImp #(TYPE), GetImp #(TYPE); typedef TYPE T; endclass\nmodule top; endmodule\n"
    );
    let collides = format!(
        "{PUT_GET}interface class PutGet #(type TYPE = logic) extends PutImp #(TYPE), GetImp #(TYPE); endclass\nmodule top; endmodule\n"
    );
    let diamond = |parameter: &str| {
        format!(
            "interface class B #(type T = int); endclass\ninterface class E1 extends B #(bit); endclass\ninterface class E2 extends B #({parameter}); endclass\ninterface class E3 extends E1, E2; endclass\nmodule top; endmodule\n"
        )
    };
    let same = diamond("bit");
    let different = diamond("logic");
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        ("a_parameter_overridden", &overridden, &[], &[]),
        (
            "a_parameter_of_two_interface_classes",
            &collides,
            &[],
            &["`PutGet` inherits `T` from interface class `PutImp` and from interface class `GetImp`"],
        ),
        ("a_diamond", &same, &[], &[]),
        (
            "two_specializations",
            &different,
            &[],
            &["`E3` inherits `T` from two specializations of interface class `B`"],
        ),
        (
            "a_type_and_a_method",
            "interface class A; typedef int t; endclass\ninterface class B; pure virtual function void t(); endclass\ninterface class C extends A, B; endclass\nmodule top; endmodule\n",
            &[],
            &["`C` inherits `t` from interface class `A` and from interface class `B`"],
        ),
    ];
    check_with_verilator("inherited-interface-names", programs);
}

#[test]
fn inherited_interface_names_through_a_typedef_a_class_and_a_dimensioned_type_follow_the_standard_where_verilator_differs(
) {
    // There is no diamond between specializations of an interface class that
    // differ in what a typedef, a class or a dimensioned type gives a
    // parameter (§8.26.6.3, §6.18, §8.25.1), so the parameter and the type
    // of both are inherited and shall be overridden (§8.26.6.2). Verilator
    // 5.054 lints each of these programs, the ones the standard refuses too.
    // Icarus Verilog 13.0 reads no class.
    const BASE: &str = "interface class Base #(type T = int); typedef int t; endclass\n";
    let diamond = |declarations: &str, first: &str, second: &str| {
        format!(
            "{declarations}{BASE}interface class E1 extends Base{first}; endclass\ninterface class E2 extends Base{second}; endclass\ninterface class E3 extends E1, E2; endclass\nmodule top; endmodule\n"
        )
    };
    fn refused_in(
        class: &'static str,
        name: &'static str,
        program: String,
    ) -> (&'static str, String, Vec<String>) {
        let collides = |member: &str| {
            format!(
                "`{class}` inherits `{member}` from two specializations of interface class `Base`, and declares no parameter or type `{member}` to override them (§8.26.6.2, §8.26.6.3)"
            )
        };
        (name, program, vec![collides("T"), collides("t")])
    }
    let refused = |name: &'static str, program: String| refused_in("E3", name, program);
    fn accepted(name: &'static str, program: String) -> (&'static str, String, Vec<String>) {
        (name, program, Vec::new())
    }
    let programs = [
        refused(
            "a_typedef",
            diamond("typedef int TI; typedef bit TB;\n", "#(TI)", "#(TB)"),
        ),
        refused(
            "a_typedef_and_a_keyword",
            diamond("typedef int TI;\n", "#(TI)", "#(bit)"),
        ),
        refused(
            "a_chain_of_typedefs",
            diamond(
                "typedef int TI; typedef TI TA; typedef bit TB;\n",
                "#(TA)",
                "#(TB)",
            ),
        ),
        refused(
            "a_typedef_in_a_package",
            diamond(
                "package pk; typedef int TI; typedef bit TB; endpackage\n",
                "#(pk::TI)",
                "#(pk::TB)",
            ),
        ),
        refused(
            "a_class",
            diamond("class C; endclass\nclass D; endclass\n", "#(C)", "#(D)"),
        ),
        refused(
            "a_class_and_a_keyword",
            diamond("class C; endclass\n", "#(C)", "#(int)"),
        ),
        refused(
            "a_class_specialization",
            diamond(
                "class C #(type X = int); endclass\n",
                "#(C #(bit))",
                "#(C #(logic))",
            ),
        ),
        refused(
            "a_typedef_of_a_class",
            diamond(
                "class C; endclass\nclass D; endclass\ntypedef C CA; typedef D CB;\n",
                "#(CA)",
                "#(CB)",
            ),
        ),
        refused(
            "a_packed_dimension",
            diamond("", "#(logic [1:0])", "#(logic [3:0])"),
        ),
        refused(
            "a_packed_array_and_a_vector",
            diamond("", "#(logic [1:0])", "#(logic)"),
        ),
        refused(
            "a_typedef_of_a_packed_array",
            diamond(
                "typedef logic [1:0] L2; typedef logic [3:0] L4;\n",
                "#(L2)",
                "#(L4)",
            ),
        ),
        refused(
            "a_typedef_of_an_unpacked_array",
            diamond(
                "typedef int IA2 [2]; typedef int IA3 [3];\n",
                "#(IA2)",
                "#(IA3)",
            ),
        ),
        refused(
            "a_struct",
            diamond(
                "typedef struct {int a;} s1; typedef struct {int a;} s2;\n",
                "#(s1)",
                "#(s2)",
            ),
        ),
        refused(
            "an_enum",
            diamond(
                "typedef enum {A1, A2} e1; typedef enum {B1, B2} e2;\n",
                "#(e1)",
                "#(e2)",
            ),
        ),
        accepted(
            "one_type_through_a_typedef",
            diamond("typedef int TI;\n", "#(TI)", "#(int)"),
        ),
        accepted(
            "one_class_through_a_typedef",
            diamond(
                "package pk; class C; endclass typedef C CA; endpackage\nimport pk::C;\n",
                "#(C)",
                "#(pk::CA)",
            ),
        ),
        accepted(
            "one_packed_array",
            diamond("", "#(logic [1:0])", "#(reg [1:0])"),
        ),
        refused_in(
            "B",
            "a_specialization_of_a_generic_interface_class",
            concat!(
                "interface class Base #(type T = int); typedef int t; endclass\n",
                "interface class B #(type U = int) extends Base#(U), Base#(bit); endclass\n",
                "interface class C extends B#(logic); endclass\n",
                "module top; endmodule\n",
            )
            .to_owned(),
        ),
        (
            "the_specialization_of_a_generic_interface_class_that_inherits_one",
            concat!(
                "interface class Base #(type T = int); typedef int t; endclass\n",
                "interface class B #(type U = int) extends Base#(U), Base#(bit); endclass\n",
                "interface class C extends B#(bit); endclass\n",
                "module top; endmodule\n",
            )
            .to_owned(),
            Vec::new(),
        ),
    ];
    check_with_verilator_by(
        "inherited-interface-specializations",
        programs
            .into_iter()
            .map(|(name, program, ours)| (name, program, Vec::<String>::new(), ours)),
        verilator,
    );
}

#[test]
fn a_collision_in_a_used_specialization_of_an_interface_class_follows_the_standard_where_verilator_differs(
) {
    // A specialization of a generic interface class that inherits a name
    // from two specializations of a base shall override it, whoever names
    // that specialization (§8.26.6.2, §8.26.6.3): a handle, a typedef, an
    // `implements` clause, the specialization of a generic class that
    // implements it, and an instantiation of the module the classes are
    // declared in (§6.20.3). Verilator 5.054 lints each of these programs,
    // the ones the standard refuses too. Icarus Verilog 13.0 reads no class.
    const BASES: &str = concat!(
        "interface class Base #(type T = int); typedef int t; endclass\n",
        "interface class B #(type U = int) extends Base#(U), Base#(bit); endclass\n",
    );
    let collides = |class: &str, member: &str| {
        format!(
            "`{class}` inherits `{member}` from two specializations of interface class `Base`, and declares no parameter or type `{member}` to override them (§8.26.6.2, §8.26.6.3)"
        )
    };
    let of_b = || vec![collides("B", "T"), collides("B", "t")];
    let in_top = |body: &str| format!("{BASES}module top; {body} endmodule\n");
    let programs = [
        (
            "a_handle",
            in_top("B#(logic) b;"),
            of_b(),
        ),
        (
            "the_default_specialization",
            in_top("B b;"),
            of_b(),
        ),
        ("a_legal_specialization", in_top("B#(bit) b;"), Vec::new()),
        (
            "a_typedef",
            format!("{BASES}typedef B#(logic) BL;\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "an_implements_clause",
            format!("{BASES}class D implements B#(logic); endclass\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "an_implements_clause_naming_the_legal_specialization",
            format!("{BASES}class D implements B#(bit); endclass\nmodule top; endmodule\n"),
            Vec::new(),
        ),
        (
            "two_implemented_specializations",
            format!("{BASES}class D implements B#(bit), B#(logic); endclass\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "two_implemented_specializations_reversed",
            format!("{BASES}class D implements B#(logic), B#(bit); endclass\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "an_actual_of_an_implemented_interface",
            format!("{BASES}interface class W #(type X=int); endclass\nclass D implements W#(B#(logic)); endclass\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "a_typedef_in_an_implemented_interface",
            format!("{BASES}interface class W #(type X=int); typedef B#(X) Alias; endclass\nclass D implements W#(logic); endclass\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "a_generic_class_implementing_it_through_its_parameter",
            format!(
                "{BASES}class D #(type V = int) implements B#(V); endclass\nmodule top; D#(logic) d; endmodule\n"
            ),
            of_b(),
        ),
        (
            "type_reference_in_a_typedef",
            in_top("typedef type(B#(logic)) Alias; Alias h;"),
            of_b(),
        ),
        (
            "type_reference_in_an_implemented_interface",
            format!("{BASES}interface class W #(type X=int); endclass\nclass D implements W#(type(B#(logic))); endclass\nmodule top; endmodule\n"),
            of_b(),
        ),
        (
            "instance_value_through_both_arms",
            String::from("interface class Base #(int V=0); typedef int t; endclass\nmodule m #(int P=0);\ninterface class L extends Base#(P); endclass\ninterface class R extends Base#(0); endclass\ninterface class E extends L, R; endclass\nendmodule\nmodule top; m #(1) u(); endmodule\n"),
            vec![collides("E", "V"), collides("E", "t")],
        ),
        (
            "an_instantiation_of_the_module",
            format!(
                "{BASES}module m #(type P = int);\n  interface class E1 extends Base#(P); endclass\n  interface class E2 extends Base#(bit); endclass\n  interface class E3 extends E1, E2; endclass\nendmodule\nmodule top; m #(.P(logic)) u(); endmodule\n"
            ),
            vec![collides("E3", "T"), collides("E3", "t")],
        ),
    ];
    check_with_verilator_by(
        "used-interface-specializations",
        programs
            .into_iter()
            .map(|(name, program, ours)| (name, program, Vec::<String>::new(), ours)),
        verilator,
    );
}

#[test]
fn interface_class_disagreements_with_verilator_follow_the_standard() {
    // An interface class shall not be nested within another class, and a
    // nested class and a method that is not pure virtual shall not be
    // declared in it (§8.26), which Verilator 5.054 reads. An interface
    // class inherits the members of every interface class it extends
    // (§8.26), where Verilator reports a method of a later base. An
    // interface class may not extend a class or implement an interface
    // class (§8.26.2), and neither an interface class nor a class extends or
    // implements a type parameter (§8.26.4), which Verilator reads. A method
    // of an interface class is `pure virtual method_prototype ;` with no
    // qualifier of a class item (§8.26, Syntax 8-3), where Verilator reads
    // `local`.
    let only = "an interface class shall only contain pure virtual methods, type declarations and parameter declarations (§8.26)";
    let method =
        "a method of an interface class is `pure virtual method_prototype ;` (§8.26, Syntax 8-3)";
    let parameter = "`T` is a type parameter; a class shall not implement a type parameter, nor shall an interface class extend one, even if it resolves to an interface class (§8.26.4)";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "an_interface_class_nested_in_a_class",
            "class Outer; interface class Inner; endclass endclass\nmodule top; Outer o; endmodule\n",
            &[],
            &["interface class `Inner` is nested in class `Outer`; an interface class shall not be nested within another class (§8.26)"],
        ),
        (
            "a_class_nested_in_an_interface_class",
            "interface class A; class Inner; int z; endclass endclass\nmodule top; A a; endmodule\n",
            &[],
            &["`Inner` is a class nested in interface class `A`; a nested class shall not be declared in an interface class (§8.26)"],
        ),
        (
            "a_constructor_of_an_interface_class",
            "interface class A; function new(); endfunction endclass\nmodule top; A a; endmodule\n",
            &[],
            &[&format!("`new` is a method of interface class `A` that is not pure virtual; {only}")],
        ),
        (
            "a_method_of_a_later_base",
            "interface class A; pure virtual function int a(); endclass\ninterface class B; pure virtual function int b(); endclass\ninterface class C extends A, B; endclass\nmodule top; C c; int y; initial y = c.a() + c.b(); endmodule\n",
            &["Class method 'b' not found in class 'C'"],
            &[],
        ),
        (
            "a_method_inherited_through_two_later_bases",
            concat!(
                "interface class B1; pure virtual function int b1(); endclass\n",
                "interface class B2; pure virtual function int b2(); endclass\n",
                "interface class M extends B1, B2; endclass\n",
                "interface class A0; pure virtual function int a0(); endclass\n",
                "interface class C extends A0, M; endclass\n",
                "module top; C c; int y; initial y = c.b2(); endmodule\n",
            ),
            &["Class method 'b2' not found in class 'C'"],
            &[],
        ),
        (
            "an_interface_class_extending_a_class",
            "class D; int d; endclass\ninterface class E extends D; endclass\nmodule top; E e; endmodule\n",
            &[],
            &["`D` is a class, not an interface class; an interface class may extend interface classes only (§8.26.2)"],
        ),
        (
            "an_interface_class_implementing_an_interface_class",
            "interface class A; endclass\ninterface class F implements A; endclass\nmodule top; F f; endmodule\n",
            &[],
            &["interface class `F` implements `A`; an interface class may extend interface classes but may not implement one (§8.26.2)"],
        ),
        (
            "a_class_implementing_a_type_parameter",
            "interface class A; endclass\nclass D #(type T = A) implements T; endclass\nmodule top; D d; endmodule\n",
            &[],
            &[parameter],
        ),
        (
            "an_interface_class_extending_a_type_parameter",
            "interface class A; endclass\ninterface class E #(type T = A) extends T; endclass\nmodule top; E e; endmodule\n",
            &[],
            &[parameter],
        ),
        (
            "a_pure_virtual_method_with_a_visibility",
            "interface class A; pure virtual local function int l(); endclass\nmodule top; A a; endmodule\n",
            &[],
            &[&format!("`l` is a method of interface class `A` written `pure virtual local`; {method}")],
        ),
    ];
    check_with_verilator("interface-class-disagreements", programs);
}

/// An object of an abstract class shall not be constructed directly
/// (IEEE 1800 §8.21), and an object of an interface class neither
/// (§8.26.5): by a `new` and a `new(...)` without a class name, which
/// construct an object of the class their context names (§8.7), and by a
/// typed constructor call `C::new`, which constructs an object of the
/// class its scope names (§8.8). Verilator 5.054 refuses the same forms
/// wherever the abstract class is named, in a generic class for each
/// specialization that gives one, and reads a class derived from an
/// abstract class constructed, its constructor calling `super.new()`, an
/// array allocation, a shallow copy and a typed call of a class that is
/// not abstract. Icarus Verilog 13.0 reads no class.
#[test]
fn objects_of_abstract_classes_are_not_constructed_as_verilator_refuses_them() {
    let virtual_problem = |text: &str| {
        format!(
            "`new` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21) ({text})"
        )
    };
    let interface_problem = |text: &str| {
        format!(
            "`new` constructs an object of the interface class `I`; an object of an interface class shall not be constructed (§8.26.5) ({text})"
        )
    };
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let typed_interface = |written: &str| {
        format!(
            "`{written}` constructs an object of the interface class `I`; an object of an interface class shall not be constructed (§8.26.5, §8.8) ({written})"
        )
    };
    let refused = "Illegal to call 'new' using an abstract virtual class";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_virtual_class_in_a_declaration",
            "virtual class V; endclass\nmodule top; V v = new; endmodule\n",
            &[refused],
            &[&virtual_problem("v = new")],
        ),
        (
            "an_interface_class_in_an_assignment",
            "interface class I; endclass\nmodule top; I i; initial i = new(); endmodule\n",
            &[refused],
            &[&interface_problem("i = new()")],
        ),
        (
            "a_virtual_class_through_a_typedef",
            "virtual class V; endclass\ntypedef V T;\nmodule top; T t = new; endmodule\n",
            &[refused],
            &[&virtual_problem("t = new")],
        ),
        (
            "an_interface_class_through_a_member_of_a_handle",
            "interface class I; endclass\nclass H; I i; endclass\nmodule top; H h; initial h.i = new; endmodule\n",
            &[refused],
            &[&interface_problem("h.i = new")],
        ),
        (
            "a_virtual_class_through_an_element_of_an_array",
            "virtual class V; endclass\nmodule top; V v[2]; initial v[1] = new; endmodule\n",
            &[refused],
            &[&virtual_problem("v[1] = new")],
        ),
        (
            "an_interface_class_through_its_package",
            "package pk; interface class I; endclass endpackage\nmodule top; pk::I i = new; endmodule\n",
            &[refused],
            &[&interface_problem("i = new")],
        ),
        (
            "a_parameterized_virtual_class",
            "virtual class V #(int P = 1); endclass\nmodule top; V#(2) v = new; endmodule\n",
            &[refused],
            &[&virtual_problem("v = new")],
        ),
        (
            "a_virtual_class_extending_a_virtual_class",
            "virtual class A; endclass\nvirtual class B extends A; endclass\nmodule top; B b = new; endmodule\n",
            &[refused],
            &[
                "`new` constructs an object of the virtual class `B`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21) (b = new)",
            ],
        ),
        (
            "a_nested_virtual_class",
            "class Outer; virtual class Inner; endclass endclass\nmodule top; Outer::Inner i = new; endmodule\n",
            &[refused],
            &[
                "`new` constructs an object of the virtual class `Inner`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21) (i = new)",
            ],
        ),
        (
            "a_virtual_class_with_a_local_constructor",
            "virtual class V; local function new(); endfunction endclass\nmodule top; V v = new; endmodule\n",
            &["'new' is hidden as 'local' within this context", refused],
            &[&virtual_problem("v = new")],
        ),
        (
            "a_typed_constructor_call_of_a_virtual_class",
            "virtual class V; endclass\nmodule top; V v; initial v = V::new; endmodule\n",
            &[refused],
            &[&typed_virtual("V::new")],
        ),
        (
            "a_typed_constructor_call_of_an_interface_class",
            "interface class I; endclass\nmodule top; I i; initial i = I::new(); endmodule\n",
            &[refused],
            &[&typed_interface("I::new")],
        ),
        (
            "a_typed_constructor_call_through_a_typedef",
            "package pk; interface class I; endclass endpackage\ntypedef pk::I T;\nmodule top; T t; initial t = T::new(); endmodule\n",
            &[refused],
            &[&typed_interface("T::new")],
        ),
        (
            "a_typed_constructor_call_through_its_package",
            "package pk; virtual class V; endclass endpackage\nmodule top; pk::V v; initial v = pk::V::new(); endmodule\n",
            &[refused],
            &[&typed_virtual("pk::V::new")],
        ),
        (
            "a_typed_constructor_call_of_a_parameterized_virtual_class",
            "virtual class V #(int P = 1); endclass\nmodule top; V#(2) v; initial v = V#(2)::new(); endmodule\n",
            &[refused],
            &[&typed_virtual("V#(2)::new")],
        ),
        (
            "a_virtual_class_given_to_a_type_parameter",
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); T item = new; endclass\nmodule top; Box#(V) b = new; endmodule\n",
            &[refused],
            &[&virtual_problem("item = new")],
        ),
        (
            "an_interface_class_given_to_a_type_parameter_by_default",
            "interface class I; endclass\nclass Box #(type T = I); T item = new; endclass\nmodule top; Box b = new; endmodule\n",
            &[refused],
            &[&interface_problem("item = new")],
        ),
        (
            "a_class_derived_from_a_virtual_class",
            "virtual class V; function new(); endfunction endclass\nclass D extends V; function new(); super.new(); endfunction endclass\nmodule top; D d = new; V v; initial begin v = d; d = D::new(); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_derived_from_a_virtual_class_with_implicit_constructors",
            "virtual class V; endclass\nclass D extends V; endclass\nmodule top; D d = new; initial $display(d); endmodule\n",
            &[],
            &[],
        ),
        (
            "an_array_allocation_and_a_shallow_copy",
            "virtual class V; endclass\ninterface class I; endclass\nmodule top; V v[]; V a; V b = new a; I i[]; initial begin v = new[3]; a = new b; i = new[2]; end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_of_a_class_that_is_not_abstract",
            "class C; function new(); endfunction endclass\nmodule top; C c = C::new; initial c = C::new(); endmodule\n",
            &[],
            &[],
        ),
    ];
    check_with_verilator("abstract-class-construction", programs);
}

#[test]
fn an_abstract_class_constructed_in_its_class_follows_the_standard() {
    // An object of an abstract class shall not be constructed directly
    // (IEEE 1800 §8.21): also by a `new` written in the abstract class
    // itself and in a class derived from it, which Verilator 5.054 reads.
    let virtual_problem = |text: &str| {
        format!(
            "`new` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21) ({text})"
        )
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_new_in_the_abstract_class",
            "virtual class V; function V make(); V v = new; return v; endfunction endclass\nmodule top; endmodule\n",
            &[],
            &[&virtual_problem("v = new")],
        ),
        (
            "a_new_in_a_class_derived_from_the_abstract_class",
            "virtual class V; endclass\nclass D extends V; function void f(); V v; v = new; endfunction endclass\nmodule top; endmodule\n",
            &[],
            &[&virtual_problem("v = new")],
        ),
        (
            "a_typed_constructor_call_in_a_class_derived_from_the_abstract_class",
            "virtual class V; endclass\nclass D extends V; function void f(); V v; v = V::new(); endfunction endclass\nmodule top; D d = new; endmodule\n",
            &[],
            &[
                "`V::new` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) (V::new)",
            ],
        ),
    ];
    check_with_verilator("abstract-class-construction-disagreements", programs);
}

#[test]
fn names_after_a_type_parameter_agree_with_verilator() {
    // The names written after `::` after a type parameter of a generic
    // class, or of a module, are read from the class each specialization or
    // instantiation used gives the parameter (IEEE 1800 §8.25, §6.20.3), as
    // they are after the name of a class: `T::new` constructs an object of
    // that class (§8.8), which shall not be abstract (§8.21, §8.26.5) and
    // whose constructor is called under §8.18; a class parameter, a static
    // member, a nested class and a member inherited from a base are reached
    // (§8.25.1), a member that is not static is reported (§8.10), and one
    // the class lacks. Verilator 5.054 reads and refuses the same programs.
    // Icarus Verilog 13.0 reads no class.
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let typed_interface = |written: &str| {
        format!(
            "`{written}` constructs an object of the interface class `I`; an object of an interface class shall not be constructed (§8.26.5, §8.8) ({written})"
        )
    };
    let refused = "Illegal to call 'new' using an abstract virtual class";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_typed_constructor_call_through_a_type_parameter",
            "class C; endclass\nclass Box #(type T = C); T item; function void make(); item = T::new(); endfunction endclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_without_an_argument_list",
            "class C; endclass\nclass Box #(type T = C); T item; function void make(); item = T::new; endfunction endclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_in_the_default_specialization",
            "class C; endclass\nclass Box #(type T = C); T item; function void make(); item = T::new(); endfunction endclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_with_a_named_argument",
            "class C; int x; function new(int y); x = y; endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(.y(2)); $display(item.x); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_virtual_class_given_to_the_type_parameter",
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); T item; function void make(); item = T::new(); endfunction endclass\nmodule top; Box#(V) b = new; initial b.make(); endmodule\n",
            &[refused],
            &[&typed_virtual("T::new")],
        ),
        (
            "an_interface_class_given_to_the_type_parameter",
            "interface class I; endclass\nclass C; endclass\nclass Box #(type T = C); T item; function void make(); item = T::new(); endfunction endclass\nmodule top; Box#(I) b = new; initial b.make(); endmodule\n",
            &[refused],
            &[&typed_interface("T::new")],
        ),
        (
            "two_specializations_one_of_which_gives_a_virtual_class",
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box#(C) a = new; Box#(V) b = new; initial begin a.make(); b.make(); end endmodule\n",
            &[refused],
            &[&typed_virtual("T::new")],
        ),
        (
            "a_constructor_declared_local_in_the_class_given",
            "class C; local function new(); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["'new' is hidden as 'local' within this context"],
            &[
                "`new` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (T::new)",
            ],
        ),
        (
            "a_constructor_declared_protected_in_the_class_given",
            "class C; protected function new(); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["'new' is hidden as 'protected' within this context"],
            &[
                "`new` is `protected` in the class `C`, so it is read in that class and in a class derived from it, and this name is written in the class `Box` (T::new)",
            ],
        ),
        (
            "a_named_argument_the_constructor_does_not_declare",
            "class C; function new(int y); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::new(.zzz(2)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["No such argument 'zzz' in call to function 'new'"],
            &["argument `zzz` is not declared by `new`"],
        ),
        (
            "a_built_in_type_given_to_the_type_parameter",
            "class Box #(type T = int);\n  function void make(); T item; item = T::new(); endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
            &["dotted expressions in parameters"],
            &[
                "`T` is `int`, which is not a scope; `::` needs a package, a type or a class (T::new)",
            ],
        ),
        (
            "a_class_parameter_after_the_type_parameter",
            "class C; parameter P = 3; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::P; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_static_property_after_the_type_parameter",
            "class C; static int S = 1; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::S; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "the_type_of_a_static_property_uses_the_actual_class_arguments",
            "class A; int a; endclass\nclass B; int b; endclass\nclass C #(type U = A); static U obj; endclass\nclass Box #(type T = C#(B));\n  function int read(); return T::obj.b; endfunction\nendclass\nmodule top; Box#(C#(B)) box = new; initial $display(box.read()); endmodule\n",
            &[],
            &[],
        ),
        (
            "an_array_of_class_handles_cannot_qualify_a_constructor",
            "class C; endclass\ntypedef C A[2];\nclass Box #(type T = C);\n  function void make(); C x; x = T::new(); endfunction\nendclass\nmodule top; Box#(A) box = new; initial box.make(); endmodule\n",
            &["dotted expressions in parameters"],
            &["`T` is an array type, which is not a scope"],
        ),
        (
            "a_static_method_after_the_type_parameter",
            "class C; static function int f(); return 4; endfunction endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::f(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_nested_class_and_its_static_property",
            "class C; class N; static int q = 2; endclass endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::N::q; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_static_member_inherited_from_a_base_class",
            "class Base; static int s = 1; endclass\nclass C extends Base; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::s; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "the_class_given_through_a_typedef",
            "class C; static int S = 1; endclass\ntypedef C D;\nclass Box #(type T = C);\n  function void make(); int a; a = T::S; endfunction\nendclass\nmodule top; Box#(D) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_parameterized_class_given_as_a_specialization",
            "class C #(int P = 1); static int s; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::P; a = T::s; endfunction\nendclass\nmodule top; Box#(C#(2)) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "the_default_specialization_of_a_parameterized_class",
            "class C #(int P = 1); static int s; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::P; a = T::s; endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_method_that_is_not_static_after_the_type_parameter",
            "class C; function int g(); return 5; endfunction endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::g(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["Cannot call non-static member function 'g' without object"],
            &[
                "`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (T::g)",
            ],
        ),
        (
            "a_member_the_class_does_not_declare",
            "class C; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::zzz; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["Can't find definition of scope/variable/func: 'zzz'"],
            &["`zzz` is not declared in class `C` (T::zzz)"],
        ),
        (
            "a_member_a_second_specialization_lacks",
            "class C; parameter P = 3; endclass\nclass D; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::P; endfunction\nendclass\nmodule top; Box#(C) a = new; Box#(D) b = new; initial begin a.make(); b.make(); end endmodule\n",
            &["Can't find definition of scope/variable/func: 'P'"],
            &["`P` is not declared in class `D` (T::P)"],
        ),
        (
            "a_static_member_declared_local",
            "class C; local static int l = 1; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::l; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["'l' is hidden as 'local' within this context"],
            &[
                "`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (T::l)",
            ],
        ),
        (
            "a_named_argument_of_a_static_method",
            "class C; static function int f(int y); return y; endfunction endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::f(.zzz(1)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["No such argument 'zzz' in call to function 'f'"],
            &["argument `zzz` is not declared by `f`"],
        ),
        (
            "a_typed_constructor_call_through_a_type_parameter_of_a_module",
            "virtual class V; endclass\nclass C; endclass\nmodule m #(type T = C); T item; initial item = T::new(); endmodule\nmodule top; m#(C) a(); m#(V) b(); endmodule\n",
            &[refused],
            &[&typed_virtual("T::new")],
        ),
        (
            "a_type_parameter_of_a_module",
            "class C; parameter P = 3; endclass\nmodule m #(type T = C); int a; initial a = T::P; endmodule\nmodule top; m#(C) u(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_no_specialization_of_which_is_used",
            "class C; endclass\nclass Box #(type T = C);\n  function void make(); T item; item = T::zzz(); endfunction\nendclass\nmodule top; endmodule\n",
            &[],
            &[],
        ),
    ];
    check_with_verilator("type-parameter-scope", programs);
}

#[test]
fn names_after_a_type_parameter_follow_the_standard_where_verilator_differs() {
    // After the name of a class, `::` reaches a member that is not static
    // only through an implicit object of the class (IEEE 1800 §8.10), and
    // the names of an enum are read through the type after `::` (§6.19):
    // as the class is the one each specialization gives the type parameter
    // (§8.25). Verilator 5.054 reads a property that is not static after a
    // type parameter and refuses the name of an enum, `dotted expressions
    // in parameters`.
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_property_that_is_not_static",
            "class C; int x; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::x; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[
                "`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (T::x)",
            ],
        ),
        (
            "a_nested_class_property_that_is_not_static",
            "class C; class N; int q = 2; endclass endclass\nclass Box #(type T = C);\n  function void make(); int a; a = T::N::q; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[
                "`q` is a property of the class `N` that is not static, so it is read through an object, not after `::` outside the class (T::N::q)",
            ],
        ),
        (
            "an_enum_given_to_the_type_parameter",
            "typedef enum { RED, BLUE } E;\nclass Box #(type T = E);\n  function void make(); int a; a = T::RED; endfunction\nendclass\nmodule top; Box#(E) b = new; initial b.make(); endmodule\n",
            &["dotted expressions in parameters"],
            &[],
        ),
    ];
    check_with_verilator("type-parameter-scope-disagreements", programs);
}

/// A type parameter of an element given a type named through a type
/// parameter of the element that instantiates it, `child #(.U(T::TD))` in
/// `m #(type T)` (IEEE 1800 §6.20.3): `U` is the type `TD` names in the
/// class each instantiation of `m` gives `T`. Verilator 5.054 reads it by
/// name as by position and in the default, and refuses a value named
/// through the parameter, a member the class lacks and a type that is no
/// scope, `Parameter type pin value isn't a type`, and a member the type
/// lacks. Icarus Verilog 13.0 reads no class. Before, the resolver reported
/// the override as unsupported. A directive that names a target instance
/// binds into that instance alone (§23.11), so the override is read in the
/// class that instance gives the parameter: a value in the class of
/// another instance is no error, and one in its own class is. One such
/// directive whose name denotes instances of two definitions binds into
/// each, and its override names the type parameter of each definition
/// there (§23.11, §6.20.3): a value in the class one of them gives is an
/// error, whichever definition is declared first. Verilator 5.054 reads
/// nothing of such a directive, as
/// `bind_disagreements_with_verilator_follow_the_standard` records, and
/// accepts each of them; the resolver follows the standard.
#[test]
fn types_named_through_a_type_parameter_agree_with_verilator() {
    let classes = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "typedef struct packed {int c; int d;} t_t;\n",
        "class C; static int P; typedef s_t TD; endclass\n",
        "class D; typedef t_t TD; endclass\n",
        "class E; endclass\n",
        "module child #(type U = int); U v; endmodule\n",
    );
    let program = |actual: &str, instantiations: &str, read: &str| {
        format!(
            "{classes}module m #(type T = C); child #({actual}) u(); endmodule\nmodule top; {instantiations} int y = {read}; endmodule\n"
        )
    };
    let (refused, lacks) = (
        "Parameter type pin value isn't a type",
        "Member 'a' not found in structure",
    );
    // A bound instance is given the type in its target (§23.11).
    let bound = |class: &str, default: &str| {
        format!(
            "typedef struct packed {{int a;}} rec;\ntypedef struct packed {{int b;}} other;\nclass C; typedef {class} TD; endclass\nmodule child #(type U = {default}); U v; int x; initial x = v.a; endmodule\nmodule m #(type T = C); endmodule\nmodule top; m a(); endmodule\nbind m child #(.U(T::TD)) u();\n"
        )
    };
    // A directive that names one of two instances of its target, of which
    // the class of `b` alone names a variable (§23.11).
    let bound_into = |instance: &str| {
        format!(
            "class C; typedef int TD; endclass\nclass D; static int TD; endclass\nmodule child #(type U = int); U v; endmodule\nmodule m #(type T = C); endmodule\nmodule top; m a(); m #(D) b(); bind {instance} child #(.U(T::TD)) u(); endmodule\n"
        )
    };
    // One directive whose target instance `c` is an instance of `m` under
    // `h1` and of `n` under `h2`, which give `T` the classes `C` and `D`
    // (§23.11).
    let bound_into_two = |d: &str| {
        format!(
            "class C; typedef int TD; endclass\nclass D; {d} TD; endclass\nmodule child #(type U = int); U v; endmodule\nmodule m #(type T = C); endmodule\nmodule n #(type T = D); endmodule\nmodule leaf; bind c child #(.U(T::TD)) u(); endmodule\nmodule h1; m c(); leaf l(); endmodule\nmodule h2; n c(); leaf l(); endmodule\nmodule top; h1 a(); h2 b(); endmodule\n"
        )
    };
    let cases: [(&str, String, &[&str], &[&str]); 16] = [
        ("a_bound_instance", bound("rec", "other"), &[], &[]),
        (
            "a_bound_instance_whose_type_lacks_the_member",
            bound("other", "rec"),
            &[lacks],
            &["`v` is a variable and has no member `a` where `U` is `other` (v.a)"],
        ),
        (
            "an_instance_bound_beside_one_whose_class_names_a_value",
            bound_into("a"),
            &[],
            &[],
        ),
        (
            "an_instance_bound_whose_class_names_a_value",
            bound_into("b"),
            &[],
            &["`T::TD` is a variable, not a type"],
        ),
        (
            "instances_of_two_definitions_bound_by_one_directive",
            bound_into_two("typedef logic"),
            &[],
            &[],
        ),
        (
            "one_of_two_definitions_bound_whose_class_names_a_value",
            bound_into_two("static int"),
            &[],
            &["`T::TD` is a variable, not a type"],
        ),
        (
            "the_default",
            program(".U(T::TD)", "m a();", "a.u.v.a"),
            &[],
            &[],
        ),
        (
            "another_class",
            program(".U(T::TD)", "m #(D) b();", "b.u.v.c"),
            &[],
            &[],
        ),
        (
            "each_instance_with_its_own_type",
            program(".U(T::TD)", "m a(); m #(D) b();", "a.u.v.a + b.u.v.c"),
            &[],
            &[],
        ),
        ("by_position", program("T::TD", "m a();", "a.u.v.a"), &[], &[]),
        (
            "a_nested_value_given_as_a_type",
            nested_type_actual::program("Ty", "Value"),
            &[refused],
            &["`U::P` is a variable, not a type"],
        ),
        ("a_nested_type", nested_type_actual::program("Value", "Ty"), &[], &[]),
        (
            "a_member_the_type_lacks",
            program(".U(T::TD)", "m #(D) b();", "b.u.v.a"),
            &[lacks],
            &["`v` is a variable and has no member `a` (b.u.v.a)"],
        ),
        (
            "a_value",
            program(".U(T::P)", "m a();", "0"),
            &[refused],
            &["`T::P` is a variable, not a type"],
        ),
        (
            "a_member_the_class_lacks",
            program(".U(T::TD)", "m #(E) e();", "0"),
            &[refused],
            &["`TD` is not declared in class `E` (T::TD)"],
        ),
        (
            "a_type_that_is_no_scope",
            program(".U(T::TD)", "m #(int) i();", "0"),
            &[refused],
            &[
                "`T` is `int`, which is not a scope; `::` needs a package, a type or a class (T::TD)",
            ],
        ),
    ];
    let programs: Vec<_> = cases
        .iter()
        .map(|(name, program, verilator, ours)| (*name, program.as_str(), *verilator, *ours))
        .collect();
    check_with_verilator("type-named-through-a-type-parameter", &programs);
}

/// IEEE 1800 §6.20.3 and §8.25.1 give the child the specialization written
/// on the final class name. Verilator 5.054 stops at an unlinked class
/// through `T` and accepts the equivalent type written through `Outer`.
/// A struct the argument writes in place declares its fields where it is
/// written (§7.2): one declared twice is refused through either spelling.
#[test]
fn a_dependent_class_override_selects_the_written_specialization() {
    let program = |children, instances, read| {
        nested_type_actual::class_override("type X = s_t", children, instances, read)
    };
    let explicit = "child #(.U(T::Inner#(t_t))) u();";
    let default = "child #(.U(T::Inner#())) u();";
    let two = "child #(.U(T::Inner#(t_t))) u(); child #(.U(T::Inner#(s_t))) v();";
    let internal = "REFDTYPE 'Inner' not linked to type";
    let twice = "Duplicate declaration of MEMBERDTYPE 'z'";
    let no_a = "`f` is a variable and has no member `a` (a.u.h.f.a)";
    let no_c = "`f` is a variable and has no member `c` (a.u.h.f.c)";
    let declared = "`z` is already declared in this scope as a variable";
    check_typed(
        "dependent-class-override",
        &[
            Typed {
                name: "explicit",
                program: &program(explicit, "m a();", "a.u.h.f.c"),
                verilator: internal,
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "explicit_rejects_default_field",
                program: &program(explicit, "m a();", "a.u.h.f.a"),
                verilator: internal,
                iverilog: "syntax error",
                ours: &[no_a],
            },
            Typed {
                name: "two_children",
                program: &program(two, "m a();", "a.u.h.f.c + a.v.h.f.a"),
                verilator: internal,
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "forwarded",
                program: &program(
                    "child #(.U(T::Inner#(A))) u();",
                    "m a(); m #(.A(d_t)) b();",
                    "a.u.h.f.c + b.u.h.f.d",
                ),
                verilator: internal,
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "empty",
                program: &program(default, "m a();", "a.u.h.f.a"),
                verilator: internal,
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "empty_rejects_explicit_field",
                program: &program(default, "m a();", "a.u.h.f.c"),
                verilator: internal,
                iverilog: "syntax error",
                ours: &[no_c],
            },
            Typed {
                name: "through_the_class",
                program: &program(
                    "child #(.U(Outer::Inner#(t_t))) u();",
                    "m a();",
                    "a.u.h.f.c",
                ),
                verilator: "",
                iverilog: "syntax error",
                ours: &[],
            },
            Typed {
                name: "inline_field_declared_twice",
                program: &program(
                    "child #(.U(T::Inner#(struct packed {int z; int z;}))) u();",
                    "m a();",
                    "a.u.h.f.z",
                ),
                verilator: twice,
                iverilog: "syntax error",
                ours: &[declared],
            },
            Typed {
                name: "inline_field_declared_twice_through_the_class",
                program: &program(
                    "child #(.U(Outer::Inner#(struct packed {int z; int z;}))) u();",
                    "m a();",
                    "a.u.h.f.z",
                ),
                verilator: twice,
                iverilog: "syntax error",
                ours: &[declared],
            },
        ],
    );
}

/// A name of the path an override names its type through may write a
/// parameter assignment, `child #(.U(T::Inner#(X)::TD))` in `m #(type T)`:
/// a type parameter is given any data type (IEEE 1800 §6.20.3), and `::`
/// after a specialization of a parameterized class reaches what the class
/// declares, read in that specialization (§8.25.1), so `U` is the type `TD`
/// names in `Inner#(X)` of the class each instantiation of `m` gives `T`.
/// Verilator 5.054 refuses every such path through the type parameter,
/// whatever it names: `Parameter type pin value isn't a type`, and then an
/// internal error, `AstNode is not of expected type, but instead has type
/// 'DOT'`. The resolver follows the standard: it reads two specializations
/// with their own types, an argument that forwards a type parameter of `m`
/// in each instance of `m`, and the default specialization written out,
/// `Inner#()`; both refuse a value so named. Written through the class,
/// `Outer::Inner#(X)::TD`, Verilator reads the same programs and gives each
/// instance the type the resolver gives it through either spelling: a
/// member the type has is read, and one it lacks is refused, `Member 'a'
/// not found in structure`. A value named through the class ends in the
/// same internal error. Icarus Verilog 13.0 stops at the nested class with
/// a syntax error. Before, the resolver reported the override through the
/// parameter as unsupported.
#[test]
fn types_named_through_a_specialized_class_of_a_type_parameter_follow_the_standard_where_verilator_differs(
) {
    let classes = concat!(
        "typedef struct packed {int a; int b;} s_t;\n",
        "typedef struct packed {int c; int d;} t_t;\n",
        "class Outer;\n",
        "  class Inner #(type X = s_t); typedef X TD; static int V; endclass\n",
        "endclass\n",
        "module child #(type U = int); U v; endmodule\n",
    );
    let program = |header: &str, body: &str, instantiations: &str, read: &str| {
        format!(
            "{classes}module m #(type T = Outer{header}); {body} endmodule\nmodule top; {instantiations} int y = {read}; endmodule\n"
        )
    };
    // One override, through the type parameter `T` or the class `Outer`.
    let one = |through: &str, assignment: &str, member: &str, read: &str| {
        program(
            "",
            &format!("child #(.U({through}::Inner{assignment}::{member})) u();"),
            "m a();",
            read,
        )
    };
    let two = |through: &str| {
        program(
            "",
            &format!(
                "child #(.U({through}::Inner#(s_t)::TD)) u1(); child #(.U({through}::Inner#(t_t)::TD)) u2();"
            ),
            "m a();",
            "a.u1.v.a + a.u2.v.c",
        )
    };
    let forwarded = |through: &str, read: &str| {
        program(
            ", type A = s_t",
            &format!("child #(.U({through}::Inner#(A)::TD)) u();"),
            "m a(); m #(.A(t_t)) b();",
            read,
        )
    };
    // The program of the issue that asked for the form, as it is written.
    let example = concat!(
        "class Outer;\n",
        "  class Inner #(type X = int);\n",
        "    typedef X TD;\n",
        "  endclass\n",
        "endclass\n",
        "module child #(type U = int); U v; endmodule\n",
        "module m #(type T = Outer); child #(.U(T::Inner#(byte)::TD)) u(); endmodule\n",
        "module top; m a(); endmodule\n",
    );
    let (refused, internal, lacks) = (
        "Parameter type pin value isn't a type",
        "Internal Error",
        "Member 'a' not found in structure",
    );
    let cases: [(&str, String, &[&str], &[&str]); 14] = [
        ("the_example", example.to_owned(), &[refused, internal], &[]),
        (
            "a_specialization",
            one("T", "#(t_t)", "TD", "a.u.v.c"),
            &[refused, internal],
            &[],
        ),
        ("two_specializations", two("T"), &[refused, internal], &[]),
        (
            "a_forwarded_argument",
            forwarded("T", "a.u.v.a + b.u.v.c"),
            &[refused, internal],
            &[],
        ),
        (
            "the_default_specialization",
            one("T", "#()", "TD", "a.u.v.a"),
            &[refused, internal],
            &[],
        ),
        (
            "a_value",
            one("T", "#(t_t)", "V", "0"),
            &[refused, internal],
            &["`T::Inner::V` is a variable, not a type"],
        ),
        (
            "a_member_the_type_lacks",
            one("T", "#(t_t)", "TD", "a.u.v.a"),
            &[refused, internal],
            &["`v` is a variable and has no member `a` (a.u.v.a)"],
        ),
        (
            "a_specialization_through_the_class",
            one("Outer", "#(t_t)", "TD", "a.u.v.c"),
            &[],
            &[],
        ),
        (
            "two_specializations_through_the_class",
            two("Outer"),
            &[],
            &[],
        ),
        (
            "a_forwarded_argument_through_the_class",
            forwarded("Outer", "a.u.v.a + b.u.v.c"),
            &[],
            &[],
        ),
        (
            "the_default_specialization_through_the_class",
            one("Outer", "#()", "TD", "a.u.v.a"),
            &[],
            &[],
        ),
        (
            "a_value_through_the_class",
            one("Outer", "#(t_t)", "V", "0"),
            &[refused, internal],
            &["`Outer::Inner::V` is a variable, not a type"],
        ),
        (
            "a_member_the_type_lacks_through_the_class",
            one("Outer", "#(t_t)", "TD", "a.u.v.a"),
            &[lacks],
            &["`v` is a variable and has no member `a` (a.u.v.a)"],
        ),
        (
            "a_member_the_forwarded_type_lacks_through_the_class",
            forwarded("Outer", "b.u.v.a"),
            &[lacks],
            &["`v` is a variable and has no member `a` (b.u.v.a)"],
        ),
    ];
    let programs: Vec<_> = cases
        .iter()
        .map(|(name, program, verilator, ours)| (*name, program.as_str(), *verilator, *ours))
        .collect();
    check_with_verilator(
        "type-named-through-a-specialized-class-of-a-type-parameter",
        &programs,
    );
}

#[test]
fn dependent_type_overrides_through_class_aliases_follow_the_standard() {
    // A typedef or a type parameter supplies the class specialization
    // (IEEE 1800 §6.20.3, §8.25.1). Verilator 5.054 reads the typedef
    // through C but refuses the three-name paths through T at the type pin.
    // Icarus Verilog 13.0 stops at the parameterized class declaration.
    // An alias of an array of a specialization is no scope (§8.23): Verilator
    // refuses a typedef that declares the dimension at the alias, as the
    // resolver does, and the others at the type pin.
    use nested_type_actual::{
        array_parameter, array_typedef, bare_class, default_specialization, specialized_parameter,
        specialized_typedef, TWO_TYPEDEF_INSTANCES,
    };

    let refused = "Parameter type pin value isn't a type";
    let no_scope = "Package/class for ':: reference' not found: 'Via'";
    let array_alias: &[&str] = &[
        "`Via` is an array type, which is not a scope",
        "has no member `b`",
    ];
    let probe = |name, program, verilator, ours| Typed {
        name,
        program,
        verilator,
        iverilog: "syntax error",
        ours,
    };
    check_typed("dependent-class-alias", &[
        probe("typedef", &specialized_typedef("T::Via::TD", "m a();"), refused, &[]),
        probe("direct_class", &specialized_typedef("C::Via::TD", "m a();"), "", &[]),
        probe("two_instances", &specialized_typedef("T::Via::TD", TWO_TYPEDEF_INSTANCES), refused, &[]),
        probe("default_specialization", &default_specialization(""), refused, &[]),
        probe("class_type_parameter", &specialized_parameter(), refused, &[]),
        probe("bare_class", &bare_class(), "Reference to parameterized class without #()",
              &["`Inner` is a parameterized class; outside the class, `::` needs a specialization"]),
        probe("array_typedef", &array_typedef("typedef Box#(B) Via[2];"), no_scope, array_alias),
        probe("queue_typedef", &array_typedef("typedef Box#(B) Via[$];"), no_scope, array_alias),
        probe("typedef_of_an_array_typedef",
              &array_typedef("typedef Box#(B) Arr[2]; typedef Arr Via;"), refused, array_alias),
        probe("array_class_type_parameter", &array_parameter(), refused,
              &["`Y` is an array type, which is not a scope", "has no member `b`"]),
    ]);
}

#[test]
fn names_after_a_type_parameter_of_the_unit_match_the_references() {
    // A type parameter may be declared at the compilation unit (A.1.1,
    // A.1.2), `parameter type T = C;`. The unit is instantiated nowhere, so
    // nothing gives the parameter another type: the names after `::` are
    // read from the class its default names, as they are after a type
    // parameter of a package (§6.20.1). Icarus Verilog 13.0 reads a typed
    // constructor call through the parameter, `T::new`, and none of the
    // other names after `::` these programs write: it accepts the call,
    // with and without arguments,
    // and refuses an abstract class (§8.21), a named argument the
    // constructor does not declare (§13.5.2.1) and a built-in type given
    // to the parameter; Verilator 5.054 reads and refuses the same
    // programs. Before, the resolver reported the parameter as no scope.
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let programs = [
        Typed {
            name: "a_typed_constructor_call_through_the_type_parameter_of_the_unit",
            program: "class C; endclass\nparameter type T = C;\nmodule top; T item; initial item = T::new(); endmodule\n",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_typed_constructor_call_without_an_argument_list",
            program: "class C; endclass\nparameter type T = C;\nmodule top; T item; initial item = T::new; endmodule\n",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_typed_constructor_call_with_a_named_argument",
            program: "class C; int x; function new(int y); x = y; endfunction endclass\nparameter type T = C;\nmodule top; T item; initial begin item = T::new(.y(2)); $display(item.x); end endmodule\n",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_virtual_class_given_to_the_parameter",
            program: "virtual class V; endclass\nparameter type T = V;\nmodule top; T item; initial item = T::new(); endmodule\n",
            verilator: "Illegal to call 'new' using an abstract virtual class 'V'",
            iverilog: "Can not create object of virtual class `V`",
            ours: &[&typed_virtual("T::new")],
        },
        Typed {
            name: "a_named_argument_the_constructor_does_not_declare",
            program: "class C; function new(int y); endfunction endclass\nparameter type T = C;\nmodule top; T item; initial item = T::new(.zzz(2)); endmodule\n",
            verilator: "No such argument 'zzz' in call to function 'new'",
            iverilog: "No argument called `zzz`",
            ours: &["argument `zzz` is not declared by `new`"],
        },
        Typed {
            name: "a_built_in_type_given_to_the_parameter",
            program: "parameter type T = int;\nmodule top; T item; initial item = T::new(); endmodule\n",
            verilator: "dotted expressions in parameters",
            iverilog: "Class/null r-value not allowed in this context",
            ours: &[
                "`T` is `int`, which is not a scope; `::` needs a package, a type or a class (T::new)",
            ],
        },
    ];
    check_typed("unit-type-parameter-scope", &programs);
}

#[test]
fn names_after_a_type_parameter_of_the_unit_agree_with_verilator() {
    // The names written after `::` after a type parameter of the
    // compilation unit are read from the class its default names as they
    // are after the name of a class (§8.7, §8.10, §8.18, §8.25.1): a typed
    // constructor call (§8.8), which shall not be abstract (§8.21,
    // §8.26.5) and whose constructor is called under §8.18; a class
    // parameter, a static property, a static method, a nested class and a
    // static member inherited from a base; a member the class lacks; a
    // member declared `local`; the named arguments of a call; and a member
    // of the result of a static method (§13.4.1). The path is read in a
    // module, in a function of the unit, in an interface, in a program, in
    // a class and in each instantiation of a module with a type parameter.
    // Verilator 5.054 reads and refuses the same programs. Icarus
    // Verilog 13.0 reports a syntax error for each of the other names
    // after `::` these programs write.
    let typed_interface = |written: &str| {
        format!(
            "`{written}` constructs an object of the interface class `I`; an object of an interface class shall not be constructed (§8.26.5, §8.8) ({written})"
        )
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_class_parameter_after_the_type_parameter",
            "class C; parameter P = 3; endclass\nparameter type T = C;\nmodule top; int a; initial a = T::P; endmodule\n",
            &[],
            &[],
        ),
        (
            "the_type_parameter_named_through_the_unit",
            "class C; static int P = 3; endclass\nparameter type T = C;\nmodule top; int a; initial a = $unit::T::P; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_local_parameter_of_the_unit",
            "class C; static int P = 3; endclass\nlocalparam type T = C;\nmodule top; int a; initial a = T::P; endmodule\n",
            &[],
            &[],
        ),
        (
            "an_interface_class_given_to_the_parameter",
            "interface class I; endclass\nparameter type T = I;\nmodule top; T item; initial item = T::new; endmodule\n",
            &["Illegal to call 'new' using an abstract virtual class 'I'"],
            &[&typed_interface("T::new")],
        ),
        (
            "a_constructor_declared_local_in_the_class_given",
            "class C; local function new(); endfunction endclass\nparameter type T = C;\nmodule top; T item; initial item = T::new(); endmodule\n",
            &["'new' is hidden as 'local' within this context"],
            &[
                "`new` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (T::new)",
            ],
        ),
        (
            "a_constructor_declared_protected_in_the_class_given",
            "class C; protected function new(); endfunction endclass\nparameter type T = C;\nmodule top; T item; initial item = T::new(); endmodule\n",
            &["'new' is hidden as 'protected' within this context"],
            &[
                "`new` is `protected` in the class `C`, so it is read in that class and in a class derived from it, and this name is written in module `top` (T::new)",
            ],
        ),
        (
            "a_static_property_and_a_static_method",
            "class C; static int S = 1; static function int f(); return 4; endfunction endclass\nparameter type T = C;\nmodule top; int a; initial begin a = T::S; a = T::f(); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_nested_class_and_its_static_property",
            "class C; class N; static int q = 2; endclass endclass\nparameter type T = C;\nmodule top; int a; initial a = T::N::q; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_static_member_inherited_from_a_base_class",
            "class Base; static int s = 1; endclass\nclass C extends Base; endclass\nparameter type T = C;\nmodule top; int a; initial a = T::s; endmodule\n",
            &[],
            &[],
        ),
        (
            "the_class_given_through_a_typedef",
            "class C; static int S = 1; endclass\ntypedef C D;\nparameter type T = D;\nmodule top; int a; initial a = T::S; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_member_the_class_does_not_declare",
            "class C; endclass\nparameter type T = C;\nmodule top; int a; initial a = T::zzz; endmodule\n",
            &["Can't find definition of scope/variable/func: 'zzz'"],
            &["`zzz` is not declared in class `C` (T::zzz)"],
        ),
        (
            "a_static_member_declared_local",
            "class C; local static int l = 1; endclass\nparameter type T = C;\nmodule top; int a; initial a = T::l; endmodule\n",
            &["'l' is hidden as 'local' within this context"],
            &[
                "`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in module `top` (T::l)",
            ],
        ),
        (
            "a_named_argument_of_a_static_method",
            "class C; static function int f(int y); return y; endfunction endclass\nparameter type T = C;\nmodule top; int a; initial a = T::f(.zzz(1)); endmodule\n",
            &["No such argument 'zzz' in call to function 'f'"],
            &["argument `zzz` is not declared by `f`"],
        ),
        (
            "a_method_that_is_not_static_after_the_type_parameter",
            "class C; function int g(); return 5; endfunction endclass\nparameter type T = C;\nmodule top; int a; initial a = T::g(); endmodule\n",
            &["Cannot call non-static member function 'g' without object"],
            &[
                "`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (T::g)",
            ],
        ),
        (
            "a_member_after_a_static_method_called_through_the_parameter",
            "class R; int good; endclass\nclass C; static function R make(); return null; endfunction endclass\nparameter type T = C;\nmodule top; int a; initial a = T::make().good; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_member_after_the_call_the_result_lacks",
            "class R; int good; endclass\nclass C; static function R make(); return null; endfunction endclass\nparameter type T = C;\nmodule top; int a; initial a = T::make().missing; endmodule\n",
            &["Member 'missing' not found in class 'R'"],
            &["`make()` returns `R`, which has no member `missing`"],
        ),
        (
            "an_array_type_given_to_the_parameter",
            "class C; endclass\ntypedef C A[2];\nparameter type T = A;\nmodule top; C x; initial x = T::new(); endmodule\n",
            &["dotted expressions in parameters"],
            &["`T` is an array type, which is not a scope"],
        ),
        (
            "in_a_function_of_the_unit",
            "class C; static int P = 3; endclass\nparameter type T = C;\nfunction int f(); return T::P; endfunction\nmodule top; initial $display(f()); endmodule\n",
            &[],
            &[],
        ),
        (
            "in_an_interface",
            "class C; static int P = 3; endclass\nparameter type T = C;\ninterface i; int a; initial a = T::P; endinterface\nmodule top; i u(); endmodule\n",
            &[],
            &[],
        ),
        (
            "in_a_program",
            "class C; static int P = 3; endclass\nparameter type T = C;\nprogram pg; int a; initial a = T::P; endprogram\nmodule top; pg p(); endmodule\n",
            &[],
            &[],
        ),
        (
            "in_a_class",
            "class C; static int P = 3; endclass\nparameter type T = C;\nclass D; function int f(); return T::P; endfunction endclass\nmodule top; initial $display(1); endmodule\n",
            &[],
            &[],
        ),
        (
            "in_each_instantiation_of_a_module_with_a_type_parameter",
            "class C; static int P = 3; endclass\nparameter type T = C;\nmodule m #(type U = int); int a; initial a = T::P; endmodule\nmodule top; m#(int) u(); m#(C) v(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_value_of_the_type_the_parameter_names",
            "class C; int x; endclass\nparameter type T = C;\nmodule top; T v; int a; initial a = v.x; endmodule\n",
            &[],
            &[],
        ),
    ];
    check_with_verilator("unit-type-parameter-scope-verilator", programs);
}

#[test]
fn names_after_a_type_parameter_of_the_unit_follow_the_standard_where_verilator_differs() {
    // After the name of a class, `::` reaches a member that is not static
    // only through an implicit object of the class (§8.10), and the names
    // of an enum are read through the type after `::` (§6.19). The class a
    // type parameter of the compilation unit names is the one its default
    // names. Verilator 5.054 reads a property that is not static after the
    // parameter, as it does after the name of a class, and refuses the
    // name of an enum, `dotted expressions in parameters`.
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_property_that_is_not_static",
            "class C; int x; endclass\nparameter type T = C;\nmodule top; int a; initial a = T::x; endmodule\n",
            &[],
            &[
                "`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (T::x)",
            ],
        ),
        (
            "a_nested_class_property_that_is_not_static",
            "class C; class N; int q = 2; endclass endclass\nparameter type T = C;\nmodule top; int a; initial a = T::N::q; endmodule\n",
            &[],
            &[
                "`q` is a property of the class `N` that is not static, so it is read through an object, not after `::` outside the class (T::N::q)",
            ],
        ),
        (
            "an_enum_given_to_the_parameter",
            "typedef enum { RED, BLUE } E;\nparameter type T = E;\nmodule top; int a; initial a = T::RED; endmodule\n",
            &["dotted expressions in parameters"],
            &[],
        ),
    ];
    check_with_verilator("unit-type-parameter-scope-disagreements", programs);
}

#[test]
fn names_after_a_type_parameter_and_a_class_name_agree_with_verilator() {
    // A type parameter reached after another scope qualifier, `Box#(C)::T::new`
    // and `Box::T::new` in `Box`, is the class the specialization written
    // gives it, or the class each specialization of the receiver class gives
    // it (IEEE 1800 §8.25, §8.25.1), as a type parameter named first is: the
    // names after `::` are read in that class as after its name (§8.8,
    // §8.21, §8.26.5, §8.10, §8.18), and a type that is no scope is
    // reported at the parameter. The qualifier is read as any scope
    // qualifier is: a package, whose type parameter cannot be overridden
    // (§6.20.1), a typedef of a specialization, and the class that declares
    // a nested class. Verilator 5.054 reads and refuses the same programs.
    // Icarus Verilog 13.0 reads no class.
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let refused = "Illegal to call 'new' using an abstract virtual class";
    let classes = "virtual class V; endclass\ninterface class I; endclass\nclass C; endclass\n";
    let through = |body: &str, top: &str| {
        format!(
            "{classes}class Box #(type T = C); T item; function void make(); {body} endfunction endclass\nmodule top; {top} endmodule\n"
        )
    };
    let statics = "class C; parameter P = 3; static int S = 1; local static int l = 1; static function int f(int y); return y; endfunction function int g(); return 5; endfunction endclass\nclass D; static int d; endclass\n";
    let members = |body: &str, top: &str| {
        format!(
            "{statics}class Box #(type T = C);\n  function void make(); int a; {body} endfunction\nendclass\nmodule top; {top} endmodule\n"
        )
    };
    let defaulted_member = |member: &str| {
        format!(
            "class C; int c; endclass\n\
             class D; int d; endclass\n\
             class Box #(type T=C, type V=T); endclass\n\
             class Reader #(type U=C);\n\
               function int f(); Box#(U)::V v = new; return v.{member}; endfunction\n\
             endclass\n\
             module top; Reader#(D) r = new; initial $display(r.f()); endmodule"
        )
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_typed_constructor_call_through_a_specialization",
            &through("C c; c = Box#(C)::T::new();", "Box#(C) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_virtual_class_given_by_the_specialization_written",
            &through("V v; v = Box#(V)::T::new();", "Box#(C) b = new; initial b.make();"),
            &[refused],
            &[&typed_virtual("Box#(V)::T::new")],
        ),
        (
            "the_specialization_written_decides_whatever_the_design_uses",
            &through("C c; c = Box#(C)::T::new();", "Box#(V) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "forwarding_the_receiver_parameter_to_a_constructor",
            &through("item = Box#(T)::T::new();", "Box#(V) b = new; initial b.make();"),
            &[refused],
            &[&typed_virtual("Box#(T)::T::new")],
        ),
        (
            "a_static_property_of_the_forwarded_class",
            &members("a = Box#(T)::T::d;", "Box#(D) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_static_property_only_the_default_class_declares",
            &members("a = Box#(T)::T::S;", "Box#(D) b = new; initial b.make();"),
            &["Can't find definition of scope/variable/func: 'S'"],
            &["`S` is not declared in class `D` (Box#(T)::T::S)"],
        ),
        (
            "a_defaulted_parameter_inherits_the_forwarded_type",
            &defaulted_member("d"),
            &[],
            &[],
        ),
        (
            "a_defaulted_parameter_does_not_keep_the_original_members",
            &defaulted_member("c"),
            &["Member 'c' not found in class 'D'"],
            &["has no member `c` where `U` is `D`"],
        ),
        (
            "the_default_specialization_written",
            &through("C c; c = Box#()::T::new();", "Box#(V) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_after_the_receiver_class",
            &through("item = Box::T::new();", "Box#(C) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_virtual_class_given_to_the_receiver_specialization",
            &through("item = Box::T::new();", "Box#(V) b = new; initial b.make();"),
            &[refused],
            &[&typed_virtual("Box::T::new")],
        ),
        (
            "two_specializations_each_giving_an_abstract_class",
            &through(
                "item = Box::T::new();",
                "Box#(V) a = new; Box#(I) b = new; initial begin a.make(); b.make(); end",
            ),
            &[refused],
            &[
                &typed_virtual("Box::T::new"),
                "`Box::T::new` constructs an object of the interface class `I`; an object of an interface class shall not be constructed (§8.26.5, §8.8) (Box::T::new)",
            ],
        ),
        (
            "a_constructor_declared_local_in_the_class_given",
            "class C; local function new(); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = Box#(C)::T::new(); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["'new' is hidden as 'local' within this context"],
            &[
                "`new` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (Box#(C)::T::new)",
            ],
        ),
        (
            "a_named_argument_the_constructor_does_not_declare",
            "class C; function new(int y); endfunction endclass\nclass Box #(type T = C);\n  function void make(); T item; item = Box#(C)::T::new(.zzz(2)); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &["No such argument 'zzz' in call to function 'new'"],
            &["argument `zzz` is not declared by `new`"],
        ),
        (
            "a_built_in_type_given_to_the_parameter",
            "class Box #(type T = int);\n  function void make(); T item; item = Box#(int)::T::new(); endfunction\nendclass\nmodule top; Box b = new; initial b.make(); endmodule\n",
            &["dotted expressions in parameters"],
            &[
                "`T` is `int`, which is not a scope; `::` needs a package, a type or a class (Box#(int)::T::new)",
            ],
        ),
        (
            "an_array_of_class_handles_cannot_qualify_a_constructor",
            "class C; endclass\ntypedef C A[2];\nclass Box #(type T = C);\n  function void make(); C x; x = Box#(A)::T::new(); endfunction\nendclass\nmodule top; Box#(A) b = new; initial b.make(); endmodule\n",
            &["dotted expressions in parameters"],
            &["`T` is an array type, which is not a scope"],
        ),
        (
            "a_class_parameter_after_a_specialization",
            &members("a = Box#(C)::T::P;", "Box#(D) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_static_property_after_the_receiver_class",
            &members("a = Box::T::S;", "Box#(C) b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_member_the_class_given_lacks",
            &members("a = Box#(C)::T::zzz;", "Box#(C) b = new; initial b.make();"),
            &["Can't find definition of scope/variable/func: 'zzz'"],
            &["`zzz` is not declared in class `C` (Box#(C)::T::zzz)"],
        ),
        (
            "a_member_a_second_specialization_lacks",
            &members(
                "a = Box::T::S;",
                "Box#(C) a = new; Box#(D) b = new; initial begin a.make(); b.make(); end",
            ),
            &["Can't find definition of scope/variable/func: 'S'"],
            &["`S` is not declared in class `D` (Box::T::S)"],
        ),
        (
            "a_named_argument_of_a_static_method",
            &members("a = Box::T::f(.zzz(1));", "Box#(C) b = new; initial b.make();"),
            &["No such argument 'zzz' in call to function 'f'"],
            &["argument `zzz` is not declared by `f`"],
        ),
        (
            "a_method_that_is_not_static_after_a_specialization",
            &members("a = Box#(C)::T::g();", "Box#(C) b = new; initial b.make();"),
            &["Cannot call non-static member function 'g' without object"],
            &[
                "`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (Box#(C)::T::g)",
            ],
        ),
        (
            "a_static_member_declared_local_after_the_receiver_class",
            &members("a = Box::T::l;", "Box#(C) b = new; initial b.make();"),
            &["'l' is hidden as 'local' within this context"],
            &[
                "`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (Box::T::l)",
            ],
        ),
        (
            "a_type_parameter_of_a_package",
            "virtual class V; endclass\nclass C; endclass\npackage p; parameter type T = V; endpackage\nmodule top; V v; initial v = p::T::new(); endmodule\n",
            &[refused],
            &[&typed_virtual("p::T::new")],
        ),
        (
            "a_typedef_of_a_specialization",
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\ntypedef Box#(V) B;\nmodule top; V v; initial v = B::T::new(); endmodule\n",
            &[refused],
            &[&typed_virtual("B::T::new")],
        ),
        (
            "through_the_class_that_declares_a_nested_class",
            "virtual class V; endclass\nclass C; endclass\nclass Outer; class Inner #(type T = C); endclass endclass\nmodule top; V v; initial v = Outer::Inner#(V)::T::new(); endmodule\n",
            &[refused],
            &[&typed_virtual("Outer::Inner#(V)::T::new")],
        ),
        (
            "a_nested_class_reaches_the_receiver_specialization",
            "class C; static int S; endclass\nclass D; endclass\nclass Box #(type T = C);\n  class N; function void f(); int a; a = Box::T::S; endfunction endclass\nendclass\nmodule top; Box#(D)::N n = new; initial n.f(); endmodule\n",
            &["Can't find definition of scope/variable/func: 'S'"],
            &["`S` is not declared in class `D` (Box::T::S)"],
        ),
        (
            "a_nested_class_reaching_a_class_that_declares_the_member",
            "class C; static int S; endclass\nclass Box #(type T = C);\n  class N; function void f(); int a; a = Box::T::S; endfunction endclass\nendclass\nmodule top; Box#(C)::N n = new; initial n.f(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_no_specialization_of_which_is_used",
            &through("item = Box::T::zzz();", ""),
            &[],
            &[],
        ),
    ];
    check_with_verilator("type-parameter-after-scope", programs);
}

#[test]
fn qualified_type_parameter_declarations_use_the_written_specialization() {
    // Both the omitted defaults and inherited type parameters belong to the
    // explicitly written specialization (§8.25.1, §8.26).
    let classes = "class C; int c; endclass\nclass D; int d; endclass\n";
    for (tag, qualifier, receiver, present, absent, class) in [
        (
            "forwarded_default",
            "Box#(T)::V",
            "Box#(D,C)",
            "d",
            "c",
            "D",
        ),
        ("concrete_default", "Box#(D)::V", "Box#(C)", "d", "c", "D"),
        ("empty_assignment", "Box#()::T", "Box#(D)", "c", "d", "C"),
        (
            "empty_assignment_default",
            "Box#()::V",
            "Box#(D)",
            "c",
            "d",
            "C",
        ),
    ] {
        let program = |member: &str| {
            format!(
                "{classes}class Box #(type T=C, type V=T);\n\
                   function int f(); {qualifier} v = new; return v.{member}; endfunction\n\
                 endclass\n\
                 module top; {receiver} b = new; initial $display(b.f()); endmodule"
            )
        };
        check_with_verilator(
            tag,
            &[
                ("selected_member", &program(present), &[], &[]),
                (
                    "member_of_other_specialization",
                    &program(absent),
                    &[&format!("Member '{absent}' not found in class '{class}'")],
                    &[&format!("has no member `{absent}`")],
                ),
            ],
        );
    }

    for parameter in ["T", "V"] {
        let program = |member: &str| {
            format!(
                "{classes}class Box #(type T=C, type V=T); endclass\n\
                 class Derived #(type W=C) extends Box#(W); endclass\n\
                 class Reader #(type U=C);\n\
                   function int f(); Derived#(U)::{parameter} v = new; return v.{member}; endfunction\n\
                 endclass\n\
                 module top; Reader#(D) r = new; initial $display(r.f()); endmodule"
            )
        };
        check_with_verilator(
            &format!("inherited_{parameter}"),
            &[
                ("selected_member", &program("d"), &[], &[]),
                (
                    "member_of_other_specialization",
                    &program("c"),
                    &["Member 'c' not found in class 'D'"],
                    &["has no member `c` where `U` is `D`"],
                ),
            ],
        );
    }
}

#[test]
fn names_after_a_type_parameter_and_a_class_name_follow_the_standard_where_verilator_differs() {
    // After a specialization, `::` reaches a member that is not static only
    // through an implicit object of the class (IEEE 1800 §8.10); outside the
    // class, the unadorned name of a parameterized class is not a prefix of
    // `::` (§8.25.1); and a class derived from the class that declares a
    // parameter inherits it, so `D::T` is read as `D::s` is for a static
    // property `D` inherits. Verilator 5.054 reads a property that is not
    // static after the specialization, passes the unadorned name with a
    // `NONSTD` warning, and refuses the parameter a derived class inherits.
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_property_that_is_not_static_after_a_specialization",
            "class C; int x; endclass\nclass Box #(type T = C);\n  function void make(); int a; a = Box#(C)::T::x; endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[
                "`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (Box#(C)::T::x)",
            ],
        ),
        (
            "a_type_parameter_inherited_through_a_derived_class",
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\nclass D extends Box#(V); endclass\nmodule top; V v; initial v = D::T::new(); endmodule\n",
            &["Package/class for ':: reference' not found: 'T'"],
            &[&typed_virtual("D::T::new")],
        ),
        (
            "the_unadorned_name_outside_the_class",
            "virtual class V; endclass\nclass C; endclass\nclass Box #(type T = C); endclass\nmodule top; Box#(C) b = new; C c; initial c = Box::T::new(); endmodule\n",
            &[],
            &[
                "`Box` is a parameterized class; outside the class, `::` needs a specialization, `Box#()` or `Box#(...)` (Box::T::new)",
            ],
        ),
    ];
    check_with_verilator("type-parameter-after-scope-disagreements", programs);
}

#[test]
fn names_after_a_typedef_of_a_type_parameter_agree_with_verilator() {
    // A typedef is another name of its type (IEEE 1800 §6.18), and a type
    // parameter of a generic class, or of a module, is the class each
    // specialization or instantiation used gives it (§8.25, §6.20.3): the
    // names written after `::` after a typedef of the parameter are read
    // as they are after the parameter itself. Verilator 5.054 reads and
    // refuses the same programs. Icarus Verilog 13.0 reads no class.
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let refused = "Illegal to call 'new' using an abstract virtual class";
    let through = |body: &str, top: &str| {
        format!(
            "virtual class V; endclass
interface class I; endclass
class C; endclass
class Box #(type T = C);
  typedef T TD;
  T item;
  function void make(); {body} endfunction
endclass
module top; {top} endmodule
"
        )
    };
    let statics = "class Base; static int s = 1; endclass
class C extends Base; parameter P = 3; static int S = 1; local static int l = 1; class N; static int q = 2; endclass static function int f(int y); return y; endfunction function int g(); return 5; endfunction endclass
class D; endclass
";
    let members = |typedefs: &str, body: &str, top: &str| {
        format!(
            "{statics}class Box #(type T = C);
  typedef T TD;
  {typedefs}function void make(); int a; {body} endfunction
endclass
module top; {top} endmodule
"
        )
    };
    let used = "Box#(C) b = new; initial b.make();";
    let built_in = "`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (TD::new)";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_typed_constructor_call_through_a_typedef_of_the_type_parameter",
            &through("T item; item = TD::new();", used),
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_in_the_default_specialization",
            &through("T item; item = TD::new();", "Box b = new; initial b.make();"),
            &[],
            &[],
        ),
        (
            "a_typed_constructor_call_with_a_named_argument",
            "class C; int x; function new(int y); x = y; endfunction endclass\nclass Box #(type T = C);\n  typedef T TD;\n  function void make(); T item; item = TD::new(.y(2)); $display(item.x); endfunction\nendclass\nmodule top; Box#(C) b = new; initial b.make(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_virtual_class_given_to_the_type_parameter",
            &through("T item; item = TD::new();", "Box#(V) b = new; initial b.make();"),
            &[refused],
            &[&typed_virtual("TD::new")],
        ),
        (
            "a_constructor_declared_local_in_the_class_given",
            "class C; local function new(); endfunction endclass
class Box #(type T = C);
  typedef T TD;
  function void make(); T item; item = TD::new(); endfunction
endclass
module top; Box#(C) b = new; initial b.make(); endmodule
",
            &["'new' is hidden as 'local' within this context"],
            &[
                "`new` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (TD::new)",
            ],
        ),
        (
            "a_named_argument_the_constructor_does_not_declare",
            "class C; function new(int y); endfunction endclass
class Box #(type T = C);
  typedef T TD;
  function void make(); T item; item = TD::new(.zzz(2)); endfunction
endclass
module top; Box#(C) b = new; initial b.make(); endmodule
",
            &["No such argument 'zzz' in call to function 'new'"],
            &["argument `zzz` is not declared by `new`"],
        ),
        (
            "a_built_in_type_given_to_the_type_parameter",
            "class Box #(type T = int);
  typedef T TD;
  function void make(); T item; item = TD::new(); endfunction
endclass
module top; Box b = new; initial b.make(); endmodule
",
            &["dotted expressions in parameters"],
            &[built_in],
        ),
        (
            "a_class_parameter_after_the_typedef",
            &members("", "a = TD::P;", used),
            &[],
            &[],
        ),
        (
            "a_static_property_after_the_typedef",
            &members("", "a = TD::S;", used),
            &[],
            &[],
        ),
        (
            "a_static_method_after_the_typedef",
            &members("", "a = TD::f(1);", used),
            &[],
            &[],
        ),
        (
            "a_nested_class_and_its_static_property",
            &members("", "a = TD::N::q;", used),
            &[],
            &[],
        ),
        (
            "a_static_member_inherited_from_a_base_class",
            &members("", "a = TD::s;", used),
            &[],
            &[],
        ),
        (
            "the_class_given_through_a_typedef",
            "class C; static int S = 1; endclass
typedef C D;
class Box #(type T = C);
  typedef T TD;
  function void make(); int a; a = TD::S; endfunction
endclass
module top; Box#(D) b = new; initial b.make(); endmodule
",
            &[],
            &[],
        ),
        (
            "through_a_typedef_of_the_typedef",
            &members("typedef TD TD2;
  ", "a = TD2::P; a = TD2::N::q;", used),
            &[],
            &[],
        ),
        (
            "a_parameterized_class_given_as_a_specialization",
            "class C #(int P = 1); static int s; endclass
class Box #(type T = C);
  typedef T TD;
  function void make(); int a; a = TD::P; a = TD::s; endfunction
endclass
module top; Box#(C#(2)) b = new; initial b.make(); endmodule
",
            &[],
            &[],
        ),
        (
            "a_method_that_is_not_static_after_the_typedef",
            &members("", "a = TD::g();", used),
            &["Cannot call non-static member function 'g' without object"],
            &[
                "`g` is a method of the class `C` that is not static, so it is called through an object, not after `::` outside the class (TD::g)",
            ],
        ),
        (
            "a_member_the_class_does_not_declare",
            &members("", "a = TD::zzz;", used),
            &["Can't find definition of scope/variable/func: 'zzz'"],
            &["`zzz` is not declared in class `C` (TD::zzz)"],
        ),
        (
            "a_member_a_second_specialization_lacks",
            &members(
                "",
                "a = TD::P;",
                "Box#(C) a = new; Box#(D) b = new; initial begin a.make(); b.make(); end",
            ),
            &["Can't find definition of scope/variable/func: 'P'"],
            &["`P` is not declared in class `D` (TD::P)"],
        ),
        (
            "a_static_member_declared_local",
            &members("", "a = TD::l;", used),
            &["'l' is hidden as 'local' within this context"],
            &[
                "`l` is `local` in the class `C`, so it is read in that class alone, and this name is written in the class `Box` (TD::l)",
            ],
        ),
        (
            "a_named_argument_of_a_static_method",
            &members("", "a = TD::f(.zzz(1));", used),
            &["No such argument 'zzz' in call to function 'f'"],
            &["argument `zzz` is not declared by `f`"],
        ),
        (
            "a_typedef_with_a_dimension_of_its_own",
            &members("typedef T TA[2];
  ", "a = TA::P;", used),
            &["Package/class for ':: reference' not found: 'TA'"],
            &["`TA` is a type; `::` needs a package, a type or a class (TA::P)"],
        ),
        (
            "a_class_no_specialization_of_which_is_used",
            &members("", "a = TD::zzz;", "initial $display(1);"),
            &[],
            &[],
        ),
        (
            "a_type_parameter_of_a_module",
            "class C; parameter P = 3; endclass
module m #(type T = C);
  typedef T TD;
  int a; initial a = TD::P;
endmodule
module top; m#(C) u(); endmodule
",
            &[],
            &[],
        ),
        (
            "a_type_parameter_of_a_module_given_a_built_in_type",
            "class C; parameter P = 3; endclass
module m #(type T = C);
  typedef T TD;
  int a; initial a = TD::P;
endmodule
module top; m#(int) u(); endmodule
",
            &["dotted expressions in parameters"],
            &[
                "`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (TD::P)",
            ],
        ),
        (
            "a_typedef_reached_after_a_specialization",
            "class C; static int P = 3; endclass
class D; endclass
class Box #(type T = C);
  typedef T TD;
endclass
module top;
  Box#(D) b = new;
  int a = Box#(C)::TD::P;
endmodule
",
            &[],
            &[],
        ),
        (
            "a_typedef_reached_after_a_specialization_whose_class_lacks_the_member",
            "class C; static int P = 3; endclass
class D; endclass
class Box #(type T = C);
  typedef T TD;
endclass
module top;
  Box#(C) b = new;
  int a = Box#(D)::TD::P;
endmodule
",
            &["Can't find definition of scope/variable/func: 'P'"],
            &["`P` is not declared in class `D` (Box#(D)::TD::P)"],
        ),
        (
            "the_receiver_class_named_in_the_class",
            "class C; static int P = 3; endclass
class Box #(type T = C);
  typedef T TD;
  function void make(); int a; a = Box::TD::P; endfunction
endclass
module top; Box#(C) b = new; initial b.make(); endmodule
",
            &[],
            &[],
        ),
        (
            "a_class_derived_from_the_one_that_declares_the_parameter",
            "class C; static int P = 3; endclass
class Box #(type T = C);
  typedef T TD;
endclass
class E #(type U = C) extends Box#(U);
  function void run(); int a; a = TD::P; endfunction
endclass
module top; E#(C) e = new; initial e.run(); endmodule
",
            &[],
            &[],
        ),
        (
            "a_class_derived_from_the_one_that_declares_the_parameter_in_a_specialization_whose_class_lacks_the_member",
            "class C; static int P = 3; endclass
class D; endclass
class Box #(type T = C);
  typedef T TD;
endclass
class E #(type U = C) extends Box#(U);
  function void run(); int a; a = TD::P; endfunction
endclass
module top; E#(D) e = new; initial e.run(); endmodule
",
            &["Can't find definition of scope/variable/func: 'P'"],
            &["`P` is not declared in class `D` (TD::P)"],
        ),
        (
            "a_class_nested_in_the_generic_one",
            "class C; static int P = 3; endclass
class Outer #(type T = C);
  typedef T TD;
  class Inner; int a = TD::P; endclass
  Inner i = new;
endclass
module top; Outer#(C) o = new; initial $display(o.i.a); endmodule
",
            &[],
            &[],
        ),
        (
            "a_typedef_of_a_type_parameter_of_a_package",
            "class C; static int P = 3; endclass
package pk;
  parameter type T = C;
  typedef T TD;
  static int Q = TD::P;
endpackage
module top; int a = pk::TD::P; int b = pk::Q; endmodule
",
            &[],
            &[],
        ),
        (
            "a_typedef_of_a_type_parameter_of_the_unit",
            "class C; parameter P = 3; endclass
parameter type T = C;
typedef T TD;
module top; int a; initial a = TD::P; endmodule
",
            &[],
            &[],
        ),
        (
            "a_typedef_of_a_type_parameter_of_the_unit_after_the_unit_named",
            "class C; parameter P = 3; endclass
parameter type T = C;
typedef T TD;
module top; int a; initial a = $unit::TD::P; endmodule
",
            &[],
            &[],
        ),
        (
            "a_typedef_of_a_type_parameter_of_the_unit_in_a_function_of_the_unit",
            "class C; parameter P = 3; endclass
parameter type T = C;
typedef T TD;
function int f(); return TD::P; endfunction
module top; initial $display(f()); endmodule
",
            &[],
            &[],
        ),
        (
            "a_member_the_class_lacks_after_a_typedef_of_the_unit",
            "class C; parameter P = 3; endclass
parameter type T = C;
typedef T TD;
module top; int a; initial a = TD::zzz; endmodule
",
            &["Can't find definition of scope/variable/func: 'zzz'"],
            &["`zzz` is not declared in class `C` (TD::zzz)"],
        ),
    ];
    check_with_verilator("typedef-of-type-parameter-scope", programs);
}

#[test]
fn names_after_a_typedef_of_a_type_parameter_follow_the_standard_where_verilator_differs() {
    // After the parameter a typedef names, as after the parameter itself,
    // `::` reaches a member that is not static only through an implicit
    // object of the class (IEEE 1800 §8.10), and outside the class the
    // unadorned name of a parameterized class is not a prefix of `::`
    // (§8.25.1). Verilator 5.054 reads a property that is not static after
    // the typedef and passes the unadorned name with a `NONSTD` warning.
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_property_that_is_not_static_after_the_typedef",
            "class C; int x; endclass
class Box #(type T = C);
  typedef T TD;
  function void make(); int a; a = TD::x; endfunction
endclass
module top; Box#(C) b = new; initial b.make(); endmodule
",
            &[],
            &[
                "`x` is a property of the class `C` that is not static, so it is read through an object, not after `::` outside the class (TD::x)",
            ],
        ),
        (
            "the_unadorned_name_outside_the_class",
            "class C; static int P = 3; endclass
class Box #(type T = C);
  typedef T TD;
endclass
class E extends Box#(C);
  function void run(); int a; a = Box::TD::P; endfunction
endclass
module top; E e = new; initial e.run(); endmodule
",
            &[],
            &[
                "`Box` is a parameterized class; outside the class, `::` needs a specialization, `Box#()` or `Box#(...)` (Box::TD::P)",
            ],
        ),
    ];
    check_with_verilator("typedef-of-type-parameter-scope-disagreements", programs);
}

#[test]
fn names_after_a_typedef_of_a_type_parameter_of_the_unit_match_the_references() {
    // A type parameter may be declared at the compilation unit (A.1.1,
    // A.1.2), and a typedef of it is another name of the type its default
    // names (§6.18, §6.20.1): a typed constructor call through the typedef
    // constructs an object of that class (§8.8), whose constructor is
    // called under §8.18 and whose named arguments name its formals
    // (§13.5.2.1). Icarus Verilog 13.0 reads the call through the typedef
    // as it does through the parameter, and reports a syntax error for
    // every other name after `::`; Verilator 5.054 reads and refuses the
    // same programs. Before, the resolver reported the typedef as no
    // scope.
    let typed_virtual = |written: &str| {
        format!(
            "`{written}` constructs an object of the virtual class `V`; an object of an abstract class shall not be constructed directly, and its constructor is called only through the constructor of a class derived from it that is not virtual (§8.21, §8.8) ({written})"
        )
    };
    let programs = [
        Typed {
            name: "a_typed_constructor_call_through_the_typedef_of_the_unit",
            program: "class C; endclass
parameter type T = C;
typedef T TD;
module top; T item; initial item = TD::new(); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_typed_constructor_call_without_an_argument_list",
            program: "class C; endclass
parameter type T = C;
typedef T TD;
module top; T item; initial item = TD::new; endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_typed_constructor_call_with_a_named_argument",
            program: "class C; int x; function new(int y); x = y; endfunction endclass
parameter type T = C;
typedef T TD;
module top; T item; initial begin item = TD::new(.y(2)); $display(item.x); end endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_virtual_class_given_to_the_parameter",
            program: "virtual class V; endclass
parameter type T = V;
typedef T TD;
module top; T item; initial item = TD::new(); endmodule
",
            verilator: "Illegal to call 'new' using an abstract virtual class 'V'",
            iverilog: "Can not create object of virtual class `V`",
            ours: &[&typed_virtual("TD::new")],
        },
        Typed {
            name: "a_named_argument_the_constructor_does_not_declare",
            program: "class C; function new(int y); endfunction endclass
parameter type T = C;
typedef T TD;
module top; T item; initial item = TD::new(.zzz(2)); endmodule
",
            verilator: "No such argument 'zzz' in call to function 'new'",
            iverilog: "No argument called `zzz`",
            ours: &["argument `zzz` is not declared by `new`"],
        },
        Typed {
            name: "a_built_in_type_given_to_the_parameter",
            program: "parameter type T = int;
typedef T TD;
module top; T item; initial item = TD::new(); endmodule
",
            verilator: "dotted expressions in parameters",
            iverilog: "Class/null r-value not allowed in this context",
            ours: &[
                "`TD` is a typedef of the type parameter `T`, which is `int`, which is not a scope; `::` needs a package, a type or a class (TD::new)",
            ],
        },
    ];
    check_typed("unit-typedef-of-type-parameter-scope", &programs);
}

/// A forward typedef is completed by the definition of its type in the
/// same scope (IEEE 1800 §6.18, §8.27), and a forward declaration nothing
/// completes is an error. Both references accept a definition after its
/// forward declaration, with the dimensions the definition writes and
/// whichever of the two writes the name as an escaped identifier; neither
/// refuses a forward declaration nothing completes until it is used, and
/// Icarus Verilog 13.0 refuses a definition that does not conform to the
/// basic data type a forward declaration names, a built-in type, a typedef
/// of a type that is another and an array among them, and a forward
/// declaration in a module completed only by a class of the compilation
/// unit, as the standard does. Verilator 5.054 reads them all. The resolver
/// follows the standard: it reports the forward declaration nothing
/// completes and the definition of another basic data type, naming the
/// declaration that says the other type where Icarus names the first of
/// the name. Icarus reads no unpacked struct, so the program whose
/// definition is an array of one has Verilator alone. Before, the resolver
/// reported every definition after a forward declaration as a second
/// declaration of the name.
#[test]
fn forward_typedefs_match_the_references() {
    let undefined =
        "is declared forward as a typedef, and no definition of the type is declared in the scope";
    let mut chain = String::from("typedef enum E;\ntypedef int A0;\n");
    for i in 1..=40 {
        chain.push_str(&format!("typedef A{} A{i};\n", i - 1));
    }
    chain.push_str("typedef A40 E;\nmodule top; E e; initial $display(e); endmodule\n");
    let programs = [
        Typed {
            name: "an_enum_defined_after_its_forward_declarations",
            program: "typedef E;
typedef enum E;
typedef enum { ONE, TWO } E;
module top; E e = ONE; initial $display(e); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "an_array_typedef_defined_after_its_forward_declaration",
            program: "typedef enum { A, B } E_t;
typedef F;
typedef E_t F[2];
module top; F f; initial $display(f[0]); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_forward_declaration_after_the_definition",
            program: "typedef struct packed { int a; } S;
typedef S;
typedef struct S;
module top; S s; initial $display(s.a); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_forward_declaration_nothing_completes",
            program: "typedef S;
module top; initial $display(1); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[&format!("`S` {undefined}")],
        },
        Typed {
            name: "a_use_of_a_forward_declaration_nothing_completes",
            program: "typedef S;
module top; S s; endmodule
",
            verilator: "Can't find typedef/interface: 'S'",
            iverilog: "Undefined type `S`",
            ours: &[&format!("`S` {undefined}")],
        },
        Typed {
            name: "a_class_defined_after_a_forward_declaration_as_a_struct",
            program: "typedef struct S;
class S; int a; endclass
module top; S s; endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is defined as a class, but it is declared forward as a struct at 1:16"],
        },
        Typed {
            name: "a_struct_defined_after_a_forward_declaration_as_a_class",
            program: "typedef class S;
typedef struct packed { int a; } S;
module top; S s; initial $display(s.a); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `class`",
            ours: &["`S` is defined as a struct, but it is declared forward as a class at 1:15"],
        },
        Typed {
            name: "a_forward_declaration_completed_only_in_an_enclosing_scope",
            program: "class C; endclass
module top; typedef class C; C c; endmodule
",
            verilator: "",
            iverilog: "Undefined type `C`",
            ours: &[&format!("`C` {undefined}")],
        },
        // The definition gives the type its dimensions: an element of the
        // array is the struct. Icarus reads no unpacked struct.
        Typed {
            name: "an_array_of_structs_defined_after_its_forward_declaration",
            program: "typedef S;
typedef struct { int a; } S[2];
module top; S s; initial $display(s[0].a); endmodule
",
            verilator: "",
            iverilog: "sorry: Unpacked structs not supported",
            ours: &[],
        },
        Typed {
            name: "a_packed_array_of_structs_defined_after_its_forward_declaration",
            program: "typedef S;
typedef struct packed { int a; } [1:0] S;
module top; S s; initial $display(s[0].a); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        // An escaped identifier is the identifier it escapes.
        Typed {
            name: "a_definition_written_as_an_escaped_identifier",
            program: "typedef S;
typedef int \\S ;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_forward_class_declaration_written_as_an_escaped_identifier",
            program: "typedef class \\C ;
class C; int x; endclass
module top; C c; initial $display(1); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "an_escaped_typedef_with_a_literal_backslash",
            program: r"typedef int S;
typedef \\S ;
typedef int \\S ;
module top; S a; \\S b; endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_long_chain_of_aliases_to_a_scalar",
            program: &chain,
            verilator: "",
            iverilog: "It was forward declared as `enum`",
            ours: &["`E` is defined as a type that is not an enum"],
        },
        // A definition of no basic data type does not conform to a forward
        // declaration that names one, before it or after it.
        Typed {
            name: "a_built_in_type_defined_after_a_forward_declaration_as_a_struct",
            program: "typedef struct S;
typedef int S;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is defined as a type that is not a struct, but it is declared forward as a struct at 1:16"],
        },
        Typed {
            name: "a_built_in_type_defined_before_a_forward_declaration_as_a_struct",
            program: "typedef int S;
typedef struct S;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is declared forward as a struct, but it is defined as a type that is not a struct at 1:13"],
        },
        Typed {
            name: "a_built_in_type_defined_after_a_forward_declaration_as_a_class",
            program: "typedef class S;
typedef int S;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `class`",
            ours: &["`S` is defined as a type that is not a class, but it is declared forward as a class at 1:15"],
        },
        // A typedef of a named type defines what that type is.
        Typed {
            name: "a_typedef_of_a_built_in_type_after_a_forward_declaration_as_an_enum",
            program: "typedef int T;
typedef enum E;
typedef T E;
module top; E e; initial $display(e); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `enum`",
            ours: &["`E` is defined as a type that is not an enum, but it is declared forward as an enum at 2:14"],
        },
        Typed {
            name: "a_typedef_of_a_struct_after_a_forward_declaration_as_a_struct",
            program: "typedef struct packed { int a; } T;
typedef struct S;
typedef T S;
module top; S s; initial $display(s.a); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_typedef_of_an_enum_after_a_forward_declaration_as_a_struct",
            program: "typedef enum { A, B } T;
typedef struct S;
typedef T S;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is defined as an enum, but it is declared forward as a struct at 2:16"],
        },
        Typed {
            name: "a_typedef_of_a_class_after_a_forward_declaration_as_a_class",
            program: "typedef class S;
class C; int x; endclass
typedef C S;
module top; S s; initial $display(1); endmodule
",
            verilator: "",
            iverilog: "",
            ours: &[],
        },
        Typed {
            name: "a_typedef_of_a_class_after_a_forward_declaration_as_a_struct",
            program: "typedef struct S;
class C; int x; endclass
typedef C S;
module top; S s; initial $display(1); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is defined as a class, but it is declared forward as a struct at 1:16"],
        },
        // An array of the basic data type named is not that type.
        Typed {
            name: "an_array_of_enums_defined_after_a_forward_declaration_as_an_enum",
            program: "typedef enum S;
typedef enum { A, B } S[2];
module top; S s; initial $display(s[0]); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `enum`",
            ours: &["`S` is defined as an array, but it is declared forward as an enum at 1:14"],
        },
        Typed {
            name: "a_packed_array_of_structs_defined_after_a_forward_declaration_as_a_struct",
            program: "typedef struct S;
typedef struct packed { int a; } [1:0] S;
module top; S s; initial $display(s[0].a); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is defined as an array, but it is declared forward as a struct at 1:16"],
        },
        // The declaration that names the other basic data type is the one
        // the resolver gives: the second line of each, where Icarus gives
        // the first declaration of the name.
        Typed {
            name: "an_enum_defined_after_a_forward_declaration_by_name_and_one_as_a_struct",
            program: "typedef S;
typedef struct S;
typedef enum { A } S;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is defined as an enum, but it is declared forward as a struct at 2:16"],
        },
        Typed {
            name: "a_forward_declaration_as_a_struct_after_the_definition_of_an_enum",
            program: "typedef S;
typedef enum { A } S;
typedef struct S;
module top; S s; initial $display(s); endmodule
",
            verilator: "",
            iverilog: "It was forward declared as `struct`",
            ours: &["`S` is declared forward as a struct, but it is defined as an enum at 2:20"],
        },
    ];
    check_typed("forward-typedefs", &programs);
}

/// An interface class shall be declared before it is implemented or
/// extended, and neither a class nor an interface class takes a forward
/// typedef of one (IEEE 1800 §8.26.4). Icarus Verilog 13.0 reads no
/// interface class. Verilator 5.054 accepts a class that implements an
/// interface class declared after it, an interface class that extends one
/// and a forward typedef of one; the resolver reports each at the name in
/// the clause. The same test holds the programs of a forward declaration of
/// a class, which Verilator accepts, to that verdict.
#[test]
fn interface_classes_declared_after_their_use_follow_the_standard() {
    let later =
        "an interface class shall be declared before it is implemented or extended (§8.26.4)";
    let forward = "a class shall not implement a forward typedef for an interface class, nor shall an interface class extend one (§8.26.4)";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "two_classes_that_hold_a_handle_to_each_other",
            "typedef class C2;
class C1; C2 c; endclass
class C2; C1 c; endclass
module top; initial $display(1); endmodule
",
            &[],
            &[],
        ),
        (
            "a_class_declared_after_its_forward_declaration_and_its_uses",
            "module top;
  typedef class C;
  C#(1, real) v2;
  C#(.p(2), .T(real)) v3;
  class C #(parameter p = 2, type T = int);
  endclass
endmodule
",
            &[],
            &[],
        ),
        (
            "a_forward_declaration_of_an_interface_class_a_class_implements",
            "typedef interface class D;
class B implements D; virtual function bit f(); return 0; endfunction endclass
interface class D; pure virtual function bit f(); endclass
module top; endmodule
",
            &[],
            &[&format!(
                "`D` is a forward typedef of an interface class, which `B` implements; {forward}"
            )],
        ),
        (
            "a_forward_declaration_of_an_interface_class_an_interface_class_extends",
            "typedef interface class D;
interface class E extends D; endclass
interface class D; pure virtual function bit f(); endclass
module top; endmodule
",
            &[],
            &[&format!(
                "`D` is a forward typedef of an interface class, which `E` extends; {forward}"
            )],
        ),
        (
            "an_interface_class_declared_after_the_class_that_implements_it",
            "package p;
  class B implements A; virtual function bit f(); return 0; endfunction endclass
  interface class A; pure virtual function bit f(); endclass
endpackage
module top; endmodule
",
            &[],
            &[&format!(
                "`A` is declared after `B`, which implements it; {later}"
            )],
        ),
        (
            // At the compilation unit the name is used before its
            // definition in the unit too (§3.12.1), which the reference
            // walk reports first.
            "an_interface_class_declared_after_the_interface_class_that_extends_it",
            "interface class C extends A; endclass
interface class A; pure virtual function bit f(); endclass
module top; endmodule
",
            &[],
            &["`A` is used before its declaration: the design element is declared at 2:1"],
        ),
        (
            "an_interface_class_alias_completed_after_the_clauses",
            "interface class I; endclass
typedef interface class Alias;
class C implements Alias; endclass
interface class D extends Alias; endclass
typedef I Alias;
module top; endmodule
",
            &["REFDTYPE 'I' not linked to type"],
            &[
                &format!("`Alias` is a forward typedef of an interface class, which `C` implements; {forward}"),
                &format!("`Alias` is a forward typedef of an interface class, which `D` extends; {forward}"),
            ],
        ),
        (
            "an_interface_class_alias_completed_before_the_clauses",
            "interface class I; endclass
typedef interface class Alias;
typedef I Alias;
class C implements Alias; endclass
interface class D extends Alias; endclass
module top; endmodule
",
            &[],
            &[],
        ),
        (
            "a_forward_declaration_after_the_interface_class",
            "interface class D; pure virtual function bit f(); endclass
typedef interface class D;
class B implements D; virtual function bit f(); return 0; endfunction endclass
module top; endmodule
",
            &[],
            &[],
        ),
    ];
    check_with_verilator("interface-class-declared", programs);
}

/// The package name space is apart from the name spaces the search of a
/// simple name reads (IEEE 1800 §3.13): a package is found by no simple
/// name, a declaration of the compilation unit can share its name, and the
/// name before `::` is the package where the scope rules do not resolve it
/// (§23.7.1). Icarus Verilog 13.0 answers `syntax error` to each of these
/// programs, so Verilator 5.054 is their one reference, and it agrees.
#[test]
fn package_names_agree_with_verilator() {
    let simple = "`p` is a package, which a simple name does not refer to";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_package_name_as_a_value",
            "package p; parameter int N = 3; endpackage\nmodule top; int x = p; endmodule\n",
            &["Can't find definition of variable: 'p'"],
            &[&format!("top.sv:2:21: error: {simple}")],
        ),
        (
            "a_package_name_as_a_value_in_a_procedural_block",
            "package p; parameter int N = 3; endpackage\nmodule top; int x; initial begin x = p; $display(p); end endmodule\n",
            &["Can't find definition of variable: 'p'"],
            &[
                &format!("top.sv:2:38: error: {simple}"),
                &format!("top.sv:2:50: error: {simple}"),
            ],
        ),
        (
            "a_package_name_as_a_type",
            "package p; parameter int N = 3; endpackage\nmodule top; p v; endmodule\n",
            &["Can't find typedef/interface: 'p'"],
            &[&format!("top.sv:2:13: error: {simple}")],
        ),
        (
            "a_package_name_after_the_unit_scope",
            "package p; parameter int N = 3; endpackage\nmodule top; int x = $unit::p::N; endmodule\n",
            &["Package/class for ':: reference' not found: 'p'"],
            &[&format!("top.sv:2:28: error: {simple}")],
        ),
        (
            "a_package_name_as_an_actual_of_a_bind",
            concat!(
                "package p; parameter int N = 3; endpackage\n",
                "module child #(int W = 1); endmodule\n",
                "module m; endmodule\n",
                "module top; m a(); endmodule\n",
                "bind m child #(.W(p)) u();\n",
            ),
            &["Expecting expression to be constant, but variable isn't const: 'p'"],
            &[&format!("top.sv:5:19: error: {simple}")],
        ),
        (
            "a_package_name_before_a_dot",
            "package p; parameter int N = 3; endpackage\nmodule top; int x = p.N; initial $display(x); endmodule\n",
            &["Can't find definition of scope/variable: 'p'"],
            &["`p` is a package; its names are read with `::` (p.N)"],
        ),
        (
            "a_variable_of_the_unit_with_the_name_of_a_package",
            "package p; parameter int N = 3; endpackage\nint p;\nmodule top; int x = p; initial $display(x); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_of_the_unit_with_the_name_of_a_package",
            "package p; parameter int N = 3; endpackage\nclass p; static int M = 7; endclass\nmodule top; int x = p::M; initial $display(x); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_of_the_module_with_the_name_of_a_package",
            "package p; parameter int N = 3; endpackage\nmodule top; class p; static int M = 7; endclass int x = p::M; initial $display(x); endmodule\n",
            &[],
            &[],
        ),
        (
            "an_import_after_a_variable_with_the_name_of_the_package",
            "package p; parameter int N = 3; endpackage\nmodule top; int p; int x = p; import p::*; int y = N; initial $display(x, y); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_variable_declared_after_the_package_is_named",
            "package p; parameter int N = 3; endpackage\nmodule top; int x = p::N; int p; initial $display(x); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_module_with_the_name_of_a_package",
            "package p; parameter int N = 3; endpackage\nmodule p; endmodule\nmodule top; int x = p::N; initial $display(x); endmodule\n",
            &[],
            &[],
        ),
    ];
    check_with_verilator("package-names-agree", programs);
}

/// "If the prefix name can be resolved using the normal scope resolution
/// rules, the `::` shall denote the class scope resolution operator.
/// Otherwise the `::` shall denote the package scope resolution operator"
/// (IEEE 1800 §23.7.1), and the left operand of the class scope resolution
/// operator is a class, a covergroup, a coverpoint, a cross, a typedef or
/// a type parameter (§8.23): a variable or a parameter the scope rules
/// find is none of them, though a package has its name. Verilator 5.054
/// reads the package; the resolver reports the name before `::`.
#[test]
fn package_names_hidden_before_the_scope_operator_follow_the_standard() {
    let hidden = "`::` needs a package, a type or a class, and this declaration hides package `p`: a prefix the scope rules resolve is not looked up among the packages (§23.7.1) (p::N)";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_variable_of_the_module",
            "package p; parameter int N = 3; endpackage\nmodule top; int p; int x = p::N; initial $display(x); endmodule\n",
            &[],
            &[&format!("top.sv:2:28: error: `p` is a variable; {hidden}")],
        ),
        (
            "a_parameter_of_the_module",
            "package p; parameter int N = 3; endpackage\nmodule top; parameter int p = 5; int x = p::N; initial $display(x); endmodule\n",
            &[],
            &[&format!("top.sv:2:42: error: `p` is a parameter; {hidden}")],
        ),
        (
            "a_variable_of_the_unit",
            "package p; parameter int N = 3; endpackage\nint p;\nmodule top; int x = p::N; initial $display(x); endmodule\n",
            &[],
            &[&format!("top.sv:3:21: error: `p` is a variable; {hidden}")],
        ),
    ];
    check_with_verilator("package-names-hidden", programs);
}

/// The classes of the built-in package `std` are read with no declaration
/// (IEEE 1800-2017 §26.7) and have the methods of §15.3, §15.4 and §9.7 and
/// no other, and a declaration of the user comes before them. Icarus Verilog
/// 13.0 answers `syntax error` to each program, so Verilator 5.054 is their
/// one reference, and it agrees.
#[test]
fn std_classes_agree_with_verilator() {
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "the_types",
            "module top; process p; mailbox #(int) m; semaphore s; endmodule\n",
            &[],
            &[],
        ),
        (
            "the_types_after_std",
            "module top; std::mailbox #(int) m = new; std::semaphore s = new(1); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_static_method",
            "module top; initial begin process p; p = process::self(); end endmodule\n",
            &[],
            &[],
        ),
        ("an_import", "module top; import std::*; endmodule\n", &[], &[]),
        (
            "an_import_by_name",
            "module top; import std::process; process p; endmodule\n",
            &[],
            &[],
        ),
        (
            "after_the_unit_scope",
            "module top; $unit::mailbox #(int) m; initial $unit::process::self().kill(); endmodule\n",
            &[],
            &[],
        ),
        (
            "the_methods_of_a_semaphore",
            "module top; semaphore s = new(1); int i; initial begin s.put(); s.put(2); s.get(); s.get(2); i = s.try_get(); i = s.try_get(2); end endmodule\n",
            &[],
            &[],
        ),
        (
            "the_methods_of_a_mailbox",
            "module top; mailbox #(int) m = new(4); int i; initial begin m.put(1); i = m.try_put(1); m.get(i); i = m.try_get(i); m.peek(i); i = m.try_peek(i); i = m.num(); end endmodule\n",
            &[],
            &[],
        ),
        (
            "the_methods_of_a_process",
            "module top; process p; process::state q; string r; initial begin p = process::self(); q = p.status(); p.kill(); p.await(); p.suspend(); p.resume(); p.srandom(1); r = p.get_randstate(); p.set_randstate(r); end endmodule\n",
            &[],
            &[],
        ),
        (
            "the_states_of_a_process",
            "module top; process p; initial begin p = process::self(); if (p.status() inside {process::FINISHED, process::RUNNING, process::WAITING, process::SUSPENDED, process::KILLED}) $display(p.status().name()); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_base_class",
            "class S extends semaphore; function new(); super.new(1); endfunction endclass\nclass M extends std::mailbox #(int); endclass\nmodule top; S s = new; M m = new; initial begin s.get(); m.put(1); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_type_argument",
            "class C #(type T = process); T t; endclass\nmodule sub #(type T = int); mailbox #(T) m = new; endmodule\nmodule top; C c; C #(mailbox #(int)) d; sub #(semaphore) s(); initial c.t.kill(); endmodule\n",
            &[],
            &[],
        ),
        (
            "a_cast_an_index_type_and_a_type_query",
            "module top; process p; int a[process]; initial begin p = process'(null); a[p] = $bits(process); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_package_that_exports_std",
            "package p; import std::*; export std::*; process a; endpackage\nmodule top; import p::*; process b; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_of_the_unit_and_that_of_std",
            "class mailbox; int k; endclass\nmodule top; mailbox m = new; std::mailbox #(int) b = new; initial begin m.k = 1; b.put(1); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_class_of_a_package_imported_in_the_module",
            "package p; class process; int k; endclass endpackage\nmodule top; import p::*; process a; std::process b; initial begin a.k = 1; b.kill(); end endmodule\n",
            &[],
            &[],
        ),
        (
            "a_variable_and_a_module_of_the_name",
            "module process(input a); endmodule\nmodule top; int semaphore; wire a; process u(a); initial semaphore = 1; std::semaphore s; endmodule\n",
            &[],
            &[],
        ),
        (
            "a_variable_declared_after_the_class_is_used",
            "module top; mailbox #(int) m; int mailbox; endmodule\n",
            &[],
            &[],
        ),
        (
            "no_method_of_a_semaphore",
            "module top; semaphore s; initial s.peek(1); endmodule\n",
            &["Class method 'peek' not found in class 'semaphore'"],
            &["top.sv:1:36: error: `s` is a variable and has no member `peek` (s.peek)"],
        ),
        (
            "no_method_of_a_mailbox",
            "module top; mailbox #(int) m; initial m.size(); endmodule\n",
            &["Class method 'size' not found in class 'mailbox#(int)'"],
            &["top.sv:1:41: error: `m` is a variable and has no member `size` (m.size)"],
        ),
        (
            "no_method_of_a_process",
            "module top; process p; initial p.stop(); endmodule\n",
            &["Class method 'stop' not found in class 'process'"],
            &["top.sv:1:34: error: `p` is a variable and has no member `stop` (p.stop)"],
        ),
        (
            "no_static_method_of_a_process",
            "module top; initial process::stop(); endmodule\n",
            &["Can't find definition of task/function: 'stop'"],
            &["top.sv:1:30: error: `stop` is not declared in class `process` (process::stop)"],
        ),
        (
            "no_function_of_std",
            "module top; int a; initial std::nosuch(a); endmodule\n",
            &["Can't find definition of task/function: 'nosuch'"],
            &["top.sv:1:33: error: `nosuch` is not exported by package `std` (std::nosuch)"],
        ),
        (
            "no_type_of_std",
            "module top; std::nosuch a; endmodule\n",
            &["Can't find typedef/interface: 'nosuch'"],
            &["top.sv:1:18: error: `nosuch` is not exported by package `std` (std::nosuch)"],
        ),
        (
            "an_undeclared_variable",
            "module top; int x; initial x = process; endmodule\n",
            &["Data type used where a non-data type is expected: 'process'"],
            &["top.sv:1:32: error: `process` is not declared"],
        ),
        (
            "a_class_of_the_unit_declared_after_its_use",
            "module top; mailbox m; endmodule\nclass mailbox; int k; endclass\n",
            &["Reference to 'mailbox' before declaration"],
            &["top.sv:1:13: error: `mailbox` is used before its declaration"],
        ),
        (
            "a_method_declared_outside_its_class",
            "function int mailbox::nosuch(int k); return 1; endfunction\nmodule top; endmodule\n",
            &["extern not found that declares 'nosuch'"],
            &["`mailbox::nosuch` is declared in another scope than the class `mailbox`"],
        ),
    ];
    check_with_verilator("std-classes", programs);
}

/// Where Verilator 5.054 and the resolver differ on the built-in package
/// `std`, the resolver follows IEEE 1800-2017: a mailbox with no type
/// argument is typeless (§15.4.9), the names of `std` are available "unless
/// they are redefined by user code" (§26.7), an object of `process` is not
/// constructed and its class not extended (§9.7), a `bind` directive does
/// not see what is imported into `$unit` (§23.11), and an import of a name
/// into `$unit` after a use that read it from `std` there is illegal (§26.3).
#[test]
fn std_class_disagreements_with_verilator_follow_the_standard() {
    let untyped = "Class parameter type without default value is never given value";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_mailbox_with_no_type_argument",
            "module top; mailbox m = new; initial m.put(1); endmodule\n",
            &[untyped],
            &[],
        ),
        (
            "an_import_of_the_mailbox_by_name",
            "module top; import std::mailbox; mailbox #(int) m; endmodule\n",
            &[untyped],
            &[],
        ),
        (
            "a_user_package_imported_by_wildcard_in_the_unit",
            "package p; class mailbox; int k; endclass endpackage\nimport p::*;\nmodule top; mailbox m = new; initial m.k = 1; endmodule\n",
            &[untyped],
            &[],
        ),
        (
            "a_user_package_imported_by_name_in_the_unit",
            "package p; class semaphore; int k; endclass endpackage\nimport p::semaphore;\nmodule top; semaphore s = new; initial s.k = 1; endmodule\n",
            &["Member 'k' not found in class 'semaphore'"],
            &[],
        ),
        (
            "two_user_packages_that_export_the_name",
            "package p; class mailbox; endclass endpackage\npackage q; class mailbox; endclass endpackage\nimport p::*; import q::*;\nmodule top; mailbox m; endmodule\n",
            &[untyped],
            &["top.sv:4:13: error: `mailbox` is ambiguous: it is exported by `p` and `q`"],
        ),
        (
            "a_class_declared_later_in_the_module",
            "module top; mailbox m; class mailbox; int k; endclass initial m.k = 1; endmodule\n",
            &["Reference to 'mailbox' before declaration"],
            &[],
        ),
        (
            "a_user_package_named_process",
            "package process; int k; endpackage\nmodule top; initial process::k = 1; endmodule\n",
            &["Can't find definition of scope/variable/func: 'k'"],
            &[],
        ),
        (
            "a_user_package_named_std",
            "package std; int k; endpackage\nmodule top; initial std::k = 1; endmodule\n",
            &["Redeclaring the 'std' package is not allowed"],
            &[],
        ),
        (
            "an_interface_named_mailbox_as_the_type_of_a_port",
            "interface mailbox; logic d; endinterface\nmodule sub(mailbox m); initial m.d = 1; endmodule\nmodule top; mailbox m(); sub s(m); endmodule\n",
            &[untyped],
            &[],
        ),
        (
            "an_import_into_the_unit_after_the_use",
            "package p; class mailbox; int k; endclass endpackage\nmailbox #(int) m;\nimport p::mailbox;\nmodule top; endmodule\n",
            &[],
            &["top.sv:2:1: error: `mailbox` is not declared"],
        ),
        (
            "a_variable_used_before_its_declaration",
            "module top; initial process = 1; int process; endmodule\n",
            &[],
            &["top.sv:1:21: error: `process` is used before its declaration"],
        ),
        (
            "a_variable_before_the_type_and_the_scope_operator",
            "module top; int process; process p; initial process::self(); endmodule\n",
            &[],
            &[
                "top.sv:1:26: error: `process` is a variable, not a type",
                "top.sv:1:45: error: `process` is a variable; `::` needs a package, a type or a class",
            ],
        ),
        (
            "a_process_constructed",
            "module top; process p = new; endmodule\n",
            &[],
            &["top.sv:1:25: error: `new` is `local` in the class `process`"],
        ),
        (
            "a_process_extended",
            "class C extends process; endclass\nmodule top; C c; endmodule\n",
            &[],
            &["top.sv:1:17: error: `process` is the built-in class `process`, which cannot be extended (§9.7)"],
        ),
        (
            "an_actual_of_a_bind",
            "module sub #(type T = int); endmodule\nmodule m; endmodule\nmodule top; m a(); bind m sub #(.T(process)) s(); endmodule\n",
            &[],
            &["top.sv:3:36: error: `process` is not declared: a `bind` directive reads its names in its target scope"],
        ),
    ];
    check_with_verilator("std-class-disagreements", programs);
}

/// The class scope resolution operator takes a class type before `::` (IEEE
/// 1800-2017 §8.23), and a typedef that declares a dimension names an array
/// of class handles, which is no class type, whatever the array is: fixed-size,
/// a queue, dynamic or associative. Verilator 5.054 refuses each form at the
/// typedef, at the line and column the resolver reports, saying
/// `Package/class for ':: reference' not found: 'Via'` of a path in an
/// expression or in a type override, `Package/class for 'class/package
/// reference' not found: 'Via'` of the type of a declaration, and both of a
/// path that starts at the typedef. It accepts each form with the scalar
/// typedef, and so does the resolver. Before, the resolver read the member in
/// the class of an element and accepted every form.
///
/// Verilator does not name a second typedef, of the array typedef: it
/// refuses the type override at the pin and then stops with an internal
/// error. The typedef names the array as the first one does (§6.18), so the
/// resolver reports it at the same place.
///
/// Icarus Verilog 13.0 stops with a syntax error on every program, the
/// scalar ones included, at the parameterized class or at the path, and so
/// gives no verdict on the name before `::`.
#[test]
fn a_typedef_of_an_array_of_a_class_before_the_scope_operator_follows_the_standard() {
    use array_qualifier::{Form, DIMENSIONS, FORMS, TYPE_OVERRIDE};

    // The line and column of the typedef before `::`, as a diagnostic prints them.
    let qualifier = |program: &str| {
        let (index, line) = program
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("Via::"))
            .expect("the path");
        format!(
            "{}:{}",
            index + 1,
            line.find("Via::").expect("the path") + 1
        )
    };
    // What the resolver says of a program of a form: the typedef, and the
    // member read through a value the path gives no type.
    let ours = |program: &str, form: &Form| {
        let mut said = vec![format!(
            "top.sv:{}: error: `Via` is an array type, which is not a scope; `::` needs a package, a type or a class ({})",
            qualifier(program),
            form.path
        )];
        said.extend(
            form.read
                .map(|read| format!("`v` is a variable and has no member `b` ({read})")),
        );
        said
    };
    // The name of a probe, its program, the fragment of Verilator's refusal
    // and the fragments of the resolver's diagnostics.
    let mut probes: Vec<(String, String, String, Vec<String>)> = Vec::new();
    for form in &FORMS {
        for dimension in DIMENSIONS {
            let program = form.typedef(dimension);
            let refused = format!(".sv:{}: Package/class for '", qualifier(&program));
            let said = ours(&program, form);
            probes.push((format!("{}{dimension}", form.name), program, refused, said));
        }
        let scalar = format!("{}_scalar", form.name);
        probes.push((scalar, form.typedef(""), String::new(), Vec::new()));
    }
    let second = TYPE_OVERRIDE.second_typedef("[2]");
    let said = ours(&second, &TYPE_OVERRIDE);
    let refused = "Parameter type pin value isn't a type";
    probes.push((
        "second_typedef".to_owned(),
        second.clone(),
        refused.to_owned(),
        said,
    ));
    let scalar = TYPE_OVERRIDE.second_typedef("");
    probes.push((
        "second_typedef_scalar".to_owned(),
        scalar,
        String::new(),
        Vec::new(),
    ));

    let fragments: Vec<Vec<&str>> = probes
        .iter()
        .map(|(_, _, _, said)| said.iter().map(String::as_str).collect())
        .collect();
    let programs: Vec<Typed<'_>> = probes
        .iter()
        .zip(&fragments)
        .map(|((name, program, verilator, _), ours)| Typed {
            name,
            program,
            verilator,
            iverilog: "syntax error",
            ours,
        })
        .collect();
    check_typed("array-typedef-scope", &programs);

    // The second typedef is refused by Verilator without a word of `Via`.
    if let Some((_, _, version)) = references()
        .into_iter()
        .find(|(name, _, _)| *name == "verilator")
    {
        let work = Scratch::new("iapyx-names", "array-typedef-scope-second");
        let source = work.path().join("second.sv");
        fs::write(&source, second).expect("the source");
        let said = verilator(&source).expect_err("Verilator refuses the second typedef");
        assert!(
            said.contains("Internal Error") && !said.contains("'Via'"),
            "Verilator {version}: {said}"
        );
    }
}

/// A formal of a `let` that writes no type, and one declared `untyped`,
/// has the type of the actual at each use (IEEE 1800 §11.12), so a member
/// of it is not read in the declaration. Verilator 5.054 accepts both
/// programs and Icarus Verilog 13.0 reads no `let`, `sorry: let
/// declarations (f) are not currently supported`. Verilator reads a member
/// of an untyped formal against the actual of each use, so it refuses
/// `let f(a) = a.nope;` with a struct actual; the resolver reports nothing
/// there, which `docs/name-resolution-coverage.md` lists under what is not
/// resolved. It refuses a typed formal as unsupported, and the resolver
/// reads the members of one as those of the type.
#[test]
fn let_formals_match_verilator() {
    let unread = "sorry: let declarations (f) are not currently supported";
    let header = "typedef struct packed { logic [7:0] x; } T;\nmodule top; T u; ";
    let programs = [
        Typed {
            name: "a_member_of_a_formal_that_writes_no_type",
            program: &format!("{header}let f(a) = a.x; initial $display(f(u)); endmodule\n"),
            verilator: "",
            iverilog: unread,
            ours: &[],
        },
        Typed {
            name: "a_member_of_a_formal_declared_untyped",
            program: &format!(
                "{header}let f(untyped a) = a.x; initial $display(f(u)); endmodule\n"
            ),
            verilator: "",
            iverilog: unread,
            ours: &[],
        },
        Typed {
            name: "a_member_a_formal_that_writes_no_type_lacks",
            program: &format!("{header}let f(a) = a.nope; initial $display(f(u)); endmodule\n"),
            verilator: "Member 'nope' not found in structure",
            iverilog: unread,
            ours: &[],
        },
        Typed {
            name: "a_typed_formal",
            program: &format!("{header}let f(T a) = a.x; initial $display(f(u)); endmodule\n"),
            verilator: "Unsupported: let typed ports",
            iverilog: unread,
            ours: &[],
        },
        Typed {
            name: "a_member_a_typed_formal_lacks",
            program: &format!("{header}let f(T a) = a.nope; initial $display(f(u)); endmodule\n"),
            verilator: "Unsupported: let typed ports",
            iverilog: unread,
            ours: &["`a` is a variable and has no member `nope` (a.nope)"],
        },
    ];
    check_typed("let-formals", &programs);
}

/// The `foreach` of a constraint declares its loop variables (IEEE 1800
/// §18.5.8.1), and the arguments of `randomize` name variables of the
/// object (§18.11) or of the scope (§18.12). Verilator 5.054 and the
/// resolver agree on these programs, each of the one top `top`: the
/// programs the clauses allow, and those they refuse, where each refuses.
/// Icarus Verilog 13.0 reads no constraint and no `randomize`, so it is no
/// reference here.
#[test]
fn randomize_names_agree_with_verilator() {
    check_with_verilator(
        "randomize-names",
        &[
            (
                "the foreach of a constraint",
                "class D; rand int v[4]; constraint k { foreach (v[j]) v[j] > j; } endclass\nmodule top; D q = new; endmodule\n",
                &[],
                &[],
            ),
            (
                "the foreach of a constraint block declared outside the class",
                "class D; rand int v[4]; int j; constraint k; endclass\nconstraint D::k { foreach (v[j]) v[j] == j; }\nmodule top; D q = new; endmodule\n",
                &[],
                &[],
            ),
            (
                "the loop variable hides a property",
                "class D; rand int v[4]; int j; constraint k { foreach (v[j]) v[j] == j; } endclass\nmodule top; D q = new; endmodule\n",
                &[],
                &[],
            ),
            (
                "the foreach of an inline constraint, in a method and in an initializer",
                concat!(
                    "class D; rand int v[4]; function void f(); int ok; ok = randomize() with { foreach (v[j]) v[j] == j; }; endfunction endclass\n",
                    "module top; int v[4]; D q = new; int ok; initial ok = std::randomize(v) with { foreach (v[j]) v[j] == j; }; endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "the foreach of the inline constraint of a call on a handle",
                "class D; rand int v[4]; endclass\nmodule top; int v[4]; D q = new; int ok;\n  initial ok = q.randomize() with { foreach (v[j]) v[j] == j; };\nendmodule\n",
                &[],
                &[],
            ),
            (
                "a loop variable after the loop",
                "class D; rand int v[4]; constraint k { foreach (v[j]) v[j] == 0; w == j; } endclass\nmodule top; D q = new; endmodule\n",
                &["Can't find definition of variable: 'w'", "Can't find definition of variable: 'j'"],
                &["`w` is not declared", "`j` is not declared"],
            ),
            (
                "a loop variable written twice",
                "class D; rand int v[4]; constraint k { foreach (v[j,j]) v[j] == 0; } endclass\nmodule top; D q = new; endmodule\n",
                &["Duplicate declaration of variable: 'j'"],
                &["`j` is already declared in this scope as a variable"],
            ),
            (
                "a loop variable written twice under a wildcard import",
                "package p; int x; endpackage\nimport p::*;\nclass D; rand int v[4]; constraint k { foreach (v[j,j]) v[j] == 0; } endclass\nmodule top; D q = new; endmodule\n",
                &["Duplicate declaration of variable: 'j'"],
                &["`j` is already declared in this scope as a variable"],
            ),
            (
                "a property of the object",
                "class D; rand int d; endclass\nmodule top; D q = new; initial void'(q.randomize(d)); endmodule\n",
                &[],
                &[],
            ),
            (
                "several arguments, a statement and an expression",
                "class D; rand int d; rand int v[2]; endclass\nmodule top; D q = new; initial begin void'(q.randomize(d, v)); q.randomize(d); end endmodule\n",
                &[],
                &[],
            ),
            (
                "a handle in parentheses",
                "class D; rand int d; endclass\nmodule top; D q = new; int ok; initial ok = (q).randomize(d); endmodule\n",
                &[],
                &[],
            ),
            (
                "an inherited property, by name in a method",
                "class B; rand int b; endclass\nclass D extends B; function void f(); void'(randomize(b)); endfunction endclass\nmodule top; D q = new; initial q.f(); endmodule\n",
                &[],
                &[],
            ),
            (
                "the object a type parameter gives, in each specialization",
                "class Item; rand int z; endclass\nclass Box #(type T = Item); T u; function void f(); void'(u.randomize(z)); endfunction endclass\nmodule top; Box b = new; initial b.f(); endmodule\n",
                &[],
                &[],
            ),
            (
                "`null`, and a member after `this`",
                concat!(
                    "class D; rand int d; endclass\n",
                    "module top; D q = new; initial void'(q.randomize(null)); endmodule\n",
                ),
                &[],
                &[],
            ),
            (
                "a member after `this`, in a method",
                "class D; rand int d; function void f(); void'(randomize(this.d)); endfunction endclass\nmodule top; D q = new; initial q.f(); endmodule\n",
                &[],
                &[],
            ),
            (
                "a property and a variable of the caller of the same name",
                "class D; rand int d; endclass\nmodule top; D q = new; int d; initial void'(q.randomize(d)); endmodule\n",
                &[],
                &[],
            ),
            (
                "a name the class does not declare a variable as",
                "class D; rand int d; endclass\nmodule top; D q = new; int lim; initial void'(q.randomize(lim)); endmodule\n",
                &["'randomize()' argument must be a variable contained in 'q'"],
                &["`lim` is not a variable of the class `D`"],
            ),
            (
                "a method of the class",
                "class D; rand int d; function void m(); endfunction endclass\nmodule top; D q = new; initial void'(q.randomize(m)); endmodule\n",
                &["'randomize()' argument must be a variable contained in 'q'"],
                &["`m` is a function of the class `D`, not a variable"],
            ),
            (
                "an element, an expression and a named argument",
                "class D; rand int d; rand int v[2]; endclass\nmodule top; D q = new; int lim; initial begin void'(q.randomize(v[0])); void'(q.randomize(d + 1)); void'(q.randomize(.d(lim))); end endmodule\n",
                &[
                    "'randomize()' argument must be a variable contained in 'q'",
                ],
                &["`v[0]` is no name", "`d+1` is no name", "`.d(lim)` is no name"],
            ),
            (
                "an element and an expression on the object of the class",
                "class D; rand int d; rand int v[2]; function void f(); begin void'(randomize(v[0])); void'(randomize(d + 1)); end endfunction endclass\nmodule top; D q = new; initial q.f(); endmodule\n",
                &["'randomize()' argument must be a variable contained in 'D'"],
                &["`v[0]` is no name", "`d+1` is no name"],
            ),
            (
                "a `local` property read from outside",
                "class D; local rand int d; endclass\nmodule top; D q = new; initial void'(q.randomize(d)); endmodule\n",
                &["'d' is hidden as 'local' within this context"],
                &["`d` is `local` in the class `D`"],
            ),
            (
                "a `protected` property read from outside",
                "class D; protected rand int d; endclass\nmodule top; D q = new; initial void'(q.randomize(d)); endmodule\n",
                &["'d' is hidden as 'protected' within this context"],
                &["`d` is `protected` in the class `D`"],
            ),
            (
                "the scope randomize function after `std::`",
                "module top; int a; initial void'(std::randomize(a)); endmodule\n",
                &[],
                &[],
            ),
            (
                "the scope randomize function without `std::`, with an inline constraint",
                "module top; int a; int ok; initial begin void'(randomize(a)); ok = randomize(a) with { a > 1; }; end endmodule\n",
                &[],
                &[],
            ),
            (
                "a struct member and an element as arguments of the scope randomize function",
                "module top; typedef struct { int f; } s_t; s_t s; int v[2]; int ok; initial ok = std::randomize(s.f, v[1]); endmodule\n",
                &[],
                &[],
            ),
            (
                "a name the scope does not declare, after `std::`",
                "module top; int a; initial void'(std::randomize(a, nope)); endmodule\n",
                &["Can't find definition of variable: 'nope'"],
                &["`nope` is not declared"],
            ),
            (
                "a name the scope does not declare, without `std::`",
                "module top; initial void'(randomize(nope)); endmodule\n",
                &["Can't find definition of variable: 'nope'"],
                &["`nope` is not declared"],
            ),
            (
                "a name the package does not export",
                "module top; int a; initial void'(std::nosuch(a)); endmodule\n",
                &["Can't find definition of task/function: 'nosuch'"],
                &["`nosuch` is not exported by package `std`"],
            ),
            (
                "an expression and `null` as arguments of the scope randomize function",
                "module top; int a; initial begin void'(std::randomize(a + 1)); void'(std::randomize(null)); end endmodule\n",
                &[
                    "Non-variable arguments for 'std::randomize()'",
                    "'std::randomize()' does not accept 'null' as arguments",
                ],
                &["`a+1` is not a variable", "`null` is not a variable"],
            ),
        ],
    );
}

/// Where Verilator 5.054 and the resolver differ on the arguments of
/// `randomize`, the resolver follows IEEE 1800-2017: §18.11 reads each
/// argument in the class of the object, whatever names the receiver, and
/// binds it to a property of the class before an argument of the method or
/// a property of another object; §18.12 lets no list of variables follow
/// `with`. Verilator reads `randomize(d)` in a method as the argument `d` of
/// the method, accepts a property of another object, gives an internal
/// error for a receiver reached through an index, a member, an interface
/// instance or a parameterized base, refuses a receiver that is the result
/// of a function as unsupported, accepts a constant of the class and a
/// `with` clause that lists variables, and gives an internal error for a
/// function of the user named `randomize`. Each is held to its own verdict.
#[test]
fn randomize_disagreements_with_verilator_follow_the_standard() {
    check_with_verilator(
        "randomize-disagreements",
        &[
            (
                "a property of the class before an argument of the method",
                "class D; rand int d; function void f(int d); void'(randomize(d)); endfunction endclass\nmodule top; D q = new; initial q.f(1); endmodule\n",
                &["'randomize()' argument must be a variable contained in 'D'"],
                &[],
            ),
            (
                "a property of another object",
                "class H; rand int e; endclass\nclass D; rand int d; H h = new; endclass\nmodule top; D q = new; initial void'(q.randomize(h.e)); endmodule\n",
                &[],
                &["`h.e` is no name of a variable of the object"],
            ),
            (
                "an element of an array of handles",
                "class D; rand int d; endclass\nmodule top; D q[2]; int ok; initial ok = q[0].randomize(d); endmodule\n",
                &["Internal Error"],
                &[],
            ),
            (
                "a member of a handle",
                "class D; rand int d; endclass\nclass H; D q; endclass\nmodule top; H h = new; initial void'(h.q.randomize(d)); endmodule\n",
                &["Internal Error"],
                &[],
            ),
            (
                "a member through an interface instance",
                "class D; rand int d; endclass\ninterface ifc; D q = new; endinterface\nmodule top; ifc b(); int ok; initial ok = b.q.randomize(d); endmodule\n",
                &["Internal Error"],
                &[],
            ),
            (
                "a handle a parameterized base declares",
                "class txn; rand int addr; endclass\nclass seq #(type T = txn); T req; endclass\nmodule top; seq s = new; initial void'(s.req.randomize(addr)); endmodule\n",
                &["Internal Error"],
                &[],
            ),
            (
                "the result of a function",
                "class D; rand int d; function D make(); D r; r = new; return r; endfunction endclass\nmodule top; D q = new; int ok; initial ok = q.make().randomize(d); endmodule\n",
                &["Unsupported: Inline random variable control with 'randomize()' called on complex expressions"],
                &[],
            ),
            (
                "a constant of the class",
                "class D; localparam int P = 1; rand int d; endclass\nmodule top; D q = new; initial void'(q.randomize(P)); endmodule\n",
                &[],
                &["`P` is a local parameter of the class `D`, not a variable"],
            ),
            (
                "a list of variables after `with`",
                "module top; int a; int ok; initial ok = std::randomize(a) with (a) { a > 1; }; endmodule\n",
                &[],
                &["takes no list of variables after `with`"],
            ),
            (
                "a function of the user named `randomize`",
                "module top; int a; function int randomize(int x); return 1; endfunction int ok; initial ok = randomize(a); endmodule\n",
                &["Internal Error"],
                &[],
            ),
        ],
    );
}

/// "A genvar shall not be referenced anywhere other than in a loop generate
/// scheme" (IEEE 1800 §27.4), and the names of a `for` statement that
/// declares no variable are resolved (§12.7.1, §23.9). These are programs
/// all three refuse and programs all three elaborate.
#[test]
fn genvar_references_and_for_loop_names_match_the_references() {
    let outside = "`i` is a genvar, which shall not be referenced outside";
    let outside_message: &[&str] = &[outside];
    let refused = |name, program| Typed {
        name,
        program,
        iverilog: "Unable to",
        verilator: "Genvar 'i' used outside generate for loop",
        ours: outside_message,
    };
    check_typed(
        "genvar-references",
        &[
            refused(
                "a_system_task_argument",
                "module top; genvar i; initial $display(i); endmodule\n",
            ),
            refused(
                "a_continuous_assignment",
                "module top; genvar i; wire [31:0] x; assign x = i; endmodule\n",
            ),
            refused(
                "a_parameter_value",
                "module top; genvar i; localparam P = i; endmodule\n",
            ),
            Typed {
                name: "the_scheme",
                program: "module top; genvar i; for (i = 0; i < 2; i++) begin : g wire [i:0] w; initial $display(i); end endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "an_undeclared_for_variable",
                program: "module top; initial for (nope = 0; 0; ) ; endmodule\n",
                iverilog: "nope",
                verilator: "nope",
                ours: &["`nope` is not declared"],
            },
            Typed {
                name: "an_undeclared_name_in_a_for_statement",
                program: "module top; integer k, s; initial for (k = 0; k < 2; k = k + 1) s = nope; endmodule\n",
                iverilog: "nope",
                verilator: "nope",
                ours: &["`nope` is not declared"],
            },
            Typed {
                name: "a_for_loop_over_a_declared_variable",
                program: "module top; integer k, s; initial for (k = 0; k < 2; k = k + 1) s = k; endmodule\n",
                iverilog: "",
                verilator: "",
                ours: &[],
            },
        ],
    );
}
/// `triggered` of an event and of a sequence (IEEE 1800 §15.5.3, §16.9.11).
/// Icarus Verilog 13.0 reads no event method and no sequence, so Verilator
/// 5.054 is the reference that agrees on events. It reads no method of a
/// sequence either, where the resolver follows the standard.
#[test]
fn the_triggered_state_of_events_and_sequences_matches_verilator() {
    let read = |name, iverilog, program| Typed {
        name,
        program,
        iverilog,
        verilator: "",
        ours: &[],
    };
    check_typed(
        "triggered-state",
        &[
            read(
                "a_named_event",
                "member names",
                "module top; event e; initial wait (e.triggered); endmodule\n",
            ),
            read(
                "an_element_of_an_array_of_events",
                "event arrays",
                "module top; event a[2]; initial wait (a[1].triggered); endmodule\n",
            ),
            read(
                "an_event_argument",
                "syntax error",
                "module top; task t(event a); wait (a.triggered); endtask endmodule\n",
            ),
            read(
                "a_typedef_of_event",
                "error",
                "module top; typedef event ev_t; ev_t e; initial wait (e.triggered); endmodule\n",
            ),
            read(
                "a_class_property",
                "error",
                "class C; event e; endclass module top; C c; initial begin c = new; wait (c.e.triggered); end endmodule\n",
            ),
            Typed {
                name: "a_sequence",
                program: "module top; logic clk, a; sequence s; @(posedge clk) a; endsequence initial wait (s.triggered); endmodule\n",
                iverilog: "error",
                verilator: "Can't find definition of variable/method: 'triggered'",
                ours: &[],
            },
            Typed {
                name: "a_sequence_with_an_argument",
                program: "module top; logic clk, a; sequence s(x); @(posedge clk) x; endsequence initial wait (s(a).triggered); endmodule\n",
                iverilog: "error",
                verilator: "Unsupported: Member call",
                ours: &[],
            },
            Typed {
                name: "matched_of_an_event",
                program: "module top; event e; initial wait (e.matched); endmodule\n",
                iverilog: "member names",
                verilator: "Unknown built-in event method 'matched'",
                ours: &["`e` is an event and has no member `matched`"],
            },
            Typed {
                name: "a_whole_array_of_events",
                program: "module top; event a[2]; initial wait (a.triggered); endmodule\n",
                iverilog: "event arrays",
                verilator: "Unknown built-in array method 'triggered'",
                ours: &["`a` is an event and has no member `triggered`"],
            },
        ],
    );
}

/// The state an event method reads is not a variable (IEEE 1800 §15.5.3,
/// A.8.5). Icarus Verilog 13.0 refuses an assignment to it; Verilator 5.054
/// accepts one, so the standard decides.
#[test]
fn an_assignment_to_a_triggered_state_is_refused_as_icarus_refuses_it() {
    let refused = |name, iverilog, program| Typed {
        name,
        program,
        iverilog,
        verilator: "",
        ours: &["is not a variable, so it shall not be assigned"],
    };
    check_typed(
        "triggered-state-write",
        &[
            refused(
                "a_blocking_assignment",
                "Could not find variable",
                "module top; event e; initial e.triggered = 1; endmodule\n",
            ),
            refused(
                "a_nonblocking_assignment",
                "Could not find variable",
                "module top; event e; initial e.triggered <= 1; endmodule\n",
            ),
            refused(
                "an_increment",
                "Could not find variable",
                "module top; event e; initial e.triggered++; endmodule\n",
            ),
            refused(
                "a_continuous_assignment",
                "cannot be l-values in continuous assignments",
                "module top; event e; wire w; assign e.triggered = w; endmodule\n",
            ),
        ],
    );
}

/// The action blocks of an assertion item are read as procedural statements
/// are (IEEE 1800 §16.3, §16.14). Their blocks belong to the assertion's
/// label scope when present, or to the surrounding scope (§9.3.5).
/// Icarus Verilog 13.0 marks concurrent and deferred assertions unsupported
/// and reports a duplicate block even under separate assertion labels.
/// Verilator 5.054 checks the lookup. Both tools refuse procedural
/// checker syntax. The resolver checks the placement under §17.3.
#[test]
fn an_action_block_of_an_assertion_item_is_read_as_verilator_reads_it() {
    check_typed(
        "assertion-action-blocks",
        &[
            Typed {
                name: "an_undeclared_name_in_a_block",
                program: "module top; logic c, a, b; \
                          assert property (@(posedge c) a) begin b = zz; end endmodule\n",
                iverilog: "concurrent_assertion_item not supported",
                verilator: "Can't find definition of variable: 'zz'",
                ours: &["`zz` is not declared"],
            },
            Typed {
                name: "an_undeclared_name_in_a_deferred_action",
                program: "module top(input bit a); \
                          assert #0 (a) $display(zz); endmodule\n",
                iverilog: "Deferred assertions are not supported",
                verilator: "Can't find definition of variable: 'zz'",
                ours: &["`zz` is not declared"],
            },
            Typed {
                name: "a_labelled_deferred_assertion",
                program: "module top(input bit a); \
                          p: assert #0 (a) $display(a); \
                          initial $assertoff(0, top.p); endmodule\n",
                iverilog: "Deferred assertions are not supported",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "separate_productions_reuse_a_block_label",
                program: "module top(input bit c); \
                          assert property (@(posedge c) 1'b1) randsequence () \
                          first : { begin : n $display(1); end }; \
                          second : { begin : n $display(2); end }; \
                          endsequence endmodule\n",
                iverilog: "concurrent_assertion_item not supported",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_block_inside_a_production_is_local",
                program: "module top(input bit c); \
                          ap: assert property (@(posedge c) 1'b1) randsequence () \
                          first : { begin : n int v; v = 1; end }; \
                          endsequence initial $display(top.ap.n.v); endmodule\n",
                iverilog: "concurrent_assertion_item not supported",
                verilator: "Can't find definition of 'n'",
                ours: &["`n` is not declared in block `ap` (top.ap.n.v)"],
            },
            Typed {
                name: "two_blocks_of_one_name",
                program: "module top; logic c, a, b; \
                          assert property (@(posedge c) a) begin : n b = 0; end \
                          assert property (@(posedge c) a) begin : n b = 1; end endmodule\n",
                iverilog: "'n' has already been declared",
                verilator: "Duplicate declaration of block: 'n'",
                ours: &["`n` is already declared in this scope"],
            },
            Typed {
                name: "two_labelled_assertions_qualify_blocks_of_one_name",
                program: "module top(input logic c, a); \
                          first: assert property (@(posedge c) a) begin : n int v; v = 1; end \
                          second: assert property (@(posedge c) a) begin : n int v; v = 2; end \
                          initial $display(top.first.n.v, top.second.n.v); endmodule\n",
                iverilog: "'n' has already been declared",
                verilator: "",
                ours: &[],
            },
            Typed {
                name: "a_labelled_assertion_requires_a_qualified_block_path",
                program: "module top(input logic c, a); \
                          first: assert property (@(posedge c) a) begin : n int v; v = 1; end \
                          initial $display(top.n.v); endmodule\n",
                iverilog: "concurrent_assertion_item not supported",
                verilator: "Can't find definition of 'n'",
                ours: &["`n` is not declared in `top` (top.n.v)"],
            },
            Typed {
                name: "a_checker_outside_a_procedure",
                program: "checker ck(input logic x); endchecker \
                          module top(input logic c, a); \
                          assert property (@(posedge c) a) ck u(a); endmodule\n",
                iverilog: "syntax error",
                verilator: "syntax error",
                ours: &["checker `ck` shall not be instantiated in an assertion action outside an initial or always procedure (§17.3)"],
            },
        ],
    );
}

#[test]
fn wildcard_controls_read_what_a_size_depends_on_and_no_static_initializer() {
    let program = "interface bus; logic data, flag; int payload; endinterface\n\
        module top; bus b(); virtual bus vif = b; int n;\n\
        initial @* begin static logic s = vif.data;\n\
          n = $bits(string'(vif.payload)) + $bits(vif.flag ? 1 : 2); end\n\
        endmodule\n";
    check_typed(
        "wildcard-sizes",
        &[Typed {
            name: "only_the_cast_value_is_read",
            program,
            verilator: "Unsupported: Event control with implicit sensitivity (@*) in this context",
            iverilog: "syntax error",
            ours: &["`payload` is reached through a virtual interface, whose components shall not be used in a sensitivity list (§25.9) (vif.payload)"],
        }],
    );
}

#[test]
fn virtual_method_overrides_follow_the_standard_where_verilator_differs() {
    // "Virtual method overrides in subclasses shall have matching argument
    // types, identical argument names, identical qualifiers, and identical
    // directions", and the presence of a default shall match (§8.20).
    // Verilator 5.054 reads each of these programs, and Icarus Verilog 13.0
    // reads no class.
    let derived = |base: &str, derived: &str| {
        format!("class B; {base} endclass\nclass C extends B; {derived} endclass\nmodule top; C c; initial c = new; endmodule\n")
    };
    let report = |difference: &str| {
        format!("`C::f` {difference}; a virtual method override shall match the method it overrides, `B::f` (§8.20)")
    };
    const F: &str = "virtual function void f(int a); endfunction";
    let count = derived(F, "function void f(); endfunction");
    let name = derived(F, "function void f(int b); endfunction");
    let direction = derived(F, "function void f(output int a); endfunction");
    let default = derived(F, "function void f(int a = 1); endfunction");
    let kind = derived(F, "task f(int a); endtask");
    let implementation = "interface class I; pure virtual function void f(int a); endclass\nclass C implements I; virtual function void f(int b); endfunction endclass\nmodule top; C c; initial c = new; endmodule\n";
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "an_override_with_fewer_arguments",
            &count,
            &[],
            &[&report("has 0 arguments where the method it overrides has 1")],
        ),
        (
            "an_override_that_renames_an_argument",
            &name,
            &[],
            &[&report(
                "names an argument `b` where the method it overrides names it `a`",
            )],
        ),
        (
            "an_override_of_another_direction",
            &direction,
            &[],
            &[&report(
                "has argument `a` with direction `output` where the method it overrides has `input`",
            )],
        ),
        (
            "an_override_that_adds_a_default",
            &default,
            &[],
            &[&report(
                "gives argument `a` a default where the method it overrides gives none",
            )],
        ),
        (
            "a_task_that_overrides_a_function",
            &kind,
            &[],
            &[&report("is a task where the method it overrides is a function")],
        ),
        (
            "an_implementation_that_renames_an_argument",
            implementation,
            &[],
            &["`C::f` names an argument `b` where the method it overrides names it `a`; the implementation of a pure virtual method of an interface class shall match its prototype, `I::f` (§8.20, §8.26)"],
        ),
    ];
    check_with_verilator("virtual-method-overrides", programs);
}

/// The references stop at the pattern-matching syntax. IEEE 1800-2017
/// §12.6.1–§12.6.3 determine where the variables become visible.
#[test]
fn pattern_variable_scopes_follow_section_12_6() {
    check_typed(
        "pattern-variable-scopes",
        &[
            Typed {
                name: "case_matches",
                program: "module top; function automatic int f(int u);
                case (u) matches .v &&& (v > 0): return v; default: return 0; endcase
                endfunction endmodule",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected &&&",
                ours: &[],
            },
            Typed {
                name: "structure_members",
                program: "module top; struct packed { int a, b; } pair; int r;
                initial case (pair) matches '{a: 1, b: .v}: r = v; endcase endmodule",
                iverilog: "syntax error",
                verilator: "Unsupported: case matches",
                ours: &[],
            },
            Typed {
                name: "tagged_member",
                program: "module top; union tagged { int Valid; int Invalid; } u; int r;
                initial if (u matches tagged Valid .v) r = v; endmodule",
                iverilog: "syntax error",
                verilator: "Unsupported: tagged pattern",
                ours: &[],
            },
            Typed {
                name: "if_matches",
                program: "module top; int u, r;
                initial if (u matches .v &&& v > 0) r = v; else r = v; endmodule",
                iverilog: "syntax error",
                verilator: "Unsupported: &&& expression",
                ours: &["`v` is not declared"],
            },
            Typed {
                name: "conditional_matches",
                program: "module top; int u, r;
                initial r = (u matches .v) ? v : 0; endmodule",
                iverilog: "syntax error",
                verilator: "Unsupported: matches operator",
                ours: &[],
            },
            Typed {
                name: "bound_members",
                program: "module top; typedef struct packed { int field; } rec_t;
                function automatic int f(rec_t arg);
                case (arg) matches .p &&& p.field > 0: return p.field; default: return 0; endcase
                endfunction endmodule",
                iverilog: "syntax error",
                verilator: "syntax error, unexpected &&&",
                ours: &[],
            },
            Typed {
                name: "hidden_iterator",
                program: "module top; int a[$], q[$], u;
                initial q = a.find(x) with ((u matches .x &&& x > 0 ? x : x)); endmodule",
                iverilog: "syntax error",
                verilator: "Unsupported",
                ours: &[],
            },
        ],
    );
}

#[test]
fn built_in_method_types_are_matched_as_the_standard_matches_types() {
    // An out-of-block declaration "shall match the prototype declaration
    // exactly" (§8.24), and a virtual method override has matching argument
    // types and a matching return type (§8.20, §6.22.1). Verilator 5.054
    // compares the former and not the latter; Icarus Verilog 13.0 reads
    // neither.
    let outside = |prototype: &str, definition: &str| {
        format!("module top;\n class C; extern function {prototype}; endclass\n function {definition}; endfunction\n initial begin C c; c = new; end\nendmodule\n")
    };
    let derived = |base: &str, derived: &str| {
        format!("module top;\n class B; virtual function {base}; endfunction endclass\n class C extends B; virtual function {derived}; endfunction endclass\n initial begin C c; c = new; end\nendmodule\n")
    };
    let returns = outside("int f()", "byte C::f()");
    let argument = outside("void f(logic [3:0] a)", "void C::f(logic [7:0] a)");
    let unpacked = outside("void f(int a[])", "void C::f(int a[4])");
    let synonyms = outside("void f(logic b, real c)", "void C::f(reg b, realtime c)");
    // `int` and `bit signed [31:0]` are matching types (§6.22.1 e).
    // Verilator holds the two to be different.
    let vector = outside(
        "int f(bit signed [31:0] a)",
        "bit signed [31:0] C::f(int a)",
    );
    let sized = outside("void f(logic [4'h7:0] a)", "void C::f(logic [3:0] a)");
    let grouped = "module top;\n class C; extern function void f(int a, byte b); endclass\n function void C::f; input int a, b; endfunction\n initial begin C c; c = new; end\nendmodule\n";
    let void = outside("void f()", "logic C::f()");
    let events = outside(
        "void f(int a, event ev)",
        "void C::f(int a, input event ev)",
    );
    let override_return = derived("int f()", "byte f()");
    let override_argument = derived("void f(int a)", "void f(byte a)");
    let prototype = "the declaration outside the class shall match the prototype (C::f)".to_owned();
    let returns_report = format!(
        "`C::f` declares the return type `byte` where the prototype of `f` declares `int`; {prototype}"
    );
    let argument_report = format!(
        "`C::f` declares argument `a` of type `logic [7:0]` where the prototype declares `logic [3:0]`; {prototype}"
    );
    let unpacked_report = format!(
        "`C::f` declares argument `a` of type `int[4]` where the prototype declares `int[]`; {prototype}"
    );
    let sized_report = format!(
        "`C::f` declares argument `a` of type `logic [3:0]` where the prototype declares `logic [4'h7:0]`; {prototype}"
    );
    let grouped_report = format!(
        "`C::f` declares argument `b` of type `int` where the prototype declares `byte`; {prototype}"
    );
    let void_report = format!(
        "`C::f` declares the return type `logic` where the prototype of `f` declares `void`; {prototype}"
    );
    let overridden =
        "a virtual method override shall match the method it overrides, `B::f` (§8.20)";
    let override_return_report =
        format!("`C::f` returns `byte` where the method it overrides returns `int`; {overridden}");
    let override_argument_report = format!(
        "`C::f` has argument `a` of type `byte` where the method it overrides has `int`; {overridden}"
    );
    let programs: &[(&str, &str, &[&str], &[&str])] = &[
        (
            "a_return_type_that_differs_outside_the_class",
            &returns,
            &["PROTOTYPEMIS", "return data type"],
            &[&returns_report],
        ),
        (
            "an_argument_type_that_differs_outside_the_class",
            &argument,
            &["PROTOTYPEMIS", "argument 'a' data-type"],
            &[&argument_report],
        ),
        (
            "an_unpacked_dimension_that_differs_outside_the_class",
            &unpacked,
            &["PROTOTYPEMIS", "argument 'a' data-type"],
            &[&unpacked_report],
        ),
        ("synonyms_of_the_types", &synonyms, &[], &[]),
        (
            "a_based_bound_that_differs_outside_the_class",
            &sized,
            &["PROTOTYPEMIS", "argument 'a' data-type"],
            &[&sized_report],
        ),
        (
            "a_grouped_declaration_in_the_body",
            grouped,
            &["PROTOTYPEMIS", "argument 'b' data-type"],
            &[&grouped_report],
        ),
        (
            "a_void_return_type_that_differs_outside_the_class",
            &void,
            &["PROTOTYPEMIS", "return data type"],
            &[&void_report],
        ),
        ("an_event_argument", &events, &[], &[]),
        (
            "a_vector_that_matches_int",
            &vector,
            &["PROTOTYPEMIS", "return data type"],
            &[],
        ),
        (
            "an_override_of_another_return_type",
            &override_return,
            &[],
            &[&override_return_report],
        ),
        (
            "an_override_of_another_argument_type",
            &override_argument,
            &[],
            &[&override_argument_report],
        ),
    ];
    check_with_verilator("built-in-method-types", programs);
}

/// IEEE 1800 §6.22.1, §7.4.2, §7.8 and §8.24. Fixed bounds and associative
/// index types participate in the match of an external method's formal.
#[test]
fn array_dimensions_in_external_method_prototypes() {
    let method = |prototype: &str, definition: &str| {
        format!(
            "module top; class C; extern function void f({prototype}); endclass\n\
             function void C::f({definition}); endfunction\n\
             initial begin C c; c = new; end endmodule\n"
        )
    };
    let external = "External methods are not yet supported";
    let mismatch = "PROTOTYPEMIS";
    check_typed(
        "external-method-dimensions",
        &[
            Typed {
                name: "different_packed_bounds",
                program: &method("logic [2*4-1:0] a", "logic [6:0] a"),
                verilator: mismatch,
                iverilog: external,
                ours: &["argument `a` of type `logic [6:0]` where the prototype declares `logic [2*4-1:0]`"],
            },
            Typed {
                name: "equivalent_size_and_range",
                program: &method("int a[3+1]", "int a[0:3]"),
                verilator: mismatch,
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "different_bounds",
                program: &method("int a[3+1]", "int a[0:2]"),
                verilator: mismatch,
                iverilog: external,
                ours: &["argument `a` of type `int[0:2]` where the prototype declares `int[3+1]`"],
            },
            Typed {
                name: "same_associative_index_type",
                program: &method("int a[string]", "int a[string]"),
                verilator: "",
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "different_associative_index_types",
                program: &method("int a[string]", "int a[int]"),
                verilator: mismatch,
                iverilog: external,
                ours: &[
                    "argument `a` of type `int[int]` where the prototype declares `int[string]`",
                ],
            },
            Typed {
                name: "wildcard_and_typed_index",
                program: &method("int a[*]", "int a[int]"),
                verilator: mismatch,
                iverilog: "syntax error",
                ours: &["argument `a` of type `int[int]` where the prototype declares `int[*]`"],
            },
            Typed {
                name: "matching_associative_index_types",
                program: &method("int a[int]", "int a[bit signed [31:0]]"),
                verilator: mismatch,
                iverilog: external,
                ours: &[],
            },
        ],
    );
}

/// A typedef names the index type of an associative array (§6.18, §7.8).
/// Compare it by the matching rules of §6.22.1 for both an external
/// definition (§8.24) and a virtual override (§8.20).
#[test]
fn typedef_indexes_in_method_prototypes() {
    let method = |unit: &str, declared: &str, defined: &str| {
        format!(
            "{unit} module top; class C; extern function void f(int a[{declared}]); endclass\n\
             function void C::f(int a[{defined}]); endfunction\n\
             initial begin C c; c = new; end endmodule\n"
        )
    };
    let integer = |defined: &str| method("typedef int T;", "T", defined);
    let qualified = |declared: &str, defined: &str| {
        format!(
            "typedef string T; parameter W = 4; module top; typedef bit T; localparam W = 6;\n\
             class C; typedef int T; localparam W = 8; extern function void f(int a[{declared}]); endclass\n\
             function void C::f(int a[{defined}]); endfunction\n\
             initial begin C c; c = new; end endmodule\n"
        )
    };
    let external = "External methods are not yet supported";
    let mismatch = "PROTOTYPEMIS";
    check_typed(
        "method-typedef-indexes",
        &[
            Typed {
                name: "alias_and_its_type",
                program: &integer("int"),
                verilator: "",
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "alias_and_a_matching_vector",
                program: &integer("bit signed [31:0]"),
                verilator: mismatch,
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "alias_and_a_different_index",
                program: &integer("string"),
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[string]` where the prototype declares `int[T]` (read as `int[int]`)"],
            },
            Typed {
                name: "alias_and_a_fixed_dimension",
                program: &integer("4"),
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[4]` where the prototype declares `int[T]` (read as `int[int]`)"],
            },
            Typed {
                name: "package_index",
                program: &method("package p; typedef string K; endpackage", "p::K", "int"),
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[p::K]` (read as `int[string]`)"],
            },
            Typed {
                name: "class_and_unit_indexes",
                program: &qualified("C::T", "$unit::T"),
                verilator: mismatch,
                iverilog: "syntax error",
                ours: &["`int[$unit::T]` (read as `int[string]`) where the prototype declares `int[C::T]` (read as `int[int]`)"],
            },
            Typed {
                name: "unit_bound",
                program: &qualified("$unit::W", "5"),
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[$unit::W]` (read as `int[0:3]`)"],
            },
            Typed {
                name: "class_bound",
                program: &qualified("C::W + 1", "4"),
                verilator: mismatch,
                iverilog: "syntax error",
                ours: &["`int[C::W + 1]` (read as `int[0:8]`)"],
            },
            Typed {
                name: "two_names_of_one_enum",
                program: &method("typedef enum {A, B} E; typedef E T;", "E", "T"),
                verilator: "",
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "index_inside_a_named_argument_type",
                program: "typedef int Key; typedef int Map[Key]; module top; class C; extern function void f(Map a); endclass\n\
                          function void C::f(int a[string]); endfunction\n\
                          initial begin C c; c = new; end endmodule\n",
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[string]` where the prototype declares `Map` (read as `int[int]`)"],
            },
            Typed {
                name: "index_inside_a_named_return_type",
                program: "typedef int Key; typedef int Map[Key]; typedef int Other[string]; module top; class C; extern function Map f(); endclass\n\
                          function Other C::f(); endfunction\n\
                          initial begin C c; c = new; end endmodule\n",
                verilator: mismatch,
                iverilog: external,
                ours: &["return type `Other` (read as `int[string]`) where the prototype of `f` declares `Map` (read as `int[int]`)"],
            },
            Typed {
                name: "override_hides_index_type",
                program: "module top; class B; typedef int T; virtual function void f(int a[T]); endfunction endclass\n\
                          class D extends B; typedef string T; function void f(int a[T]); endfunction endclass\n\
                          initial begin D d; d = new; end endmodule\n",
                verilator: "",
                iverilog: "Type names are not valid expressions here",
                ours: &["`int[T]` (read as `int[string]`) where the method it overrides has `int[T]` (read as `int[int]`)"],
            },
        ],
    );
}

/// A method's types use the names visible at each occurrence (§6.5,
/// §6.18, §7.10, §8.24, §23.7.1). In each case the differing argument
/// or return type is independent of another declaration or bound.
#[test]
fn independent_lookups_in_method_headers() {
    let method = |context: &str, declared: &str, defined: &str, body: &str| {
        format!(
            "{context} class C; extern function {declared}; endclass\n\
             function {defined}; {body} endfunction\n\
             initial begin C c; c = new; end endmodule\n"
        )
    };
    let mut chain = String::from("module top; localparam W0 = 4;");
    for i in 1..=33 {
        chain.push_str(&format!(" localparam W{i} = W{};", i - 1));
    }
    let imported = "package q; typedef int V; endpackage typedef int T; module top;";
    let external = "External methods are not yet supported";
    let mismatch = "PROTOTYPEMIS";
    check_typed(
        "method-header-lookups",
        &[
            Typed {
                name: "bound_after_a_long_dependency_chain",
                program: &method(
                    &chain,
                    "void f(int a[W33], int b[W1])",
                    "void C::f(int a[4], int b[5])",
                    "",
                ),
                verilator: mismatch,
                iverilog: external,
                ours: &["argument `b` of type `int[5]` where the prototype declares `int[W1]`"],
            },
            Typed {
                name: "package_member_and_formal",
                program: &method(
                    "package p; typedef int T; endpackage module top;",
                    "void f(int a[p::T], int T)",
                    "void C::f(int a[string], int T)",
                    "",
                ),
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[p::T]` (read as `int[int]`)"],
            },
            Typed {
                name: "unit_index_and_body_import",
                program: &method(
                    imported,
                    "void f(int a[string])",
                    "void C::f(int a[$unit::T])",
                    "import q::V;",
                ),
                verilator: mismatch,
                iverilog: external,
                ours: &["`int[$unit::T]` (read as `int[int]`)"],
            },
            Typed {
                name: "unit_return_and_body_import",
                program: &method(imported, "string f()", "$unit::T C::f()", "import q::V;"),
                verilator: mismatch,
                iverilog: external,
                ours: &["return type `$unit::T` (read as `int`)"],
            },
            Typed {
                name: "class_qualifier_alias",
                program: &method(
                    "class K; typedef int T; endclass typedef K D; module top;",
                    "void f(int a[D::T])",
                    "void C::f(int a[string])",
                    "",
                ),
                verilator: mismatch,
                iverilog: "syntax error",
                ours: &["`int[D::T]` (read as `int[int]`)"],
            },
            Typed {
                name: "queue_element_despite_overridable_bound",
                program: &method(
                    "module top; parameter W = 4; typedef int Q[$:W];",
                    "void f(Q a)",
                    "void C::f(string a[$])",
                    "",
                ),
                verilator: mismatch,
                iverilog: external,
                ours: &["prototype declares `Q` (read as `int[$]`)"],
            },
        ],
    );
}

/// IEEE 1800 §6.20.4, §6.22.1, §8.20 and §8.24. A bound that names a local
/// parameter, or a parameter of a package or of the compilation unit, is
/// read where its header is written: the arguments in the class, and the
/// type before the name of a declaration outside the class where that
/// declaration stands. Verilator 5.054 reads both headers of an external
/// method in one scope and compares no override, and Icarus Verilog 13.0
/// reads neither form.
#[test]
fn named_bounds_in_method_prototypes() {
    let method = |unit: &str, module: &str, class: &str, prototype: &str, definition: &str| {
        format!(
            "{unit}module top; {module} class C; {class} extern function void f({prototype}); endclass\n\
             function void C::f({definition}); endfunction\n\
             initial begin C c; c = new; end endmodule\n"
        )
    };
    let local = |prototype: &str, definition: &str| {
        method("", "localparam W = 4;", "", prototype, definition)
    };
    let package = "package p; parameter W = 4; endpackage\n";
    let returning = "module top; localparam W = 8;\n\
                     class C; localparam W = 4; extern function logic [W-1:0] f(); endclass\n\
                     function logic [W-1:0] C::f(); return 0; endfunction\n\
                     initial begin C c; c = new; end endmodule\n";
    let imported = "package p; localparam W = 8; endpackage\nlocalparam W = 4;\n\
                    module top; class C; extern function void f(int a[W]); endclass\n\
                    import p::*;\n\
                    function void C::f(int a[W]); endfunction\n\
                    initial begin C c; c = new; end endmodule\n";
    let overriding = |derived: &str| {
        format!(
            "module top; localparam W = 8;\n\
             class B; localparam W = 4; virtual function void f(int a[W]); endfunction endclass\n\
             class D extends B; function void f(int a[{derived}]); endfunction endclass\n\
             initial begin D d; d = new; end endmodule\n"
        )
    };
    let external = "External methods are not yet supported";
    let unpacked = "Subroutine ports with unpacked dimensions are not yet supported";
    let mismatch = "PROTOTYPEMIS";
    check_typed(
        "method-named-bounds",
        &[
            Typed {
                name: "the_same_local_parameter",
                program: &local("int a[W]", "int a[W]"),
                verilator: "",
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "a_local_parameter_and_its_value",
                program: &local("int a[W]", "int a[4]"),
                verilator: "",
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "a_local_parameter_and_another_value",
                program: &local("int a[W]", "int a[5]"),
                verilator: mismatch,
                iverilog: external,
                ours: &["argument `a` of type `int[5]` where the prototype declares `int[W]` (read as `int[0:3]`)"],
            },
            Typed {
                name: "a_packed_range_of_a_local_parameter",
                program: &local("logic [W-1:0] a", "logic [4:0] a"),
                verilator: mismatch,
                iverilog: external,
                ours: &["argument `a` of type `logic [4:0]` where the prototype declares `logic [W-1:0]` (read as `logic [3:0]`)"],
            },
            Typed {
                name: "a_package_parameter_and_another_value",
                program: &method(package, "", "", "int a[p::W]", "int a[5]"),
                verilator: mismatch,
                iverilog: external,
                ours: &["where the prototype declares `int[p::W]` (read as `int[0:3]`)"],
            },
            Typed {
                name: "a_compilation_unit_parameter_and_another_value",
                program: &method("parameter W = 4;\n", "", "", "int a[W]", "int a[5]"),
                verilator: mismatch,
                iverilog: external,
                ours: &["where the prototype declares `int[W]` (read as `int[0:3]`)"],
            },
            // The arguments of both headers are read in the class (§8.24).
            Typed {
                name: "an_argument_bound_of_the_class",
                program: &method("", "localparam W = 8;", "localparam W = 4;", "int a[W]", "int a[W]"),
                verilator: "",
                iverilog: external,
                ours: &[],
            },
            // The type before `C::f` is read in the module, whose `W` is
            // another (§8.24): Verilator reads it in the class.
            Typed {
                name: "a_return_type_bound_of_the_declaring_scope",
                program: returning,
                verilator: "",
                iverilog: external,
                ours: &["the return type `logic [W-1:0]` (read as `logic [7:0]`) where the prototype of `f` declares `logic [W-1:0]` (read as `logic [3:0]`)"],
            },
            // The wildcard import follows the prototype and precedes the
            // definition (§26.3): Verilator reads one `W` for both.
            Typed {
                name: "an_import_between_the_prototype_and_the_definition",
                program: imported,
                verilator: "",
                iverilog: external,
                ours: &["`int[W]` (read as `int[0:7]`) where the prototype declares `int[W]` (read as `int[0:3]`)"],
            },
            // A parameter an instantiation may override is not compared.
            Typed {
                name: "an_overridable_parameter",
                program: "module top #(parameter N = 4); class C; extern function void f(int a[N]); endclass\n\
                          function void C::f(int a[5]); endfunction\n\
                          initial begin C c; c = new; end endmodule\n",
                verilator: mismatch,
                iverilog: external,
                ours: &[],
            },
            Typed {
                name: "an_override_with_the_inherited_bound",
                program: &overriding("W"),
                verilator: "",
                iverilog: unpacked,
                ours: &[],
            },
            // Verilator compares no override (§8.20).
            Typed {
                name: "an_override_with_another_bound",
                program: &overriding("8"),
                verilator: "",
                iverilog: unpacked,
                ours: &["`D::f` has argument `a` of type `int[8]` where the method it overrides has `int[W]` (read as `int[0:3]`)"],
            },
        ],
    );
}
