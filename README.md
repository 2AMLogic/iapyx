# iapyx

A from-scratch, MIT-licensed Rust simulator for Verilog and SystemVerilog:
four-state, event-accurate, compiled, and built to run a whole regression
as one job. Named for the brother of Icarus who kept flying.

**Status: nothing simulates yet.** This repository holds the plan, the
rules, the kernel's four-state value layer (`iapyx-value`), the preprocessor
(`iapyx-preproc`), the first parsing stage, `iapyx-syntax` (the
Verilog-2005 lexer and parser with a lossless syntax tree, which also
reads SystemVerilog, its synthesizable half and its verification
half), and the elaborator in `iapyx`. The crate types expressions,
evaluates constants, resolves instance hierarchies, parameters, `defparam`
and generate constructs, and lowers ports, objects and processes into the
design tables. The `iapyx` command takes source files through parsing and
elaboration. No performance claim is made until one is measured and
committed with its method.

## Why another simulator

The two open simulators split the problem. Icarus Verilog is four-state
and event-accurate and runs as an interpreter. Verilator is fast and is
two-state and cycle-based, with a slow compile step and limited support
for gate-level simulation with timing. Sign-off work needs the first
one's semantics at something near the second one's speed, and neither is
built for how tests are run now. Five things are open to a new engine:

1. **Regressions as one job.** A test suite runs one design under many
   stimuli. Compile once, then run many tests in the lanes of a machine
   word (bit-parallel simulation) and across cores.
2. **Gate-level with timing.** Netlists with SDF delays are the slowest
   workload in open tools and the one with the most published headroom,
   including on GPUs.
3. **Four-state at compiled speed.** X and Z propagation and standard
   event ordering, without interpreting.
4. **Fast turnaround.** Start simulating in seconds, not after a
   minutes-long compile, so short benches in an edit loop are cheap.
5. **Cheap waveforms.** A compact native trace format with selective
   dumping, and VCD/FST for compatibility.

## Scope

