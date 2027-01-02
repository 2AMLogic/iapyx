# Architecture

The simulation kernel is planned. The workspace holds the kernel's value
layer, the preprocessor, and the lexer and parser for Verilog-2005 and
SystemVerilog. The `iapyx` crate resolves names, types expressions and
evaluates constants over the syntax tree. Its elaborator reads parsed
units directly, resolves the instance hierarchy, parameters and generate
blocks, and lowers declarations and processes into the design tables.

`iapyx/tests/docs.rs` reads this document next to `Cargo.toml`. A crate
that joins or leaves the workspace fails `cargo test` until the crate table
below says so.

## Crate layout

One Cargo workspace at the repository root. A crate that takes part in a
run is named `iapyx` or `iapyx-<stage>`; a tool that supports the work
without taking part in a run lives under `tools/`. The table lists every
workspace member as `Cargo.toml` names it.

| Crate | Stage | Status | What it does |
|---|---|---|---|
| `iapyx` | driver | built | The published crate holds [name resolution](../iapyx/src/names/mod.rs), [expression typing and constant evaluation](typing.md), the elaborator, the kernel-facing [design tables](elaborated-design.md), the [text of the display tasks](display-formatting.md), the [memory files](memory-files.md) of `$readmemh` and `$writememh`, the [formatted input](formatted-input.md) of `$sscanf` and `$fscanf`, the [file table](file-io.md) of `$fopen` and the other file calls and the [tables of user-defined primitives](user-defined-primitives.md). See the coverage by language section for [name resolution](name-resolution-coverage.md), [typing](typing-coverage.md) and [elaboration](elaboration-coverage.md). A stage that has no crate of its own yet starts here. |
| `tools/preproc-fuzz` | tool | built | The fuzz target of `iapyx-preproc`: random directive soup preprocessed for a bounded time in CI, with the source map checked on every input. It takes no part in a run. |
| `tools/result-compare` | tool | built | Compares two simulation runs: value change dumps signal by signal at each time with four-state values, `$display` output as text under a normalisation list, and exit status and `$finish` time ([README](../tools/result-compare/README.md), [rules](comparison.md)). It takes no part in a run. |
| `tools/timing-census` | tool | built | Counts the gate-level timing and SDF constructs in pinned cell libraries; the census behind [`gate-level.md`](gate-level.md). It takes no part in a run. |
| `iapyx-preproc` | preprocessing | built | Compiler directives resolved: macros, includes, conditionals and `line`, with a source map back to the original text ([README](../iapyx-preproc/README.md)). |
| `iapyx-syntax` | parsing | built | A hand-written lexer and parser for IEEE 1364-2005 and for IEEE 1800, its synthesizable half and all of its verification half, producing a lossless syntax tree, a typed view over it, and one diagnostic per bad construct with its line and column. See [syntax.md](syntax.md) and [grammar-coverage.md](grammar-coverage.md). |
| `iapyx-value` | kernel values | built | Four-state vectors as two bit-planes, the operators of the standard, and net strengths. |
| `tools/kernel-exec` | none (tool) | built | The measured prototype behind the execution-strategy comparison in [`kernel.md`](kernel.md): one generated design on one scheduler through an interpreter, a Cranelift JIT and a C ahead-of-time back end. Not engine code, and it takes part in no run. |
| `iapyx-wasm` | tool | built | Zero-dependency `wasm32-wasip1` JSON runner for the browser front-end workbench (`site/`): drives `iapyx-preproc`, `iapyx-syntax`, `iapyx-value`, `iapyx::names` and `iapyx::elab` in memory. It takes no part in a CLI run. |

*Built* means the crate is a workspace member today. *Planned* means a
roadmap issue names the crate and no code exists yet. A crate moves from
one to the other in the pull request that lands its code.

Three rules hold the layout as it grows:

- A new stage starts as a module of `iapyx` and becomes a crate when
  something other than the driver uses it, or when its build or its
  dependencies need to stand alone.
- Crates depend on one another in one direction only, along the data flow:
  a later stage may use an earlier one, never the reverse. `iapyx-value`
  stands at the bottom; nothing in it knows about a design.
