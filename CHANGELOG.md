# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
The entry format and the release steps are in
[`CONTRIBUTING.md`](CONTRIBUTING.md#releases).

## [Unreleased]

### Added

- The module paths of a specify block are read into the design (IEEE
  1364-2005 clause 14; IEEE 1800 clause 30), where each path declaration
  was reported as not elaborated yet. Each instance holds its paths,
  `Design::paths_of`, with the condition of a state-dependent path, `if
  (expression)` or `ifnone`, the edge and the data source of an
  edge-sensitive path, the polarity operators, the sources and the
  destinations as ports of the instance or constant selects of them,
  whether the connection is parallel or full, and the delays as they are
  written; `Design::path_text` writes a path back and the `elaborate`
  example lists them. The restrictions of clause 30 are errors, under the
  new diagnostic code `path`: an end that is no port of the right
  direction (§30.4.1), a parallel connection of more than one source or
  destination or of ends of different widths (§30.4.5), `ifnone` before
  an edge-sensitive path or beside an unconditional path for the same
  module path (§30.4.4.4), a number of delays other than 1, 2, 3, 6 or 12
  and a delay that is no constant expression (§30.5.1). The parser now
  reads a list of path delays without parentheses, `(a => y) = 1, 2;`, and
  `edge` as the edge of a path read as IEEE 1800 (A.7.4). The design holds
  the paths and nothing runs them yet: no delay is applied to a
  transition. System timing checks, pulse style declarations and
  `PATHPULSE$` specparams are still reported as not elaborated yet.
- An initializer of a variable a task or a function declares, `int c = 0`,
  is read (IEEE 1800 clause 6, clause 13), where it was reported as not
  elaborated yet. It is lowered once per declaration, in the scope of the
  subroutine and as the body is, so it names an argument, a variable of
  the body declared before it and the objects of the instance as a
  statement of the body does, and `Subroutine::initializers` holds each
  with its variable, in the order of the declarations. An initializer on the one
  variable declaration of a function's return variable, or of an input,
  output or inout declared in the body, initializes that object; on a
  `ref` argument it is not supported, and a second declaration of a name
  in a task or a function is reported as a duplicate. A `static` subroutine applies them once, before the
  processes start, and an `automatic` one at each call. Read as
  Verilog-2005, the `=` is a syntax
  error, as Icarus Verilog refuses it where Verilator reads it. An
  initializer can call a function declared later or recursively call its
  owning function. A call in an initializer reads the default and the
  return type of its function in the scope that declares it, so a function
  a generate block declares names a parameter of the block. Automatic
  initializer calls become reachable with
  their subroutine, and their diagnostics are reported then. Static
  initializer diagnostics are reported independently of calls, as are
  those of the variables, parameters, arguments and return variable such
  an initializer can name and of an initialized variable written `static`.
  `docs/elaboration-coverage.md` records the references' disagreements,
  including reads by a static initializer and initialization of an `input` or an `inout`.
  A type error inside such an initializer is reported, and an unpacked
  array concatenation as one is not elaborated yet.

- A module type override that names its type through a type parameter of
  the instantiating module may write a parameter assignment on a nested
  class of the path, `child #(.U(T::Inner#(byte)::TD)) u();` in `module m
  #(type T = Outer)`: name resolution gives `U` the type `TD` names in that
  specialization of the class each instantiation of `m` gives `T` (IEEE
  1800-2017 §6.20.3, §8.25.1), where the override was reported as not
  supported yet. An argument that forwards a type parameter of `m` is read
  in each instance of `m`, and the empty `Inner#()` gives the defaults.
  Verilator 5.054 refuses every such path, with `Parameter type pin value
  isn't a type` and an internal error, and reads the same override written
  through the class, where it agrees with the resolver; Icarus Verilog
  13.0 stops at the nested class with a syntax error.

- The `size` method of an associative array counts its entries, as `num`
  does, in a constant expression and in a constant function (IEEE
  1800-2017 §7.9.1), where it was reported as not supported yet. `first`,
  `last`, `next` and `prev` of an associative array with the wildcard index
  type `*`, and a `foreach` over one, are errors at the method name and at
  the loop variable (§7.8.1), where they were reported as not supported
  yet; Verilator 5.054 refuses each. `first`, `last`, `next` and `prev`
  give -1, and the key truncated, where their argument is of an integral
  type narrower than the index type (§7.9.8), where they gave 1. Verilator
  5.054 reads no such call and Icarus Verilog 13.0 reads no associative
  array, so that result is checked against the standard alone.

- A blocking and a nonblocking assignment and a variable initializer, at
  the module level, in a named block and in the header of a `for`, take a
  value assignment-compatible with the type of the target (IEEE 1800
  §6.22, §7.6), where a mismatch was read without a diagnostic. A scalar
  into an unpacked array, an unpacked array into a scalar and arrays of
  different lengths are errors at the value, in a statement and in an
  initializer. A slice of an unpacked array of fixed size has the type of
  the elements it takes. The value is typed by the typing layer's
  evaluator in the scope of the assignment, which also reports a type
  error inside the value that lowering does not, such as a select of a
  `real` or an unpacked array as an operand of a concatenation; a call
  the evaluator cannot read has the type its function returns. An
  unpacked array concatenation (§10.10), braces assigned to an unpacked
  array, is reported as not elaborated yet instead of being lowered as a
  concatenation of bits. With the pinned references, both refuse each
  mismatch above and read an element of an array into a scalar as
  elaboration does. Icarus Verilog 13.0 refuses a slice of an unpacked
  array and an assignment of a whole one, Verilator reads a slice of two
  elements into a scalar and an unpacked array as an operand of a
  concatenation, and Icarus Verilog 13.0 stops with an internal error on
  an unpacked array concatenation where Verilator reads it;
  `docs/elaboration-coverage.md` records each.

- The default value of an input argument of a task or a function is read
  (IEEE 1800 §13.5.4), where it was reported as not elaborated yet. The
  default is lowered once per declaration, in the scope of the subroutine,
  so it names an argument, a variable of the body and the objects of the
  instance as a statement of the body does, and `Argument::default` holds
  it. A call that leaves the argument out passes it: by position, `f(5)`,
  by name, `f(.c(7))`, with an empty argument, `f(, 6)`, an empty named
  argument, `f(1, .b())`, or a comma that ends the list, `f(5, 6,)`. An
  argument with no default that a call leaves out is an error at the call,
  and a comma after a full list gives one argument more than the
  subroutine takes, as both references refuse it. Read as Verilog-2005, a
  default value is a syntax error at the default, as Icarus Verilog
  refuses it where Verilator reads it. A default on an `output`, an
  `inout` or a `ref` argument is still reported as not elaborated yet.

- The `iapyx` command runs the front end over the files of its command
  line, read as one design: preprocessing, parsing and elaboration, with
  `-I` and `-D` as `iapyx-preproc` takes them, `--top` for the module to
  elaborate from, `--verilog` for Verilog-2005 and `--stop-after` for the
  last stage to run, `parsing` or `elaboration`. A run asked to simulate is
  refused, because the kernel is not built. Each diagnostic is printed with
  its file, line and column, and the exit status is 0 for a design that is
  accepted, 1 for one that is rejected and 3 when at least one error is a
  construct iapyx does not read yet, whatever other errors come with it.

- `tools/conformance/conformance run` takes `--unsupported-exit STATUS`: a
  step that exits with that status is unsupported whatever it printed, so a
  simulator that keeps an exit status for what it does not support yet needs
  no `--unsupported-regex`. The results record the status under `options`.
  With it the suite's `parsing` and `elaboration` tests run through the
  `iapyx` command; `tools/conformance/README.md` has both invocations.

- A task or a function declared in a module is held in the design (IEEE
  1364-2005 clause 10; IEEE 1800 clause 13): its name in the scope of the
  module, its arguments, the variable a function returns its result
  through and the variables of its body in a scope of its own, and the
  body a call reaches, lowered as a process is. A call in an expression or
  as a statement names the subroutine, a named argument binds to the
  argument of its name, and the actuals are held in the order the
  declaration lists them. A call that does not fit is an error at the
  call, `return` is held in the body it stands in and is an error
  elsewhere, and read as Verilog-2005 a function called as a statement is
  an error, as Icarus Verilog refuses it. A function only a constant
  expression calls is read by the constant evaluator alone and keeps its
  body out of the design.

- `elaborate --tree` lists the generate blocks and the named blocks an
  instance holds, each under its path with the objects and the tasks and
  functions the block declares, where the listing printed the declarations
  of the instance's own scope alone.

- Associative array assignment patterns can give missing keys a default
  value. A scalar default fills the members of an unpacked struct or the
  elements of a fixed-size array. Writes to a new key count the stored
  result toward the constant width limit.

- The bit-vector queries `$countones`, `$onehot`, `$onehot0`, `$isunknown`
  and `$countbits` read a fixed-size unpacked array or struct of bit-stream
  types as one bit-stream, the bits of its elements and members in order, in
  a constant expression and in a constant function (IEEE 1800-2017 §20.9,
  §6.24.3), where they were reported as not supported yet. Verilator 5.054
  reads `$isunknown` alone of such an operand and Icarus Verilog 13.0 reads
  none of the five.

- The bit-vector queries `$countones`, `$onehot`, `$onehot0`, `$isunknown`
  and `$countbits` read a dynamically sized bit-stream the same way: a value
  of the string type, a dynamic array, a queue, an associative array and an
  aggregate that holds one, in a constant expression and in a constant
  function (IEEE 1800-2017 §20.9, §6.24.3), where they were reported as not
  supported yet. No reference reads a count of one, and Verilator 5.054
  reads `$isunknown` alone.

- A `do` loop of SystemVerilog, `do statement while (condition);`, is
  elaborated as it is written: the design holds the statement and the
  condition tested after each pass, so the statement runs at least once
  (IEEE 1800-2017 §12.7.5).

- The `unique`, `unique0` and `priority` written before an `if` or a
  `case` statement are elaborated as the statement's qualifier (IEEE
  1800-2017 §12.4.2, §12.5.3), where they were reported as not elaborated
  yet; the statement is lowered as it is without one.

