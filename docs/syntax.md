# The syntax tree

The design note for `iapyx-syntax`: how source text becomes a tree, what
the tree keeps, how it is read, and how it reads two languages. The
crate's own README holds the measurements and the conformance records;
this note holds the design. Which productions are read is in
[grammar-coverage.md](grammar-coverage.md).

## Layers

| Layer | Module | What it does |
|---|---|---|
| Text | `text` | Byte offsets, ranges, and the line and column of an offset. |
| Kinds | `syntax_kind` | One variant per token, keyword, trivia and node of IEEE 1364-2005, and per token, keyword and node of the productions of IEEE 1800 that the parser reads. |
| Lexer | `lexer` | Source text to tokens and trivia, losslessly (clause 2, and the lexical conventions IEEE 1800 adds). |
| Green tree | `green` | The immutable, position-independent tree: kinds and lengths. |
| Cursor | `syntax` | `SyntaxNode`, `SyntaxToken` and their iterators over a green tree. |
| Parser | `parser` | Recursive descent over the grammar of Annex A, with recovery; the productions of IEEE 1800 are in `parser/sv.rs`. |
| Typed view | `ast` | Wrappers that cast a node of one kind and give its parts by role. |
| Diagnostics | `diagnostics` | A message with a range, rendered with file, line and column. |

## Two languages

A text is read as Verilog-2005 or as SystemVerilog, and the call decides
which: `parse` and `lex` read Verilog-2005, `parse_systemverilog` reads
IEEE 1800, and `parse_in` and `lex_in` name either with a `Language`. The
two are not two parsers. The lexer chooses its keyword set, the parser
branches at the places a construct of either language may appear, and a
production the two share, a module header or a continuous assignment, is
parsed by one function for both. Everything a tree is built from is a
variant of `SyntaxKind`, so no shape changes between the languages: a
SystemVerilog keyword is a new variant that Verilog-2005 never produces,
because there the word spells an identifier.

The keywords are the difference that decides the most. The words IEEE
1800 reserves in Annex B, `logic`, `bit`, `always_comb` and the rest, are
plain identifiers to Verilog-2005, as IEEE 1364-2005 requires, and the
same text reads differently in the two languages: `logic a;` is a
variable of a type named `logic` in one and of the type `logic` in the
other. `` `begin_keywords "1364-2001" `` switches the keyword set back
for a stretch of the text, `` `end_keywords `` restores it, nested as the
standard allows (§22.14); the keywords of 1364-2005 stand for every
generation of 1364 the directive may name. Read as Verilog-2005, the
directive has no effect.

IEEE 1800 adds five tokens besides its keywords: the apostrophe that
opens an assignment pattern `'{ ... }` or a cast `int'(x)`, which
Verilog-2005 reports as a stray `'`; the scope operator `::`; `++` and
`--`, which Verilog-2005 reads as two signs; the time literal, a number
and its unit standing directly after it, `1ns`, `2.1ms` (§5.8); the
equivalence operator `<->` (§11.4.7). A unit follows an integer or a
fixed-point number only (IEEE 1800-2017 A.8.4). After an exponent the
letters are a name, so `x = 1e3ns;` is a syntax error and `#1e3ns = 1;`
is a delay of `1e3` and an assignment to `ns`, as both references read
them.

`&&&` is not among them: both languages read it as one token, the pattern
guard of IEEE 1800 (§12.6.1) and the condition of a timing-check event in
IEEE 1364 (§A.7.5.2). Verilog-2005 therefore refuses `y = a &&& b;` rather
than reading `a && &b`, as the pinned Icarus Verilog does.

The verification half of IEEE 1800, the classes, the assertions, the
constraints, the coverage, the clocking blocks, the checkers and the
program blocks, is read by the productions in `parser/verification.rs`,
each into a node of its own kind
([grammar-coverage.md](grammar-coverage.md)). A keyword that opens a
construct no production reads where it stands is reported by name rather
than skipped silently, so the rest of the file is parsed and one file
reports one such diagnostic per construct.

A property or a sequence expression is read in layers over the boolean
expression. Sequence delays and the `throughout`, `within` and
`intersect` operators bind inside `not`. The `not` operator binds tighter
than `and`, which binds tighter than `or`. For example, `not a and b`
groups as `(not a) and b`, and `a or b and c` groups as `a or (b and c)`.
Implications such as `|->` and `|=>` take a property as their consequent.
The parser also accepts property prefixes in binary operands, including
`a and always b` and `a until not b` (§16.12).

`PropertyExpr::operator` gives the complete operator spelling. A repetition
such as `a[*2]` or `a[+]` forms a `SEQUENCE_EXPR` with its operand, with the
repetition available through `SequenceExpr::repetition`. For `a ##1 b`,
`SequenceExpr::operator` gives `##`, `operands` gives `a` and `b`, and
`cycle_delay` gives `##1`. Both a parenthesized sequence and `first_match` can
have assignments, increments or decrements, and subroutine calls as match
items. Their typed views expose these through `sequence_match_items`.

Parentheses preserve the enclosing assertion grammar. Inside a sequence,
they can group a sequence such as `(a ##1 b)`. Inside a property, they can
also group a property such as `(a |=> b)`. The branches of a property's
`if` and `case` are properties. In either grammar a `[` after an operand
may open a repetition such as `[*3]`. The property operators `strong` and
`weak` each take a sequence as their operand. Assertion operands and
conditions can carry a distribution. For example, in
`a dist {0 := 1, 1 := 3} ##1 b`, the first operand is a `DistExpr` that
contains both weights.

For `cover (ready) count++;`, `ImmediateAssertion::body()` returns the
increment statement. It also returns the null statement for `cover (ready);`.
The same accessor works for the deferred forms `cover #0` and `cover final`.

## Lossless by construction

Every byte of the source is in exactly one token of the tree, white space,
comments and compiler directives included, so concatenating every token's
text in order gives the source text again. A based number whose size, base
and digits stand apart (`8 'h FF`, which the standard allows, §2.5.1) is
three tokens inside one `NUMBER` node, and the white space between them
stays in the node.

Trivia is emitted into the node that is open before the token it precedes,
so a node holds none of the white space or comments that come before its
first token: `NAME` is the name and nothing else. The root opens before
any trivia is emitted, so a trailing comment stays inside the file.

A green tree stores kinds and lengths only, and the offsets at which each
child starts, so a node's absolute range is a sum along its path and its
text is one slice of the source. Nothing in it points at a parent, so a
cursor is a pointer, an offset and a pointer to the source, and copying
one is three pointer copies.

## Directives and text macros

The parser's input is preprocessed text (the preprocessor is the stage
before it). A file that has not been preprocessed still parses, so the
crate is useful on its own:

