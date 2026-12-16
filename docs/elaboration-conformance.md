# Elaboration conformance

The conformance suite's elaboration tests
([`tools/conformance`](../tools/conformance/README.md)), run through `iapyx`
and through both pinned references in the modes that stop before simulation,
with the outcome observed for each test and each tool. The table below is a
baseline: `tests/elaboration_conformance.rs` in the `iapyx` crate runs the
three tools again on the pinned revision of the suite
([`suite.toml`](../tools/conformance/suite.toml)) with the pinned references
([`pins.toml`](../tools/oracle/pins.toml)), and fails when an outcome differs
from its row, when the rows are not the selection, or when the selection is
empty. What elaboration reads, section by section, is in
[`elaboration-coverage.md`](elaboration-coverage.md).

## What is run

The selection is the suite's tests typed `elaboration` (a test with no
`:type:` counts as one) that carry a tag of IEEE 1800 §6.20.2 to §6.20.6, the
constants, or of §13.4.3, constant functions. The runner enumerates them:

```sh
tools/conformance/conformance list --type elaboration \
    --tag 6.20.2 --tag 6.20.3 --tag 6.20.4 --tag 6.20.5 --tag 6.20.6 --tag 13.4.3
```

At the pinned revision, `ba024934`, that is 16 tests: 15 the suite expects a
simulator to accept and 1 it expects to be rejected,
`chapter-6/6.20.5--specparam_inv.sv`. Each test is run three ways, with the
files, the include directories, the defines, the runner flags and the top
module that the runner's presets give it:

| Tool | Command | What runs |
|---|---|---|
| iapyx | `iapyx::elab::elaborate` on the files, parsed as IEEE 1800 | Builds an [elaborated design](elaborated-design.md) from the parsed files. The harness passes the source directly to the parser. |
| Icarus Verilog 13.0 | `iverilog -g2012 -o top.vvp -I<dir> <files>` | Preprocessing, parsing and elaboration. The assembly is written and never run with `vvp`. |
| Verilator 5.054 | `verilator --lint-only --timing -Wno-fatal --top-module <top> -I<dir> <files>` | Parsing, elaboration and linking. No model is built. |

## What a state means

| State | Meaning |
|---|---|
| `elaborated` | A reference's command ended with status 0, or iapyx elaborated the test without an error. |
| `rejected` | The tool refused the test at elaboration with an error about the design's meaning. For the references, this requires a source-located diagnostic specific to elaboration, such as the constant-expression error in `specparam_inv.sv`. |
| `unsupported` | Icarus Verilog reported `sorry:`, Verilator reported `%Error-UNSUPPORTED`, or iapyx reported a diagnostic with code `Unsupported`. |
| `not parsed` | The tool reported a preprocessing or syntax error. |
| `timeout`, `crashed` | The tool exceeded its time limit, was killed by a signal, reported an internal error or exited unsuccessfully without a diagnostic the harness can classify. |

An expectation is met by one state only: a test to accept by `elaborated`, a
test to reject by `rejected`. A test that should be rejected is not met by
`unsupported`, `not parsed`, `timeout` or `crashed`: a tool that cannot read
the construct has not found the error.

## The record

Observed on 2026-12-16 with suite revision `ba024934` and the pinned
references. The sixth column is the first diagnostic iapyx prints for the
test, without its location. The seventh names, in the words of the coverage
table of [`elaboration-coverage.md`](elaboration-coverage.md), the construct
that is not elaborated.

| Test | Expects | iapyx | Icarus Verilog 13.0 | Verilator 5.054 | iapyx's first diagnostic | Not elaborated |
|---|---|---|---|---|---|---|
| `chapter-13/13.4.3--const-function.sv` | accept | `unsupported` | `elaborated` | `elaborated` | a call to the function `fun` in a constant expression (IEEE 1364-2005 §5.4; IEEE 1800 clause 11) is not elaborated yet | Constant function calls |
| `chapter-6/6.20.2--parameter.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.2--parameter_aggregate.sv` | accept | `unsupported` | `unsupported` | `elaborated` | an array parameter (IEEE 1364-2005 §12.2; IEEE 1800 §23.10) is not elaborated yet | unpacked array parameters |
| `chapter-6/6.20.2--parameter_dep.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.2--parameter_port_list.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.2--parameter_range.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.2--parameter_real.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.3--parameter_type.sv` | accept | `unsupported` | `elaborated` | `elaborated` | a type parameter (IEEE 1364-2005 §12.2; IEEE 1800 §23.10) is not elaborated yet | Type parameters |
| `chapter-6/6.20.4--localparam.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.4--localparam_int.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.4--localparam_logic.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.4--localparam_string.sv` | accept | `unsupported` | `elaborated` | `elaborated` | a string parameter (IEEE 1364-2005 §12.2; IEEE 1800 §23.10) is not elaborated yet | string parameters |
| `chapter-6/6.20.4--localparam_unsigned_int.sv` | accept | `elaborated` | `elaborated` | `elaborated` | — | — |
| `chapter-6/6.20.5--specparam.sv` | accept | `unsupported` | `elaborated` | `elaborated` | a specparam declaration (IEEE 1800 clause 30, clause 31) is not elaborated yet | a specparam declaration outside a specify block |
| `chapter-6/6.20.5--specparam_inv.sv` | reject | `unsupported` | `elaborated` | `rejected` | a specparam declaration (IEEE 1800 clause 30, clause 31) is not elaborated yet | a specparam declaration outside a specify block |
| `chapter-6/6.20.6--const.sv` | accept | `unsupported` | `elaborated` | `elaborated` | a class declaration (IEEE 1800 clause 8) is not elaborated yet | class and an interface class |