- The `edge` keyword and the `iff` qualifier of an event control are
  elaborated (IEEE 1800-2017 §9.4.2, §9.4.2.3), where each was reported
  as not elaborated yet: an item of the control holds its edge, `edge`
  being a posedge or a negedge, and the condition after `iff`, which
  qualifies that item alone. Read as Verilog-2005, both are syntax
  errors. An event control requires parentheses around an edge keyword
  or an `iff` qualifier, and rejects the `edge [01]` descriptor of a
  timing check.

- The nonblocking event trigger `->>`, with the delay or event control
  written before its event, and the `disable fork` and `wait fork`
  statements are elaborated (IEEE 1800-2017 §15.5.1, clause 9), where each
  was reported as not elaborated yet: the trigger holds its event and its
  control, and each of the two statements is held on its own. Read as
  Verilog-2005, each is a syntax error.

- The `break` and `continue` statements (IEEE 1800-2017 §12.8) are
  elaborated as statements of their own, where each was reported as not
  elaborated yet: `break;` jumps out of the enclosing loop, and
  `continue;` to the end of its statement and on to the control of the
  loop. Each can only be used in a loop, and neither inside a fork-join
  block to control a loop outside the block; elsewhere each is an error
  at its keyword. Read as Verilog-2005, each is a call of a task.

