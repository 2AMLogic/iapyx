# The elaborated design

The design note for the elaborated design representation, `iapyx::design`,
and for the elaborator that builds it, `iapyx::elab`. The elaborator reads
the typed view of the syntax tree ([syntax.md](syntax.md)) and produces the
design the kernel runs. Which constructs it reads is tracked by language
section in [elaboration-coverage.md](elaboration-coverage.md); this note
holds the shape of the representation, the rules elaboration follows
where it reads a construct, and what it shares with
[capsaicin](https://github.com/2AMLogic/capsaicin).

## What the kernel reads

A [`Design`](../iapyx/src/design/mod.rs) owns everything it holds, in
tables an index points into. The indices are plain `u32` newtypes
(`InstanceId`, `ObjectId`, `ExprId`, `StmtId`, `ProcessId`, `PathId`), cheap to copy
and free of lifetimes, and every part of the design says where it was
written. The kernel reads the tables and nothing else: a design holds no
syntax, so running one never looks at the text it came from.

| Table | What it holds | Key fields |
|---|---|---|
| definitions | A module, a `macromodule`, an interface, a program, a built-in gate or switch type, or a user-defined primitive | name; kind; the ports and parameters of a module header, in order, a port with the object it binds when the header names it apart from the port or binds the port to a select of it, and with the objects of the concatenation it binds; where it was written |
| instances | The instance tree: one entry per module instance and per gate instance | its definition, its name, its parent instance, its enclosing scope, its children, its own scope, its processes, the module paths and the system timing checks its specify blocks declare, the clocking blocks it declares and its default clocking block, its port connections, the part of its object, or the concatenation of its objects, each port binds where the header gives one, the delay of an instance of a user-defined primitive (one value, or rise and fall; a gate's delay is on its process), its time scale, where it was written |
| scopes | An instance's own scope, a generate scope, a named statement block, a block without a name that declares, or the scope of the variables a `for` header declares | its kind (instance, generate, block or subroutine); name, empty for a loop's scope; the enclosing scope; the instance it belongs to; the objects it declares, in source order |
| objects | A net, a variable, a parameter, a localparam, a specparam or an event | name; scope; kind; type; port direction; whether an implicit net declared it; whether a block variable, named event or loop variable has automatic storage; a net's strength, charge, delay and vector kind; where the name was written |
| types | An element with its packed and unpacked dimensions | `reg`, `logic`, `bit`, `integer`, `time`, the integer and real atom types of IEEE 1800, `string`, `event`; the dimensions with their bounds resolved |
| processes | What the kernel schedules | a static variable initializer, the construct (`initial`, `always`, `always_comb`, `always_ff`, `always_latch`, `final`), a continuous assignment, or a gate instance; the instance and scope it runs in |
| subroutines | A task or a function (IEEE 1364-2005 clause 10; IEEE 1800 clause 13) | name; the scope declaring it and the instance; the scope of its own, holding its arguments with their directions and the default value of an input, the variable a function returns its result through and the variables of its body; whether it is a task or a function and whether the function is `void`; whether it is `automatic`; the statement of its body, or nothing when no call the design lowers reaches it |
| module paths | A path a specify block declares between ports of its instance (IEEE 1364-2005 clause 14; IEEE 1800 clause 30) | the instance and its scope; the condition, `if (expression)` or `ifnone`, or none; the edge of the source an edge-sensitive path names; the sources and the destinations, each a reference to a port of the instance or a select of one whose index or bounds are constants; the polarity operator; whether the connection is parallel, `=>`, or full, `*>`; the data source of an edge-sensitive path with its polarity; the delays as they are written, one, two, three, six or twelve; where it was written |
| timing checks | A system timing check a specify block holds (IEEE 1364-2005 clause 15; IEEE 1800 clause 31) | the instance and its scope; which of the twelve checks it is; the reference event and, but for `$period` and `$width`, the data event, each with its edge or its list of transitions, a reference to a port of the instance or a select of one whose index or bounds are constants, and its condition; the limits or the edge offsets as they are written, and the threshold of `$width`; the variable that is its notifier; the timestamp and the timecheck condition and the delayed reference and data signals of `$setuphold` and `$recrem`; the event-based and the remain-active flag of `$timeskew` and `$fullskew`; where it was written |
| clocking blocks | A clocking block an instance declares (IEEE 1800 clause 14) | the instance and its scope; its name, or nothing; its clocking event, an event control; the default input and output skews of its `default` item; its signals, each with its name, the expression bound to it after `=` or otherwise a reference to the net or the variable it names, its direction, the input and the output skews its declaration writes, an edge, a delay or `#1step`; whether it is the `global clocking`; where it was written. The instance names its default clocking block (§14.11), the one a cycle delay waits for |
| user-defined primitives | A user-defined primitive (IEEE 1364-2005 clause 8; IEEE 1800 clause 29) | the name of its output, the first port; whether that output is declared `reg`, a sequential primitive; the names of its inputs in order; the first value its `initial` statement gives the output, a bit; the rows of its table, each with a symbol per input, `0 1 x b ?` a level and `r f p n *` or two levels in parentheses an edge, the current state of a sequential row, and what the row gives the output, a level or `-` for no change; where each was written |
| expressions and statements | Trees of indices | see below |

The names in a scope resolve to an object of the instance whatever the
order of declaration, because a body is read in two passes: the first
declares, the second lowers. A hierarchical name resolves to an object of
any instance, when all are lowered. `Design::find` resolves paths such as
`top.g[1].u.q` through instance and generate scopes. Use `instance_path`,
`scope_path` and `object_path` to render names. `Design::time_precision` is
the global time precision (IEEE 1800-2017 §3.14.3), declarations no
instance keeps included.

An expression is one of these: a constant, with its value (an integer as
a four-state vector of the literal's width or a context-sized fill bit, a real, a string's bytes with
its escape sequences decoded, or a time literal); a reference to an
object; a scope of the design, which the argument of a system task that
takes a module names, `$dumpvars(0, top.u)`, and which is no value; a
unary, binary or conditional operator over its operands; a
concatenation or a replication; a select of a name, of another select, of
a concatenation, of a replication, of an operator expression or of a call
(a bit, a part, or the indexed `+:` and `-:` forms), the last two the share
of an actual that an instance array splits, counting from the least
significant bit of the base's value; a call,
of a system task or function by the name after the `$`, or of a task or a
function of the design by its index, with its actuals in the order the
declaration lists its arguments, the index being the subroutine of the
instance a hierarchical name leads to where the call is written through a
hierarchy, `u.f(1)`, which the call writes as it was written. A dynamic
`$cast` call records whether it is a task or a function (§6.24.2). The
function form includes `void'($cast(dst, src));`, which discards the return
value. An expression can also be a
`min:typ:max` triple; an assignment pattern as the left-hand side of an
assignment, `ExprKind::PatternTarget` (IEEE 1800-2017 §10.9); or
an unread expression, which elaboration reports where it stands. A
statement is one of the statements of Verilog-2005 (IEEE 1364-2005
clause 9): assignments with their intra-assignment timing control,
`if`, the three `case` kinds, the four loops, delay and event controls,
`wait`, `disable`, event triggers, the procedural continuous assignments,
the sequential and parallel blocks, and a call; an item of an event
control carries the `edge` keyword and the `iff` condition of IEEE 1800
(§9.4.2, §9.4.2.3); the `do` loop of IEEE 1800 (§12.7.5),
`StmtKind::DoWhile`, with the statement run once before its condition is
first tested; the `foreach` of IEEE 1800 (§12.7.3), `StmtKind::Foreach`,
with its array and, for each loop variable, the dimension of the array
the variable iterates; an `if` or a `case` statement carries the `unique`,
`unique0` or `priority` written before it as its qualifier (§12.4.2,
§12.5.3); `disable fork` and `wait fork`, `StmtKind::DisableFork` and
`StmtKind::WaitFork` (IEEE 1800 clause 9); a `->>` with the delay or
event control written before its event (§15.5.1); the `break` and
`continue` of IEEE 1800 (§12.8), `StmtKind::Break` and
`StmtKind::Continue`, statements of their own in the loop they control;
the `return` of IEEE 1800 (§13.4.1, §13.5.1), `StmtKind::Return`, with the
value a function returns or none; an immediate assertion of IEEE 1800
(§16.4), `StmtKind::ImmediateAssertion`, `assert`, `assume` or `cover` with
the expression it tests, how it is deferred, by `#0` or by `final`, and the
statements of its action block; the `randcase` of IEEE 1800 (§18.16),
`StmtKind::RandCase`, with each item as its weight and the statement taken
with it; the `wait_order` of IEEE 1800 (§15.5), `StmtKind::WaitOrder`,
with the named events it waits for and the statements of its action block;
a cycle delay of IEEE 1800 (§14.13), `StmtKind::CycleDelay`, with its
count and its statement; or an unread statement.

A continuous assignment is one process per statement, holding each of its
`lvalue = expression` pairs with the drive strength and the delay; a
declaration assignment (`wire w = a;`, `reg r = 0;`) is a continuous
assignment for a net (IEEE 1364-2005 §6.1). A variable declaration
uses `Construct::VariableInit` so the kernel can apply its assignment
before starting procedural blocks (see [scheduling §S4](specs/scheduling.md#s4-initial-values-before-any-process--standard)). The value of a variable initializer, of the initializer of a `for` header's declaration and of a blocking or a nonblocking assignment shall be assignment-compatible with the type of the target (IEEE 1800 §6.22, §7.6): the type of the target is read from the lowered object, an element or a slice of an unpacked array, and the type of the value by the typing layer's evaluator in the scope of the assignment, which also reports a type error inside the value that lowering does not, such as a select of a `real` or an unpacked array as an operand of a concatenation. A scalar into an unpacked array, an unpacked array into a scalar and arrays of different lengths are errors at the value, and the statement or the initializer is held as it is written.

A procedural or continuous assignment target consumes one dimension per select
(IEEE 1800 §11.5.1), starting with unpacked dimensions, then packed dimensions.
An integer atom allows one more select for its bits (§7.4.1). Thus
`pk[1][2][0]` for `logic [1:0][3:0] pk` and `v[1][0]` for `logic [3:0] v`
are errors at the target. A hierarchical target is checked once its name
resolves.

An assignment pattern as a target, `'{a, b} = c;` or `a_t'{a, b} = c;`
(IEEE 1800-2017 §10.9, A.8.5), is the left-hand side of one assignment whose
right-hand side is the whole value. `ExprKind::PatternTarget` holds the
unpacked array type it takes apart, the one written or that of the value,
and for each target, in the order written, the index of its element in the
first dimension of that type. The kernel evaluates the right-hand side once,
as a value of that type, before it writes any target (§10.4.1). A nonblocking
assignment keeps the value of the time the statement ran (§10.4.2). The value
is assigned to the type by position from the left bound (§7.6), so
`int c[5:4]` gives `a_t'{a, b}` of `typedef int a_t[2]` its `c[5]` as element
0. A target that is a pattern takes its own element apart in the same way.

Indexing a `string` selects a byte (§6.16). As in a constant function,
iapyx accepts assignments to a bit or part of that byte, such as
`s[0][0] = 0;` and `s[1][3:0] += 3;`. Icarus Verilog 13.0 rejects both
writes. Verilator 5.054 accepts both during linting. The
[differential test record](elaboration-coverage/disagreements/1168-string-byte-writes.md)
gives the cases and their results.

A call the evaluator cannot read as a constant function has the type its function returns, and what the evaluator reports of the callee's own declarations stays with the callee. Braces whose value is assigned to an unpacked array are an unpacked array concatenation (IEEE 1800 §10.10), reported as not elaborated yet and not lowered as a concatenation of bits. A gate instantiation is one instance of the gate's built-in
definition and one process per instance, with the gate's drive strength
and delay on the process and its terminals, in order, on the instance.

The hierarchy pass evaluates parameters and generate conditions before
lowering each selected scope. A parameter object records its evaluated
constant, the location of its declared default, and the source and origin
of its value; a specparam object records its value. Parameters and
specparams are declared as they are written, so a name the scope declares
twice is reported at its second declaration. Two kinds of constant belong
to parameters alone: a type parameter's object is of the data type it
names and holds that type as its value, and an unpacked array parameter's
object holds its elements in order, from the left bound of its first
dimension, while its type names the dimensions. In a loop, the implicit
localparam records that iteration’s genvar value. Declaration bounds use
the parameters visible in the declaring scope.

What the representation leaves to compilation, the stage after it:

- **The type of every expression.** Objects have types; an expression
  does not yet record the width and signedness its operands give it.
- **State numbering.** Objects are not numbered into the state vector;
  the kernel numbers them once per run, in the layout it chooses.
- **The sensitivity of a process.** `@*` is recorded as implicit; which
  objects a process reads follows from its tree, and the kernel lists
  them when it lowers the process.

## Where a design came from

Every object, instance, process, expression and statement carries a
[`Loc`](../iapyx/src/design/source.rs): a unit and a half-open byte range
in the text that was parsed. The units are the design's `Sources`: a file
parsed as it is, or the preprocessed text of a compilation unit with the
preprocessor's map ([`iapyx-preproc`](../iapyx-preproc/README.md)). The
locations round-trip both ways:

- from the source to the design: elaboration records where each part was
  written;
- from the design back to the source: `Design::place` resolves a location
  to the file, the one-based line and column, the text of that line, and
  every macro expansion around it, innermost first, with the use site and
  the definition of each.

A location therefore points at the original file through an `` `include ``
and through a macro expansion, which is what a diagnostic needs
([What is reported](#what-is-reported)). The text a location covers is
`Sources::text`, sliced from the parsed text, and the expression or the
statement it names prints as Verilog again (`Design::expr_text`,
`Design::stmt_text`) for a message.

## The rules elaboration follows

Each is cited where it is implemented, and each was checked against what
the pinned references, Icarus Verilog 13.0 and Verilator 5.054, accept on
2026-12-16. Where the two disagree, the table says so.

- **Top-level modules.** Without a named top, every module that no
  module instantiates is a top-level module (IEEE 1364-2005 §12.1); a
  module that instantiates itself, directly or through others, is
  reported. Icarus Verilog compiles a design whose modules instantiate
  one another and reports no top; Verilator rejects the recursion;
  iapyx reports that the design has no top-level module.
- **Ports.** A header of port declarations declares its ports with their
  direction and type; a port that inherits the direction of the
  declaration before it, the `b` of `input a, b`, inherits its whole
  declaration (IEEE 1364-2005 §12.3.3). A header of names takes the
  direction from the
  `input`, `output` or `inout` declaration of the body, and the net or
  variable declaration of the body has to agree with it: one range in
  both or in neither, the same net type, the same signing (IEEE 1364-2005
  §12.3.3). For a Verilog-2005 non-ANSI input with a separate `reg`
  declaration, Verilator accepts the variable and Icarus Verilog and
  iapyx report an error. In SystemVerilog, input and inout ports default
  to the current net type, even with an explicit data type. An output
  with an explicit data type defaults to a variable. An explicit net
  kind or `var` selects the kind directly (IEEE 1800 §23.2.2.3).
  For an ANSI-style port written `input .EXT(sig)` (IEEE 1800 §23.2.2.1/2),
  the definition's port is `EXT`, `Port::object_name` is `sig`, and the
  body declares `sig` as any net or variable, without a direction.
  `Object::port` of `sig` combines the directions of the ports that bind it,
  including an ordinary declaration in the header. It is `Inout` where some
  are inputs and some are outputs, and `Ref` where one is a `ref`. Each
  `Port` keeps its own direction. A constant select or a concatenation of
  integral references in the parentheses is held by `Design::port_select`,
  as in a header of names. An index into a packed array selects the entire
  row, including when it contributes to the width of a concatenation.
  A specify terminal needs a suitable port direction on every bit it names.
  An SDF entry naming an alias uses its direction and selection in that
  instance. A subscript on a slice counts from its right bound, so for
  `input .A(x[3:3])`, `A[0]` means row 3. If the alias binds a concatenation
  or faces the wrong way for a path, the annotator warns and skips the entry.
  Inside the module, a reference to `EXT` needs its own declaration. A bare
  port following `input .EXT(sig)` inherits its direction and default type.
  A direction in the body cannot replace a direction in an ANSI header.
  A `ref` port aliases a connected variable of equivalent type (IEEE
  1800 §6.22.2 and §23.3.3). The port and actual keep their declaration
  IDs. Given either ID, including the `ExprKind::Ref` in a child
  assignment, `Design::variable_storage` returns the same storage owner.
  A rejected reference connection has no storage owner. An empty
  `ref .E()` has no variable to alias, so elaboration reports it as
  unsupported and leaves the slot unconnected. A port of the header that
  nothing declares is reported.
  A header of names can [repeat a reference](elaboration-coverage/disagreements/178-repeated-port-references.md).
  In `module m(a, a)`, one declaration of `a` serves both positions
  (IEEE 1800-2017 §23.2.2.1, example 6). A named connection reaches the
  first position. A wildcard fills every remaining named position.
  Declaring two ANSI ports or [defining two explicit ports](elaboration-coverage/disagreements/178-duplicate-explicit-port.md)
  with the same name is an error.
  A port of a header of names may be written `.EXT(sig)`, which names the
  port apart from the object it binds (IEEE 1364-2005 §12.3.2): the
  definition's port is `EXT`, `Port::object_name` is `sig`, and the body
  declares `sig` as any port of a header of names, with its direction
  and its net or variable declaration. Two ports may bind one object.
  The port's own name names no object, inside the module or below it.
  A bit or part select may take the place of the object, `bus[1]`,
  `bus[3:0]` or `.SEL(bus[1])`, and binds the port to that part of the
  object (IEEE 1364-2005 §12.3.2). The object is declared whole;
  `Design::port_select` gives, for each instance, the part a port binds
  as an lvalue in the scope of the instance. The index or bounds are
  evaluated with the instance's parameters and stored as integer constants.
  Each must lie within the declared range, and a part select must follow
  the direction of that range. An indexed
  part select and a second select are refused, as both references refuse
  them. A plain select port `bus[1]` has no name, as Icarus Verilog reads
  it: an instance connects it by position alone, a named connection
  `.bus(x)` is refused, and `.*` connects nothing to it. `.SEL(bus[1])`
  connects by `SEL`. A select in a `ref` formal is reported as unsupported
  and leaves that connection unbound. An empty pair of parentheses, `.E()`,
  binds the port to nothing, and its `Port::object_name` is empty. Another
  expression in place of `sig` is reported as unread.
  A concatenation of references may stand where a select does, `{b, c}` in
  the list or `.CX({b, c})` in the parentheses of a port (IEEE 1364-2005
  §12.3.2): the port binds the concatenation of its references, each whole
  or the part its select gives; `Port::members` names the references in
  order and `Port::object_name` is empty. Each reference is declared as the
  object of a port of a header of names is, and takes its own direction
  declaration; a port of the list has no name and connects by position
  alone, and `.CX({b, c})` connects by `CX`, by position and with `.*`. A
  reference nothing declares a direction, and a member that is not a port
  reference, are errors where they stand, and the port then binds nothing.
  A concatenation whose references are declared with different directions
  is reported as unread and binds nothing: Icarus Verilog reads each
  reference with its own direction, and no reading of the standard was
  checked against that. A concatenation in a `ref` port is reported as a
  select in one is.
  In a header of port declarations, a port expression such as a
  concatenation, a select or `.EXT(sig)` is reported where it stands and
  the design is incomplete (IEEE 1800 §23.2.2, A.2.1.2). A leading
  `.EXT(sig)` keeps its name in the port list and has no direction of its
  own.
  An input declared in an ANSI-style module header can have a default,
  such as `input logic [7:0] a = D` (IEEE 1800 §23.2.2.4). An instance
  that leaves the input unconnected takes that default. Elaboration
  treats a root input as unconnected. It checks the default as a constant
  expression using the instance's parameter values even when an actual
  supplies the value. An unconnected net port gets a continuous assignment,
  and an unconnected variable port gets an initializer.
  If `.*` finds no matching name, binding reports the missing name, unless
  the port is an input with a default: that port takes its default and
  nothing is reported (IEEE 1800 §23.3.2.4). An implicit `.name` connection
  reports the missing name, the default written or not.
  In a module whose header lists port names, an output variable declared
  in the body can have an initializer. Verilog-2005 requires a constant
  expression (IEEE 1364-2005 A.2.1.2), which can read an earlier
  module-body specparam. SystemVerilog also permits a signal
  reference such as `output reg y = a;`. An initializer on an input, an
  `inout` or an output net is an error at the initializer.
- **Connections.** Connections bind by order or by name, and the two are
  not mixed in one instantiation: the first connection written in the
  other form than the first is an error (IEEE 1800 §23.3.2). `.name`
  connects the object of that name and `.name()` connects nothing.
  The wildcard `.*` makes an implicit named connection for each remaining
  port. [Both forms](elaboration-coverage/disagreements/1458-implicit-port-connections.md)
  require a previous declaration, even in the instantiating scope
  (IEEE 1800 §23.3.2.3, §23.3.2.4). Neither declares a net. Mixed
  forms, more connections than ports, a port the module does not have, a
  port connected twice, and something that cannot take a value connected
  to an `output` or `inout` port are reported, as both references report
  them. Which port a connection reaches, and each of these refusals, are
  read once for elaboration and for name resolution.
  An [inout connection](elaboration-coverage/disagreements/178-inout-net-actual.md)
  requires a net on both sides, including every member of a concatenation.
  An output may drive a variable. Within one instance, two input ports may
  drive the same bit of a resolved wire. For a variable or
  [`uwire`](elaboration-coverage/disagreements/178-uwire-inputs.md), their
  driven ranges must be disjoint (IEEE 1800 §6.5, §6.6.2, §23.3.3).
  An open input contributes a driver only if it has a default.
- **Implicit nets.** An undeclared identifier in a port connection, gate
  or user-defined primitive terminal, or continuous assignment target can
  declare a scalar net (IEEE 1364-2005 §4.5, IEEE 1800 §6.10). The net
  takes the `` `default_nettype `` in force at the identifier. Under
  `` `default_nettype none `` elaboration reports the directive at that
  identifier and declares nothing.

  The directive can be used only outside of design elements (IEEE 1800
  §22.8), and of module definitions in Verilog-2005 (IEEE 1364-2005
  §19.2). One written inside is an error at the directive, and the type
  in force before it stays in force.

  A legal `` `resetall `` restores `wire` and clears the active
  `` `timescale ``. Inside a SystemVerilog design element (IEEE 1800 §22.3)
  or a Verilog-2005 module or primitive definition (IEEE 1364-2005 §19.6),
  elaboration reports the reset once and keeps both settings.

  An input expression can declare a net for a bare name or an operand of
  an operator, concatenation, replication, call or select index. For
  example, `leaf u(.p(~x));` declares `x` and `leaf v(.p(w[i]));` can
  declare `i` if `w` is a declared vector. A continuous assignment, output
  or inout can declare the destination itself or the destinations in a
  concatenation such as `assign {x, y} = 2;`. A call or replication is
  invalid as a continuous assignment target. A [driven net select](elaboration-coverage/disagreements/1458-a-name-in-the-index-of-a-select-in-a-connection.md)
  needs a constant index, so `assign w[i] = 1;` and a gate driving
  `w[i]` cannot declare `i`, and neither can the output of a [primitive
  connected by name](elaboration-coverage/disagreements/1458-the-index-of-a-named-primitive-output.md).

  A [continuously driven variable](elaboration-coverage/disagreements/1458-selects-of-continuously-driven-variables.md)
  also needs a fixed destination. IEEE 1800-2017 §10.2 Table 10-1 requires
  constant bit and part selects of packed variables, including those in
  concatenations. This covers the base in `assign w[n +: 2] = 3;` and
  applies to output connections through §23.3.3. The table does not list
  unpacked element or string byte selects as continuous targets. iapyx
  accepts these writes at a constant index (§6.5, §7.4.6, §6.16) and
  requires the destination to stay fixed. Reads and procedural writes can
  use a runtime index.

  A selected name, a part-select bound or width,
  a packed replication count, a delay, a hierarchical name, an assignment
  value and a procedural assignment also declare nothing. Neither does the
  [index of an instance](elaboration-coverage/disagreements/1458-an-undeclared-name-in-an-instance-index.md)
  in `u[i].w`, which is a constant (IEEE 1800 §23.6). A net cannot
  supply a [constant index or base](elaboration-coverage/disagreements/1458-implicit-net-index-on-a-driven-wire.md), bound or width, even when an
  earlier operand of the same concatenation declares it. A type query
  such as `$bits(n)` or `$bits(top.n)` can supply the index without reading
  the net's value. Select positions and packed replication counts must be
  integral. A function that returns `$time` or `$time()` cannot supply a
  constant. Indexed widths must be positive. A packed replication count
  may be zero only when the concatenation can ignore that operand beside
  one of positive size. A select on the replication itself needs a bit to
  read, so `{x, {0{x}}[0]}` fails even though `{x, {0{x}}}` is legal
  (IEEE 1800 §11.4.12.1, §11.5.1). A [string replication](elaboration-coverage/disagreements/1458-string-replication-in-a-port.md)
  can use an integral runtime count (IEEE 1800 §6.16). If either the
  count or the operand names an object through the hierarchy, elaboration
  checks both types once the names resolve. An undeclared count of a
  string replication declares a net where it is written, so a later
  `$bits(m)` reads it. This holds also where a
  [hierarchical name](elaboration-coverage/disagreements/1483-the-count-of-a-hierarchical-replication.md)
  holds the string, as in `leaf v(.p({m{child.s}}));`. Only the built
  hierarchy gives the type of `child.s`, so elaboration reads it there and
  builds the hierarchy again with the net declared, which the parameters
  and generate conditions after the connection then read. The search
  checks local instances, [tasks and functions](elaboration-coverage/disagreements/1552-the-count-of-a-replication-of-a-subroutine-local.md)
  and named procedural blocks before searching upward for the whole path.
  The type of a local or argument uses the names visible at its declaration.
  The declarators of one declaration share its type, and the dimensions of
  each can name [those before it](elaboration-coverage/disagreements/1552-a-dimension-of-a-local-before-the-name-it-reads.md).
  A bound can also query a [local event array](elaboration-coverage/disagreements/1552-a-local-array-sized-by-an-event-array.md).
  In `event e[2]; string s[$size(e)];`, both arrays have two elements.
  The variables of an enclosing `for` or
  `foreach` header hide outer names (§12.7.1, §12.7.3), and so does a block
  name, also from the header of its subroutine (§3.13).
  A non-ANSI argument has its completed type from its first declaration
  (§13.3, §23.9). An [automatic local](elaboration-coverage/disagreements/1552-an-automatic-string-of-a-static-task.md)
  hides an enclosing match but cannot supply a type through a hierarchical
  name (§6.21). An instance array reserves its name while
  its bounds are unknown. A nested body searches its declaring instance
  first. A nested program reserves its instance name even though its
  body is not elaborated. Each rebuild checks the operand types again,
  since a nearer declaration can hide an enclosing string. A count can
  itself contain a string replication. Once those counts settle, the
  pass binds new `defparam` target indices. If another override makes
  `inst[$bits(m)].P` readable on a later pass, that index binds then.
  Earlier bindings in the same statement keep their original indices.
  Grouping parentheses keep a destination writable, as in the
  output connection `.p({(x), y})`.

  Connections, assignments and procedural reads look up objects in
  declaration order. A [later local wire](elaboration-coverage/disagreements/1458-declaration-order-in-connections.md)
  leaves an earlier enclosing wire visible to `.p`, `.p(p)` and `.*`
  alike. If no enclosing declaration is visible, using the wire before
  its declaration in the same scope is an error. A module port is visible
  from the header.

  A [later declaration](elaboration-coverage/disagreements/1458-a-later-declaration-around-a-generate-block.md)
  of `wire x;` in the module leaves `assign x = 1;` in block `g` driving
  its own implicit `g.x`, and so does a later `event x;` or a specparam
  `x` of the module body. So does any [other name](elaboration-coverage/disagreements/1458-a-later-name-around-a-generate-block.md)
  the module declares later: a gate, an instance, a block, a subroutine, a
  genvar or a type. A connection reads a [later parameter of its own scope](elaboration-coverage/disagreements/1458-a-later-parameter-of-the-same-scope.md)
  and declares no net. An unnamed generate block takes `genblk01` where
  `genblk1` is an implicit net (IEEE 1800 §27.6). A later [`$bits(x)`](elaboration-coverage/disagreements/1458-implicit-net-width-in-a-generate-block.md) in that block reads the
  same one-bit net in a parameter, a declaration bound or a generate
  condition. The query in `leaf u(.p($bits(x)));` can itself declare
  that net before a [later enclosing typedef](elaboration-coverage/disagreements/1458-type-query-before-a-typedef.md).
  Each operand of an instance array connection is typed at
  its own position, so `{~x, x}` and `{x, ~x}` both use that one net.

  In `{x[0], x}` above a later module declaration
  of `x`, the first use fails because a select needs an existing object.
  The second can declare a local net. In the opposite order, a select of
  the new scalar is an error, including in a procedural expression or
  primitive terminal. A declared one-bit vector such as `wire [0:0] x;`
  allows `x[0]`.
- **Literals.** An integer literal's bits, width and signedness are read
  from its size, base and digits (IEEE 1364-2005 §2.5): a sized literal is
  extended with zeros, or with `x` or `z` when its leftmost digit is one
  of them, and truncated to its size; an unsized based one is at least 32
  bits; `?` is `z`. An unbased unsized literal keeps its fill bit for
  context-dependent extension (IEEE 1800 §5.7.1). In a constant expression
  the typing layer's evaluator reads the literal, for the plan and for a
  constant function: an unsized decimal is 32 signed bits whatever its
  value (IEEE 1364-2005 §5.4.1, Table 5-22), and a time literal is a real
  in the unit of the scale of time of its module (IEEE 1800 §5.8). The
  lowering pass reads an integer literal, sized or unsized, through the
  typing layer's reader too, `typing::literal::integral_number`, so a
  process expression and a net declaration assignment hold what a
  parameter holds and refuse what it refuses: a decimal number that mixes
  a digit with `x` or `z` or that writes a second `x` or `z` digit, where
  the grammar writes one, and a based number whose value has no digit
  (IEEE 1364-2005 §2.5.1, Annex A.8.7). The reader says which rule refuses
  a literal and whether digits were dropped, and each caller words that
  itself: the lowering pass reports a size of zero and a literal wider
  than 1048576 bits in its own words, holds a zero for a literal it
  refuses, of no bits and of 1048576 bits for those two and of 32
  otherwise, and warns of a literal with more digits than its size keeps
  (a whole digit, or a one of a digit kept in part, so not of `3'h3`),
  which the constant evaluator does not. The typing layer, expression
  elaboration and the plan's constant evaluation all read a string's
  escape sequences through `iapyx_syntax::string::unescape`, so they
  agree on what a literal holds. `\n`, `\t`, `\\`, `\"` and
  the octal `\ddd` are IEEE 1364-2005 §2.6.1; `\v`, `\f`, `\a` and `\xhh`,
  one or two hexadecimal digits, are IEEE 1800-2017 §5.9.2, as is a
  backslash that ends a line and continues the string on the next. Every
  escape is one byte: an octal escape over 255 keeps its low eight bits,
  as Icarus Verilog 13.0 and Verilator 5.054 read `"\400"` as 0 and
  `"\777"` as 255, though §2.6.1 lets an implementation report the
  overflow, and `\377` and `\xff` are the byte 0xFF, in a parameter's
  value as in a literal. An escape the standard does not define, such as
  `\d`, `\q`, `\r` or `\x` with no digit, is reported once an occurrence,
  at its backslash, by expression elaboration and by the plan, and the
  literal holds the character after the backslash: Verilator 5.054 refuses
  the program, Icarus Verilog 13.0 holds that character for `\d` and `\q`,
  and the two disagree on `\x` and `\r`
  ([where the references disagree](elaboration-coverage.md#where-the-references-disagree)).
  A packed literal keeps embedded zero bytes, including octal `\0`.
- **Selects of a constant.** An out-of-range bit-select or one with an
  `x` or `z` in its index reads `0` for a two-state constant and `x` for
  a four-state constant (IEEE 1800-2017 §11.5.1). A genvar is four-state.
  For a part-select, §11.5.1 specifies `x` for out-of-range bits. iapyx
  reads those bits as `0` in a two-state result, consistent with §6.11.2.
  A concatenation joins bits into an unsigned packed vector, and a
  replication repeats its contents (§11.4.12, §11.4.12.1, §11.8.1). A
  replication with a count of zero has no bits and is ignored beside an
  operand of a positive size, leaving the state type of the vector to the
  operands that remain; alone in its braces or outside them it is reported.
  §11.3.4 describes the possible result values. iapyx interprets the
  vector's type as two-state when every operand is two-state and four-state
  when any operand is four-state. The evaluator reads the type of each
  operand's expression: a named constant, a select of one, an operator over
  two-state operands, or a nested concatenation or replication. A cast to
  a data type has that type's state. A `signed'` or `unsigned'` cast keeps
  the state its operand would give a concatenation. A call has the state
  of its result. `$bits`, `$clog2`, the bit counts and the two dimension
  counts return `int`. The six queries of a single dimension and `$rtoi`
  return `integer`, and `$realtobits` returns `time`. A constant function
  has its declared return type. A bare number literal gives
  four-state behavior (§5.7), including when selected by a min:typ:max
  expression or kept by a signing cast. An operand is also four-state if its
  evaluation produces an unknown bit that a later operation may mask, or if
  the scope reports its call, since its type is then not read. A
  conditional evaluates the branch its condition selects when the condition
  is known (IEEE 1800 §11.4.11). The untaken branch is checked for type
  errors and contributes to the width and signedness of the result.
  A parameter with no written type has the state of its
  value's type (IEEE 1800 §6.20.2), two-state when that type is and the
  value holds no unknown bit, and four-state otherwise. A concatenation, a
  replication and the select after them are read by the typing layer's
  evaluator wherever elaboration reads a constant, by the rule
  [typing-coverage.md](typing-coverage.md#a-select-after-a-concatenation-or-a-replication)
  states. Icarus Verilog 13.0 reads `x` for an out-of-range
  select of a two-state named constant too, and Verilator 5.054 stops with
  an internal error on a constant unknown index. The readings are in
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).
- **Gates.** A gate takes the terminals its type takes (IEEE 1364-2005
  clause 7): `buf` and `not` two or more, `bufif`, `notif`, `nmos`,
  `pmos` and their resistive forms exactly three, `cmos` four, `tran`
  two and `tranif` three, `pullup` and `pulldown` one or more. Icarus
  Verilog gives these verdicts; Verilator stops at the syntax, and does
  not read `cmos` or the `tran` switches at all.
- **Instance arrays.** Arrays of gates, user-defined primitives and modules
  record one instance per element (IEEE 1364-2005 clauses 7, 8 and §12.1).
  Each element receives the entire actual when its width matches the
  port or terminal. If the actual spans the whole array, the element at
  the left bound takes the most significant bits, whichever bound is the
  larger and whichever way the actual is declared.
  The declared right bound of a packed vector
  is its least significant bit; a size-only instance array `[N]` has
  the bounds `[0:N-1]`. The bits are read of a name, a select of a name,
  a concatenation, a replication, an integer literal, an operator
  expression, a call, a multidimensional packed name read whole or a
  select of a name that is no select of a single
  packed vector (IEEE 1800 §23.3.3, §28.3.6, numbered as Verilator 5.054
  cites them). An operator expression is as wide as its self-determined
  type, which the typing layer reads as the actual is lowered (IEEE
  1364-2005 §5.4.1; IEEE 1800 §11.6.1); a share of it is a select of the
  expression from its least significant bit, a zero-based descending
  vector as the result of an indexed part select is, so the expression is
  evaluated once, at its own width. An input can have a
  variable integral bit index or indexed part-select base. A non-integral
  select operand is reported at its source and leaves the connection empty
  on every element. Splitting an indexed part select on an input preserves
  the base expression. A driven bit select or
  indexed part select requires a known constant index or base, respectively.
  The elaborator reports a variable select once and leaves the destination
  unconnected for every element. The width of a port is
  the one its instance gives it, so an override reaches it. An actual of
  another width, an operator expression or a call included, is an error at
  the connection, reported once for the array, and the port or the
  terminal is left unconnected. Both references
  reject a two-bit actual on a four-element module array with scalar ports.
  For a three-bit actual on a one-element module array with a scalar port,
  Icarus Verilog 13.0 warns and truncates. Elaboration follows Verilator
  5.054 and rejects it. An unpacked formal port is reported and left
  unconnected. A scalar wire cannot be selected. A wire declared `[0:0]`
  can be selected at index zero. A
  call as the actual is read so too, as wide as the self-determined type
  of the value its function returns, a system function among them (IEEE
  1364-2005 §10.3; IEEE 1800 §13.4), and a share of it is a select of the
  call from its least significant bit, so the function is called once, at
  the width of its result. A user function supplies its declared result
  range. For a result declared `[0:1]`, the elements of `buf b[1:0]`
  read `f(x)[0]` and `f(x)[1]`, respectively. Each argument is checked
  against its elaborated formal, including a whole unpacked array or a
  fixed slice such as `x[1:2]` for a two-element input.
  A select of a name that is no select of a single
  packed vector is read the same way, as one unsigned vector as wide as
  its type: a word of an unpacked array with every dimension indexed, a
  packed select of such a word, a word selected with a variable index on
  an input, or a slice of a multidimensional packed value (IEEE 1364-2005
  §5.2.1; IEEE 1800 §11.5.1), and a share of it names its bits by the
  packed indices the declaration leaves, in their direction: `words[0][5]`
  and `words[0][4]` of a word declared `[5:4]`. A multidimensional packed
  name read whole is read so too, as a select of it naming every element
  is: `.b(p)` of `reg [2:0][1:0] p` binds as `.b(p[2:0])` does, and a port
  of three bits takes `{p[2], p[1][1]}` and `{p[1][0], p[0]}` for its
  shares. A gate or module array can drive
  a packed select of a word. For `wire [7:4] words [0:1]`, the outputs
  of `buf b[1:0](words[0][6:5], a)` connect to `words[0][6]` and
  `words[0][5]` in that order. A share that does not start
  and end between the elements of a multidimensional value is a
  concatenation of selects of them. An indexed part select with a variable
  base keeps the written base and uses the packed dimensions of its result.
  For `logic [4:3][2:1] p`, `p[idx +: 1]` has type `logic [0:0][2:1]`.
  The two bits are `p[idx +: 1][0][2]` and `p[idx +: 1][0][1]`.
  The elements of an array share one evaluation of an actual that
  calls a function: the actual is lowered once, and the connections of the
  elements are that one expression, or select from it, by its `ExprId`. A task, or a function declared `void`,
  called as an actual is the error of the call alone (§13.4.1), and an
  expression elaboration could not read is not reported of the connection
  again. An operator expression or a call whose type is no integral one,
  as one with a real operand or a function that returns a real is, an
  unpacked array whole or with a dimension left unindexed are reported and
  left unconnected. When splitting a part select of a single packed vector,
  the elaborator reports reversed or out-of-range bounds and leaves the
  connection empty. For a partly out-of-range input select of an array word,
  the connections preserve the written select. With `wire [4:1] words [0:0]`,
  the two elements of `buf b[1:0](y, words[0][5:4])` read `words[0][5:4][1]`
  and `words[0][5:4][0]`. Icarus Verilog 13.0 reads `x1` when the word
  holds `4'b1010`.
  An array of several dimensions is a syntax error
  read as Verilog-2005, as Icarus Verilog 13.0 refuses it under `-g2005`.
  Read as IEEE 1800, it has an element for every combination of indices,
  named with one index for each dimension, `u[1][0]`, and the elements
  share an actual with the rightmost dimension varying most rapidly
  (§23.3.3.5).
- **Type parameters.** A type parameter's value is a data type (IEEE 1800
  §6.20.3): the default of its declaration, a data type written in an
  override, `#(bit [3:0])` or `#(.T(bit [3:0]))`, or the name of another
  type parameter of the instantiating scope (IEEE 1800 §23.10.2); an empty
  override, `#(.T())`, keeps the default. A declaration may name the
  parameter as its data type, `T x;`, and another parameter may be of that
  type, `parameter T P = 1;`. In a constant expression `$bits(T)` gives the
  bits of an integral type, as `$bits` of a data type written as its
  argument does, the array query functions read `T` as a type, and `T'(x)`
  casts to the type. An expression that
  is not a type given to a type parameter, and a defparam naming one, are
  errors, as both references report them. `$bits` of a real, a string or an
  event type is an error (IEEE 1800 §20.6.2), where Verilator 5.054 gives
  64 for a real type and Icarus Verilog 13.0 rejects it too.
- **Typedefs.** A typedef of the body of a module or of a generate block
  (IEEE 1800-2017 §6.18) is resolved into the type of each declaration that
  names it and holds no object of its own, so a consumer of the design never
  meets its name. The hierarchy pass reads the type the typedef writes where
  it stands, once in each instance and once in each generate block, and a
  parameter, a variable, a net, a port, an argument, a cast, `$bits` and a
  type parameter that name it take that type: `typedef logic [W-1:0] word_t;
  word_t x;` declares `x` as `logic [W-1:0]` with the `W` of its instance.
  A range after the name of a typedef or of a type parameter makes a packed
  array of the type (§7.4.1), held as the dimensions of one vector with the
  range first: `word_t [1:0] y;` declares `y` as `logic [1:0][W-1:0]`.
  A dimension after the name of a typedef makes an unpacked array type
  (§7.4.2), held as the unpacked dimensions of each declaration that names
  it, after the dimensions the declaration writes itself (§7.4.5):
  `typedef logic [3:0] mem_t [0:1]; mem_t ba [7:4];` declares `ba` as
  `logic [3:0]` with the unpacked dimensions `[7:4][0:1]`.
  A typedef is no parameter, so an override or a defparam that names it
  names no parameter; its name is declared once in its scope (§3.13) and
  names the type only after the declaration.
  [`elaboration-coverage.md`](elaboration-coverage.md#structures-unions-enumerations-typedefs-and-the-const-rand-and-lifetime-qualifiers)
  lists the typedefs that are not read yet.
- **Fixed-size queries of nets and variables.** `$bits` of an operand that
  names a net or a variable reads its declared type and none of its value,
  in a parameter initializer, a range bound, a generate condition, an
  instance override, a defparam and a `$display` probe (IEEE 1800 §11.2.1,
  §20.6.2), as it does
  for a specparam: the typing layer types the operand, alone, selected,
  concatenated or as an unpacked array. The nearest declaration decides how
  a name is read, so a localparam of a generate block is read by its value
  where a net of the module is read by its type. A real, a string or a name
  that declares nothing is an error at the operand, and a net or a variable
  read by its value still is. A hierarchical name is not read yet. Icarus
  Verilog 13.0 and Verilator 5.054 agree on the fixed-size operands
  measured on 2026-12-18: each gives `8` for `$bits(n)` of `wire [7:0] n`
  and `5` for `$bits(v)` of `logic [4:0] v`. They disagree on the real and
  the string operand and on a net declared after the query, in
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).
- **Signedness functions and size casts.** `$signed(x)` and `$unsigned(x)`
  keep the bits of an integral `x` at the width of `x` and read them with
  that signedness (IEEE 1364-2005 §5.5.2; IEEE 1800 §11.7). A size cast
  `N'(x)` gives the low `N` bits of `x` with the signedness of `x` (IEEE
  1800 §6.24.1): `x` is read as the right side of an assignment to `N` bits
  is (IEEE 1364-2005 §5.5.2), so a sum keeps its carry when `N` is the
  wider and a shift keeps the width of its left operand. A real operand is
  rounded to the nearest integer, away from zero at a half (IEEE 1364-2005
  §4.8.2), and a string literal is the unsigned constant it stands for
  (§2.6.1). The size shall be a positive constant integer and the operand
  an integral value; each is an error where it is written. Both are read in
  a parameter initializer, a range bound, a generate condition, an instance
  override, a defparam value and a probe. A size cast also keeps its
  operand's signedness inside a constant function. Icarus Verilog
  13.0 refuses a real operand, which Verilator 5.054 rounds, and
  elaboration follows Verilator. A `string` parameter given to `$signed`
  is refused by Icarus Verilog and read as 0 by Verilator, and
  elaboration refuses it. The readings are in
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).
- **Constant system functions.** The mathematical functions give a real of
  their arguments (IEEE 1364-2005 §17.11; IEEE 1800-2017 §20.8). The array
  query functions `$size`, `$left`, `$right`, `$high`, `$low`,
  `$increment`, `$dimensions` and `$unpacked_dimensions` give a dimension
  of the declared type of a parameter, of a net or a variable, of a data
  type or of a type parameter, and of the width of another integral value
  (IEEE 1800-2017 §20.7): the unpacked dimensions first and the packed
  ones after, an integer type's implicit bit range included, and dimension
  1 the outermost. The first six return a signed four-state `integer`.
  An out-of-range selector or an operand with zero dimensions gives 32 X
  bits (§20.7). Omitting the selector requests dimension 1. The two counts
  still give zero for a scalar `bit` or a `real`.
  A query of a fixed-size function result reads the
  return shape without executing the function. A string value is read from
  the value as the packed constant of its characters, with a minimum of
  one packed byte for an empty string, and a type parameter written with a
  packed dimension, `T [1:0]`, as a packed array of it.
  `$itor`, `$rtoi`, `$realtobits` and `$bitstoreal` convert between an
  integer and a real and between a real and its bits (IEEE 1364-2005
  §17.4; IEEE 1800-2017 §20.4). Each is read in a parameter initializer, a
  range bound, a generate condition, an instance override, a defparam
  value and a probe; `$bits`, `$clog2`, the mathematical functions, the
  conversions and the array query functions by the typing layer's
  evaluator, in the scope of the call, as the same call inside a constant
  function is (#523, #524), so a string parameter, a type parameter, a
  real argument of `$itor` and a named argument are errors at the
  argument. `$rtoi` of an integral argument extends it by its
  signedness or keeps the low 32 bits directly. An integral value becomes
  a real by reading `x` and `z` bits as zero and rounding the whole
  magnitude once. This applies to real operators, real conditionals, a
  cast to `real` and arguments to system functions, in each layer. The
  array query functions are of IEEE 1800 alone. An array query of a net or
  variable reads its declared shape. A query that needs the current runtime
  length of a dynamic array is rejected in a constant expression.
  `$shortrealtobits` and `$bitstoshortreal` are read, an integral argument
  of the first rounded to single precision once. The references disagree on the
  value of a real beyond the range of an `integer`, on a `string`
  parameter and on a real given to the mathematical functions and the
  conversions, on `$dimensions` of a packed vector and on the size of a
  value without a dimension; elaboration follows the standard and, where
  the standard leaves room, Icarus Verilog 13.0. The readings are in
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).
- **Unpacked array parameters.** A parameter with unpacked dimensions
  (IEEE 1800 §6.20.2, §6.7) takes an assignment pattern with one element
  per position, from the left bound of each dimension, or the name of
  another array parameter with as many elements, whose elements take the
  same positions and are converted to the element type. A pattern with
  another number of elements is an error. In a constant expression,
  `[index]` after the parameter's name selects an element, one select per
  dimension; an index out of range or not known reads the default of the
  element type, `0` for a two-state element and unknown for a four-state
  one (IEEE 1800-2017 §11.5.1, Table 6-7). A pattern takes one form
  throughout (IEEE 1800-2017 §10.9): positional, where a replication
  `N { ... }` gives the values of its list `N` times over where it
  stands; or keyed, where an index gives its element a value, counted
  from the left bound of the range whichever way the range runs, and a
  `default` gives every other element its value. A default can initialize
  an entire unpacked row with a pattern or an array value. A scalar default
  fills the row recursively in the type of each innermost element.
  Elaboration checks the default even when explicit keys fill every slot.
  An index outside the range, one given twice and an element left with no
  `default` are errors. A type key and a pattern of both forms are not read
  yet. Grouping parentheses preserve the target type of a pattern, and so
  do a branch of a conditional and a corner of a `min:typ:max` (IEEE
  1800-2017 §10.8): `parameter int A[2] = W ? '{1, 2} : '{3, 4}`.
  A packed vector or an integer atom type takes one value per bit, starting
  at the declared left bound, with each value converted to one bit of its
  element type. A scalar `logic` or `bit` declaration cannot take an
  assignment pattern. An explicit one-bit vector can.
  Icarus Verilog 13.0 follows the declared left bound for a positional
  pattern on an ascending packed vector. Verilator 5.054 reverses the
  bit order for positional and keyed patterns on that range. Verilator
  5.054 reads unpacked array parameters and keyed and replicated patterns,
  which Icarus Verilog 13.0 rejects.
- **String parameters.** A parameter declared `string` keeps a string
  (IEEE 1800 §6.16) and takes an integer as its bytes, the zero bytes
  dropped wherever they stand, leading, embedded or trailing. A string
  literal given to an integer parameter is its bytes as an unsigned value
  (IEEE 1364-2005 §2.6.1), and to a real parameter that value as a real.
  Icarus Verilog 13.0 rejects an integer given to a `string` parameter;
  Verilator 5.054 takes its bytes, as elaboration does.
- **An integral value given to a real parameter.** A real parameter, an
  element of an array of reals and a cast to `real` read an integral value
  by its known bits, each `x` and each `z` bit 0 and the others kept with
  their sign, as a real operator reads it (IEEE 1364-2005 §4.8.2, §5.4.1;
  IEEE 1800 §6.24.1): `localparam real R = 8'hx1;` is 1.0. A string given
  to either is the unsigned constant it stands for (§2.6.1), so a cast of
  the string literal `"AB"` to `real` is 16706.0. Icarus Verilog 13.0 and
  Verilator 5.054 read an unsigned value the same way; of a signed value
  with an unknown bit they disagree, which
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records. A cast to `real` of a value that is no number is an error at
  the operand.
- **A real given to an integer parameter.** The real is rounded to the
  nearest integer, away from zero at a half, and written in two's
  complement in the parameter's width (IEEE 1364-2005 §4.8.2, §5.4.1): a
  negative value is extended with ones above bit 127 as below it, so
  `localparam signed [199:0] X = -2.5;` is −3, and a value beyond 128
  bits keeps every bit of the integer it rounds to, as `1e40` does in a
  parameter of 200 bits. A NaN or an infinity is unknown: `x` in a
  four-state parameter and `0` in a two-state one (IEEE 1800 §6.11.2).
  Icarus Verilog 13.0 and Verilator 5.054 give the same values, with the
  disagreements
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records.
- **Constant functions.** A function called in a constant expression runs
  on its arguments, read where the call is written, and the free names of
  its body are read where the function was declared, each in the instance
  at hand (IEEE 1364-2005 §10.3.5; IEEE 1800 §13.4): a parameter the body
  reads takes the value the instance gives it, and a cycle through the call
  is reported. A declaration's packed and unpacked bounds can call a
  constant function. The nearest declaration supplies the callee or
  argument name. A named generate or procedural block can hide a function
  in an enclosing scope. Time literals use the module's effective time scale.
  A call to a function declared in a generate block is an error
  (IEEE 1800 §13.4.3). A type query of one, `$bits(f())` in a range, is
  not: it calls nothing and reads the type the function returns (§20.6.2),
  wherever it stands in the expression, and the function is checked without
  being run. A function executed by a constant expression,
  including through a nested call, is read. When a `defparam` changes the
  hierarchy, function uses come from the final hierarchy and from resolving
  the targets and values of the applied overrides.
- **`defparam` dependencies.** The hierarchy is elaborated once with the
  defparams collected, and then again with their values applied; a value is
  read in the scope the defparam stands in, as a constant expression of the
  parameters there (IEEE 1364-2005 §12.2.1; IEEE 1800 §23.10.2). After each
  pass the defparams are resolved again in the hierarchy the pass left, and
  a value that changed is applied in another pass, until none changes: a
  defparam whose value reads a parameter another defparam sets takes the
  final value of that parameter, `defparam m.P = 7;` with `defparam u.W =
  P + 1;` in `m` giving `W = 8`, as both references read it. A defparam in
  a scope the defparams removed keeps the target and the value it had. A
  cycle of defparams, each reading a parameter another sets, directly or
  through a parameter, is an error with code `parameter` at each defparam
  of the cycle, `` `P` is defined in terms of itself: a recursive parameter
  reference `` (IEEE 1364-2005 §12.2.2); a defparam that only reads a
  parameter of the cycle reports nothing. The hierarchy is rebuilt on each
  applying pass, with a limit of one pass per defparam plus a final
  convergence check. A chain whose hierarchy grows with its length can
  therefore take quadratic work. An assignment still changing at the
  limit reports that its target or value did not settle.
- **Tasks and functions.** A task or a function declared in a module, or in
  a generate block, is a subroutine of each instance (IEEE 1364-2005
  clause 10; IEEE 1800 clause 13). Its name shares the namespace of the
  scope with every object, block label, instance and generate block of it,
  and is no value: read as one, it is an error at the name. The
  declaration is read whole before the processes are lowered: the
  arguments of an ANSI-style header, each with the direction it writes or
  that of the argument before it and `input` for the first, a bare name
  inheriting the whole declaration before it, or the direction
  declarations of the body, where `output [7:0] q; reg [7:0] q;` gives
  the argument the type of either; the variable a function returns its
  result through, of the type its header writes and a bit when it writes
  none, with the name of the function, in the scope of the subroutine, so
  inside the body the name is the variable and a call of it still names
  the function; a function declared `void` has none. The default value
  of an input argument (IEEE 1800 §13.5.3) is lowered once per
  declaration, in the scope of the subroutine and as the body is, so it
  names an argument, a variable of the body and the objects of the
  instance as a statement of the body does; `Argument::default` holds it.
  One rule decides a name in a default that an argument and the scope
  that declares the subroutine both know, as `P` in `localparam P = 6;`
  with `function automatic int f(input int P = 2, input int b = P)`: the
  name is the argument when the argument is declared before the default,
  and the name of the scope otherwise. A default is written in the
  subroutine, and of a name referenced there §23.9 says that "if it is
  declared locally, then the local item shall be used"; an argument
  declared after the default is not declared yet where the default
  stands (§6.5). §13.5.3 has the default "evaluated in the scope
  containing the subroutine declaration each time a call using the
  default is made", read here as placing the names the subroutine does
  not declare where it is declared and not where it is called, as the
  example of that clause shows. Lowering binds the default of `b` to
  `top.f.P`, so the run-time call `f(7)` passes 7 for `b`. An evaluated constant
  call reports a variable read at `P` in the default (§13.4.3, §11.2.1).
  A default of `$bits(P)` reads only the formal's type and gives 32.
  A call read only for its type, in a type query or an untaken arm, binds
  no values, so a dimension an argument selects there decides nothing. A
  call in a skipped operand, as in `0 && f(1)`, binds its arguments to
  find which statements and arms of its body it would reach. Its defaults
  are held to the rule of an evaluated call, one the call does not use
  included, so `0 && f(7)` reports the read of `P` too. A call a function
  body makes is checked as the same call written in the operand is. In a
  constant initializer, iapyx accepts `$bits(f(7))` and `1 ? 9 : f(7)`,
  which type the call alone. Both pinned references diagnose the variable
  read at `P` in all three.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records how the pinned references handle each call.
  A default on an `output`, an `inout` or a `ref` argument is read as the
  default of an input is (IEEE 1800 §13.5.3), and a call that leaves the
  argument out passes it as its actual; where a call passes it, the
  default is checked as an actual of its direction is (§13.5.1, §13.5.2),
  so a constant in place of an lvalue or of a variable is an error at the
  default, and a default no call passes is not read. A
  variable or an event the body declares is an object of the scope of the
  subroutine, `top.f.c` for a `c` declared in `f`. An initializer of a
  variable the body declares, `int c = 0`, is the blocking assignment the
  declaration stands for, lowered once per declaration in the scope of
  the subroutine and as the body is, so it names an argument, a variable
  of the body declared before it and the objects of the instance as a
  statement of the body does. Initializer expressions are lowered after
  all subroutine signatures in the scope are declared, so forward and
  recursive calls can bind, and where the subroutine stands among the
  items of the scope, so they name the implicit nets declared above it.
  `Subroutine::initializers` holds each with its variable, in the order
  of the declarations. An initializer on the one variable declaration of
  a function's return variable, or of an implicitly typed input, output or
  inout argument declared in the body, initializes that object. The separate
  variable declaration supplies the argument's type in declaration order,
  including bounds that name preceding local parameters, and also when it
  stands above the port and is read ahead of the body for the type of an
  argument; the port then gives the object its direction. Conflicting ranges
  and signing are errors, and an explicitly typed argument cannot be
  redeclared. An initializer on a `ref` argument is not supported, and a
  second variable declaration of a name is a duplicate. The initializer's
  expression must be assignment-compatible with the variable's type
  (IEEE 1800 §6.22, §7.6), and a type error inside it is reported. An
  unpacked array concatenation as the value (§10.10) is not elaborated
  yet.
  A `static` subroutine applies them once, before the processes start
  ([scheduling.md](specs/scheduling.md) §S4), and an `automatic` one at
  each call, which is the kernel's. Read as Verilog-2005, the `=` is a
  syntax error reported with the declaration, as Icarus Verilog refuses
  it where Verilator reads it, and none is held. Its block labels are
  names of that scope, so a `disable` in the body finds them. The lifetime
  written in the declaration is held, and the lifetime of an `automatic`
  module is inherited. The body is lowered once a call the design lowers reaches
  the subroutine, from a process, a static initializer, a reachable
  subroutine's body or automatic initializer, or a call through a
  hierarchy once every scope is lowered, as a process is
  lowered, in the scope of the subroutine: its statement, or a block
  without a name over its statements. A subroutine no call reaches keeps
  its body out of the design (`Subroutine::body` is `None`). Its static
  initializer diagnostics are reported even then, because the initializers
  run at startup, and so are those of the arguments, return variable,
  local variables and parameters of a `static` subroutine that has an
  initializer, and those of an initialized variable written `static`.
  The other declaration diagnostics wait until
  a call reaches the subroutine. A name the ports, the parameters or the
  variables of the subroutine declare twice is the program's error and not
  the call's: it is reported at once, at the later declaration with a note
  at the first, whether or not anything calls the subroutine. A function
  only a constant expression calls
  has its body read by the constant evaluator. The rules of a body that
  need neither a type nor a scope are decided once for the two readers, in
  `iapyx/src/body_rules.rs`, as `iapyx/src/connections.rs` decides the
  rules of a connection list for name resolution and for elaboration: a
  `break` and a `continue` outside a loop, a `return` the subroutine does
  not return, a timing control in a function and the loop variables of a
  `foreach`, each reported by the reader that meets the body, where the
  statement stands and in the words of that reader. Where both readers
  meet a body, the lowering's word on a name declared twice stands and the
  evaluator's is not added; a name two statements of the body declare
  twice is the evaluator's report alone where only a constant expression
  calls the function. A call in an expression
  or as a statement names the subroutine it declares, and the nearest
  declaration supplies it; a task called without parentheses, `nop;`, is
  a call with no arguments. A named argument binds to the argument of its
  name, and the call holds its actuals in the order the declaration lists
  its arguments. An argument a call leaves out takes the default of its
  declaration (IEEE 1800 §13.5.3), for an `output`, an `inout` or a `ref`
  argument as for an `input`: by position, `f(5)`, by name,
  `f(.c(7))`, with an empty argument, `f(, 6)`, an empty named argument,
  `f(1, .b())`, or a comma that ends the list, `f(5, 6,)`, which both
  references read as an argument left out; the call holds the default as
  the actual of the argument. A call gives each argument once and in no
  other number: an argument it does not have, one given twice or left out
  with no default, a name after a named argument and a count the
  declaration does not take, which a comma after a full list gives, are
  errors at the call. Read as Verilog-2005, a default value is a syntax
  error at the default, reported with the declaration whether or not a
  call reaches the subroutine, as Icarus Verilog refuses it where Verilator
  reads it. A default value written after a port the body of a task or a
  function declares, `task t; input a = 1;` and `output q = a;` alike, is
  a syntax error at the default in either language, reported with the
  declaration in the same places: only a declaration of the ANSI style
  takes a default (IEEE 1800-2017 §13.5.3), and the argument has no
  default, as Icarus Verilog 13.0 refuses it where Verilator reads the
  declaration and takes no default from it. An actual of an output or an
  inout argument shall
  be an lvalue, of a `ref` argument a variable, or an element of an
  unpacked array one of a type equivalent to the argument's (IEEE 1800
  §13.5.2), for a task and for a
  function alike, where Icarus Verilog 13.0 refuses an output, an inout
  or a `ref` argument of a function and Verilator 5.054 reads it. The
  call writes the actual of an output or an inout, so a parameter, a
  localparam, a specparam, a genvar in its generate loop and the loop
  variable of a `foreach` are refused there with the one error an
  assignment to them gives, by themselves, in a select and in a
  concatenation (IEEE 1364-2005 §10.2.2; IEEE 1800 §13.5). A name that an
  index of the actual reads is not written. The regressions are
  `tests/elaboration.rs::an_actual_that_cannot_be_written_is_refused_as_an_assignment_to_it_is`
  and
  `tests/elaboration_differential.rs::an_actual_that_cannot_be_written_is_refused_as_the_references_refuse_it`.
  A task
  and a function declared `void` cannot be called in an expression, and
  neither can a system task (IEEE 1364-2005 clause 17; IEEE 1800 clauses
  20 and 21) nor a system timing check (clause 31): each is reported once
  at the call, wherever an expression is read, in Verilog-2005 and in
  SystemVerilog. Called as a statement, with or without its parentheses, a
  task of the design, a function declared `void` and a system task are
  read, and so are they in the step of a `for` header, alone or in a list,
  in SystemVerilog (IEEE 1800 §12.7.1 and A.6.8), which Verilator 5.054
  runs and Icarus Verilog 13.0 refuses with a syntax error. A system
  timing check called as a statement, `initial $setup(a, b, 1);` or
  `$setup;`, is an error at its name with the code `timing_check`, in each
  of those places: a specify block alone holds it (IEEE 1364-2005
  clause 15; IEEE 1800 §31.2, A.7.5.1), and both references refuse it
  with a syntax error. A function
  calls no task (§13.4), so in the body of a function a task of the design,
  called as a statement or in that step, is one error at the call, in
  Verilog-2005 and in SystemVerilog, but for a call in a
  `fork ... join_none` block (§13.4.4); Verilator 5.054 refuses the one and
  reads the other. A system function in an expression is read; a system
  name the standard does not have may be a function of the user's and is
  held. A system name in a port connection is a call and declares no
  implicit net. Where a constant expression reads the call, the constant
  evaluator reports it, and the call stays one error when a process reads
  it too, as in the body of a function both call. Nor is an actual that
  holds the call reported as a whole, for its share of an instance array,
  for the index of a select or as what an output cannot write. The
  regressions are
  `tests/elaboration.rs::a_system_task_called_in_an_expression_is_reported_at_the_call`,
  `tests/elaboration.rs::a_call_of_a_system_task_is_one_error_whoever_reads_it`,
  `tests/elaboration.rs::a_task_in_the_step_of_a_for_header_is_refused_in_a_function`
  and
  `tests/elaboration.rs::a_task_called_as_a_statement_is_refused_in_a_function`.
  Icarus Verilog 13.0 refuses the call in a continuous assignment and
  reads it in a procedural statement without a diagnostic, and Verilator
  5.054 refuses it with a syntax error, as
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records. A `return` is held in the body it stands in, a function
  returning the value written and a task and a `void` function none;
  outside a body, in a fork-join block of one, or with a value the
  subroutine does not return, it is an error at the keyword. Read as
  Verilog-2005, a function cannot be called as a statement (A.6.3), as
  Icarus Verilog refuses it where Verilator reads it, and `return` names a
  task nothing declares.
  Whether a call copies its actuals back and what a `static` subroutine
  keeps between calls is the kernel's. The regressions are
  `tests/elaboration.rs::a_task_and_a_function_are_held_in_the_design_and_their_calls_name_them`
  and
  `tests/elaboration_differential.rs::tasks_and_functions_run_as_the_references_run_them`;
  a default value of an argument is checked by
  `tests/elaboration.rs::a_default_value_of_an_argument_is_read_in_the_scope_of_the_subroutine_and_used_by_a_call_that_omits_it`
  and
  `tests/elaboration_differential.rs::default_argument_values_run_as_the_references_run_them`;
  an initializer of a variable a subroutine declares is checked by
  `tests/elaboration.rs::an_initializer_of_a_variable_a_subroutine_declares_is_lowered_in_its_scope_and_held_with_it`
  and
  `tests/elaboration_differential.rs::subroutine_variable_initializers_run_as_the_references_run_them`.
  Constant calls require input ports. In `input integer a, b`, both
  formals are integers. In `input integer a, input b`, `b` is one bit.
  A timing control, parallel block, nonblocking assignment, hierarchical
  value reference, or read of a module variable is diagnosed at its source
  even in an untaken branch. A type query such as `$bits(v)` can use a
  module variable's declared width. In a statement the call does not run,
  an index of a path is checked for the names in it alone, and needs a
  constant value where the statement runs. An untaken branch still has to
  resolve names and match user-function arguments to their ports. It does
  not evaluate the arguments or their defaults. A `disable` can exit an
  enclosing named block. Disabling the function itself is an error.
  Icarus Verilog 13.0 also rejects a constant function that reads a parameter declared after
  the function; Verilator 5.054 and iapyx read it, as they read a
  parameter declared after the expression that uses it.
- **Hierarchical names in constant expressions.** No constant expression
  reads a hierarchical name: a value parameter takes none, in its
  declaration, in an instance override and in a defparam value (IEEE
  1800-2017 §6.20.2); the operands of a constant expression are the ones
  §11.2.1 lists, and none of them is a hierarchical reference, so a range
  bound, a generate condition, a case item and a loop limit refuse one as
  well; and a constant function contains none (§13.4.3). Elaboration
  computes parameter values before it resolves hierarchical names
  (§23.10.4). The name is an error of the design where it stands, read
  downward `u.W`, upward `top.P0` or into a generate block `g.G`, and so is
  a call of a function through one, `u.f(1)`; until 2026-12-19 each was
  reported as not elaborated yet. A parameter read by its simple name from
  an enclosing scope is no hierarchical name, and a defparam names its
  target through the hierarchy (§23.10.1). The first name of the path tells
  a hierarchical name from a member select (§23.7): where it is a constant
  of the scope, the path selects a member of it or calls a method on it,
  which is reported as not elaborated yet, as a name that `::` qualifies
  with a package or a class scope is. Within a concatenation, a
  replication or the select after them, which the typing layer reads for
  elaboration (#519), the name is refused in that layer's words: `u.W` and
  `g.G` as a variable a constant expression may not read, `top.P0` as a
  name in another scope that is not elaborated yet. With the pinned
  references, both
  refuse a parameter value that reads a hierarchical name; Icarus Verilog
  13.0 refuses it in a range bound and a generate condition too, where
  Verilator 5.054 reads an upward one, and reads a call through a
  hierarchy, where Verilator 5.054 refuses it
  ([where the references disagree](elaboration-coverage.md#where-the-references-disagree)).
- **Hierarchical names.** A hierarchical name in an expression, `u.x`,
  `g[1].q`, `b.v`, refers to the object its path leads to (IEEE 1364-2005
  §12.5 to §12.7; IEEE 1800 §23.6 to §23.9), which another instance can
  declare. The path can name what is lowered after it, a later instance or
  an implicit net of one, so lowering holds each name, and resolves them
  all when every scope has declared what it holds. The first name decides
  what the name is (§23.7): an object of the scopes around it makes the
  rest a member of the object, which is an error on a vector and is not
  read on a structure; any other name starts a path. The first name is
  searched in the scopes around it up to its module, where the nearest
  scope of the name is the one the path goes through; then as the name of
  that module; then in the scopes around each enclosing instance and as
  the name of its module, outward, where a scope that does not hold the
  rest of the path does not end the search (§23.8); and last among the
  top-level modules, where `$root` starts. The index of an instance array
  or of a loop generate construct is one constant expression of the scope
  the name is written in. A generate block written without a name, and an
  object of an automatic task or function, have no hierarchical name
  (§23.6, §27.6, §6.21). A path that leads to an instance, a block or a
  task is no value. A bound of a part-select, the width of an indexed one
  and a replication count are constant expressions and take no hierarchical
  name, but for the operand of a type query, `$bits(u.x)`. The checks that
  need the object are made when it is known: whether it can be written,
  whether its type takes the value and gives one an edge can be detected
  on. A name that is not found is an error once for the module it is
  missing from, whatever the instances. `Design::expr_text` writes the
  path as it was written, with each index by its value. A scope is no
  value, by a path or by the bare name of a module: `` `top` names an
  instance and cannot be used as a value ``.
- **Arguments left out.** A system task called as a statement can leave an
  argument out, between two commas or after the comma that ends the list,
  and the call holds `ExprKind::Omitted` in its place: `$display(a,,b)` has
  three arguments, `$display(a,)` and `$display(,)` two, and `$display()`
  none (IEEE 1364-2005 §17.1.1; IEEE 1800 §21.2.1, A.8.2). An operand the
  callee requires, such as the descriptor of `$fdisplay` or the operand of
  `$clog2`, cannot be left out; an optional one, such as the `start` of
  `$fread`, can, whether or not the value of the call is read.
- **Scopes as arguments of system tasks.** Where the syntax of a system
  task gives it a module, its argument names a scope of the design and the
  design holds it, `ExprKind::Scope`: `$printtimescale(u)`, the arguments
  of `$dumpvars` after its levels, `$dumpvars(0, top.u)`, the scope list of
  `$dumpports` before its file, `$dumpports(u, top.v, "p.dump")`, and the
  module instance of `$sdf_annotate("a.sdf", u)` (IEEE 1364-2005
  §17.1.1.2, §17.3.1; IEEE 1800 §20.4.1, §21.7.1.2, §21.7.3.1, §32.9).
  The name is searched for, and its index read, as a hierarchical name's
  are (§23.6, §23.8): it names an instance, an element of an instance
  array, a generate block, a named block or a task, and an object where
  the last name is one; a name nothing answers to, an array without its
  index and an index that is no constant are errors where a hierarchical
  name makes them. The arguments of every other system task are
  expressions (A.2.2.2), and a scope there is an error at the name,
  `` `u` names an instance and cannot be used as a value ``. Which
  variables a dump writes for a scope and its levels is the kernel's.
  Icarus Verilog 13.0 names the scope `$printtimescale` is given, and
  elaboration holds the scope of the same path; it compiles `$display(u)`
  and refuses it at run time, where Verilator 5.054 refuses it at
  elaboration, and elaboration follows the standard and Verilator 5.054.
  Verilator 5.054 reads no argument of `$dumpvars`, and Icarus Verilog
  13.0 stops on an assertion of its own where the last name of the
  argument is an element of an instance array
  ([where the references disagree](elaboration-coverage.md#where-the-references-disagree)).
  The regressions are
  `tests/elaboration.rs::a_scope_an_argument_of_a_system_task_names_is_held_in_the_design`,
  `tests/elaboration_differential.rs::scopes_as_arguments_of_system_tasks_name_what_icarus_verilog_names`
  and
  `tests/elaboration_differential.rs::a_scope_is_read_where_a_system_task_takes_one_and_refused_where_one_reads_an_expression`.
- **A call and a `disable` through a hierarchy.** A call whose callee is a
  hierarchical name, `u.f(1)`, `a[1].t(2, r);`, `g.t;` or
  `$root.top.u.t(3, r);`, names the task or the function of the instance,
  the element of an instance array or the generate block its path leads
  to (IEEE 1364-2005 §10.2.2, §12.5; IEEE 1800-2017 §13.5, §23.6; A.9.3
  `hierarchical_tf_identifier`), by the search under **Hierarchical
  names** below. Lowering holds the call with its actuals, which are read
  where the call stands; when every scope is lowered the call is bound as a
  call by name is, its checks made at the call, and the body of the callee
  is lowered after, in the scope the callee is declared in, so it runs in
  the instance the path leads to. A subroutine only a call through a
  hierarchy reaches is in the design with its body; one in an instance no
  call reaches keeps its body out of the design. An automatic task or
  function is called so, though no hierarchical name reaches what it
  declares (§13.3.1, §13.4.2). A task called as a statement without its
  parentheses, `u.t;`, is the call of the task as `t;` is. What else a
  path leads to cannot be called, an instance, a variable or a block,
  which is an error at the path; a call through `$unit` or a `::` scope
  and a method called on an object are not read; a call through a
  hierarchy in a constant expression is an error at the name, as any
  hierarchical name there is. `disable u.b;`, `disable u.tk;` and
  `disable top.own;` end the named block or the task of the instance the
  path leads to (IEEE 1800-2017 §9.6.2, §23.6; A.6.5
  `hierarchical_block_identifier` and `hierarchical_task_identifier`): the
  statement holds that block, or the body of that task, as its target,
  in that instance alone, and every activation of it. The target is known
  when every body is lowered, since a block of a task is lowered with the
  body. A function cannot be disabled, and what else a path leads to
  cannot; a task no call reaches has no body in the design and no
  activation to end, so the statement is held with its name and no target,
  and ends nothing, as both references read it, and a block of a task no
  call reaches is not in the design. A `disable` of a task by its name,
  `disable tk;`, is held and bound the same way, in the instance the
  statement is written in (IEEE 1364-2005 clause 11; IEEE 1800-2017
  §9.6.2): its target is the body of the task, from another process, from
  inside the task, where it returns from it, from another task and from a
  generate block that declares the task, and a function is an error at the
  statement. A `disable` by the name of a named block that does not
  enclose the statement, `disable b;`, is held and bound the same way
  (IEEE 1800-2017 §9.6, §9.6.2, §23.6, §23.7.1): a `disable` stops a
  named block with no regard to parent-child relationship, and a simple
  name is a `hierarchical_identifier` (A.9.3), so the search under
  **Hierarchical names** below finds the block, in a process lowered
  later, in the body of a task, in the iteration of a generate loop the
  statement is in or in an instance around, and the statement holds it as
  its target, in that instance alone. A name nothing declares is an error
  at the name, and a name that leads to an instance, to a generate block
  or to a genvar cannot be disabled. An index of an instance array in the path selects the element,
  so `disable u[1].b;` ends the block of that element alone. With the pinned references, both
  read the calls and the `disable` statements, run them alike in
  Verilog-2005 and in SystemVerilog, and refuse a call of what is no task
  or function and a `disable` of what is no block or task, as elaboration
  does; Verilator 5.054 refuses a `disable` of a block inside a task and
  of a block of an element of an instance array
  ([where the references disagree](elaboration-coverage.md#where-the-references-disagree)).
  The regressions are
  `tests/elaboration.rs::a_call_through_a_hierarchy_names_the_task_or_the_function_its_path_leads_to`,
  `tests/elaboration.rs::a_call_statement_through_a_hierarchy_names_its_task`,
  `tests/elaboration.rs::a_call_through_a_hierarchy_is_checked_as_a_call_by_name_is`,
  `tests/elaboration.rs::a_disable_through_a_hierarchy_ends_the_block_or_the_task_its_path_leads_to`,
  `tests/elaboration.rs::a_disable_through_a_hierarchy_names_a_block_or_a_task`,
  `tests/elaboration.rs::a_disable_of_a_task_by_name_takes_its_body_as_its_target`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::calls_and_disables_through_a_hierarchy_run_as_the_references_run_them`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::calls_and_disables_through_a_hierarchy_are_refused_as_the_references_refuse_them`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::disables_through_a_hierarchy_the_references_read_apart_are_recorded`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::disables_of_a_task_by_name_run_as_the_references_run_them`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::a_disable_of_a_task_in_a_function_is_read_by_icarus_and_refused_by_verilator`,
  `tests/elaboration.rs::a_disable_by_name_ends_a_named_block_that_does_not_enclose_it`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::disables_of_a_block_by_name_run_as_the_references_run_them`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::a_disable_by_name_of_what_is_no_block_or_task_is_refused_as_the_references_refuse_it`,
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::a_disable_by_name_of_an_instance_or_a_generate_block_is_read_apart_by_the_references`
  and
  `tests/elaboration_differential/hierarchical_calls_and_disables.rs::a_disable_of_a_block_in_a_function_is_read_by_icarus_and_refused_by_verilator`.
- **Specparams.** A module-body specparam is declared in each instance and
  evaluated in the instance's scope. It takes its declared range or the
  type of its initializer. A module-body specparam must precede every
  reference to it, including a type query. Its initializer can read parameters
  and earlier specparams, including earlier assignments in the same declaration
  (IEEE 1364-2005 §3.12 and IEEE 1800 §6.20.5). The names share
  the module namespace and are reserved when implicit generate blocks
  receive their names (§27.6).
  Delays, input terminals and process expressions can read specparams.
  In processes they can supply bit indices, indexed-select bases, constant
  part-select bounds and widths, and replication counts (§11.5.1,
  §11.4.12.1 and A.8.4).
  A fixed-size `$bits` query reads the type at elaboration time
  (§11.2.1 and §20.6.2), including in a parameter initializer, a
  declaration range or a constant function. A replication count or select width
  inside the query still needs a value, which a subsequent specparam initializer
  can read. Parameter initializers,
  overrides, declaration ranges and constant functions reject direct
  reads of the specparam value. The hierarchy evaluator also rejects
  direct reads in generate conditions. Assignments, driven connections
  and parameter overrides cannot change a specparam.
  A specparam in a generate region belongs to the enclosing module, as a
  parameter of one does. A specparam inside a generate block is an error at
  its declaration, reported once with its definition wherever the block is
  written, in a branch no instance takes too: a specparam is declared in
  the body of a module or in a specify block, and both references refuse
  it there.
  A specparam in an interface or in a program is an error of the design
  for the same reason (IEEE 1800 §6.20.5, A.1.6 and A.1.7): it is
  reported at each assignment in the written body, even when no instance
  reaches it, a program follows its extern declaration, or the program
  is nested inside a module or interface.
  A specparam a specify block declares is one of the instance too, with
  those of the body, and a specify block that declares nothing else is read
  whole (IEEE 1364-2005 §3.12; IEEE 1800 §6.20.5). A `PATHPULSE$`
  specparam is no constant of the module and declares no name in its scope:
  its limits belong to the module paths, as *Pulse control* below gives. A
  specify block inside a generate block, in an interface and in a
  program is an error of the design at its keyword, reported once with
  its definition, as a specparam is in each (IEEE 1364-2005 A.1.4; IEEE
  1800 A.1.4, A.1.6 and A.1.7); one written directly in a generate
  region belongs to the module, as a specparam of one does.
- **Module paths.** A path declaration of a specify block is a module
  path of each instance of its module (IEEE 1364-2005 clause 14; IEEE 1800
  §30.4, §30.5), which `Design::paths_of` lists in the order they are
  written and `Design::path_text` writes back. The design holds what the
  declaration says and runs nothing: which delay a transition takes, the
  delays to and from `x`, a negative delay read as zero and the pulses a
  path filters are the kernel's. The source of a path is a net of an input
  or an inout port and its destination a net or a variable of an output or
  an inout port (§30.4.1), each a scalar or a vector (§30.4); anything
  else is an error at the name. A terminal may select a bit or a part of
  its port (A.7.3): the index and the bounds are constant expressions the
  instance reads, with its parameters and its specparams, so two instances
  of one module can hold different selects, and the design holds the
  values. A part select runs as the range of the declaration does, an
  indexed one has a positive width and a scalar takes no select (§11.5.1).
  A select outside the range of the port is an error too: it names no net
  connected to a port, where the same select in an expression reads `x`.
  When a header [lists only part of a vector](elaboration-coverage/disagreements/178-partly-listed-path-terminal.md),
  every bit the path uses must have a port of the required direction.
  If a failed header binding leaves coverage uncertain, elaboration skips
  the path without reporting a missing port. Other valid bindings still
  establish the directions of the bits they cover.
  A parallel connection `=>` joins one source and one destination of the
  same number of bits, and a full connection `*>` joins lists of any
  (§30.4.5, §30.4.6). An edge-sensitive path gives its destination a data
  source in parentheses, `(posedge clk => (q +: d))`, with or without the
  edge, which is `posedge`, `negedge` or, read as IEEE 1800, `edge`
  (§30.4.3, A.7.4); the data source and the condition of a
  state-dependent path are expressions of the instance, lowered as any
  other, and the operators Table 30-1 lists for a condition are not
  checked. `ifnone` stands before a simple path, and an `ifnone` path and
  an unconditional simple path that connect the same bit of a source to
  the same bit of a destination are an error at the later of the two
  (§30.4.4.4). The delays are one, two, three, six or twelve constant
  expressions (§30.5.1), each possibly a `min:typ:max`, in parentheses or
  not (A.7.4 `path_delay_value`); the typing layer's evaluator checks the
  complete delay at each corner. A delay that reads a net, a variable or a
  nonconstant system function is an error. The design keeps each valid
  expression as it is written. A declaration that is reported gives no
  instance a path. Icarus Verilog 13.0 elaborates paths under
  `-gspecify` and Verilator 5.054 ignores a specify block, and
  [where the references disagree](elaboration-coverage.md#where-the-references-disagree)
  records what Icarus Verilog reads otherwise.
- **Pulse control.** A `PATHPULSE$` specparam gives the reject and the
  error limit of the module paths of its module, and a pulse style or a
  showcancelled declaration says how the outputs it names show a pulse (IEEE
  1364-2005 §14.6; IEEE 1800 §30.7). `ModulePath::pulse_limits` holds the
  limits a path takes, `None` when no specparam gives it any and each is the
  delay, and `Design::pulse_styles_of` lists the declarations of an instance
  in the order they are written; `Design::pulse_limits_text` and
  `Design::pulse_style_text` write them back. The design holds what they say
  and filters nothing: which pulse is rejected, which is an `x` and from
  when is the kernel's.
  `PATHPULSE$a$y` names the path declarations whose first input terminal is
  `a` and whose first output terminal is `y`, and gives its limits to all
  their paths; `PATHPULSE$` alone gives its limits to every path no other
  specparam names (§30.7.1). Both may stand in the body of the module or in a
  specify block, before the paths or after them, so the limits are given
  once the items of the module are read. The limits are written `(2, 9)`,
  or as one value, `(3)` or `3`, which is both. A specparam that names other
  terminals than the first of a declaration is ignored, as the standard has
  it, and elaboration warns of it; a terminal of a path with a select is none
  a specparam can name. The two names are an input and an output end of a
  path by the rules above, whether or not a path connects them. As the name
  of a port may hold a `$`, `PATHPULSE$a$b$c` is read at each `$` that leaves
  such an end on both sides, and is an error when two of the readings name
  paths. A `PATHPULSE$` name is declared once in its module, among the
  objects, instances, blocks, tasks, functions and genvars whose namespace it
  shares (§3.13): the later of two declarations is the error, and a limit
  declared first keeps its paths. A limit is a constant expression, possibly a
  `min:typ:max` (A.2.4), and the error limit is at least as large as the
  reject limit at each corner (§30.7). A parameter, a localparam or a
  specparam a limit names is read at the corner too, from its default or from
  the override that gives it its value. The standard has
  no rule for a negative limit, which is held as it is written, as is one
  with an `x` or a `z`.
  The outputs of a pulse style or a showcancelled declaration are those a
  path can have, with their selects, and the declaration comes before every
  path declaration that names one of their bits as an output (§30.7.4.1,
  §30.7.4.2). The standard does not say what two declarations that
  contradict each other for one output mean, and the instance holds both.
  Anything else is an error, and a declaration that is reported gives nothing
  to an instance: a name declared twice under the code `duplicate`, a terminal
  or an output nothing declares under `undeclared`, and what breaks a rule
  of clause 30 under `path`. A range written before the names of a specparam
  declaration that gives pulse limits, `specparam [3:0] PATHPULSE$a$y = (2, 9)`,
  is read as the range of any specparam is, once per instance, and no limit
  takes its width: the limits are the constant expressions written (IEEE
  1364-2005 §3.12; IEEE 1800 §6.20.5). Neither
  reference applies a limit or a style, so
  [the standard decides](elaboration-coverage.md#where-the-references-disagree)
  what is an error.
- **Timing checks.** A system timing check of a specify block is one of
  each instance of its module (IEEE 1364-2005 clause 15; IEEE 1800
  clause 31), which `Design::timing_checks_of` lists in the order they are
  written and `Design::timing_check_text` writes back. The design holds
  what the check says and runs nothing: when it is violated, how its
  notifier toggles, the data event `$period` and `$width` derive and what a
  negative limit delays are the kernel's. A check takes the arguments
  A.7.5.1 gives it: one it needs is neither missing nor null, none comes
  after its last, and `$width` takes a notifier only after a threshold
  (§31.4.4). An event is a transition of an input, an output or an inout
  port of the module, or of a constant select of one, a scalar or a vector
  (A.7.5.3, A.7.3, §31.8), and its condition is an expression of the
  instance, lowered as any other. That condition and those `$setuphold` and
  `$recrem` take are tested, so none calls a system task, which returns no
  value and is reported where it is called, as anywhere an expression is
  read, or computes with a named event, which has none. SystemVerilog
  compares two events and tests one for true or false (IEEE 1800-2017
  §15.5.5.3), so `a == b` and `a` are conditions there and `$clog2(a)` is
  not. The reference event of `$width` and of
  `$period` names an edge (§31.4.4, §31.4.5), and that of `$nochange` is a
  `posedge` or a `negedge` (§31.4.6). A limit, an offset, a threshold and a
  flag are constant expressions that may read specparams (§31.2), each
  possibly a `min:typ:max`, checked at each corner as a path delay is and
  kept as it is written; a limit and a threshold are not negative, but for
  the limits of `$setuphold` and `$recrem` (§31.9), and one with an `x` or a
  `z` is not taken for a negative number. The notifier is a
  variable, named alone (§31.6), and a delayed signal a net or a variable
  or one bit of it (A.7.5.2). The select of an event or of a delayed signal
  is read at the typical corner alone and held as the constant it gives:
  `v[(0:1:2)]` is held as `v[1]`, and the design keeps no other corner of
  it, where a limit keeps its three. Anything else is an error at the argument,
  under the code `timing_check`, and a check that is reported is held by no
  instance, one the parser reports among them. A timing check is written in
  a specify block alone: called as a statement elsewhere, `initial
  $setup(a, b, 1);`, it is an error at its name under the same code, as the
  rule for calls gives it.
- **Time scale.** A module's delays are read in the scale of the
  `` `timescale `` in force where it starts, of the compilation unit's
  `timeunit`, with the module's own `timeunit` and `timeprecision` over
  them (IEEE 1364-2005 clause 19; IEEE 1800 §3.14.2). One rule reads a
  declaration for elaboration and for the typing layer's flat scope: each
  keyword changes its own part, whichever order the two stand in. A module
  with no scale takes its `timeunit` for a precision it does not declare.
  One that declares a precision alone is in units of `1ns`, the default,
  or of the precision where that is longer. The number is 1, 10 or 100,
  and may carry a fraction of zeros, `1.0ns`. `timeunit 1ns / 10ns` is an
  error. A precision left longer than the unit otherwise, by two
  declarations or by a directive under a `timeunit`, reads as the unit.
- **Operator assignments and increments.** An operator assignment `a op= b`
  lowers to the blocking assignment it stands for, `a = a op b`, and `++a`,
  `a++`, `--a` and `a--` as statements to `a = a + 1` and `a = a - 1` (IEEE
  1800 §11.4.1): the left-hand side is read again as the operand, the
  operation stands where the operator was written, and the same forms in
  the header of a `for` lower the same way. Neither is of Verilog-2005:
  read as Verilog-2005, the operator is an error, `` `+=` requires
  SystemVerilog ``. An increment or a decrement inside an expression,
  `y = x++`, is not read. Verilator 5.054 prints the same for the two
  writings; Icarus Verilog 13.0 reads `/=`, `%=` and the shift assignments
  otherwise than the assignments written out when the right-hand side is
  wider, or signed and narrower, reads an operator assignment under
  `-g2005`, and refuses `{a, b}++`, which
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records.
- **Static casts.** A cast in a process or a continuous assignment,
  `type'(x)`, is `ExprKind::Cast` of the operand and of the target the cast
  writes (IEEE 1800 §6.24.1): a written type, a size, read with the
  parameters of the instance, a signing or `const`. A size takes the
  signedness of the operand and a signing its width, which the node does
  not restate. The operand is converted as an assignment to a value of the
  resulting type converts it, so it is evaluated at least as wide as that
  type: `16'(a + b)` of two bytes keeps the carry. A size must be a
  positive constant integer. A cast to a type the design cannot hold is
  reported as not elaborated yet. For an operand named through a hierarchy,
  elaboration checks its stored type once the name resolves. A signing
  requires an integral operand, a size cast rejects a string, and a cast
  to `string` takes a string or an integral value. A cast to a real type
  rejects an unpacked aggregate. A cast is no lvalue.
- **The `do` loop.** `do statement while (condition);` is held as it is
  written, `StmtKind::DoWhile` with its statement and its condition: the
  statement runs once, and again while the condition holds (IEEE 1800
  §12.7.5). The statement is lowered once, as it stands, and the condition
  after it, outside the scope a block of the statement opens, so a name the
  statement declares is no name in the condition. A label before `do` names
  an enclosing block, as a label before any statement does. The loop is of
  IEEE 1800 alone: read as Verilog-2005, `do` is an identifier and the
  statement is a syntax error. For the examples in the differential test,
  Icarus Verilog 13.0 and Verilator 5.054 print the same trace for each
  loop and its hand-written `while` comparison. Every pass through a
  native loop shares any static local declared in its body. Copying that
  declaration into a first-pass block and a `while` body would give each
  its own variable.
- **The `unique`, `unique0` and `priority` qualifiers.** A `unique`,
  `unique0` or `priority` written before an `if` or a `case` is held on
  the statement as its qualifier (IEEE 1800 §12.4.2, §12.5.3), and the
  statement is lowered as it is without one: its condition, its branches,
  its selector and its arms are the same, and its position is the
  keyword's. Only the first `if` in an `if`–`else if` chain may carry a
  qualifier. The parser reports a misplaced qualifier at its keyword.
  An `if` nested inside an `else begin … end` block, or one with a label
  (`else sub: priority if …`, whose implicit block starts a chain of its
  own, §9.3.5), may carry its own qualifier. Its position stays at the
  keyword when a label or attributes come first; the labeled block keeps
  the position of its label. The qualifier makes a claim of the run: with
  `unique` or `priority`, a condition or an item shall match unless the statement has
  an `else` or a `default`, and with `unique` and `unique0`, no two shall;
  a broken claim is reported in the Observed region of the time step, by
  the kernel, which does not run yet. Read as Verilog-2005, `unique` and
  `priority` are identifiers and the statement is a syntax error, as both
  references refuse it read as 1364-2005. With the pinned references,
  Verilator 5.054 prints for a qualified statement what it prints for the
  statement without its qualifier, and Icarus Verilog 13.0 does the same
  for a qualified `case` and refuses a qualified `if` with a syntax
  error. What each does with a claim that does not hold is in
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree).
- **Event controls: `edge` and `iff`.** An item of an event control carries
  the edge written before it and the condition written after it with `iff`
  (IEEE 1800 §9.4.2, §9.4.2.3). `edge` is a third edge, `Edge::Both`,
  detected whenever a posedge or a negedge is, on the least significant bit
  of the expression. All three edge keywords require an integral result.
  A change of a real variable can trigger `@(r)`, and a comparison such as
  `@(edge (r > 0.0))` supplies a single bit. `@(edge r)` reports an error
  at `r` (IEEE 1800 §6.12.1, §9.4.2).
  `Sensitivity::cond` is the condition, an expression of
  the statement: the item triggers only while it is true, the condition is
  evaluated when the expression it qualifies changes and is not waited on
  itself, and `iff` has precedence over `or`, so it qualifies the item it
  follows: `@(a or b iff c)` waits for a change of `a`, or of `b` while
  `c` is true. The text of the control prints the keyword and the
  condition as they are written. Whether an edge is detected and a
  condition holds is for the kernel to check as the design runs, which it
  does not yet. Both are of IEEE 1800: read as Verilog-2005, `edge` is a
  keyword that opens no event and `iff` an identifier, and the control is
  a syntax error. An `iff` belongs to the form in parentheses, an
  unparenthesized `@` takes none, and the `edge [01]` of a timing check
  (A.7.5.3) is no form of an event control (A.6.5): each is a syntax
  error of the parser, which read the last one before. A list of events,
  `@a or b` or `@a, b`, takes parentheses too (A.6.5), and is a syntax
  error without them. With the pinned
  references, both read `edge` as IEEE 1800 alike; Verilator 5.054 reads
  `iff` and Icarus Verilog 13.0 refuses every `iff` with a syntax error,
  and read as 1364-2005 Icarus Verilog 13.0 refuses `edge` where Verilator
  5.054 reads it.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records both.
- **`->>`, `disable fork` and `wait fork`.** A nonblocking event trigger
  `->>` is held on the trigger with the event it names and the delay or
  event control written before it, `->> #2 ready;` and `->> @(posedge clk)
  ready;`, lowered as the control of an assignment is (IEEE 1800 §15.5.1):
  `StmtKind::Trigger` carries `nonblocking` and `control`, a `->` holds its
  event alone, and the expressions of the control are expressions of the
  statement. The event a `->` or a `->>` names is a named event (IEEE
  1364-2005 §9.7.2; IEEE 1800 §15.5.1): the type of the operand decides and
  not the kind of its declaration, so a formal argument of a task declared
  `event` is read, and a net, a variable and a constant are errors at the
  operand, through a hierarchy as in the scope of the trigger, where the
  name is resolved once the design is lowered; a whole array of events is
  not one event, and an operand elaboration cannot read keeps its own
  diagnostic alone. Icarus Verilog 13.0 refuses a net, a variable and a
  constant with `is not a named event`, and Verilator 5.054 reads them,
  warns `REALCVT` on a real and refuses a parameter; elaboration follows
  the standard and Icarus Verilog 13.0. The event is made in the
  nonblocking assign region of the time
  step, and the process goes on without waiting for the processes waiting
  on the event; whether the kernel resumes them so, and reads the control
  as the standard does, is for the kernel to decide as the design runs,
  which it does not yet. `disable fork` ends every descendant process of
  the process that runs it and no other process, and `wait fork` blocks the
  process until every descendant process of it has ended (IEEE 1800
  clause 9); each is a statement alone, `StmtKind::DisableFork` and
  `StmtKind::WaitFork`, and a `wait` whose statement is a `fork` block is a
  `wait` on its condition still. All three are of IEEE 1800: read as
  Verilog-2005, each is a syntax error, as Icarus Verilog 13.0 refuses
  `disable fork` and `wait fork` and Verilator 5.054 reads them, and
  Verilator 5.054 refuses `->>` where Icarus Verilog 13.0 stops with a
  fault of the tool. With the pinned references, both run `disable fork`
  and `wait fork` alike, Verilator 5.054 reads `->>` and its process goes on
  at once, Icarus Verilog 13.0 refuses every `->>`, and neither reads the
  `repeat` control of one.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records it.
- **`break` and `continue`.** `break;` jumps out of the enclosing loop,
  and `continue;` jumps to the end of the statement of the enclosing loop
  and runs the control of the loop, the step of a `for`, when it has one
  (IEEE 1800 §12.8). Each is held on the statement as it is written,
  `StmtKind::Break` and `StmtKind::Continue`, with nothing else on it,
  wherever it stands in the loop that encloses it: in a branch of an `if`,
  in a block of the body, in a named block, as an item of a `case`, in a
  `for`, a `while`, a `do` loop, a `repeat` and a `forever`, and in a loop
  inside a branch of a `fork` block. The continue
  and break statements can only be used in a loop, and neither can be used
  inside a fork-join block to control a loop outside the block: each is an
  error at the keyword where it stands so, with code `jump`, and the
  statement is held. The loop a jump controls is the innermost one that
  encloses it with no fork-join block between. Whether the kernel jumps as
  the standard says is for the kernel to check as the design runs, which it
  does not yet. Both are of IEEE 1800: read as Verilog-2005, `break` and
  `continue` are identifiers and `break;` a call of a task nothing
  declares, reported as a call of a task is. With the pinned references,
  both print the same for loops with each as for the loops written without
  them, and both refuse the statements outside a loop and read as
  1364-2005. Verilator 5.054 reads each wherever it stands in its loop, as
  the standard does; Icarus Verilog 13.0 prints the statement after the
  loop twice for a `break` in a block of the body of the loop, and stops
  with a fault of the tool for a `break` or a `continue` that is an item of
  a `case`. Neither reference refuses a `break` inside a fork-join block
  written to end the loop outside it, which the standard forbids:
  Verilator 5.054 breaks the loop and Icarus Verilog 13.0 ends the branch
  alone.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records it.
- **`foreach`.** A `foreach` runs its statement once for each combination
  of the indices its loop variables take (IEEE 1800 §12.7.3).
  `StmtKind::Foreach` holds the array, an expression lowered in the scope
  the loop stands in; the statement; and one entry for each slot of the
  header, in the order the slots are written: a `LoopVariable`, the
  variable and the `LoopDimension` it iterates, or nothing for a slot
  left empty, which iterates no dimension. A dimension is the `Bounds` of
  one of the declaration or the `Characters` of a string. The dimensions
  of the array are
  counted as §20.7 numbers them: the unpacked dimensions as they are
  written, then the packed ones, and after them the bits of an integer
  atom, `[31:0]` for an `int`. A loop variable takes the indices of its
  dimension from the left bound to the right bound, `5`, `4`, `3` for
  `[5:3]` and `0`, `1` for `[2]`, and the first loop variable is the
  outermost loop. The bounds are those of the instance the loop stands in,
  so a dimension a parameter gives differs from instance to instance, and
  for an array named through a hierarchy, those of the instance its path
  leads to. The
  loop opens a scope without a name for its loop variables, as a `for`
  header that declares does: each is an `int` variable of that scope,
  hides a name of the scopes around the loop, is no name after the loop,
  and is found through the `unnamedblk<n>` segment of the loop
  (`top.unnamedblk1.i`); a block of the statement is named through the
  scope around the loop. A statement label before the loop is read as a
  block around the loop, as one before a `for` is, where §12.7.3 has the
  label name the block of the loop: a block of the statement is found
  through the label either way, `top.lbl.b`, and the loop variable at
  `top.lbl.unnamedblk1.i`, not at `top.lbl.i`. A `foreach` is a loop a
  `break` and a `continue` control. A header names no more loop variables than its array has
  dimensions, counted by the position of the slot, and no loop variable
  with the name of the array: each is an error at the loop variable, with
  code `loop`, and its slot is held empty. The identifier of the header
  designates an array, whatever the header names: a scalar, a `real` and
  an event have no dimension, and a loop over one is one error at its
  name, with code `loop`, with a loop variable, `foreach (r[i])`, and with
  none, `foreach (r[])`; no loop variable of it is reported after that.
  The characters of a string are one dimension, counted once, after the
  dimensions its declaration gives: `string names [2]` has two, so the
  `k` of `foreach (names[i, , k])` is past them, an error at `k` as on
  any array, also where a slot left empty skips the characters. A loop
  variable named twice is a
  name declared twice in one scope, and a loop variable is read-only: an
  assignment, an increment or a `force` that writes one is an error at
  the target. The statement is held with each of these errors. A loop
  variable over the characters of a string, `foreach (str[i])`, iterates
  the one dimension §20.7 gives the string data type, which no
  declaration bounds: the design holds it as `LoopDimension::Characters`,
  the variable takes the index of each character, and how many a string
  holds is known as the design runs. An array named through a hierarchy,
  `foreach (u.a[j])` (A.6.8), is held as the object of the instance its
  path leads to, once every path names what it leads to, and its loop
  variables take the dimensions of the array as that instance declares
  them; the rules of the header are read with it, a loop variable with
  the name of the array being compared with the identifier of the last
  name of the path, one with a name before it in the path being the same
  error, and a path that leads nowhere being an error at the
  name as any hierarchical name is. One form is not read, and it is
  reported as not elaborated yet where it stands: a select of an array as
  the array, `foreach (m[1][j])`. A loop over a dynamic array, a queue or an associative array is
  left unread with the declaration of its array, which is reported.
  Whether the kernel runs the loop as the standard says, and what each
  loop variable holds in a pass, is for the kernel to check as the design
  runs, which it does not yet. The loop is of IEEE 1800: read as
  Verilog-2005, `foreach` is an identifier, the header a call of a task
  and the statement after it a syntax error. With the pinned references,
  both print the same for loops over unpacked and packed dimensions, an
  empty slot, a header with no loop variable, an integer atom, a net,
  loops one inside another, loops with delays and in the branches of a
  `fork`, and the arrays of two instances, and the lines are the ones the
  dimensions the design holds give. Both refuse a loop variable past the
  dimensions of the array and one named twice. Neither refuses a loop
  variable that is written or one with the name of the array, each an
  error here; Verilator 5.054 refuses a loop over a `real` and Icarus
  Verilog 13.0 reads it where the header names a loop variable and stops
  with a fault of the tool where it names none; both refuse a loop over a
  scalar or an event that names no loop variable, and a loop variable
  past the characters of a string; Verilator reads a select of an array
  and an array through a hierarchy as the array, where Icarus Verilog
  refuses each with a syntax error, and Verilator iterates the characters
  of a string, where Icarus Verilog runs the statement once; the loop
  through a hierarchy and the one over the characters are held as
  Verilator runs them.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records it.
- **Generate constructs.** The initialization and the step of a loop
  generate construct are one assignment each (IEEE 1364-2005 §12.4.1 and
  A.4.2 `genvar_assignment`; IEEE 1800 §27.4 and A.4.2
  `genvar_initialization`, `genvar_iteration`): a second assignment is a
  syntax error at its comma, which both references make too. A case
  generate construct takes `case` alone, and `casez` or `casex` there is a
  syntax error at the keyword, which both references make too. A generate
  region is an item of a body: one inside another region or inside a
  generate block is a syntax error at its `generate` (A.1.4, A.4.2), and its
  items are read where it stands. The references part on some of these
  shapes, and a checker may nest regions (A.1.8). In a generate
  case, a real selector or item makes every numeric comparison real. Item
  values are evaluated in source order until the first match. An integral
  operand converts by its own signedness with each X or Z bit read as zero,
  whether it is written as a literal or named by a parameter.
  [The reference results](elaboration-coverage.md#where-the-references-disagree)
  cover both forms and an integral match before a later real item.
  The label of a generate block is a name of the scope its construct
  stands in (IEEE 1800-2017 §27.5, §23.9), the name space of the objects
  and of the genvars of that scope (§3.13): a label that spells a net, a
  variable, an event, a parameter, a port or a genvar of the scope is
  declared twice, at the later of the two with a note at the earlier,
  whether or not the block is selected. Each block of a loop declares the
  loop index as an implicit localparam (§27.4), which a label in the
  loop's block spells the same way; Verilator 5.054 refuses that program
  and Icarus Verilog 13.0 reads it, as
  [the reference results](elaboration-coverage.md#where-the-references-disagree)
  record.
- **Declarations in blocks and in the header of a `for`.** A named block
  opens a scope, and so does a block without a name that declares
  something; its variables and its events declare there, a statement of the
  block or of a block inside it names the nearest declaration, and the
  names are not names after the block (IEEE 1364-2005 §9.8.1; IEEE 1800
  §9.8.1). A label before `begin` or `fork` names the block (IEEE 1800
  §9.3.5). A closing label must match the opening name. A label before a
  statement such as `for` or `if` names an enclosing block that `disable`
  can target. The hierarchical path and `%m` include that label. An
  unnamed `begin` or `fork` with no declarations leaves labels inside it
  in the enclosing scope. For example, a block
  named `body` inside the loop `loop_label` has the path
  `top.loop_label.body`. A block
  label shares the namespace of its
  declaring scope; a duplicate is reported at the later declaration with
  a note at the first. A `disable` uses the nearest declared label and
  canonical identifier. Range expressions and constant-function arguments
  in procedural declarations and arguments to a display probe follow the
  same source-order visibility as ordinary references. Event declaration
  initializers produce an unsupported diagnostic at the initializer. A static block variable's declaration assignment
  initializes it once, before the processes start, as one at the module
  level does (IEEE 1800 clause 6;
  [scheduling.md](specs/scheduling.md) §S4). By default, block variables
  and named events inherit the lifetime of their enclosing task or function,
  or the module default outside a subroutine
  (IEEE 1800 §6.21). A block in a `static` task of an `automatic` module
  therefore has static storage by default.
  Each entry allocates fresh storage for the block's automatic variables.
  If the block encloses a fork, its activation lasts until the block has
  exited and all processes spawned within it have finished. A delayed child
  of a `join_none` can still read a variable of an enclosing sequential
  block after the task returns. Two overlapping calls retain separate copies.
  The design marks these objects with `Object::automatic` and lowers their
  declaration assignments to blocking assignments in declaration order at
  block entry. Two or more initializers of one declaration form an unnamed
  block. In a fork, `StmtKind::Parallel::entry` holds these assignments so
  they run before any branch starts (IEEE 1800 A.6.3).
  The arguments, the body variables and events and the return variable of an
  `automatic` task or function are marked the same way.
  A nonblocking assignment can read an automatic variable in its
  value, target index, or delay. Writing an automatic variable this
  way is an error.
  Procedural continuous assignments and monitor tasks cannot reference
  automatic variables, including through select indices or function
  arguments (IEEE 1800 §6.21). An immediate `$display` call can read them.
  These uses are checked once the other errors are known, and a statement
  with an error at its start, as one a constant function cannot contain has,
  keeps that error alone.
  The reference records cover [procedural force](elaboration-coverage/disagreements/178-retained-automatic-operands.md),
  [monitors](elaboration-coverage/disagreements/178-monitor-automatic-argument.md),
  [the variables of a subroutine](elaboration-coverage/disagreements/1560-the-variables-of-an-automatic-subroutine.md),
  and [overlapping calls](elaboration-coverage/disagreements/178-enclosing-fork-activation.md).
  Both references read a variable of a block in an `automatic` task or function
  so, initialized at each call, where elaboration held its declaration
  assignment as a static initializer of the instance, reading the
  subroutine's arguments before any call. Icarus Verilog 13.0 reads a
  block variable of an `automatic` module as static, initialized once, and
  a `static` task's as static too, where Verilator reads the first as the
  standard does and refuses the second; [the
  record](elaboration-coverage/disagreements/178-a-block-variable-of-a-static-task-of-an-automatic-module.md)
  has the row, and the row of the `automatic` module in the table of
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  the other. No hierarchical name reaches an automatic block variable,
  where both references read one of a sequential block
  ([the
  record](elaboration-coverage/disagreements/178-a-hierarchical-name-of-an-automatic-block-variable.md)).
  A `for` header that declares
  opens a scope without a name for the loop. Its declared indices have automatic
  lifetime [even inside a static scope](elaboration-coverage/disagreements/178-for-variable-lifetime.md), and each initializer is the
  blocking assignment it stands for, the first statement of the loop, made
  on each entry (IEEE 1800 §12.7.1). A header holds several declarations,
  each with a data type of its own, one named by a typedef as one that is
  a keyword: a type with its name after a comma starts the next
  declaration, and a name alone is the next variable of the one before it
  (IEEE 1800 Annex A.6.8). Every variable is declared once in the scope of
  the loop, in the order written and with the type of its own declaration,
  and the initializers are lowered in that order. Verilator 5.054 runs
  such a loop as written, and Icarus Verilog 13.0 refuses every header
  that declares more than one variable
  ([the record](elaboration-coverage/disagreements/1510-a-second-type-in-a-for-header.md)).
  A dimension after the name of a variable, `word_t k[2] = src`, is an
  error at the `[`, here as in both references: an array takes its type
  from a typedef. A variable without an initializer, `word_t k`, is an
  error at its name, which the parser reports wherever the loop stands, and
  the loop is lowered without an assignment for it.
  A declaration after an assignment, `i = 0, word_t k = 2`, is no
  initialization of the grammar: it is an error where the declaration
  starts and declares nothing, where Verilator reads it
  ([the record](elaboration-coverage/disagreements/1510-a-declaration-after-an-assignment-in-a-for-header.md)).
  Two or more assignments of the
  initialization or of the step of a `for` header are lowered in the order
  they are written, as the statements of a block without a name that opens
  no scope (IEEE 1800 Annex A.6.8), each an operator assignment or an
  increment as the blocking assignment it stands for. The initialization
  of a `for` header takes assignments written with `=` alone: an increment,
  a decrement or an operator assignment as the whole of it is a syntax
  error at the operator, in a process and in a constant function, as both
  references refuse it, in Verilog-2005 and in SystemVerilog, while the
  step of a SystemVerilog header may use them. Verilator 5.054 runs
  the loops as written; Icarus Verilog 13.0 refuses the header with a
  syntax error in every generation, which
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records. Read as Verilog-2005, whose grammar gives each clause one
  assignment (IEEE 1364-2005 Annex A.6.8), a second assignment in a clause
  is an error at the comma before it. A variable of a scope without a name, a
  loop's or a block's, is named through the `unnamedblk<n>` segment of that
  scope (for example, `top.unnamedblk1.i`). Numbering skips names already
  declared in the enclosing named scope, including declarations later in the
  source. The design and its display probes use the same segments, and
  `Design::find` resolves each variable's path. A `parameter` or a
  `localparam` declared in a block is an object of the scope of the block,
  a `Param` with its value and its type, as a parameter of a module is an
  object of the scope of the instance (IEEE 1364-2005 §9.8.1; IEEE 1800
  §9.8.1, §6.20.1). Its value is a constant expression read in the scope of
  the block, once per instance and once per iteration of a generate loop
  that holds the block: a parameter of an enclosing block, of a generate
  block or of the instance gives a name, a constant function may be called,
  and a variable of the block can supply its type to a width query such
  as `$bits(data[3:0])`, a select or a concatenation of one included, read
  by the typing layer's evaluator as of a variable of the module, and a
  width query requires a fixed-size bit-stream type. A value parameter takes an expression. Only a
  type parameter can take a data type as its initializer. A value parameter
  takes its declared type or infers one from its value. Its name hides a
  parameter of an enclosing scope, is no name after the block, and no instance
  override reaches it; a `defparam` that names it is refused. Read as
  Verilog-2005, a declaration assignment in a block and a declaration in a
  block without a name are errors where they stand; Icarus Verilog 13.0
  makes each for a variable, and reads a `localparam` of a block without a
  name.
  [The reference results](elaboration-coverage.md#where-the-references-disagree)
  record what Verilator 5.054 and Icarus Verilog 13.0 do with each.
- **Immediate assertions.** `assert`, `assume` and `cover` of an expression
  are held on the statement as it is written (IEEE 1800 §16.4),
  `StmtKind::ImmediateAssertion`, where each was reported as not elaborated
  yet: the expression tested; how the assertion is deferred, by `#0` or by
  `final` (§16.4.3), or not; and the statement before `else` and the
  statement after it, either alone, a null statement included. A `cover`
  holds its one statement as the statement before `else` and takes no
  `else`. The expression and the statements are lowered as the statements
  around them are, in the scope the assertion stands in: in a process, in a
  task, in a function a call reaches, in a named block, in a branch of a
  `fork` block, in a loop and in a block an action block declares, and a
  label before the assertion names a block around it. An `else` after the
  pass statement of an assertion is the `else` of its action block and not
  of an `if` the assertion stands in, as both references read it. The `#0` of a
  deferred assertion is no timing control, so a function holds a deferred
  assertion as it holds a simple one. Which statement runs, and when in the
  time step a deferred assertion reads its expression, is for the kernel to
  decide as the design runs, which it does not yet. Two forms are errors
  with the code `assertion`: a `cover` written with `#0` or `final`, which
  A.6.15 gives to `assert` and `assume` alone, held as written beside its
  error, and an immediate assertion written among the items of a module,
  which is a statement alone (A.1.4, A.6.5) and which both references
  refuse with a syntax error. The parser reads both. `expect` (§16.17) is
  reported where it stands, and so is a concurrent assertion, `assert
  property (...)`. In the body of a constant function an immediate
  assertion is reported by the typing layer as a verification statement.
  Read as Verilog-2005, `assert`, `assume` and `cover` are identifiers and
  the statement is a syntax error of the parser, as both references refuse
  it read as 1364-2005. With the pinned references, both run a simple
  immediate assertion alike, the statement before `else` when the expression
  is true and the one after it when the expression is false or holds an
  unknown bit, and neither runs the statement of an immediate `cover`.
  Verilator 5.054 reads a deferred assertion where Icarus Verilog 13.0
  refuses every one with `Deferred assertions are not supported`. For an
  assertion that fails and has no `else`, Icarus Verilog 13.0 reports the
  failure and goes
  on, and the model Verilator builds stops there; what the default action
  does is for the kernel to decide. An assertion written as a branch of a
  `fork` block is read by Icarus Verilog 13.0, and Verilator 5.054 stops on
  it with an internal fault of the tool; elaboration holds it in the branch.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records the three disagreements. The text of IEEE 1800 was not opened for
  this increment: the clauses follow the syntax crate's citations, and
  A.6.15 and A.1.4 were read as this change recalls them.
- **`randcase`.** `randcase weight : statement ... endcase` is held on the
  statement as it is written (IEEE 1800 §18.16), `StmtKind::RandCase`,
  where it was reported as not elaborated yet: each item with its weight
  and the statement taken with it, `RandCaseArm`, a null statement included
  where an item holds one. The weights and the statements are lowered in
  the scope the statement stands in, as the statements around them are: in
  a process, in a loop, in a named block an item opens, in a task and in a
  function a call reaches; a `break` and a `continue` in an item control the
  loop the `randcase` stands in, and a timing control in an item is an
  error in the body of a function. An item's weight is a non-negative
  integral value, and one of another type, a real, a string or an unpacked
  array, is an error at the weight with the code `randomize`; a weight that
  is negative or unknown as the design runs is the kernel's. The grammar
  gives one item or more and no `default` item (A.6.7): a `randcase` with
  no item and one with a `default` item are errors at the keyword with the
  same code, as both references refuse each with a syntax error; the parser
  reads both, and an item written with `default` is held by no arm. Which
  item is taken, each weight being read at most once in an unspecified
  order, and what the statement does when every weight is zero, where the
  standard takes no branch and lets a tool warn, are for the kernel to
  decide as the design runs. In the body of a constant function a
  `randcase` is reported by the typing layer as a verification statement.
  The statement is of IEEE 1800: read as Verilog-2005, `randcase` is an
  identifier and the statement is a syntax error of the parser. With the
  pinned references, Verilator 5.054 runs a `randcase` as the standard says
  and Icarus Verilog 13.0 refuses every one with a syntax error; Verilator
  5.054 reads a weight that is a real where elaboration refuses it, and
  stops with an internal error on a string.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records the two disagreements. The text of IEEE 1800-2017 §18.16 and
  A.6.7 was read on 2026-12-24.
- **`wait_order`.** `wait_order ( event, ... ) statement [else statement]`
  is held on the statement as it is written (IEEE 1800 §15.5),
  `StmtKind::WaitOrder`, where it was reported as not elaborated yet: the
  named events it waits for, in the order they are written, and the
  statements of its action block, the one that runs when each event
  triggers in its turn and the one after `else`, an action written `;`
  holding none. The events and the statements are lowered in the scope the
  statement stands in, as the statements around them are: in a process, in
  a loop, in a named block an action opens and in a task a call reaches; a
  `break` and a `continue` in an action control the loop the `wait_order`
  stands in, and the statement and a timing control in an action are errors
  in the body of a function. Each event is a named event, as the event of
  a trigger is: a net, a variable and a constant are errors at the event
  with the code `event_control`, in the scope of the statement and through
  a hierarchy, and an array of events is not one event. An `else` after the
  action is the `wait_order`'s and not the `else` of an `if` it stands in.
  Whether the events trigger in their order, and which statement runs, is
  for the kernel to decide as the design runs. In the body of a constant
  function a `wait_order` is reported by the typing layer as a wait. The
  statement is of IEEE 1800: read as Verilog-2005, `wait_order` is an
  identifier and the statement is a syntax error of the parser. Neither
  reference reads it: Icarus Verilog 13.0 refuses every `wait_order` with a
  syntax error and Verilator 5.054 with `Unsupported: wait_order`.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records it. The text of IEEE 1800 was not opened for this increment: the
  clauses follow the syntax crate's citations.
- **A cycle delay.** `## count statement` is held on the statement as it
  is written (IEEE 1800 §14.13), `StmtKind::CycleDelay`, where it was
  reported as not elaborated yet: its count, a number, a name or an
  expression in parentheses (A.6.2), and its statement, when it has one.
  The count and the statement are lowered in the scope the statement
  stands in: in a process, in a loop and in a task a call reaches; in
  the body of a function the statement is an error at the control. A
  cycle delay waits for the event of the default clocking block of its
  module (§14.11), which the clocking blocks of the instance name: where
  the module declares none, the statement is an error at the `##` with
  the code `clocking`, as Verilator 5.054 refuses it, and which event is
  waited for is the kernel's. Elaboration reads the type of the count
  nowhere, as the clause that gives it was not found: a real and a
  string are held as written, where Verilator 5.054 reads a real and
  stops with an internal error on a string. A cycle delay written inside
  a nonblocking assignment is held on the drive of a signal of a
  clocking block as the timing control of the assignment (§14.16),
  `TimingControl::Cycle` with its count, `cb.q <= ##2 y;`: the drive
  counts cycles of the block of its clockvar and needs no default
  clocking block, the count is lowered in the scope the assignment
  stands in, and when the drive is made is the kernel's. Inside any
  other assignment, a concatenation, a variable of the instance or a
  hierarchical name that leads to any other object, the delay is an
  error at the `##` with the code `clocking`, as Verilator 5.054 refuses
  it, `Cycle delays not allowed as intra-assignment delays`. A function
  can schedule a cycle-delayed drive from a `fork ... join_none` branch
  (§13.4.4). A direct drive with a cycle delay in a function reports a
  `timing` error at `##` (§13.4). In a constant function the typing
  layer reports the cycle delay statement as a timing control.
  In a `final` procedure, both the statement (`final ##1;`) and the
  drive (`final cb.q <= ##2 1;`) report a `timing` error at `##`
  (§9.2.3), including inside a `fork ... join_none` branch.
  Verilog-2005 parsing reports a syntax error for either form because
  its grammar has no `##` token. Verilator 5.054 runs cycle delays in a
  process, in a task and in the drive of a clocking block signal. Icarus
  Verilog 13.0 refuses them with a syntax error.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records the disagreements. The text of IEEE 1800 was not opened for
  this increment: the clauses follow the syntax crate's citations and
  the clause Verilator cites.
- **Clocking blocks.** A clocking block is held by each instance of its
  module as it is written (IEEE 1800 clause 14), where it was reported as
  not elaborated yet: `clocking cb @(posedge clk); ... endclocking`,
  `default clocking ...` and `global clocking ...`, with a name or without
  one. `Design::clocking_blocks_of` lists the blocks of an instance in the
  order they are written and `Design::clocking_text` writes one back. Its
  event is an event control, as the one of a process is; its `default`
  item gives the default input and output skews, and each other item gives
  its signals their direction, the skews written after it, `#1step` being
  the time check unit, and the expression written after `=`, which is what
  the signal is bound to (§14.5) and gives the clockvar its type. Such a
  signal needs no object of its name; one without an expression names a
  net or a variable of the scope, held as a reference to it; `input #1 output #2 a` is a signal of both directions with a skew
  for each, as an `inout` is, which takes no skew. A skew is that of the
  keyword it follows, so the one of `input output #2 a` is the output skew.
  An item the grammar refuses, `default input output #3;`, `input #1;` or
  `inout #1 a;`, is an error with the code `clocking`. The design holds what
  the block says and runs nothing: when a signal is sampled and driven as
  its skews say is the kernel's. The name of a block is declared in the
  first pass, so it is known to every expression of the scope and shares
  the namespace with every object, block label, instance and task of it;
  it names no value and nothing to call. The default clocking block of an
  instance is the one a `default clocking` declares or `default clocking
  name ;` names, read once the whole body is, so the order of the items
  does not matter; a module declares one at most. A signal declared twice
  in one block, a second default clocking block, a `default clocking` that
  names no block and a skew written `#2step` are errors with the code
  `clocking`, each where it stands, as Verilator 5.054 refuses each; a
  block whose name another declaration has is a name declared twice, and a
  signal without an expression that names nothing an undeclared name. A drive and a read through
  a block, `cb.q <= 3;` and `cb.a` (§14.3, §14.16), are the clockvar they
  name, `ExprKind::Clockvar`: the signal of the block by its position among
  its signals, which `Design::clocking_signal` gives, with the skews it
  takes there. A drive is the nonblocking assignment it is written as, with
  the clockvar on its left; a read is the clockvar in its expression, of the
  type of what it is bound to; a select of a clockvar is a select of it. An `input`
  signal is not driven and an `output` signal not read, and a clockvar is
  written by a nonblocking assignment alone: each break is an error at the
  clockvar with the code `clocking`. A clocking block named in an event
  control, `@(cb)`, `@cb` and `@(u.cb)`, is `ExprKind::ClockingEvent`, the
  expression of the item that waits for the clocking event of the block; an
  edge before it is an error with the code `event_control`. The block is
  reached as any name is, through an instance, an element of an instance
  array and a generate block; a block is no value, and a `disable` of one is
  refused as of an instance. A clocking block statement,
  `clocking cb; ... endclocking`, is reported where it stands. A
  concurrent assertion, a `property`, a `sequence` or a `let` written among
  the items of a block is reported where it stands, under its own section.
  With the pinned references, Verilator 5.054 reads a clocking block and
  Icarus Verilog 13.0 refuses every one with a syntax error, under
  `-g2012`; Verilator 5.054 refuses a default clocking block declared
  after the cycle delay that waits for it, which elaboration reads, and an
  edge written in a skew, which elaboration holds. Verilator 5.054 runs
  the drives and the events of a block, reads `disable cb;`, which
  elaboration refuses, and gives a read of an input clockvar a sampled
  value of its own, which is the kernel's to read by the standard.
  [elaboration-coverage.md](elaboration-coverage.md#where-the-references-disagree)
  records it. The text of IEEE 1800 was not opened for the increments of the
  clocking blocks: the clauses follow the syntax crate's citations and the
  clauses Verilator 5.054 cites.

- **User-defined primitives.** A primitive (IEEE 1364-2005 clause 8; IEEE
  1800 clause 29) is held as `Udp`, one per definition the design
  instantiates, which an instance connects by position or by port name:
  `Design::udps` lists them, `Design::udp` gives the one a definition
  declares and `Design::udp_text` writes it back. A primitive has an output
  and at least one input. The output is the first port and the only one; each port of a list of names is declared once, as
  `output` or as `input`; an output declared `reg` makes a sequential
  primitive, whose rows give the inputs, the current state and the next
  state, where a combinational primitive's give the inputs and the output
  alone. A row has a symbol per input, a level for each in a combinational
  primitive and an edge indicator for one input at most in a sequential
  one; the output of a row is `0`, `1` or `x`, and the next state of a
  sequential row one of them or `-`. An `initial` statement names the
  output and gives it `1'b0`, `1'b1` or `1'bx`. An instance takes one
  terminal per port. Rows of one kind that match the same event and state
  and give different outputs, and a row of all-`x` inputs that gives
  another output than `x`, break a rule too (IEEE 1800-2017 §29.3.4);
  those rows are held. A rule broken is an error with the code `udp` where
  it stands: a primitive a rule leaves without a known output or input is
  held by none, and another is held with the rows that could be read, so a
  design with an error is not run. With the pinned references, both read a
  primitive written with either header and refuse the rules they check;
  where they disagree with each other or stop on an assertion of their
  own,
  [elaboration-coverage.md](elaboration-coverage.md#user-defined-primitives)
  names the files that record it. In a primitive array each terminal takes
  one bit. For example, `p u[1:0](y, a, en)` with two-bit vectors declared
  `[0:1]` and a scalar `en` connects `u[1]` to `y[0], a[0], en` and `u[0]`
  to `y[1], a[1], en`. The table is evaluated by `iapyx::udp`
  ([user-defined-primitives.md](user-defined-primitives.md)); scheduling
  its output is the kernel's job.
  The clause references follow the syntax crate and Verilator's
  diagnostics. They have not been checked against the standard's text.

## What is reported

One elaboration reports in one list: the parser's diagnostics, passed on
with their positions, and its own. Each diagnostic has a severity, a code
(`Syntax`, `Unsupported`, `Undeclared`, `Duplicate`, `Port`, `Connection`,
`Definition`, `Recursion`, `Literal`, `Range`, `Parameter`, `Gate`,
`TimeScale`), a message, a position, and for an unsupported construct the
section of the language it belongs to. It renders as a compiler prints
it, with a note per macro expansion:

```
defs.vh:1:30: error: a `matches` expression (IEEE 1364-2005 §5.4; IEEE 1800 clause 11) is not elaborated yet
top.v:3:3: note: in this expansion of macro `LIMIT`
defs.vh:1:9: note: macro `LIMIT` defined here
```

A construct elaboration does not read is reported once, under its
section, where it stands: a module instantiated many times reports its
unsupported statement once, not once per instance. The design keeps the
positions of everything it could not read (`Design::unread`), and
`Design::is_complete` says whether there are none. A design with an error
is not run.

## What capsaicin's netlist layer holds, and what is shared

Capsaicin's netlist layer was read at commit `dc8a5c3` on 2026-12-16: the
crate `capsaicin-netlist` (lexer, parser, parameter expressions, the
expander, the source map, the error type and the printer, with no
dependencies) and the flattened circuit it produces, which lives in the
`capsaicin` crate. It is MIT and open to all
([sources.md](sources.md)). The two layers were compared concern by
concern:

| Concern | capsaicin | iapyx | Decision |
|---|---|---|---|
| A source range | `source::Span { file, start, end }`, a byte range in one file | `design::Loc { unit, start, end }`, a byte range in one parsed text | The same shape. iapyx's carries a macro-expansion chain, which capsaicin's text never has. |
| A resolved position | `source::Location { path, line, column }` | `design::Position { file, line, column }` and `Place`, with the line's text and the expansions | The same shape; iapyx's resolves through `` `include `` and macros. |
| Files of one parse | `source::SourceMap` over the files a deck `` `include `` d | `design::Sources` over the parsed texts | The same role. |
| A diagnostic | `error::Error { kind, span, location, message }`, rendered `path:line:column: error[kind]: message` | `Diagnostic { severity, code, loc, message, notes }`, rendered `file:line:column: error: message`, with notes | The same shape and nearly the same rendering; iapyx's three stages print no `[kind]`. |
| Hierarchy | `.subckt` definitions, `X` instances, bodies inlined with names prefixed `x1.x2.` | module definitions, an instance tree that is kept, names `top.u1.q` | The same convention, a path-qualified name per instance; the languages fix their own separators. |
| Parameters | `.param` and subcircuit parameters evaluated to `f64` before the solver runs | per-instance parameter values and source locations | Both designs resolve parameters before the engine runs. |
| What the engine consumes | `Circuit`: a flat list of elements with nodes by name and values as numbers | the `Design` tables above | capsaicin flattens; iapyx keeps the hierarchy the kernel and the VPI need. |
| Elements | `R L C V I K E F G H X` and four source waveforms | nets, variables, gates, processes and statements | Nothing in common: different languages. |
| Reading the text back | `printer.rs`, with `parse(print(parse(d))) == parse(d)` | locations and `expr_text`, `stmt_text` for diagnostics | iapyx prints parts for messages, not the design as source. |

The overlap is in shape, not in code either project could take today.
**Nothing is shared by pinned reference in this change**, for two reasons
that were checked, not assumed:

- `capsaicin-netlist` is not published. On 2026-12-16 the crates.io
  registry held no crate of that name and one `0.0.0` placeholder release
  of `capsaicin`.
- Both repositories admit crates.io as the only source of a dependency
  (`deny.toml` in each denies every git source, and `CONTRIBUTING.md` in
  each says so), so a dependency pinned to a commit is not admissible
  in either.

What to take once it can be taken, and when:

1. When `capsaicin-netlist` is published at a version, iapyx can pin it
   and take its `source` module in place of the first half of
   `design::source` (the span and the resolved position), keeping the
   expansion chain, which only iapyx's preprocessor produces. That is a
   change to `design::source` and to nothing else, and the tests of
   [elaboration-coverage.md](elaboration-coverage.md) and of the locations
   (`iapyx/tests/elaboration.rs`) hold it to the same behaviour.
2. The reverse order works as well: if iapyx publishes first, capsaicin
   can pin `iapyx` for the same two types. Which comes first is a
   maintainer's decision; until one is published the two are kept alike
   by this table.
3. The diagnostic shape is the second candidate, after its rendering is
   agreed: whether a diagnostic prints its code, as capsaicin does, or
   not, as iapyx's three stages do.

Until then the record of what was compared is the register row for
capsaicin in [sources.md](sources.md), which names the commit read.

## Keeping this note true

- `iapyx/tests/elaboration.rs` holds the design to what this note says
  it holds: the tables and their fields, the two passes, the rules above,
  the round trip through an include and a macro, and what is reported.
- `iapyx/tests/elaboration_coverage.rs` reads
  [elaboration-coverage.md](elaboration-coverage.md) with the code and
  fails when the two disagree.
- `iapyx/tests/design_boundary.rs` fails if the `design` module imports
  the syntax tree, which is what keeps the kernel from re-parsing.
- `cargo run -p iapyx --example elaborate -- --tree FILE...` prints a
  design from files, for reading one by hand, the module paths and the
  timing checks of each instance among its lines.