- A compiler directive (IEEE 1364-2005 §19, IEEE 1800-2017 §22) is one
  `DIRECTIVE` trivia token. For directives the preprocessor passes through
  with a [fixed number of operands](../iapyx-preproc/README.md#what-it-does)
  the token ends at the last operand, or at the name for a directive such
  as `` `resetall ``. Thus `` `begin_keywords "1364-2005" module m; `` switches
  the keyword set at the closing quote, before the lexer reads `module`.
  In `` `timescale 1ns/1ps `default_nettype none `` the two directives have
  separate tokens. Elaboration reads the timing and the net restriction
  in source order. `` `define `` keeps the rest of its line, including the
  line continuations its body may carry.
- A text macro substitution is a token, and an opaque item: as a primary
  in an expression, as a statement, or with a parenthesised argument list
  kept as `MACRO_ARGS`.

A macro body that opens a string the file closes after the substitution
cannot be lexed as written; such a file parses once preprocessed, and the
conformance test hands the parser the oracle's preprocessor output for it.

## Error recovery

Parsing never fails and never panics. A production that does not find the
token it expects records one diagnostic at the token it found and leaves
the token in place; the construct's parser carries on, and at the next
item or statement boundary whatever could not be placed is skipped inside
an `ERROR` node up to the next boundary. After the first diagnostic inside
a construct, further diagnostics for the same construct are suppressed
until the next boundary, so one mistake reports once and a file with ten
mistakes reports ten diagnostics, each with its file, line and column.

The boundaries are the tokens that may start an item or a statement, so
the parser never skips a good item while recovering from a bad one; they
include the statements of IEEE 1800 (`foreach`, `do`, `return`, `++`) and
an attribute instance, so `(* attr *)` before a statement is never
skipped as part of the one before it. A statement header that fails
(`if (a = 1;`) does not parse a body. An
expression nested deeper than 200 levels is reported, not followed, whatever its
form (parentheses, a chain of unary operators, a concatenation or a
replication); so
is a statement or generate item nested deeper than 500 levels, which is
skipped to the end of its construct (balanced `begin`/`fork`/`case`
groups whole) so that recursion stays off the thread stack and the rest of
the file still parses.

## Forms of Annex A that look like gaps

- A user-defined primitive has both headers of A.5.1: the ANSI form
  (`primitive p (output q, input a);`) and a list of port names followed
  by `output`, `input` and `reg` declaration statements
  (`primitive p (q, a); output q; input a; ...`). `UdpDecl::ports` yields
  the declaration nodes of either; in the second form one node is a whole
  statement and may name several ports.
- `pullup` and `pulldown` take one strength or a pair (A.3.1); every
  other gate needs a pair.
- A configuration's `use` clause takes the keyword `config` after a
  colon (`use lib.cell:config`, A.1.5), never a name after the colon.
  IEEE 1364-2005 ends the clause there (§13.3.1.6): a parameter list after
  the cell is a syntax error. IEEE 1800-2017 may override the parameters of
  its cell with named parameter assignments before the colon
  (`use lib.cell.W(4), .X(1)`, `use lib.cell.W(4):config`), alone or after
  no cell (`use .W(4)`), so a `.` that a named parameter assignment
  follows does not continue the cell, and an entry without its dot is
  reported.
  `cell` is a keyword (Annex B), so `use lib.cell` names no cell and is
  reported.
- A configuration declares local parameters before its design statement
  (A.1.5 `{ local_parameter_declaration ; }`), which the parameter
  overrides of its use clauses read, and may end with its name
  (`endconfig : cfg`); both are IEEE 1800's, and a local parameter after
  the design statement is not read. Two transcriptions of Annex A were
  read for this, the grammar of Verible at `18044dc` and the grammar of
  slang at `d958dd0` ([`sources.md`](sources.md)), and the pinned
  Verilator 5.054, which reads a local parameter before the design
  statement and refuses it as `Unsupported: config localparam
  declaration`, and refuses one after it ("expecting cell or default or
  endconfig or instance").

- A module instance array needs no parameter override: `DFF u[7:0] (...)`
  is an instance (A.4.1 `name_of_instance`), while `logic b [3:0];` stays
  a declaration; the token after the balanced ranges decides.
- `pulsestyle_onevent`, `pulsestyle_ondetect`, `showcancelled` and
  `noshowcancelled` are specify items (A.7.1) over a list of output
  terminals, which `PulseDecl::keyword` and `PulseDecl::outputs` give.
- The polarity operator of an edge-sensitive path is read as the single
  `+:` or `-:` token (A.7.4). The grammar spells it as two tokens, but
  `+:` and `-:` are tokens of the language (A.8.3), so maximal munch makes
  the spaced `+ :` unlexable as written. Icarus Verilog 13.0 accepts `+:`
  and rejects `+ :` ("Invalid simple path"); this parser does the same.
- The parenthesised output side of an edge-sensitive path is a list, as
  `full_edge_sensitive_path_description` spells it: `(posedge a *> (c, d +:
  b)) = (1, 2);` has the outputs `c` and `d`, the polarity `+` and the
  data source `b`, which `PathDesc::outputs`,
  `PathDesc::data_source_polarity` and `PathDesc::data_source` give. The
  list needs its data source: Icarus Verilog 13.0 rejects `(a *> (c, d))`
  ("Invalid simple path") and so does this parser, in one diagnostic,
  where Verilator 5.054 takes it. Both references take the list in the `=>`
  spelling and without an edge as well, and so does this parser.
- `specparam PATHPULSE$ = ( reject , error )` is a
  `pulse_control_specparam` (A.2.4): a `specparam` whose simple name
  begins `PATHPULSE$` and whose whole value stands in parentheses takes one or
  two limits, `PulseControl::reject_limit` and `PulseControl::error_limit`;
  `PATHPULSE$ = 1` and `PATHPULSE$ = (3 + 1) * 2` are ordinary specparams, as
  the grammar reads them. A
  limit is a `constant_mintypmax_expression`, and here the references
  disagree: Icarus Verilog 13.0 reports a syntax error for
  `PATHPULSE$ = (1:2:3, 4:5:6);` and Verilator 5.054 accepts it. This
  parser accepts it, as the standard does, and records the disagreement
  here.
- A delay without parentheses is a `delay_value` (A.2.2.3): an unsigned
  number, a real number or an identifier, to which IEEE 1800-2017 adds the
  time literal, the package scope of a `ps_identifier` (`#pk::P`,
  `#$unit::P`) and the `1step` of a clocking skew. It is complete by
  itself, so what follows it is the value of the assignment, the terminals
  of the gate, the instances of a user-defined primitive or the statement:
  `q <= #D -x;` assigns `-x`, `q <= #D (x);` calls nothing, `q <= #8'd5;`
  assigns `'d5` after 8, `and #D (o, x, y);` is a gate without a name, and
  `ud #1 (o, x, y);` an instance of a primitive without one. A text macro
  stands for a delay as well, with its arguments when a `(` follows it. Any
  other expression is a delay only in parentheses (A.6.5): `#x + y q = 1;`,
  `#-1 q = 1;`, `#8'd5 q = 1;`, `#a[0] q = 1;` and `wire #1:2:3 w;` are
  errors, at the first token the delay cannot hold, and both references
  refuse each. They disagree on an unsized based number and on a
  hierarchical name: Icarus Verilog 13.0 refuses `#'d5 q = 1;`, `#top.t
  q = 1;` and, as IEEE 1800, `#'1 q = 1;`, and Verilator 5.054 reads
  them. This parser refuses them, as the grammar does. Both references
  refuse `#pk::P q = 1;`, which the grammar has, and this parser reads it.
- An instance of a user-defined primitive takes a drive strength and a
  `delay2` before its instances (A.5 `udp_instantiation`):
  `ud #1 u1 (o, x, y);`, `ud #1 u1 (o, x, y), u2 (o2, x, y);` and
  `ud (strong0, strong1) #(1, 2) u1 (o, x, y);`. A `#( ... )` that is
  also the text of a module's ordered parameter values, `#(1)` and
  `#(1, 2)`, is read as those, a `PARAM_VALUE_ASSIGNMENT`, since the
  parser does not know that the name is a primitive's; only a drive
  strength before it, which a module instance cannot have, or a
  `min:typ:max` inside it makes it a `DELAY`. Elaboration reads both as
  the delay of a primitive's instance and holds it on the instance,
  `design::Instance::delay`: one value, or the rise and fall values.
  There it refuses three values, a named entry, `#(.a(1))`, which Icarus
  Verilog 13.0 reads and Verilator 5.054 refuses, and a data type,
  `#(int)`, which Verilator reads and Icarus Verilog refuses: `delay2`
  derives neither. The second is ambiguous in IEEE 1800, where an
  ordered parameter value may be a `min:typ:max` (A.4.1.1
  `ordered_parameter_assignment`, A.10 `param_expression`), so
  `sub #(1:2:3) u1 (a);` is also a module's override; IEEE 1364-2005 has
  no such reading, since it gives the value an `expression`. Both
  references refuse the override, and elaboration refuses it on an
  instance of a module, an interface or a program, as it refuses a drive
  strength there. `Instantiation::drive_strength` and
  `Instantiation::delay` give them. The references disagree with each
  other and with the grammar here, in both languages: Icarus Verilog
  13.0 reads `ud #1 (o, x, y);`, an instance without a name, and refuses
  `ud #d u1 (o, x, y);`, a name as the delay, and Verilator 5.054 reads
  the second and refuses the first. This parser reads both, as the
  grammar does. Both references refuse a drive strength and a
  `min:typ:max`, `ud (strong0, strong1) u1 (o, x, y);` and
  `ud #(1:2:3) u1 (o, x, y);`, which the grammar has and this parser
  reads, and both refuse a delay that is an expression without
  parentheses, `ud #1 + 1 u1 (o, x, y);`, which this parser reports as
  it does everywhere. The grammar of Verible at `877f60da` reads a
  primitive's instance as any instantiation, without a `delay2`
  ([`sources.md`](sources.md)). A `bind` instantiation takes parameter
  values only (§23.11), so it reads neither a drive strength nor a
  delay.
  A `udp_instance` takes an `output_terminal` and at least one
  `input_terminal` (A.5.4), so an instance under a drive strength with
  fewer than two terminals, `p (strong0, strong1) u1 (o);`, is reported
  once at the `(` of its list, and the item after it is still read.
  Elaboration drops that report where the design declares the name a
  module, an interface or a program, and reports the strength alone. The
  count is made under a drive strength alone, since a bare `#` may hold
  the parameter values of a module, `sub #1 u1 (a);`: `p #1 u1 (o);` and
  `assert #0 (a != 0);` are read, and an instance without a strength is
  counted by no stage here yet, elaboration reporting a user-defined
  primitive as not elaborated yet. The references are no oracle for the
  count: both refuse a drive strength with a syntax error, whatever the
  number of terminals. Read as Verilog-2005, Icarus Verilog 13.0 parses
  `p #1 u1 (o);` and refuses it at elaboration, and Verilator 5.054 reads
  it with a `PINMISSING` warning. A deferred assertion at the level of a
  module, `assert #0 (a != 0);`, Icarus Verilog reads as an instance of a
  module `assert` and refuses for the unknown module, and Verilator
  refuses with a syntax error. This parser reads both, as it reads any
  instantiation of one connection.
- A `#value` without parentheses after the name of a module, an interface
  or a program is the first ordered parameter value of each instance where
  the value is a number: `sub #5 u1 (a);` sets `P` to 5, and a real rounds
  to an integer parameter as `#( ... )` rounds it, several instances and an
  instance array under the one value alike. Annex A gives the form to the
  instance of a primitive alone (A.5 `delay2`); Icarus Verilog 13.0 and
  Verilator 5.054 read it so, in IEEE 1364-2005 and in IEEE 1800, and so
  does elaboration. They disagree on a name and on a time literal,
  `sub #W u1 (a);` and `sub #1ns u1 (a);`, which Verilator reads and Icarus
  Verilog refuses with a syntax error: elaboration refuses both and says to
  write the value in parentheses, `#(W)`, as it refuses the package scope
  of a `ps_identifier` there, `sub #pk::P u1 (a);`, which both references
  refuse. A `min:typ:max` in parentheses, `sub #(1:2:3) u1 (a);`, which
  IEEE 1800 derives as an ordered value and IEEE 1364-2005 does not, both
  references refuse, and so does elaboration.
  `Instantiation::param_values` gives the values, and
  [`elaboration-coverage.md`](elaboration-coverage.md#where-the-references-disagree)
  records the disagreements.
- An attribute instance before a declaration at the start of the body of
  a task, a function or a named block belongs to the declaration: IEEE
  1364-2005 gives the port of a body and of a function's header an
  instance (A.2.6, A.2.7) and each block item declaration one (A.2.8),
  and so does IEEE 1800-2017 (A.2.6, A.2.7, A.2.8). The instance is kept
  inside the `BLOCK_ITEM` of its declaration, as one before a module item
  is kept inside its `MODULE_ITEM`, and one before the first statement of
  a body stays with the statement (IEEE 1364-2005 A.6.4; IEEE 1800-2017
  A.6.3). The references disagree: Icarus Verilog 13.0 reports a syntax
  error at the instance under `-g2005` and under `-g2012`, and Verilator
  5.054 reads it as 1364-2005 and as 1800-2017. This parser reads it, as
  the grammar does, and records the disagreement here and in
  [`elaboration-coverage.md`](elaboration-coverage.md).
- A `const ref` port is declared in the body of a task or a function as
  `input`, `output`, `inout` and `ref` are, after any attribute instances:
  `tf_port_direction ::= port_direction | const ref`, and
  `tf_port_declaration ::= { attribute_instance } tf_port_direction [ var ]
  data_type_or_implicit list_of_tf_variable_identifiers ;` (IEEE 1800-2017
  A.2.7). So `const ref int r;` there is a `TF_PORT` whose `is_const` is
  set and whose direction is `ref`, and the declarations after it are read.
  A `begin`/`end` block takes block item declarations alone, and none of
  them declares a port (A.2.8, A.6.3 `seq_block`), so the same line there
  is still an error, `expected a data type` at the `ref`; both references
  refuse it with a syntax error. They disagree on the port of a subroutine:
  Icarus Verilog 13.0 reports a syntax error at the declaration under
  `-g2012`, and Verilator 5.054 reads it. This parser reads it, as the
  grammar does, and records the disagreement here.
- A single-line block comment before an operand, as in
  `` `default_nettype /* strict */ none ``, is white space inside the
  directive (§3.2). A comment after the last operand is a separate trivia
  token. A `//` comment hides the rest of its line. A block comment may span
  lines and source resumes after `*/`. An unterminated comment is reported
  where it opens. In `` `timescale 1ns/1ps /* a */ module m; endmodule ``,
  Icarus Verilog 13.0 and iapyx read the module. Verilator 5.054 reports a
  precision syntax error, as it does without the comment. The
  [directive comparison](elaboration-coverage/disagreements/1460-directive-boundaries.md)
  also covers the legacy decay time, strength and delay mode directives.
  A comment cannot supply the slash missing in `` `timescale 1ns/*c*/1ps ``.
- A `` `define `` body is the exception: a comment in it is replaced by a
  space and the body continues, so the token covers the whole comment, even
  across lines. Icarus Verilog 13.0 rejects a macro body whose comment
  crosses a line ("Unterminated comment in define") and Verilator accepts
  it. This parser accepts it, as Verilator does, rather than reject input a
  reference takes; the standard's text on macro bodies does not settle it,
  and the case is recorded here as an open disagreement.
- A design element without its closing keyword holds the directives before
  the token where the parser ends it, since no keyword has closed it there.
  In `` module m; `resetall primitive ``, the `MODULE_DECL` node ends after
  the directive. Once closed, an element holds no directive that follows it.
- Every directive is trivia but one that changes the language:
  `` `begin_keywords `` and `` `end_keywords `` are read by the lexer for
  the keyword set they open and close, and stay in the tree as trivia.
- A module header's ANSI list declares several ports with one direction
  in Verilog-2005 as well (§12.3.3, A.1.3 `list_of_port_declarations`):
  `module m(input a, b, output y);` gives `a`, `b` and `y` each a
  `PORT_DECL` with a `DECL_ITEM`, the shape IEEE 1800 gives them. The
  names after the first carry no direction of their own:
  `PortDecl::direction` reports the keyword written, and the declaration
  before supplies the rest. Only an output variable may have an initializer,
  including on a later name in `output reg a, b = 1`. A non-ANSI header
  such as `module m(a, b, y);` keeps its `PORT` nodes. Icarus Verilog 13.0
  (`-g2005`) and Verilator 5.054 (`--lint-only --language 1364-2005`)
  accept the inherited `output reg` initializer and refuse an `inout`
  initializer. Verilator also accepts initializers on inputs and output
  nets in this mode. Icarus rejects them. The parser retains the named-type
  extension accepted by Icarus, including `output logic a, b = 1`.
  Verilator requires a declared type for `logic` in Verilog-2005 mode.
- A comma stands between two elements of a header's parameter port list
  and none follows the last (IEEE 1364-2005 A.1.3
  `module_parameter_port_list`, IEEE 1800-2017 A.1.3
  `parameter_port_list`), so `module m #(parameter N = 2,)();` is an error
  at the `)` in both languages, and so is the same comma in the header of
  an interface, a program or a class. Icarus Verilog 13.0 (`-g2005`,
  `-g2012`) and Verilator 5.054 (`--lint-only`, with `--language
  1364-2005` for Verilog-2005) refuse it in a module header in both
  languages and in an interface and a class header, Verilator at the `)`.
  The empty list `#()` parses in SystemVerilog and is an error at the `)`
  in Verilog-2005: IEEE 1800-2017 A.1.3 has `#( )` as a
  `parameter_port_list`, and the `module_parameter_port_list` of IEEE
  1364-2005 A.1.3 has no empty form. On `module m #()(); endmodule` the
  references part: Verilator accepts it in both languages and Icarus
  Verilog reports a syntax error in both.

## Forms of IEEE 1800 that look like gaps

- A type that is one keyword, `logic`, `int` or `string`, is laid out in a
  declaration as Verilog-2005 lays out `reg`: the keyword, its signing
  and its packed dimensions directly in the declaration, so the view that
  reads a `reg` declaration reads it too. Every other type, a struct, a
  union, an enum, a type named by an identifier or `type ( expression )`,
  is a `DATA_TYPE` node with its packed dimensions, and the view looks
  through it: `VarDecl::range` finds a range in either layout.
- `event` is a data type (§A.2.2.1 lists it among the alternatives of
  `data_type`), the keyword alone, with no signing and no packed dimension
  (§15.5): `typedef event ev_t;` is a `TYPEDEF_DECL` whose type is the
  keyword and not a forward declaration, and a port takes it as its type,
  `input event ev`. A declaration of an event keeps its own node,
  `EVENT_DECL`. The references disagree: Verilator 5.054 accepts
  `typedef event ev_t;` (`--lint-only --timing -Wno-fatal`) and Icarus
  Verilog 13.0 refuses it (`-g2012`, "Syntax error in typedef clause").
  This parser reads it, as the standard does, and records the
  disagreement here.
- The dimensions after a declared name are `UNPACKED_DIMENSION` nodes,
  `[3:0]`, `[4]`, the `[]` of a dynamic array, the `[$]` and `[$:n]` of a
  queue and the `[*]` or `[type]` of an associative array, where
  Verilog-2005 has a `SELECT`. The declaration of each parses; what the
  arrays do is a later stage.
- An identifier at the start of an item names a declaration, a statement
  or an instantiation, and the token after its name and its balanced
  brackets decides: a name makes a declaration (`my_t [3:0] x;`,
  `pkg::t x;`), a `#` or a `(` an instantiation (`mod u (a)`,
  `pkg::mod #(.W(1)) u ()`), an operator a statement (`x[3] = 1;`). In
  a port list, `bus p`, `bus.slave p` and `interface p` can declare
  interface ports (§A.1.3). In `input logic a, b [2], c = 1`, the
  three ports share a direction and type. Each port keeps its own
  dimensions and default in its declaration.
- `var` may stand without a data type (§A.2.1.1 `var_data_type`): `var v;`
  declares `v` with the implicit type, a `VAR_DECL` whose `data_type` and
  `range` are none, and `var T w;` keeps `T` as the type of `w`. Without
  `var` a declaration names its type, and the header of a `for` names one
  after `var` (§12.7.1): `const c = 1;` and `for (var i = 0; ...)` are
  reported. Both references read it so: Icarus Verilog 13.0 (`-g2012`) and
  Verilator 5.054 (`--lint-only --timing -Wno-fatal`) accept `var v;` and
  `var w = 1;`, and refuse the other two.
- `randsequence` writes its parentheses even where it names no production:
  `randsequence ( [ production_identifier ] ) production { production } endsequence`
  (§18.17). Three transcriptions of Annex A were read for this, the grammar
  of Verible at `33ddf69` and the parser of slang at `f4450d0`
  ([`sources.md`](sources.md)), and Verilator 5.054, which refuses
  `randsequence main : ...` ("expecting '('") and accepts the empty selector
  in `randsequence() main : {}; endsequence`.
  This parser reports the missing parentheses once, at the name of the
  first production, and still reads the productions. An empty body is
  reported at `endsequence`. Statements in a production stand in braces.
  The parser reports a bare `begin ... end` block once and resumes at the
  next production. Verilator also refuses the bare block.
  Icarus Verilog 13.0 reads no `randsequence` at all.
- A modport port may name a clocking block: `modport m (clocking cb)`
  (§A.2.9 `modport_clocking_declaration ::= clocking clocking_identifier`).
  The `MODPORT_PORT` keeps the keyword and the name of the block, and
  `ModportPort::is_clocking` tells it from the other ports; the block
  itself is read as a clocking declaration (§14). Verilator 5.054 accepts the modport
  (`--lint-only --timing -Wno-fatal`) and Icarus Verilog 13.0 does not
  support it (`-g2012`: "modport clocking declaration is not yet
  supported"), so Verilator is the oracle for this form. A port that is a
  bare name, `modport m (cb)`, is not in the grammar; Verilator 5.054
  takes it and Icarus Verilog 13.0 refuses it, and this parser reads it
  as Verilator does.
- `inside` and `matches` bind with the relational operators (Table 11-5),
  and what follows `matches` is a pattern, which binds as one operand:
  `a matches b ? x : y` is `(a matches b) ? x : y`. A pattern that is a
  constant expression ends at the `:` of its case arm.
- `&&&` is one token in both languages, as both references read it: the
  condition of a timing check event in IEEE 1364 (§A.7.5.2), a
  `TIMING_CONDITION` node in `$setup(d, posedge clk &&& en, 1)`, and the
  guard of a pattern in IEEE 1800. In a conditional predicate (§12.4),
  the header of an `if` and the condition of `?:`, each term after the
  first is a `PATTERN_GUARD` and is a whole expression, so
  `a matches p &&& b || c` guards with `b || c`, and `a &&& b &&& c`
  is a `COND_PREDICATE` of three terms. In `if (a ? b : c &&& d)` the
  first term is `a ? b : c`. In `if (a &&& b -> c)` the second is
  `b -> c`. The guard of a `matches` is read
  to the next `&&&`, and `MatchesExpr::guards` gives them all; it is
  evaluated only when the pattern matched. `a matches p && &b`, with a
  space, is the operator `&&` with a reduction. In a `case ... matches`
  arm (§12.6.1) the guard is read to the `:` of its arm. Elsewhere `&&&`
  is no expression: both references refuse `x &&& y`. Verilator 5.054
  reads the token and reports the expression unsupported; in a case arm
  it refuses the guard ("unexpected `&&&`"), which A.6.7.1 allows.
  Icarus Verilog 13.0 reads `&&&` in a timing check in `-g2005` and
  `-g2012`, and neither `matches` nor tagged unions.
- `const' ( expression )` is a cast whose type is `const` (§6.24): a
  `CAST_EXPR` whose type text is `const`. `const signed'(x)` is no cast
  of A.8.1. Verilator 5.054 accepts the constant cast; Icarus Verilog
  13.0 reports a syntax error on it, and both reject `const signed'`.
- `tagged member [expression]` (§11.9) takes its payload bare, in
  parentheses or as an assignment pattern, each an expression child of
  the `TAGGED_EXPR`, the parentheses the payload's own; a tagged pattern
  under `matches` keeps its pattern. Neither reference reads tagged
  unions: Icarus Verilog 13.0 reports a syntax error and Verilator 5.054
  reports them unsupported, so the standard alone decides the tree.
- `wait_order ( event {, event} ) statement [else statement]` (§15.5.4)
  is a `WAIT_ORDER_STMT` whose events are `PATH_EXPR` nodes; the
  statement before `else` and the one after it are the two statements
  the view gives. An empty action is the null statement, as an empty
  branch of an `if` is, and it ends the statement: in
  `if (en) wait_order(a, b); else x = 1;` the `else` is the `if`'s. An
  event path may start at `$root` and select an instance, as in
  `$root.top.u[0].ready`, or open with the `package_scope` of the
  compilation unit, as in `-> $unit::e;` (§3.12.1). Verilator 5.054
  reports `wait_order` unsupported. Icarus Verilog 13.0 reports a syntax
  error.
- The key of an assignment pattern's element is found by a bounded look
  ahead: a `:` before the next `,` or `}` at the element's depth that is
  not the `:` of a conditional operator. The look ahead stops after 256
  tokens, so an element never scans the rest of the file.
- The built-in array methods `unique`, `and`, `or` and `xor` take keyword
  spellings after a dot (§7.12, A.8.2). Other method names such as `sum`
  are identifiers. A user-defined member whose name is a reserved word
  uses an escaped identifier, as in `obj.\if ()`.
- A `;` alone is an item of a body, as tools read a `;` after `end`
  (`initial begin ... end;`).
- `typedef name;` and `typedef struct name;` are forward declarations
  (§6.18): the first a `TYPEDEF_DECL` with a name and no type, the second
  a type whose struct has no members. Only a `typedef` makes one, with the
  keyword alone: elsewhere, and after `packed`, a struct, a union or an
  enum without its braces is an error, as are empty braces and a comma
  after the last name of an enum (§A.2.2.1). Both references refuse each
  of these.
- A concatenation and a replication may carry one select, `{b, c}[9:6]`
  (Annex A.8.1; §11.4.12). A second is a syntax error at its bracket, and
  a concatenation that stands as an lvalue carries none (A.8.3): the
  bracket is left for the assignment to report. In `{2{a,b}}[3:0]` the select
  applies to the whole replication. In `{2{{a,b}[3:0]}}` it applies to an
  operand. A bracket between the closing braces of `{2{a,b}}` is a syntax
  error, as is a select after the repeated list in an assignment pattern or
  after the braced list of port references in a module header. Verilator
  5.054 diagnoses these brackets. Icarus Verilog 13.0 reports a syntax
  error at every select after a concatenation. An empty concatenation `{}`
  is the empty queue or string (§5.11).
- A member, a method call or a select may follow the argument list of a
  call, `make().x`, `u.f(1).g()` and `f()[3:0]` (Annex A.8.1). Each is a
  node whose first child is the expression it applies to, the call or the
  suffix before it, so a chain nests to the left: a `MEMBER_EXPR` holds the
  receiver, the `.` and the `PATH_NAME` of the member, with an `ARG_LIST`
  and a `with` clause when the member is called, and a `SELECT_EXPR` holds
  the receiver and its `SELECT`. In `u.f(1).g()` the receiver is the `CALL`
  of `u.f(1)`, so the result of the call is the object of `g()`, and
  `f(1)[3:0].x` is a member of a select of a call. `MemberExpr::receiver`,
  `MemberExpr::name`, `MemberExpr::args`, `SelectExpr::receiver` and
  `SelectExpr::select` read them. A call result and a select of that
  result are values, and a write to one is an error in both languages
  (A.8.5). A write through a returned handle can target a
  property, as in `make().x[0] = 1`. An attribute instance may stand
  before the argument list of a method (A.8.2), and the chain goes on
  after a `with` clause. A repetition of a sequence, `f(1)[*2]`, is not
  a select. In a sequence, a method called on the result of a call is a
  match item,
  `SequenceMatchItem::Member`, and a select of the result is not one. A
  suffix is read after an argument list that closed: the `[` an argument
  left open is not a select of the result. IEEE 1364-2005 has none of the
  readings: read as Verilog-2005, the `.` and the `[` are errors where
  they stand. The references part on the forms: Verilator 5.054 lints each
  probe of `POST_CALL_PROBES` in
  [`tests/conformance.rs`](../iapyx-syntax/tests/conformance.rs) without
  an error, and Icarus Verilog 13.0 reports a syntax error at each, so
  Verilator is the reference for them, and
  `tests/conformance.rs::every_probe_of_a_suffix_after_a_call_is_read_as_the_references_part`
  holds both to that verdict. The name resolver reads the member in the
  type the function returns
  ([`name-resolution-coverage.md`](name-resolution-coverage.md)), and the
  typing and the elaboration report the expression as one they do not
  read.
- A member or a method call may follow a parenthesized expression, `(v).a`,
  `((v)).b`, `(arr[0]).a`, `(c).m()` and `(make()).x`, and a cast,
  `s_t'(y).a` and `(s_t'(y)).a`: the parentheses are the expression they
  enclose, and the cast has the type written before its apostrophe (§6.24).
  The node is the one a suffix after a call is, a `MEMBER_EXPR` whose first
  child is the `PAREN_EXPR` or the `CAST_EXPR` it applies to, and a chain
  nests to the left from there: in `(c).f(1).g()` the result of `(c).f(1)`
  is the receiver of `g()`. The first suffix is a member: a select is not
  read after a parenthesized expression or after a cast, `(v)[3:0]` and
  `s_t'(y)[3:0]`, as neither reference reads one. Nor is a member read
  after a sequence in parentheses, `(a ##1 b).matched`. In a sequence, a
  method called through parentheses is a match item. The references part on
  the forms as they do on the suffixes of a call: Verilator 5.054 lints each
  probe of `PAREN_AND_CAST_PROBES` without a syntax error, reading
  `s_t'(y).a` as a member of the cast's type and refusing `s_t'(y).nope`
  after parsing, and Icarus Verilog 13.0 reports a syntax error at each, so
  `tests/conformance.rs::every_probe_of_a_member_after_parentheses_or_a_cast_is_read_as_the_references_part`
  holds both to that verdict. Verilator 5.054 refuses a member after a cast
  to a built-in type, `int'(y).a`, and after a parenthesized operator
  expression, `(v + v).a`, which this parser reads into the same node; the
  name resolver reports the one and has no type for the other. Read as
  Verilog-2005, the `.` after the parentheses and the `'` of the cast are
  errors where they stand.
- `(lvalue = expression)` and `(lvalue += expression)` are assignments
  within an expression, in parentheses (§11.3.6).
- A statement cannot open with `(` and assign. The left-hand side of an
  assignment is a `variable_lvalue` (A.8.5): an identifier with its
  selects, a braced list, an assignment pattern or a streaming
  concatenation, never an expression in parentheses nor a member of one.
  So `(a) = 1;` is no `blocking_assignment` (A.6.2), and neither are
  `(a) <= 1;` and `(a) += 1;` nor `(a)++;`, an `inc_or_dec_expression`
  (§11.4.1) that A.6.2 admits as a `blocking_assignment` over a
  `variable_lvalue`, nor `(v).a = 1;` and `(make()).x = 1;`. This parser
  reports `a parenthesized expression is not a left-hand side` for a
  bare parenthesized target in either dialect. For a member of that target,
  IEEE 1800 reports `a member of a parenthesized expression is not a
  left-hand side`; Verilog-2005 reports an unexpected opening parenthesis.
  The references agree on a bare parenthesized target: Verilator 5.054
  refuses each form at its operator ("syntax error, unexpected `=`") and
  so does Icarus Verilog 13.0 (`-g2012`). For a member of that target,
  the references part: Verilator 5.054 reads
  `(v).a = 1;` and `(make()).x = 1;`, the latter up to the member the
  struct does not have ("Member 'x' not found in structure"), and
  `(make()).a = 1;` with a member it has without a diagnostic, while
  Icarus Verilog 13.0 reports a syntax error at each. The standard
  decides: a member after the parentheses makes the expression no
  `variable_lvalue`, so these forms stay unread. The `primary` row in the
  coverage table records support for member access in expressions. Its
  `blocking_assignment` row lists the statement forms and the verdicts of
  the references ([grammar-coverage.md](grammar-coverage.md)).
- A method called on a receiver in parentheses is a subroutine call
  statement of §13, a `subroutine_call_statement` (A.6.9) whose
  `method_call` takes the parenthesized expression for its
  `method_call_root` (A.8.2, A.8.4). So `(c).m();` is read at the start
  of a statement as a statement that starts with a name is: a
  `TASK_ENABLE` whose call is the `MEMBER_EXPR` the parentheses are the
  receiver of, the node `(c).m()` is in an expression. The argument list
  of a method call is optional (A.8.2), so `(c).m;` is read the same way,
  and `(v).a;` with it: syntax does not tell a method from a member that
  is none, which is decided after parsing, as it is for `c.m;`. A member
  chain that is neither called to its `;` nor assigned to keeps what a
  statement that starts with a name reports: `(c).m() + 1;` reports the
  missing `;`, as `c.m() + 1;` does. A select can supply the receiver in
  `(b).xs[0].m();`. If the select ends the statement, as in
  `(c).m()[0];`, the parser reports the select at the semicolon.
  The references part on the form as they do on a member after parentheses
  in an expression: Verilator 5.054
  reads `(c).m();`, `(c).m;`, `((c)).m();`, `(make()).m();` and
  `(c).randomize() with { ... };`, and parses `(v).a;` as the call of a
  member that is no method, refusing it after parsing; Icarus Verilog
  13.0 reports a syntax error at the `(` of each. A conditional expression
  in parentheses also supplies a `primary`, so this parser reads
  `(p ? c : d).m();`. Verilator 5.054 rejects the conditional when
  resolving the member, and Icarus Verilog 13.0 reports a syntax error.
  A parenthesized `mintypmax_expression` is also a `primary` (A.8.4),
  so `(a:b:c).m();` is read with a `MIN_TYP_MAX` inside the receiver.
  Verilator 5.054 reads it and warns that it selects the typical arm;
  Icarus Verilog 13.0 reports a syntax error.
  Read as Verilog-2005, which has no member access, `(c).m();` is reported as
  `expected a statement, found `(``.
- Two transcriptions of Annex A were read for this, the grammar of slang at
  `d958dd0` and the grammar of Verible at `18044dc`
  ([`sources.md`](sources.md)): the first gives
  `method_call_root ::= primary | implicit_class_handle` with the argument
  list optional in `method_call_body`, and derives no left-hand side in
  parentheses; the second derives none of the assignment forms, its
  left-hand side being a name with extensions, a braced list, an
  assignment pattern or a streaming concatenation. An assignment to a
  parenthesized target or its member is reported once at the opening parenthesis.
  Its error node is flat and includes the terminating semicolon, even when
  an inline constraint contains semicolons of its own.
  A missing terminator leaves an enclosing `else` for the conditional.
  A bare `(a);` reports `a parenthesized expression is not a statement`.
- A checker (§17, §A.1.5) is a `CHECKER_DECL` at compilation-unit scope or
  in a module body. The form is
  `checker name [ ( ports ) ] ; { item } endchecker [: name]`.
  Each `TF_PORT` takes attributes, an optional `input` or `output`
  direction, a `property_formal_type` (`data_type_or_implicit`,
  `sequence`, `property` or `untyped`), and an optional event, sequence
  or property default. Use
  `CheckerDecl::ports` and `TfPort::default_value` to reach the defaults.
  An event default is an `EVENT_EXPR`. The parser reports a trailing
  comma and preserves a missing name on an attributed port.
  `CheckerDecl::name` and `CheckerDecl::end_label` give the declaration
  name and optional end label.
- The body follows `checker_or_generate_item` (§A.1.8). Each item is a
  `CHECKER_ITEM` with a `CheckerItem::kind`, including empty items,
  declarations, `initial`, `always` and `final` processes, continuous
  assignments, concurrent assertions and named checker instances. The
  parser accepts `default disable iff rst;` and
  `default disable iff (rst);`. Deferred immediate assertions can use
  `#0` or `final`. A checker's generate regions, loops and branches use
  the same grammar as its body, including `rand` declarations and
  elaboration system tasks such as `$info`. The parser diagnoses a task
  declaration, a parameter declaration, a net declaration, a `randc`
  qualifier and a checker parameter port list, and recovers at the
  following item.
- Icarus Verilog 13.0 reports a syntax error on every checker probe.
  Verilator 5.054 accepts the process, continuous assignment and
  unparenthesized default-disable examples. It reports syntax errors
  for an edge-event port default and for instantiating a checker within
  another checker. Its unsupported-feature diagnostics include checker
  declarations below compilation-unit scope, `sequence` and `property`
  ports, other port defaults, `rand` declarations, `nettype`
  declarations and nested checker declarations.
- A class declaration can specify its lifetime before the name, as in
  `class automatic C` or `class static C`.
- A method may be declared outside its class, `function void C::m()`, and
  the name keeps its scope in one `NAME` node; a constructor is `function
  new`, and its label after `endfunction` may be `new` (§8.7, §8.24). A
  method qualified with `extern` or `pure` is a prototype that ends at
  the `;` of its header; any other method has a body, which `endfunction`
  or `endtask` closes, even when it is empty.
- Parameterized class types and virtual interface types have a
  `CLASS_TYPE` node inside the declaration's `DATA_TYPE`. A type argument
  can be named, as in `Box#(.T(int))`, or include packed dimensions, as
  in `Box#(logic [7:0])`. A specialized class can itself be a type
  argument, as in `Box#(pkg::Inner#(bit))`. A specialization can qualify
  another name, as in `Box#(int)::value_t`. `ClassType::name` returns the last segment,
  and `ClassType::modport` returns `rd` for `virtual bus#(4).rd`.
- The lexer reads `|=>` as `|` then `=>`, `|->` as `|` then `->`, and
  `##`, `#-#` and `#=#` as the tokens they are made of; the parser reads
  each as one property operator. The nonblocking event trigger `->>` is
  likewise `->` then `>` (§15.5.1). Its `EVENT_TRIGGER` node includes
  any delay or event control before the target, as in `->> #2 ready;`.
  For the `#1step` input skew of a
  clocking block, `CLOCKING_SKEW` holds `DELAY_CONTROL` for `#1` and
  the identifier token `step` (§14.4).
- IEEE 1800-2017 §A.2.10 requires a sequence on the left of `|->`,
  `|=>`, `#-#` and `#=#`. The parser accepts `a and b |-> b` and
  `(a ##1 b) |-> b`. It reports `expected a sequence operand, found a property`
  for `not a |-> b`, `(not a) |-> b` and `strong(a) |-> b`.
  Verilator 5.054 (`--lint-only --timing -Wno-fatal`) accepts both
  `not` forms and both sequence antecedents without diagnostics. It
  accepts `strong(a)` as a complete property and reports a syntax error
  at `|->` in `strong(a) |-> b`.
  Icarus Verilog 13.0 (`-g2012 -tnull`) reports a syntax error in the
  module's property declaration even for the valid control `a |-> b`.
- Value and type parameters in module and class headers may omit their
  defaults, as in `#(int N, type T)`. Body declarations require defaults.
  A comma can continue a list of type parameters, as in `#(type T = int,
  U = T)`, or introduce a value parameter with its own data type, as in
  `#(type T = int, T N = 4)`.
- `default clocking cb;` is a reference to a clocking block and ends at
  the semicolon. A clocking block ends at `endclocking` (§14).
- A clocking drive can place a cycle delay before the statement or after
  `<=` (§A.6.2, §14.13). In `cb.b <= ##n (a ^ b);`,
  `NonblockingAssign::control` contains the `CYCLE_DELAY` for `##n` and
  `NonblockingAssign::value` gives `(a ^ b)`.
- Property and sequence ports can carry attributes and `local`.
  IEEE 1800 §A.2.10 allows `input` after `local` on a property port and
  `input`, `inout` or `output` on a sequence port. `ArgList::ports` gives
  these declarations as `TfPort` nodes with `is_local` and `direction`
  accessors.
- A module's `default disable iff (rst);` is an `Item::DefaultDisable`.
  `DefaultDisableDecl::condition` returns its condition (§16.15).
- The header of a `for` may declare several variables, each with its own
  type: `for (int i = 0, bit c = 1; ...)` (§A.6.8). Each declaration is a
  `VAR_DECL` child of the `FOR_SPEC`, with the comma between two of them
  between their nodes. After a comma, a data type of §A.2.2.1 with the
  declared name after it starts the next declaration, with `var` or
  without it: a type named by an identifier, `word_t k = 2`,
  `pkg::t k = 2`, `C#(int)::t k = 2`, a `type(...)`, a struct, a union or
  an enum, as a type that is one keyword does. A name alone is the next
  variable of the declaration before it, so
  `int i = 0, j = 1, word_t k = 2, m = 3, bit c = 1` is three declarations
  of two, two and one variables. The same types start the first
  declaration. A variable of a header takes no dimension after its name:
  `word_t k[2] = src` is one error at the `[`, which both references
  refuse too, and an array is declared with a type named by a typedef. The
  dimension is still read, as an `UNPACKED_DIMENSION` of the name. Each
  variable requires its initializer: `int i = 0, word_t k` is one error at
  `k`, and the names after it are read. The parser reports it, so a loop
  that is never lowered, as in a constant function or in a generate branch
  that is not taken, has the error too.
  The initialization either assigns or declares: a
  declaration after an assignment, `i = 0, word_t k = 2`, is one error
  where the declaration starts, and is read as an `ERROR` node.
  Verilator 5.054 reads the header forms as written; it also reads a
  declaration after an assignment, which Annex A.6.8 does not derive.
  Icarus Verilog 13.0 refuses every header that declares more than one
  variable. The records are
  [a second type](elaboration-coverage/disagreements/1510-a-second-type-in-a-for-header.md)
  and
  [a declaration after an assignment](elaboration-coverage/disagreements/1510-a-declaration-after-an-assignment-in-a-for-header.md).
- A covergroup's items stand between its header's `;` and `endgroup`.
  For `int pa: coverpoint a;`, `CoverpointDecl::data_type` gives `int`
  and `CoverpointDecl::label` gives `pa`. A cross bin's `with` filter
  follows the `intersect` range list (§19).
  For `ab: cross pa, pb;`, `CrossDecl::label` gives `ab` and
  `CrossDecl::identifiers` gives `pa` and `pb` (§19).
- In `randomize() with (x, y) { x < y; }`, the `WITH_CLAUSE` holds the
  names `x` and `y` and the `CONSTRAINT_BLOCK` (§18.7).

## Evidence from the suite

The conformance test requires every file that Icarus Verilog parses with
`-g2005`, not only the ones it accepts: the oracle's exit status counts the
errors of every stage alike, so the test reads the stage from stderr, and a
file the oracle refuses at elaboration only, for an unknown module type,
must parse. Ten such files are SystemVerilog that the oracle reads as
Verilog-2005, and the test lists them. At the pinned revision the suite
holds no module instance array, `pulsestyle_*`, `showcancelled` or polarity
operator of an edge-sensitive path outside the directories the test
excludes, so those forms above are covered by `tests/syntax.rs` alone: they
were found by probing, not by the suite.

Read as IEEE 1800, the measure is the same with both references. The
test `every_systemverilog_test_of_the_covered_directories_parses` takes
the directories of the suite whose subject the parser reads (its
`SV_SCOPE`: the chapters on lexical conventions, data types, aggregate
data types, processes, assignment statements, expressions, procedural
statements, tasks and functions, the system tasks, module definitions,
interfaces and packages, and the `generic` directories that are not
about classes) and runs two references on each test: Icarus Verilog with
`-g2012`, the mode `tools/conformance/conformance` runs it in, and
Verilator with `--lint-only --timing -Wno-fatal`, the preset's flags
without the build. A file is parsed by a reference when that reference
reports no syntax error in it; an elaboration error, an unsupported
construct or a type error comes after a parse that succeeded. Icarus
Verilog refuses many legal constructs of IEEE 1800 for their syntax, so
a file either reference parses is required, and a test that declares
itself illegal (`:should_fail_because:`) is not. A file that a reference
parses and this parser rejects goes into the test's `SV_DEFERRED` with
the construct it uses, and the test reports an entry whose file no
longer needs it; at the pinned revision the list is empty. The numbers
are in the crate's README.

The suite holds no chapter for checkers (§17). `CHECKER_PROBES` in
`tests/conformance.rs` checks 26 fixtures directly against both versions
in `tools/oracle/pins.toml`. All 26 parse here. Icarus Verilog 13.0
reports syntax errors on all 26. Verilator 5.054 accepts 16, reports
eight unsupported features after parsing, and rejects two for syntax.
The test reports each verdict and fails if a required simulator cannot
run or reports a version that differs from its pin.

## Growing into SystemVerilog

- Every token and keyword is a variant of `SyntaxKind`, and the keyword
  tables are two functions, one per standard, so a SystemVerilog keyword
  is a new variant and never a change of shape. The SystemVerilog
  keywords are plain identifiers to the Verilog-2005 lexer, as
  Verilog-2005 requires.
- Nodes follow the productions of Annex A; a SystemVerilog production
  that matches a Verilog-2005 one reuses its node kind, an interface's
  header is a `MODULE_HEADER` and its body's items are `MODULE_ITEM`s,
  and a new production gets a new one, listed in `syntax_kind.rs` after
  the Verilog-2005 ones.
- Icarus Verilog reads a few SystemVerilog constructs in its
  Verilog-2005 mode, and the conformance set defined by it contains them.
  The parser reads them too, as the same tree a SystemVerilog parser
  would give: a variable type named by an identifier (`logic a;`), the
  unbased literals `'0` `'1` `'x` `'z`, the compound assignments, the
  `.*` port connection, and a `parameter` inside a block.
- What is read of IEEE 1800 and what is not is tracked by grammar
  section in [grammar-coverage.md](grammar-coverage.md), with a test
  that keeps the table true. No construct of the verification half is
  left unread as a whole; what is not read of it is named by its row.

## Measuring

`cargo bench -p iapyx-syntax --bench throughput` parses a synthetic
netlist the bench generates, 20 001 modules and 220 024 lines, and prints
the lexer and the parser's throughput with the machine and the compiler.
`IAPYX_SYNTAX_BENCH_MODULES` changes the size. The record is in the
crate's README, under the rules of [benchmarks.md](benchmarks.md).