- The `foreach` loop (IEEE 1800-2017 §12.7.3) is elaborated, where it was
  reported as not elaborated yet: the statement holds its array and, for
  each loop variable, the dimension of the array it iterates, from the
  left bound to the right bound, with the bounds of the instance the loop
  stands in. A loop variable is a read-only `int` of the scope the loop
  opens. A loop variable past the dimensions of the array, one with the
  name of the array and a write to one are errors, and so is a loop over
  what has no dimension, a scalar, a `real` or an event, at its name. The
  characters of a string count as one dimension. A select of an array
  or an array through a hierarchy as the array, and a loop over the
  characters of a string, are reported as not elaborated yet.

- A method called on a receiver in parentheses is read at the start of a
  statement, `(c).m();` and, its argument list being optional, `(c).m;`, as
  a subroutine call statement with the parentheses for the receiver
  (IEEE 1800-2017 A.6.9, A.8.2, A.8.4). An assignment to a member of a
  parenthesized expression, `(v).a = 1;`, stays unread, as Annex A derives
  no left-hand side for it (A.8.5), and reports `a member of a
  parenthesized expression is not a left-hand side`; Verilator 5.054 reads
  the form and Icarus Verilog 13.0 refuses it.

- Module and gate arrays accept packed string literals on their inputs. Each
  element receives the whole literal or its share of the bits according to
  the port width.

- `iapyx-value`, the four-state value library: two-plane vectors, the IEEE
  1364 and 1800 expression operators, net strength resolution and a two-state
  fast path, with differential tests against the pinned references.
- `iapyx-syntax`, a lexer and recursive-descent parser for Verilog and
  synthesizable SystemVerilog that produces a lossless syntax tree.
- `iapyx-preproc`, a Verilog and SystemVerilog preprocessor that resolves
  macros, includes and conditionals and maps its output back to the source.
- Pinned reference simulators under `tools/oracle`: Icarus Verilog and
  Verilator, built and verified at fixed revisions for local runs and CI.
- A conformance runner over the pinned SystemVerilog suite,
  `tools/conformance`, recording an outcome per test by IEEE clause against
  any simulator and keeping both references' baselines.
- A design corpus with a pinned manifest, `tools/corpus`, fetched, verified
  and run in CI under both references.
- `tools/result-compare`, which reports the first divergence between
  simulation runs by comparing VCD waveforms, text output and exit status.
- `tools/bench`, a harness and baselines for timing benchmark designs on
  the pinned reference simulators.