The whole language from the start: IEEE 1364 Verilog and IEEE 1800
SystemVerilog elaboration and simulation, the standard system tasks, SDF
annotation, and the VPI surface cocotb needs so existing cocotb benches run
unchanged. Mixed-signal simulation with
[capsaicin](https://github.com/2AMLogic/capsaicin) is a later goal that
shapes the netlist and results layers now.

## Targets

Each is published with its design, hardware, thread count, reference
version and reproducing command, under the protocol in
[`docs/benchmarks.md`](docs/benchmarks.md):

- 10x Icarus Verilog on a single RTL run.
- 10x Icarus Verilog on gate-level simulation with timing.
- 100x on a batched regression, against one reference process per test.

## Roadmap

[`ROADMAP.md`](ROADMAP.md) tracks which milestones have landed and what comes next.

1. **Conformance and differential infrastructure.** Pinned reference
   simulators, the public conformance suites, a design corpus and a result
   comparator. Everything else is paced by this.
2. **Profile the reference.** Where time goes in real cocotb benches:
   simulator kernel, interface crossings, Python, waveform dumping.
3. **Front end.** Preprocessor, parser, elaboration.
4. **Kernel.** Four-state values, the stratified event queue, a compiled
   intermediate representation.
5. **cocotb compatibility** through VPI.
6. **Gate-level and SDF**, from the semantics in
   [`docs/gate-level.md`](docs/gate-level.md).
7. **Batched regressions.**
8. **GPU study** for gate-level and batched runs: measure, then build if
   justified.

## Correctness

Icarus Verilog and Verilator are the oracles. Every feature lands with
differential tests against them and with the relevant conformance tests.
Where the two references disagree, the standard decides and the
disagreement is recorded. The reference versions are pinned in
[`tools/oracle/pins.toml`](tools/oracle/pins.toml), and [`tools/oracle`](tools/oracle/README.md)
builds and verifies them for local runs and CI. The public SystemVerilog
conformance suite is run by [`tools/conformance`](tools/conformance/README.md),
which records an outcome per test by IEEE clause against any simulator and
keeps both references' baselines. The pass rate of iapyx itself, by clause
and by corpus design, is [`docs/status.md`](docs/status.md): regenerated
from `main` after every merge by [`tools/status`](tools/status/README.md),
with the change since the previous report.

## Documentation

- [`docs/random-functions.md`](docs/random-functions.md) covers the eight
  explicitly seeded legacy random functions and their seed updates, and the
  `$urandom` generator with its process and object seeding.
- [`docs/display-formatting.md`](docs/display-formatting.md): what the display
  tasks write, and where the two references part.
- [`docs/formatted-input.md`](docs/formatted-input.md): what `$sscanf` and
  `$fscanf` read into four-state values, and where the references part.
- [`docs/file-io.md`](docs/file-io.md): the file table behind `$fopen` and the
  other file calls, and where the references part.
- [`docs/memory-files.md`](docs/memory-files.md): how `$readmemb`, `$readmemh`,
  `$writememb` and `$writememh` read and write a memory file, and where the
  two references part.
- [`docs/user-defined-primitives.md`](docs/user-defined-primitives.md): how the
  table of a user-defined primitive gives its output, the event contract of
  the evaluator, and where the two references part.
- [`docs/architecture.md`](docs/architecture.md): the crate layout and the
  path from source text to results.
- [`docs/syntax.md`](docs/syntax.md): the syntax tree, how it is built,
  read and extended to SystemVerilog.
- [`docs/grammar-coverage.md`](docs/grammar-coverage.md): which sections
  of the grammar of IEEE 1800 the parser reads, as done, partial or not
  started.
- [`docs/typing.md`](docs/typing.md) covers the type system, expression
  typing and constant evaluation. [`docs/typing-coverage.md`](docs/typing-coverage.md)
  lists the rules implemented and where the reference simulators disagree.
- [`docs/elaborated-design.md`](docs/elaborated-design.md): the design tables
  and source locations the kernel can read directly.
- [`docs/gates.md`](docs/gates.md): how the built-in gate and switch
  primitives are evaluated on four-state inputs and strengths, and where
  the two references cannot confirm the result.
- [`docs/elaboration-coverage.md`](docs/elaboration-coverage.md): which
  sections of IEEE 1364 and 1800 elaboration reads, the instance tree it
  builds, and where the two references disagree.
- [`docs/elaboration-conformance.md`](docs/elaboration-conformance.md): the
  conformance suite's elaboration tests through iapyx and both references,
  with the outcome of each recorded per test and per tool.
- [`docs/benchmarks.md`](docs/benchmarks.md): the rules every published
  performance number follows, the three benchmarks and the reference
  baselines, run by [`tools/bench`](tools/bench/README.md).
- [`docs/kernel.md`](docs/kernel.md): the simulation kernel's values,
  strengths, event regions and execution strategy, with the measured
  prototype behind it.
- [`docs/sources.md`](docs/sources.md): the register of external sources,
  their licences and what may be opened from each.
- [`CHANGELOG.md`](CHANGELOG.md): the notable changes of each release,
  newest first. A change not yet released is a file of its own under
  `changelog.d/`, collected into the changelog when its release is cut.
- [`corpus/README.md`](corpus/README.md): the design corpus of open designs
  with testbenches, pinned in [`corpus/manifest.toml`](corpus/manifest.toml),
  and how it is fetched and run under the references.
- [`docs/comparison.md`](docs/comparison.md): how two simulation runs are
  compared, waveforms, output text and exit status, and the rule for the
  ordering differences the standard leaves open.
- [`docs/status.md`](docs/status.md): the pass rate of iapyx on `main` by
  IEEE clause and by corpus design, and its change since the previous
  report; written by [`tools/status`](tools/status/README.md).

## Licence

MIT. See [`LICENSE`](LICENSE) and the licence boundary in
[`CONTRIBUTING.md`](CONTRIBUTING.md). The licence of every external source
is in the sources register, [`docs/sources.md`](docs/sources.md).
