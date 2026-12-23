# iapyx-syntax

The parsing stage of [iapyx](https://github.com/2AMLogic/iapyx): a
hand-written lexer and recursive-descent parser for IEEE 1364-2005 Verilog
and for the synthesizable half of IEEE 1800 SystemVerilog, written from
the standards, that produces a lossless syntax tree with a typed view
over it. The design is in [`docs/syntax.md`](../docs/syntax.md), and
which productions are read is in
[`docs/grammar-coverage.md`](../docs/grammar-coverage.md).

## What it does

- **Verilog-2005, aimed at the whole of it**: every token of clause 2 and
  every keyword of Annex B, and the productions of Annex A from a module
  header's ANSI ports to specify blocks, user-defined primitives and
  configurations. Coverage is measured, not proved: it is the set of
  files the conformance test requires (see below), plus the forms listed
  in [`docs/syntax.md`](../docs/syntax.md). A production outside both may
  still be missing, and is reported as a diagnostic, not skipped.
- **SystemVerilog, the synthesizable half**: read by `parse_systemverilog`,
  with every keyword of IEEE 1800 and the productions it adds to Annex A
  for data types (the integer and real types, enums, structs, unions,
  typedefs, packed, unpacked, dynamic, associative and queue arrays),
  packages and imports, interfaces and modports, `always_comb`,
  `always_ff`, `always_latch` and `final`, the extended operators and
  assignment forms (`inside`, `matches`, casts, streaming concatenation,
  assignment patterns, `++` and `--`, the compound assignments), the new
  statements (`do`, `foreach`, `return`, `break`, `continue`,
  `wait_order`), tasks and functions with their new argument forms, and
  generate constructs in a body or a region. The verification half is
  read too, into nodes of its own kind: program blocks, classes with
  their methods, constructors, inheritance and parameter values,
  constraints and randomization (`randcase`, `randsequence`, `randomize
  ... with`), immediate and concurrent assertions with properties and
  sequences, clocking blocks and their statements, covergroups, checkers
  with their ports and items (§17), and `import`/`export "DPI-C"`.
  [`docs/grammar-coverage.md`](../docs/grammar-coverage.md) lists every
  section as done, partial or not started.
- **A lossless tree.** Every byte of the source is in exactly one token,
  white space, comments and compiler directives included; `tree.text()`
  is the source again.
- **A typed view.** [`ast`](module@ast) casts a node of one kind to a
  type and gives its parts by role: a module's header, ports and items, a
  declaration's names, an instantiation's connections, a statement's
  branches, a number's size, base and digits.
- **One reader of string escapes.** [`string`](module@string) reads a
  string literal's escape sequences into bytes (IEEE 1364-2005 §2.6.1;
  IEEE 1800-2017 §5.9), once for every stage that reads a literal: the
  typing layer, expression elaboration, the plan's constant evaluation and
  the preprocessor's `` `elsif `` expression. An escape neither standard
  defines is handed back, at its backslash, for the stage to report.
- **Recovery.** A bad construct is reported once, with its file, line and
  column, skipped to the next item or statement boundary, and the rest of
  the file is parsed: ten mistakes give ten diagnostics, and the good items
  around them are whole.
- **Text that was not preprocessed** still parses: a directive is trivia
  and a text macro substitution is an opaque item.

```
let parse = iapyx_syntax::parse("module m; wire w; endmodule\n");
assert!(parse.is_ok());
assert_eq!(parse.syntax().text(), "module m; wire w; endmodule\n");
let source = "module m; always_comb begin a = ~b; end endmodule";
assert!(!iapyx_syntax::parse(source).is_ok());
assert!(iapyx_syntax::parse_systemverilog(source).is_ok());
```

The language is chosen per call: `parse` and `lex` read Verilog-2005,
`parse_systemverilog` reads IEEE 1800, and `parse_in` and `lex_in` take
a `Language`. `cargo run -p iapyx-syntax --example sv -- FILE` parses a
file as SystemVerilog and prints each diagnostic.

## The tree

Three layers. The lexer gives tokens and trivia; the parser follows Annex
A and emits one node per production; a green tree stores kinds and
lengths only, so a cursor is a pointer, an offset and the source. Trivia
goes into the node that is open before the token it precedes, so a node
holds none of the white space before its first token: `NAME` is the name.