- `tools/preproc-fuzz`, a seeded fuzz target that checks preprocessor
  diagnostics and source maps in CI.
- `timing-census`, a lexical census of timing constructs in Verilog cell
  libraries, Liberty views and SDF files.
- CI on every pull request and push to `main`: fmt, clippy and tests on Linux
  x86-64 and arm64.
- A licence gate on every pull request: cargo-deny licence and source checks,
  a copyleft-notice scan and the spec-route path check.
- Design notes: the architecture, batched simulation, fewer cocotb crossings,
  gate-level timing and SDF, and the VPI surface cocotb uses; the benchmark
  protocol and the sources register; a specification of event scheduling in
  the reference simulators.
- Release plumbing: this changelog, a release workflow that runs the
  pull-request gates before it packages the crates, and a check that the tag,
  the crates and this changelog agree on a version.

### Changed

- A parameter declared `shortreal` keeps that element through elaboration
  (IEEE 1800-2017 §6.3.3, §6.20.2), where the keyword was read as `real`:
  the design lists it as `shortreal`, `type(p) == type(shortreal)` is true
  of it, and its value is rounded to single precision as a `shortreal`
  variable's is: once, from the value it is given, as the cast
  `shortreal'(...)` rounds it, so an integral value or a string is not
  rounded to a `real` on the way. The same holds for an element of an
  array of them, for a parameter whose type is a type parameter given
  `shortreal`, and for an instance override. A `realtime` parameter is
  listed as `realtime` and still matches `type(real)` and `type(realtime)`
  (§6.22.1), and a `real` parameter is not a `shortreal`. The public
  `iapyx::elab::ParamType::Real` now carries the element it names:
  `ParamType::Real(Element)`. No reference separates the two types:
  Verilator 5.054 promotes `shortreal` to `real` and Icarus Verilog 13.0
  refuses an unpacked array parameter, so this is read from the standard.
- The coverage tables of `docs/elaboration-coverage.md`,
  `docs/typing-coverage.md` and `docs/name-resolution-coverage.md` keep one
  row per section in the table under `## The table`: the section, its
  clauses and its status. What a row says beyond that, its rules, what is
  not read yet, the functions that read it and its tests, is in a block per
  row under the table, a statement or a name a line. Every statement and
  every test name stays, and the coverage tests read a block where they read
  a cell. Two changes to one section no longer rewrite the one line of its
  row, and where both append at one place they meet on those lines alone.
  `tools/coverage_table_layout.py` writes a copy of one of the three
  documents in the old layout in the new one, for a branch that edited a
  row before the layout changed.

### Removed

- `iapyx::elab::eval`, the elaborator's own constant-expression evaluator with
  its `Constants` trait. A constant expression is read by the typing layer's
  `Evaluator` over the scope of the instance, in a parameter initializer, a
  range bound, a generate condition, an instance override, a defparam value, a
  declaration bound and a `$display` probe alike (IEEE 1800-2017 clause 11).

### Fixed

- A constant function call that leaves out an argument whose default value
  names an earlier argument, `localparam int Q = f(4);` for `function
  automatic int f(input int a, input int b = a + 1)`, is refused at the
  name in the default: `` `a` is a variable: a constant expression may only
  read parameters, localparams, specparams, genvars and the members of
  enums ``. The call was evaluated with what it bound to the argument, so
  `Q` was 5. A default value of a constant function shall be a constant
  expression (IEEE 1800-2017 §13.4.3), and an argument is a variable of the
  function, none of the operands §11.2.1 gives one, whatever constant the
  call bound to it. The call that names its argument, `f(.a(4))`, a later
  default that reads an argument the call supplies, and the default of a
  function another constant function calls are refused the same way. A
  default that names a parameter, `b = K + 1`, is read as before, and so
  is one that reads the type of an argument and not its value, `b =
  $bits(a)`. The same function called where the call runs, `int x = f(4);`
  in a task, and a call read for its type alone, `$bits(f(4))` there, are
  read as before. Icarus Verilog 13.0 and Verilator 5.054 both refuse the
  parameter; Verilator reads the default of a function another constant
  function calls, which `docs/elaboration-coverage.md` records.

- A decimal number that writes a second `x` or `z` digit, such as `8'dzz`,
  `8'dz_z`, `8'dxx` and `8'd?z`, is an error wherever it is written,
  reported at the literal as
  ``a decimal number may not have more than one `x` or `z` digit``. The
  grammar writes one such digit, with underscores after it (IEEE 1364-2005
  Annex A.8.7; IEEE 1800-2017 Annex A.8.7), so `8'dx`, `8'dz_` and `8'd?`
  are read as before, and the rule is the same in either case, with `?`,
  and whatever the size and the sign: `8'dZz`, `8'd??`, `'dzz` and `8'sdzz`
  are errors too. Each was read as a number whose every bit is `x` or `z`.
  `8'dxz`, which was already an error, is now reported in these words.
  Icarus Verilog 13.0 refuses each of the four literals named first with a
  syntax error, and Verilator 5.054 reads each.