- Netlist, waveform and results code is shared with
  [capsaicin](https://github.com/2AMLogic/capsaicin) where the two projects
  overlap. Check there before building a second one, and take shared code
  by pinned reference.

## Data flow

A run takes source text in and returns results. It starts with the files
named on the command line or in a filelist. Each stage's output is the next
stage's input.

| Stage | Input | Output | Crate | Status |
|---|---|---|---|---|
| Preprocessing | Source text | Directives resolved: macros expanded, files included, conditionals decided. Every position still maps to its original file, line and column. | `iapyx-preproc` | built |
| Parsing | Preprocessed text | A lossless syntax tree that keeps every token, and a typed view over it. | `iapyx-syntax` | built |
| Elaboration | Parsed compilation units with source maps | Design tables for instances, scopes, objects and processes, with parameters and generate constructs resolved. See [coverage](elaboration-coverage.md). | `iapyx` | built |
| SDF reading | An SDF file | Typed delay and timing-check tables, times in femtoseconds, one diagnostic per bad construct. See [coverage](gate-level.md#sdf-reader-coverage). | `iapyx` | built |
| Memory files | The text of a memory file, or the words of a memory | The writes of `$readmemb` or `$readmemh` with a diagnostic per broken rule, or the text of `$writememb` or `$writememh` for the words. See [coverage](memory-files.md). | `iapyx` | built |
| File table | A base directory, the standard streams and the arguments of a file call | What the call returns, and the files read and written. See [file I/O](file-io.md). | `iapyx` | built |
| Primitive tables | An elaborated user-defined primitive, its previous and new inputs and its output | The output after one event, read from the table's rows. See [the rules](user-defined-primitives.md). | `iapyx` | built |
| Annotation | An elaborated gate-level design and the SDF tables, the instance a file is applied at and the `min:typ:max` member a run uses | The delay of every transition of every module path and interconnect, the pulse limits, the limit of every timing check and the value of every annotated specparam, in femtoseconds, with a warning per unmatched entry. The design and the tables are not changed. See [coverage](gate-level.md#annotation). | `iapyx` | built |
| Compilation | An elaborated design, annotated where it has an SDF file | The kernel's intermediate representation. | `iapyx` | planned |
| Simulation | The intermediate representation and the run options | Value changes over simulated time, under the standard's scheduling semantics, until the design finishes. | `iapyx`, `iapyx-value` | planned |
| VCD writing | Header text, a time scale, signal declarations, selected scopes and a stream of changes | A four-state [value change dump](comparison.md#the-waveform-rule-the-end-of-each-time-step) on any Rust writer. | `iapyx`, `iapyx-value` | built |
| Results | Value changes and process output | The log, the waveform dump and an exit status. | `iapyx` | planned |

[`iapyx::vcd`](../iapyx/src/vcd.rs) takes a `Header` (the `$date` and
`$version` texts and a `design::Scale`) and declarations with scope paths. It
reads no clock, so equal inputs give identical bytes. Names for the same signal share one identifier code.
Selection follows `$dumpvars(levels, scope)`, counting the named scope as
level one and taking the whole subtree for zero. The writer accepts
`iapyx_value::Vec4` and real values directly. Running the dump system tasks
and connecting the writer to the kernel are still planned.

[`iapyx::evcd`](../iapyx/src/evcd.rs) is the separate writer of the
[extended dumps](extended-vcd.md) of `$dumpports`, which record the drivers
and strengths of ports.

Two things cross these stages rather than sit in one:

- The VPI surface of the standard opens the kernel to a host program during
  simulation. cocotb attaches to iapyx through it, registers callbacks, and
  reads and writes values. It is part of the simulation stage and is
  specified in a design note of its own.
- A regression runs compilation once and simulation many times over the one
  compiled design, with the tests of one design in the lanes of a machine
  word and across cores.

## Where the standard decides

The IEEE standard decides at every stage, and Icarus Verilog and Verilator
are the oracles ([README](../README.md#correctness)). In code, the clause a
piece of behaviour implements is cited where it is implemented. By stage:

- Preprocessing and parsing: the lexical conventions and the compiler
  directives of IEEE 1364 and IEEE 1800. `iapyx-syntax` implements IEEE
  1364-2005 clause 2 and Annex A, and the lexical conventions of IEEE
  1800 clause 5 with the productions of its Annex A that
  [grammar-coverage.md](grammar-coverage.md) lists as read, and cites
  them in the code.
- Elaboration and compilation cover data types, expression widths and
  signedness (IEEE 1364-2005 clause 3, §5.4 and §5.5 and IEEE 1800 clauses
  6 and 7, §11.6), documented in [typing.md](typing.md). Hierarchy,
  parameters, generate constructs, assignments, gates, switches and timing
  constructs are tracked by section in
  [elaboration-coverage.md](elaboration-coverage.md).
- Annotation: IEEE 1497, Standard Delay Format.
- Simulation: the scheduling semantics (IEEE 1800, clause 4), four-state
  logic and strengths.
- Results: the four-state value change dump format (IEEE 1364-2005 §18.2)
  and the system tasks that print.
- VPI: the VPI chapters of IEEE 1800.

## Rules that hold across every stage

- **Licence boundary.** Nothing is copied or translated from another
  simulator. What may be opened is decided per source by the register in
  [`sources.md`](sources.md).
- **Differential testing.** A feature lands with tests against both
  references. Where they disagree, the standard decides and the
  disagreement is recorded.
- **Whole-language scope.** An unsupported construct is reported with a
  clear error and the gap is filed; the supported language is not narrowed
  to make a piece of work easier.
- **Measured performance.** A performance number follows
  [`benchmarks.md`](benchmarks.md), and optimization follows a committed
  profile.

## Keeping this document true

- A stage is marked *built* in the pull request that lands its code, and
  its crate is marked *built* in the same change.
- A part of the engine gets a design note of its own under `docs/` when it
  is designed: the kernel, the VPI surface, gate-level timing, batching.
  The note holds the detail; this document stays the map and links it.