The tree is laid out so the SystemVerilog grammar of IEEE 1800 extends it
without a change of shape: every token and keyword is a variant, a new
keyword is a new variant, and a SystemVerilog production that matches a
Verilog-2005 one reuses its node kind, so an interface's header is a
`MODULE_HEADER` and its items are `MODULE_ITEM`s. A type that is one
keyword, `logic` or `int`, is laid out in a declaration as `reg` is; every
other type is a `DATA_TYPE` node, and the typed view finds both. Icarus
Verilog reads a few SystemVerilog constructs in its Verilog-2005 mode and
the Verilog-2005 conformance set below contains them; read as
Verilog-2005, the parser reads them into the same tree a SystemVerilog
parser would give: a variable type named by an identifier (`logic a;`),
the unbased literals `'0` `'1` `'x` `'z`, the compound assignments, the
`.*` port connection and a `parameter` inside a block.

## Conformance record

### IEEE 1364-2005

Run on 2026-12-23 by `cargo test -p iapyx-syntax --test conformance`,
which needs the pinned suite fetched (`tools/conformance/conformance
fetch`) and Icarus Verilog on `PATH`. The suite carries no Verilog-2005
tag, so the set is defined by the oracle: every test that Icarus Verilog
accepts with `-g2005` is a Verilog-2005 test the references accept, and so
is every test it parses and refuses later, at elaboration. The oracle's
exit status counts the errors of every stage alike, so the test reads the
stage from stderr. It also asserts the three bucket sizes below: a moved
pin that changes the set the oracle accepts, or the wording of a
diagnostic the stage is read from, fails the test instead of silently
shrinking the set required to parse.

- Icarus Verilog 13.0 (stable) (v13_0), the version `tools/oracle/pins.toml`
  pins, read as `-g2005`.
- 1016 tests in the suite (the `uvm` and `testbenches` directories
  excluded, as the runner excludes them for a missing library): 187
  accepted as Verilog-2005, 753 refused for syntax, 76 parsed and refused
  at elaboration.
- 256 are required to parse, the 187 accepted and 69 of the 76 refused at
  elaboration; 256 parsed, 0 failures. Four parse only after the oracle's
  preprocessor: two open a string in a text macro that the file closes
  after the substitution, and two carry their only content under an
  `ifdef` that is false. Three of the 69 write `assert #0 (...)`, an
  assertion the oracle reads as an instance of a primitive `assert` with a
  bare delay. This parser reads it the same way, though the grammar of IEEE
  1364-2005 does not derive it: a `udp_instance` has at least two terminals.
  The parser counts them only where the instantiation carries a drive
  strength, which a module instance cannot have, since a bare `#` may be a
  module's parameter value (#1013). The other seven of the 76 are
  SystemVerilog that Icarus Verilog reads as Verilog-2005, a declaration
  `bit [7:0] a;` as an instance of a module type `bit`; the test lists them
  with the oracle's line that shows the misreading, and this parser rejects
  each of them.
- Every one of the 1016 files round-trips through the tree, including the
  829 the oracle rejects.
- 126 of the 753 files refused for syntax parse without a diagnostic:
  SystemVerilog that happens to fit the grammar, which a parse does not
  decide. Two more than the first record: an attribute instance before a
  statement in a block (`(* full_case *) case`) is now read as the
  statement's, where recovery used to skip it.
- Verilator was not used to select the set: in its `1364-2005` mode it
  rejects legal Verilog-2005 such as `==?` (§5.1.4), so it would define a
  smaller set than the standard's.

### IEEE 1800