- A field, a union member or an enum name declared twice in a type written
  in place as the argument of a class type parameter is reported when a
  class extends or implements a typedef of that specialization (IEEE
  1800-2017 §7.2, §6.19, §8.26). For
  `typedef C#(struct packed {int z; int z;}) td_t;` name resolution
  reported the second `z` only while no class named `td_t` as its base:
  with `class D extends td_t;` the program resolved with no diagnostic,
  and the report that the range of `enum {Z[2]}` is not expanded was lost
  the same way. Each is now reported once, where it is declared, however
  many classes extend the typedef, through a chain of typedefs and for a
  typedef declared in a module or in a class. Verilator 5.054 refuses the
  duplicates at the same line and column; `docs/name-resolution-coverage.md`
  records the probe.
- In a constant function, converting an integral value to a `shortreal`
  variable, return value or argument now reads each `x` or `z` bit as
  zero (IEEE 1800-2017 §6.12.2). Assigning `4'b1x01` gives 9.0 where it
  previously gave NaN. The conversion rounds directly to binary32.
- A typedef of an array of a class named by an `extends` or an
  `implements` clause, as `Via` in `class D extends Via;` for
  `typedef K Via[2];`, is reported at the clause as no class, in the words
  of a typedef of any other type that is none, where the class of an
  element was read as the base and `D` had the members of `K`. The clause
  takes a class type (IEEE 1800-2017 §8.13, §8.26.2, A.1.2), and an array
  of class handles is not one (§7.4), whether it is fixed-size, a queue, a
  dynamic array or an associative array, whether the typedef the clause
  names declares the dimension or a typedef on the way from it to the
  class does, and whether the typedef is named by its simple name or
  through a class, a package or a specialization. The clause gives the
  class no base, so a member of the class of an element read through it,
  `d.k`, is reported too; an interface class that extends such a typedef is
  reported the same way. The scalar typedef, `typedef K Via;`, names the
  class as before, and the array typedef is the type of a declaration as
  before. Verilator 5.054 refuses each array form at the typedef in the
  clause and accepts each scalar one. Icarus Verilog 13.0 agrees for a
  typedef of a class without parameters named by its simple name; it reads
  no typedef named through a class or a package, no parameterized class
  and no interface class, so there it refuses the scalar as it refuses the
  array and gives no verdict.

- A type query of a function a generate block declares, `logic
  [$bits(f())-1:0] w;` in the block or in a task of the block, elaborates:
  the query reads the type the function returns and calls nothing (IEEE
  1800-2017 §20.6.2, §11.2.1), where it was refused with `a constant
  function may not be declared inside a generate block`, the rule §13.4.3
  gives a function a constant expression calls. The same holds for the
  query in the value of a parameter, in an operand a conditional leaves or
  a logical operator skips, and for the operand of a type reference. A
  call of the function for a value is still that error at the call, and a
  function a query names is still checked. When its body or a default
  argument calls another function, that function can read parameters of
  its own generate block (IEEE 1800-2017 §23.9). Icarus Verilog 13.0 and
  Verilator 5.054 both elaborate the query, as recorded in
  `docs/elaboration-coverage.md`.
- A decimal number that mixes a digit with `x` or `z`, such as `8'd1x`,
  `8'dx1` and `8'd1z`, and a based number whose value has no digit, such as
  `8'h_`, are errors wherever they are written (IEEE 1364-2005 §2.5.1 and
  Annex A.8.7; IEEE 1800-2017 §5.7.1). Each was refused in a parameter, a
  generate condition, a variable initializer and a procedural assignment,
  and read without a diagnostic in a net declaration assignment, a
  continuous assignment, a condition, a case item, a system task argument,
  a delay, a port connection, an operand of an operator and a gate
  terminal; `8'h_` was also read as 0 in a range bound. An unsized based
  number whose digits need more than 1048576 bits is an error in those
  places as well, where its low 1048576 bits were kept without a
  diagnostic. Elaboration now reads the size, the base and the digits of
  an integer literal with one reader in every place. A literal of size
  zero draws its error alone, where a warning that it has more digits than
  its size keeps followed it, and a literal that is refused holds a zero,
  where one wider than 1048576 bits held its low digits. Icarus Verilog
  13.0 and Verilator 5.054 refuse each of the four literals named here in
  every one of those places.
