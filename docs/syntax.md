# The syntax tree

The design note for `iapyx-syntax`: how source text becomes a tree, what
the tree keeps, how it is read, and how it grows into SystemVerilog. The
crate's own README holds the measurements; this note holds the design.

## Layers

| Layer | Module | What it does |
|---|---|---|
| Text | `text` | Byte offsets, ranges, and the line and column of an offset. |
| Kinds | `syntax_kind` | One variant per token, keyword, trivia and node of IEEE 1364-2005. |
| Lexer | `lexer` | Source text to tokens and trivia, losslessly (clause 2). |
| Green tree | `green` | The immutable, position-independent tree: kinds and lengths. |
| Cursor | `syntax` | `SyntaxNode`, `SyntaxToken` and their iterators over a green tree. |
| Parser | `parser` | Recursive descent over the grammar of Annex A, with recovery. |
| Typed view | `ast` | Wrappers that cast a node of one kind and give its parts by role. |
| Diagnostics | `diagnostics` | A message with a range, rendered with file, line and column. |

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

- A compiler directive (§19) is trivia. `` `define `` keeps the rest of
  its line, with the line continuations its body may carry.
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
the parser never skips a good item while recovering from a bad one. A
statement header that fails (`if (a = 1;`) does not parse a body. An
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
- A configuration's `use` clause ends in the keyword `config` after a
  colon (`use lib.cell:config`, A.1.5), never a name after it. `cell` is a
  keyword (Annex B), so `use lib.cell` names no cell and is reported.

- A module instance array needs no parameter override: `DFF u[7:0] (...)`
  is an instance (A.4.1 `name_of_instance`), while `logic b [3:0];` stays
  a declaration; the token after the balanced ranges decides.
- `pulsestyle_onevent`, `pulsestyle_ondetect`, `showcancelled` and
  `noshowcancelled` are specify items (A.7.1) over a list of output
  terminals.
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
  begins `PATHPULSE$` and whose value stands in parentheses takes one or
  two limits, `PulseControl::reject_limit` and `PulseControl::error_limit`;
  `PATHPULSE$ = 1` is an ordinary specparam, as the grammar reads it. A
  limit is a `constant_mintypmax_expression`, and here the references
  disagree: Icarus Verilog 13.0 reports a syntax error for
  `PATHPULSE$ = (1:2:3, 4:5:6);` and Verilator 5.054 accepts it. This
  parser accepts it, as the standard does, and records the disagreement
  here.
- A block comment on a compiler-directive line ends the directive's
  arguments for `` `timescale ``, `` `include ``, `` `ifdef `` and the rest
  (§19.3.1). The comment is its own trivia token, so it may span lines, an
  unterminated one is reported like any other, and the text after its `*/`
  is source. Both references accept a multi-line comment there and find
  the module that follows it. For a single-line comment before code on the
  same line, `` `timescale 1ns/1ps /* a */ module m; endmodule ``, they
  disagree: Icarus Verilog 13.0 accepts it and Verilator rejects it
  ("`timescale timeprecision syntax error"). This parser accepts it, as
  Icarus does, rather than swallow the module silently; the standard does
  not settle it. A comment between a directive's own arguments
  (`` `timescale 1ns/*c*/1ps ``) is therefore reported, not accepted.
- A `` `define `` body is the exception: a comment in it is replaced by a
  space and the body continues, so the token covers the whole comment, even
  across lines. Icarus Verilog 13.0 rejects a macro body whose comment
  crosses a line ("Unterminated comment in define") and Verilator accepts
  it. This parser accepts it, as Verilator does, rather than reject input a
  reference takes; the standard's text on macro bodies does not settle it,
  and the case is recorded here as an open disagreement.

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

## Growing into SystemVerilog

- Every token and keyword is a variant of `SyntaxKind`, and the keyword
  table is one function, so a SystemVerilog keyword is a new variant and
  never a change of shape. The SystemVerilog keywords are plain
  identifiers here, as Verilog-2005 requires.
- Nodes follow the productions of Annex A; a SystemVerilog production
  that matches a Verilog-2005 one reuses its node kind, and a new
  production gets a new one.
- Icarus Verilog reads a few SystemVerilog constructs in its
  Verilog-2005 mode, and the conformance set defined by it contains them.
  The parser reads them too, as the same tree a SystemVerilog parser
  would give: a variable type named by an identifier (`logic a;`), the
  unbased literals `'0` `'1` `'x` `'z`, the compound assignments, the
  `.*` port connection, and a `parameter` inside a block.

## Measuring

`cargo bench -p iapyx-syntax --bench throughput` parses a synthetic
netlist the bench generates, 20 001 modules and 220 024 lines, and prints
the lexer and the parser's throughput with the machine and the compiler.
`IAPYX_SYNTAX_BENCH_MODULES` changes the size. The record is in the
crate's README, under the rules of [benchmarks.md](benchmarks.md).
