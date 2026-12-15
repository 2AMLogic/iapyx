# iapyx-syntax

The parsing stage of [iapyx](https://github.com/2AMLogic/iapyx): a
hand-written lexer and recursive-descent parser for IEEE 1364-2005 Verilog,
written from the standard, that produces a lossless syntax tree with a
typed view over it. The design is in [`docs/syntax.md`](../docs/syntax.md).

## What it does

- **Verilog-2005, aimed at the whole of it**: every token of clause 2 and
  every keyword of Annex B, and the productions of Annex A from a module
  header's ANSI ports to specify blocks, user-defined primitives and
  configurations. Coverage is measured, not proved: it is the set of
  files the conformance test requires (see below), plus the forms listed
  in [`docs/syntax.md`](../docs/syntax.md). A production outside both may
  still be missing, and is reported as a diagnostic, not skipped.
- **A lossless tree.** Every byte of the source is in exactly one token,
  white space, comments and compiler directives included; `tree.text()`
  is the source again.
- **A typed view.** [`ast`](module@ast) casts a node of one kind to a
  type and gives its parts by role: a module's header, ports and items, a
  declaration's names, an instantiation's connections, a statement's
  branches, a number's size, base and digits.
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
```

## The tree

Three layers. The lexer gives tokens and trivia; the parser follows Annex
A and emits one node per production; a green tree stores kinds and
lengths only, so a cursor is a pointer, an offset and the source. Trivia
goes into the node that is open before the token it precedes, so a node
holds none of the white space before its first token: `NAME` is the name.

The tree is laid out so the SystemVerilog grammar of IEEE 1800 extends it
without a change of shape: every token and keyword is a variant, a new
keyword is a new variant, and a SystemVerilog production that matches a
Verilog-2005 one reuses its node kind. Icarus Verilog reads a few
SystemVerilog constructs in its Verilog-2005 mode and the conformance set
below contains them; the parser reads them into the same tree a
SystemVerilog parser would give: a variable type named by an identifier
(`logic a;`), the unbased literals `'0` `'1` `'x` `'z`, the compound
assignments, the `.*` port connection and a `parameter` inside a block.

## Conformance record

Run on 2026-12-15 by `cargo test -p iapyx-syntax --test conformance`,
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
- 253 are required to parse, the 187 accepted and 66 of the 76 refused at
  elaboration; 253 parsed, 0 failures. Four parse only after the oracle's
  preprocessor: two open a string in a text macro that the file closes
  after the substitution, and two carry their only content under an
  `ifdef` that is false. The other ten of the 76 are SystemVerilog that
  Icarus Verilog reads as Verilog-2005, a declaration `bit [7:0] a;` as an
  instance of a module type `bit` and `assert #0 (...)` as one of
  `assert`; the test lists them with the oracle's line that shows the
  misreading, and this parser rejects each of them.
- Every one of the 1016 files round-trips through the tree, including the
  829 the oracle rejects.
- 124 of the 753 files refused for syntax parse without a diagnostic:
  SystemVerilog that happens to fit the grammar, which a parse does not
  decide.
- Verilator was not used to select the set: in its `1364-2005` mode it
  rejects legal Verilog-2005 such as `==?` (§5.1.4), so it would define a
  smaller set than the standard's.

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
  of every construct through the typed view, and the recovery, with the
  line and column of each diagnostic.
- `tests/conformance.rs`: the Verilog-2005 set of the conformance suite
  against Icarus Verilog, and the round trip of every file of the suite.
  A simulator missing from `PATH`, or a suite not fetched, is reported and
  skipped; `IAPYX_REQUIRE_ORACLES` makes either fail instead and requires
  the simulator to report the version `tools/oracle/pins.toml` pins; the
  `pinned-oracles` CI job sets it.