- A parameter value assignment written inside a parameter override, the
  `#(8)` of the class type in `leaf #(.T(C#(8))) c ();` or of the class
  scope in `val #(.W(C#(8)::P)) h ();`, gives its values to the class it
  specializes and none to the instance (IEEE 1800-2017 §6.20.3, §8.25,
  §23.10). The overrides of an instance are the values of its own list:
  the instance recorded each nested value as a further override,
  `Instance::params`, and the hierarchy pass reported ``the parameter `T`
  is overridden twice``, ``too many parameter overrides: `leaf` takes at
  most 1`` or, for the named value of `C#(.N(8))`, ``no parameter named
  `N` in `leaf` ``, for text that holds no such error. A positional value
  of the class also took the place of the next positional override, so
  `two #(C#(8, 9), 5)` gave the second parameter 8, and name resolution,
  which reads the parameters of an instance from the same pass, gave the
  first type of `child #(.U(C#(t_t, s_t)::TD), .W(s_t))` to `W`.
  Verilator 5.054 accepts each form; Icarus Verilog 13.0 reads no class
  declaration and gives no verdict. A class type and a name in a class
  scope given to a parameter are reported as not elaborated yet, as
  before.
- Name resolution keeps a member read unresolved when an instance supplies
  an invalid type override. For example, `leaf #(.T(q[1])) u()` with
  `int q` reports the error at `q[1]`, and `u.v[0].fallback` no longer
  binds to a field of the default type. An omitted or empty override still
  selects the default (IEEE 1800-2017 §6.20.3).
- A typedef of an array of a class before `::`, as `Via` in `C::Via::TD`
  for `typedef Box#(B) Via[2];`, is reported at the typedef as an array
  type that is no scope, where the name after it was read in the class of
  an element and the path resolved. The class scope resolution operator
  takes a class type (IEEE 1800-2017 §8.23), and an array of class handles
  is not one, whether it is fixed-size, a queue, a dynamic array or an
  associative array, and whether the typedef declares the dimension or is
  a typedef of one that does. The path is reported wherever it is written:
  as the type of a declaration, as the type given to a type parameter, in
  an expression such as the read of a static member `C::Via::s`, and with
  the typedef as its first name or after a package, a class or a type
  parameter. A value declared with such a path has no member of the class
  of an element. The scalar typedef, `typedef Box#(B) Via;`, resolves as
  before. A typedef of an array of another type read after a package or a
  class, `p::nib_t::x` for `typedef logic [3:0] nib_t;`, was reported at
  the name after it and is reported at the typedef, in the same words as
  the others, and one of an array of an enumeration, which was accepted
  there, is reported too. Verilator 5.054 refuses each
  form of the class typedef at the same line and column, except a second
  typedef in a type override, which it refuses at the override; Icarus
  Verilog 13.0 stops at syntax on every form and gives no verdict.
- A hierarchical name written before a `bind` directive reads the instance
  the directive binds as one written after it does (IEEE 1800-2017 §23.6,
  §23.11). In `m a(); initial $display(a.u.v.c); bind m child
  #(.U(p::t_t)) u();` the member `c` resolves to the field of the struct
  the directive gives the type parameter `U`, where name resolution
  reported `` `v` is a variable and has no member `c` `` unless the
  directive came first. The same holds where the directive names a target
  instance, `bind a child #(.U(p::t_t)) u();`, where another module writes
  it, and where the type is named through a type parameter of the target
  or written in place. Verilator reads the form that names a target scope
  in either order; `docs/name-resolution-coverage.md` records the probe.
- A type parameter given a named type with packed dimensions after it, as
  in `child #(.U(rec [1:0])) u();` and `child #(.U(C::TD [1:0])) u();`,
  keeps the dimensions, in a module, an interface, a program and a class
  alike (IEEE 1800-2017 §6.20.3, §7.4.1). A member read through an element
  of a value of the parameter, `a.u.v[0].a`, resolves to the field of the
  struct, where name resolution reported `` `v` is a variable and has no
  member `a` ``; a member the struct lacks is still reported, and so is
  one read before each dimension is indexed, `u.v.a`, which was read
  without a diagnostic. Verilator 5.054 reads the element as name
  resolution now does, and so does Icarus Verilog 13.0 where the type is
  not named through a class, which it does not read;
  `docs/name-resolution-coverage.md` records the probes.
- A module type override such as `.U(T::Via::TD)` now resolves `TD` in the
  class specialization named by the typedef `Via`. A class type parameter
  can supply the specialization in the same way. Each child receives the
  type selected in its own instance (IEEE 1800 §6.20.3, §8.25.1). An alias
  of an array of a specialization is reported where it is written, as an
  array type that is no scope, and gives the child no type (§8.23).