16 tests: iapyx elaborates 9 and reports 7 as unsupported; Icarus Verilog
13.0 elaborates 15 and reports 1 as unsupported; Verilator 5.054 elaborates
15 and rejects 1. The suite's expectations are met for 9 tests by iapyx, for
14 by Icarus Verilog 13.0 and for 16 by Verilator 5.054.

- Nine tests of §6.20.2 and §6.20.4 elaborate: a value parameter with its
  default, one whose value depends on another, one in the header's `#( ... )`,
  a sized literal and a real; a local parameter of an implicit, `int`,
  `logic` or `int unsigned` type.
- Seven are reported `unsupported`, each naming its construct at its source
  location: a constant function call (§13.4.3), an unpacked array parameter
  (§6.20.2), a type parameter (§6.20.3), a string parameter (§6.20.4) and a
  specparam declaration in both tests of §6.20.5. In `6.20.6--const.sv`,
  iapyx reports the class declaration first, then the `const` variable,
  its type and its `new` expression.
- `chapter-6/6.20.5--specparam_inv.sv` is the test the suite expects to be
  rejected. Verilator rejects it and Icarus Verilog accepts it with a warning.
  iapyx reports the specparam declaration as unsupported, which does not meet
  the expectation: it has not read enough of the test to find its error.
- The selection holds no test of `defparam` or of a generate construct, so
  the rows of the coverage table that cover them, the chained-`defparam`
  limitation included, are measured by `tests/elaboration_differential.rs`
  and not here.

## Where the tools disagree

| Test | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `chapter-6/6.20.2--parameter_aggregate.sv`, a parameter of an unpacked array type | `unsupported`: `sorry: unpacked array parameters are not supported yet.` | `elaborated` | `unsupported`, with an array parameter diagnostic | IEEE 1800 §6.20.2, the clause the suite tags the test with. Icarus Verilog names the construct as one it does not support yet, so Verilator is the reference for it until it does. |
| `chapter-6/6.20.5--specparam_inv.sv`, a parameter whose value reads a specparam | `elaborated`, with a warning that the specparam is used in a constant expression | `rejected`: `Expecting expression to be constant, but variable isn't const: 'delay'` | `unsupported`, with a specparam declaration diagnostic | The suite tags the test IEEE 1800 §6.20.5 and declares the program illegal. Icarus Verilog accepts it. |

## How the record is kept true

- `tests/elaboration_conformance.rs` runs the three tools on the selection and
  fails on an outcome that differs from its row, printing what the tool
  printed.
- The header of the record names the versions `tools/oracle/pins.toml` pins,
  and the test fails on another: a moved pin re-runs the references before the
  header is changed.
- The rows are the selection, in the order the runner lists it. A moved pin
  that adds or removes a test fails the test until the rows are made again,
  and an empty selection fails it.
- A row that records `unsupported` or `rejected` for iapyx names the first
  diagnostic iapyx prints, and the test fails when the message changes or when
  the diagnostic does not stand at a line and a column of the test.
- Each `unsupported` iapyx row must name a gap from
  `elaboration-coverage.md` in the seventh column. The test fails if the cell
  is empty or the coverage table no longer lists the gap.
- The two sentences under the record, the counts of each state and the
  expectations met, are checked against what the tools did.

## Running it

```sh
tools/conformance/conformance fetch
tools/oracle/oracle ensure
PATH="$PWD/tools/oracle:$PATH" IAPYX_REQUIRE_ORACLES=1 \
    cargo test -p iapyx --test elaboration_conformance -- --nocapture
```

The `pinned-oracles` job of `.github/workflows/oracles.yml` runs the last
command. The test asks the runner for the suite's path, which fetches the
pinned suite if the cache is empty. Without `IAPYX_REQUIRE_ORACLES`, the test
skips if the suite cannot be located or fetched, or if a pinned reference is
unavailable. With `IAPYX_REQUIRE_ORACLES`, those conditions fail the test.