On 2026-12-16, CI ran
`cargo test -p iapyx-syntax --test conformance -- --nocapture --test-threads=1`
with the suite fetched and both references pinned by `tools/oracle/pins.toml`.
[Conformance run](https://github.com/2AMLogic/iapyx/actions/runs/49746149991/job/153246157397)

- Icarus Verilog 13.0 (stable) (v13_0) ran with `-g2012` and
  Verilator 5.054 with `--lint-only --timing -Wno-fatal`.
- 940 tests in the covered directories (the nineteen `chapter` directories
  whose subject the parser reads and ten `generic` directories): 629
  parsed by both references, 210 by Verilator alone, 0 by Icarus Verilog
  alone, 101 by neither. Among those 101 are the tests that declare
  themselves illegal and constructs neither reference parses, among the
  chapters of the verification half.
- 789 are required to parse, every test a reference parses that does not
  declare itself illegal; 789 parsed, 0 failures. Two parse only after
  the oracle's preprocessor: one uses a text macro the file does not
  define, one includes a file. Every directory parsed whole: chapter-5
  43, chapter-6 71, chapter-7 102, chapter-8 44, chapter-9 45, chapter-10
  9, chapter-11 85, chapter-12 27, chapter-13 13, chapter-14 4, chapter-15
  5, chapter-16 22, chapter-18 56, chapter-20 47, chapter-21 29,
  chapter-23 3, chapter-24 1, chapter-25 1, chapter-26 2, and `generic`
  180 over its ten directories.
- No file that a reference parses is rejected: the test's `SV_DEFERRED`
  is empty at the pinned revision. The four files it held before the
  verification half was read, two declaring a `class`, one a `sequence`
  and one an `assert` statement, now parse.
- Every one of the 1016 files of the suite round-trips through the tree
  read as IEEE 1800, the directories the parser does not read included.

## Measured throughput

`cargo bench -p iapyx-syntax --bench throughput` parses a netlist the
bench generates from its own text, so the design is the committed file:
20 001 module declarations and instantiations, 220 024 lines, 11 236 386
bytes, a register module with a specify block copied 20 000 times with ten
gate instances each.

| Field | The record |
|---|---|
| Design | The synthetic netlist of `benches/throughput.rs`, 220 024 lines, 11 236 386 bytes |
| Hardware | One core of an Intel Xeon Platinum 8488C, 16 vCPUs shared with other jobs (load average 2), 61 GiB, Ubuntu 24.04.4 on Linux 7.0.0-1018-aws |
| Toolchain | rustc 1.100.0 (0ef1bc386 2026-11-09), x86_64-unknown-linux-gnu, `cargo bench` release profile, no flags |
| Reference | Icarus Verilog 13.0 (stable) (v13_0). No reference number: the simulator has no parse-only span, and its whole compile of the 55 024-line netlist did not finish in 100 s, so no ratio is claimed |
| Threads | 1 |
| Command | `cargo bench -p iapyx-syntax --bench throughput`, from the repository root |
| Timed span | Lexing alone; lexing, parsing and building the tree; a walk of every token of the built tree |
| Samples | 2 warm-up runs discarded, then every run that fits in 2 s: 30 of lexing, 2 of parsing, 3 of the walk; the mean |
| Result | Below |
| Date | 2026-12-15 |

| Span | ms per run | Mlines/s | MB/s |
|---|---:|---:|---:|
| lex | 67 | 3.28 | 167 |
| lex + parse + tree | 1952 | 0.11 | 5.8 |
| walk the tree's tokens | 891 | 0.25 | 12.6 |

The time is linear in the size: the same parse takes 233 ms at 27 524
lines, 471 at 55 024 and 939 at 110 024. The parser is unoptimized; this
is the measurement the first profile starts from, and no performance claim
is made for it beyond these numbers.

## Tests

- `tests/syntax.rs`: the tokens, the keywords, the round trip, the shape
  of every construct of Verilog-2005 through the typed view, and the
  recovery, with the line and column of each diagnostic.
- `tests/string.rs`: the escape sequences of a string literal, each with
  its clause: what each reads, the one byte an escape keeps, a line
  continuation, and what is handed back for a stage to report.
- `tests/systemverilog.rs`: the same for IEEE 1800: its keywords and
  tokens, the constructs it adds through the typed view, those of its
  verification half (classes, constraints, assertions, clocking blocks,
  covergroups, checkers, the DPI declarations), what is reported as not
  read yet, and the same text read as both languages.
- `tests/grammar_coverage.rs`: `docs/grammar-coverage.md` names a reader
  and a test for every row that reads something, its totals agree with
  its rows, and every alternative a row with probes names agrees with
  what the parser does to its probe.
- `tests/conformance.rs`: the Verilog-2005 set of the conformance suite
  against Icarus Verilog, the SystemVerilog set of the covered directories
  against both references, the probes of the checker (§17), of a suffix
  after a call and of a member after parentheses or a cast against both,
  the probes of a statement that opens with `(`, a method called on the
  parentheses and an assignment to them or to a member of them, against
  both, and the round trip of every file of the suite
  in each language. The tests skip when a simulator is missing or the
  suite has not been fetched. The `pinned-oracles` CI job sets
  `IAPYX_REQUIRE_ORACLES` to fail in either case and to check the selected
  Icarus Verilog binary against `tools/oracle/pins.toml`.
  `IAPYX_CONFORMANCE_IVERILOG` and `IAPYX_CONFORMANCE_VERILATOR` name the
  binaries.