- The override an instance records for a named parameter override,
  `Override::value`, is what its parentheses hold, as it is for a
  positional one, where it was the first expression found anywhere below
  them. A data type with an expression below it records none, as
  `#(bit [3:0])` and `.T(int)` do (IEEE 1800-2017 §6.20.3, §23.10):
  `.T(bit [3:0])` recorded the bound `3` of its packed dimension, and a
  struct with a dimensioned member, an enumeration with a base type and a
  specialized class type, `.T(C#(8))`, recorded an expression of theirs
  the same way. A conditional, `.W(P ? A : B)`, is recorded whole, where
  only the operand after its `?` was, and an implication `->` or an
  equivalence `<->` whole, where only its left operand was. The value and
  the type on the instantiated parameter were right before and are
  unchanged. A name that the bound of such a dimension does not know,
  `.T(bit [Q:0])`, is reported once, where it was reported twice at the
  same place.
- A comma before the `)` that closes a parameter port list, as in
  `module m #(parameter N = 2,)();`, is a syntax error at the `)`, where
  the parser read the header without a diagnostic in Verilog-2005 and in
  SystemVerilog. The list has a comma between two elements and none after
  the last (IEEE 1364-2005 A.1.3 `module_parameter_port_list`, IEEE
  1800-2017 A.1.3 `parameter_port_list`), in the header of a module, an
  interface, a program and a class alike. The empty list `#()` and every
  list with a comma between its elements parse as before. Icarus Verilog
  13.0 and Verilator 5.054 refuse the comma in a module header in both
  languages and in an interface and a class header; on the empty list of a
  module they part, as `docs/syntax.md` records.
- A signed constant of 127 bits whose sign bit is set, such as
  `127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF` (-1), no longer aborts a debug
  build where the typing layer reads it as a number: `$size(a,
  127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF)` is reported as `the dimension
  shall be a positive constant`, where the conversion of the constant to a
  signed integer panicked with `attempt to subtract with overflow`. The
  typing layer and the elaborator now read a signed constant through one
  conversion, the one the elaborator already used for a packed range bound
  such as `[127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF:0]`: the sign bit fills
  the bits above the value (IEEE 1364-2005 §5.5.1), at every width from no
  bit, which reads 0, to 128, where the top bit is the sign. An unsigned
  constant is read as before in each: by its 128 bits in the typing layer,
  and only up to `i128::MAX` by the elaborator.
- A comma that ends the list of arguments of a call in a constant
  expression is an argument the call leaves out, as a statement reads it
  (IEEE 1800 A.6.10), where the typing layer counted none and accepted
  `f(5, 6, 7,)` for a function of three arguments, in a parameter
  initializer, in an arm that is not run and inside a constant function
  alike. After the last argument the function takes, the comma is an error
  at the call. Before it, the argument left out takes the default of its
  port, as `f(5, 6,)` does in a statement, and is an error when the port
  has none. After a named argument, the comma is an error at the comma.
  Icarus Verilog and Verilator refuse and accept the same calls; on the
  shorter named form, `f(.a(5), .b(6),)`, where they disagree, elaboration
  refuses it as a statement does, and the disagreement is recorded in
  `docs/elaboration-coverage.md`.
- An escaped identifier is no longer read as the keyword it spells, so a
  `` `resetall `` after the last module of a file is not reported as
  `` `resetall` is not allowed inside a design element `` because that
  module declares `wire \module ;`, `wire \x.module ;`, `wire \a//b ;` or
  `wire \a"module ;`. An escaped identifier (IEEE 1800-2023 §5.6.1) runs
  from its backslash to the next white space: what it spells is its name,
  and a quote or the start of a comment inside it opens neither. The
  preprocessor now reads it that way, so an `endmodule` inside one closes
  nothing either, and a `` `resetall `` that stands inside a module is
  still reported after `wire \endmodule ;`. A macro use inside an
  identifier expands as before, and nothing separates its expansion from
  the identifier: `` \x`EMPTY-module `` still gives `\x-module`.
- A `` `resetall `` after the last design element of a file is no longer
  reported as `` `resetall` is not allowed inside a design element `` when a
  comment or a string literal earlier in the file names `module`,
  `interface`, `package` or another keyword that opens a design element.
  The preprocessor counts such a keyword only as a token of the source: in a
  comment, a string literal, a macro string or the line of a directive it
  passes through, the keyword opens no design element, and `endmodule` and
  the like close none, so a `` `resetall `` inside a module is still
  reported after a comment that names `endmodule`. Twelve designs of the
  corpus, whose files end with `` `resetall `` and describe their ports in
  comments, were refused at preprocessing for this.
- A hierarchical read such as `x.a` now uses the type of `x` in the
  enclosing module instance where lookup finds it. If only some instances
  lack the field, the diagnostic names the readers in those instances.
- A statement that opens with `(` and assigns, such as `(v).a = 1;`,
  `(make()).x = 1;` or `(a) = 1;`, is reported once, at its `(`, by a
  diagnostic that names the form. One error node covers the whole
  statement. Surrounding statements and an enclosing `else`
  keep their places in the syntax tree. Annex A excludes a plain parenthesized
  assignment target (IEEE 1800-2017 A.6.2, A.8.5), and both references
  reject it.
- A statement that starts with `$unit::`, such as `$unit::x = 1;`, is read as
  an assignment to a name of the compilation unit and no longer as a system
  task enable (IEEE 1800-2017 §3.12.1, A.1.9 `variable_lvalue`).
- The size of a size cast is read as a constant expression, so an input of a
  constant function no longer gives a cast its width (IEEE 1800-2017 §6.24.1).
- `$unit::` is read before a type, as the base of an `extends` clause and in
  the class scope of a method declared outside its class, and the class the
  declaration names is resolved (IEEE 1800-2017 §3.12.1, §8.24).
- An `edge [01, 10]` list before the event of a timing check argument, the
  `edge_control_specifier` of IEEE 1364-2005 A.7.5.3 and IEEE 1800 A.7.5.3,
  is parsed with its ten edge descriptors, where it was refused with a
  cascade of parse errors. A bare `edge` before an event is read as IEEE 1800
  (A.7.5.3) and reported once as IEEE 1364-2005. Empty lists, missing or
  trailing commas, invalid or split descriptors, and edge controls in limit
  arguments each produce one diagnostic and preserve the following timing
  check (A.7.5.1, A.7.5.2, A.7.5.3). iapyx also accepts upper-case `X` and
  `Z` as specified by A.7.5.3's `z_or_x` production. Icarus Verilog 13.0
  rejects those upper-case spellings, and Verilator 5.054 accepts them with
  its warning that it ignores specify constructs.
- `Vec2`, the two-state vector of `iapyx-value`, gives what `Vec4` gives for
  `/`, `%` and `**` at a context narrower than an operand: the operand is no
  longer narrowed to the context before the operator runs, so `9'd256 / 9'd2`
  at 8 bits is `8'b10000000`, where it was `8'b00000000`. Both types now run
  one signed-division kernel and one power kernel, `limbs::divmod_signed` and
  `limbs::pow`.
- An instantiation that mixes positional and named port connections, such
  as `leaf u(p, .b(q), .y(r));`, `leaf u(.*, p);` and `leaf u(p, .*);`, is
  refused by elaboration with one error at the first connection written in
  the other form than the first, where the `iapyx` command accepted all
  three and reported `leaf u(.a(p), q, r)` and `leaf u(p, .a(q), .y(r))` as
  a port connected twice. "Positional and named module port connections
  shall not be mixed in the same module instantiation" (IEEE 1800-2017
  §23.3.2): name resolution already held the rule, Icarus Verilog 13.0
  refuses each form with a syntax error, and so does Verilator, with
  `Mixing positional and .*/named instantiation connection` (measured with
  the unpinned local 5.050 on 2026-12-22; `tools/oracle/pins.toml` pins
  5.054, which the `pinned-oracles` job runs). The connections of an
  instantiation are now matched to the ports of its definition by one
  function, `match_connections`, that name resolution and elaboration both
  read: which port a connection reaches by position or by name, which ports
  `.*` connects, and the four refusals, a port the definition does not
  have, a connection past the last port, a port connected twice and mixed
  forms. Each layer keeps the wording and the position of its diagnostics,
  and a connection of a mixed list connects nothing.
- An instance that writes `.*` more than once in its port connections, such
  as `leaf u(.*, .*);` and `leaf u(.*, .a(p), .*);`, is refused with one
  error at each `.*` after the first, by elaboration and by name resolution
  alike, where both accepted the list and connected the ports from the last
  `.*` written. IEEE 1800-2017 gives a list one: "The .* token shall appear
  at most once in a list of port connections" (Annex A, footnote 29, on
  `list_of_port_connections` and `list_of_checker_port_connections`), and
  "The .* token can only appear at most once in the port list" (§23.3.2.4).
  The first `.*` is now the one that connects, and a later one connects
  nothing. Name resolution reports it in the instance of a module, an
  interface, a program and a checker and in the instantiation of a `bind`.
  Verilator 5.054 refuses each form at the same position, with `Duplicate
  .* in an instance`, and Icarus Verilog 13.0 accepts each it reads,
  measured with the pinned releases on 2026-12-22;
  `docs/elaboration-coverage.md` and `docs/name-resolution-coverage.md`
  record the disagreement. The rule is a fifth refusal of
  `match_connections`, beside the four of the entry above.
