# Roadmap

iapyx is a from-scratch, MIT-licensed Rust simulator for the whole of IEEE 1364
Verilog and IEEE 1800 SystemVerilog: four-state, event-accurate, compiled, and
built to run a whole regression as one job. It is done when existing cocotb
benches run on it unchanged and match Icarus Verilog and Verilator under the
comparator, and when three numbers are published under the protocol in
[`docs/benchmarks.md`](docs/benchmarks.md): 10x Icarus Verilog on a single RTL
run, 10x on gate-level simulation with timing, and 100x on a batched regression
against one reference process per test ([`README.md`](README.md) §Targets, #29).
Nothing simulates yet; the work in front of it is finishing elaboration and
building the kernel.

Status as of 2026-12-21, `main` @ `c3ec3f53`. This file orders the work. It is
not the evidence: the evidence of record is the coverage documents under
[`docs/`](docs/), [`CHANGELOG.md`](CHANGELOG.md) with the changes not yet
released under `changelog.d/`, and the epics (#7, #12, #17, #21, #25). The
plan it restates is the README's §Roadmap and the roadmap issue
#29, which counts its schedule in days and weeks from 2026-12-15.
`WORK_PLAN.md` is a generated snapshot of the tracker, not direction.

## Where it stands

Done and on `main`:

- **Foundation** (epic #2, closed): CI on two architectures, the licence gate
  and the spec route ([`CONTRIBUTING.md`](CONTRIBUTING.md)), and the pinned
  references, Icarus Verilog 13.0 and Verilator 5.054
  ([`tools/oracle/pins.toml`](tools/oracle/pins.toml)).
- **Conformance and differential infrastructure** (epic #7, phase 1 but for
  the report): the conformance runner (#8,
  [`tools/conformance`](tools/conformance/README.md)), a corpus of 33 pinned
  designs (#9, [`corpus/manifest.toml`](corpus/manifest.toml)) and the result
  comparator (#10, [`docs/comparison.md`](docs/comparison.md)).
- **Front end, text to syntax tree** (epic #12, phase 1, all four items
  closed): the preprocessor, the Verilog-2005 parser and both halves of the
  SystemVerilog grammar ([`docs/grammar-coverage.md`](docs/grammar-coverage.md)).
- **Elaborated design representation** (#181,
  [`docs/elaborated-design.md`](docs/elaborated-design.md)).
- **Constant evaluation during elaboration** now uses the typing evaluator in
  the scope of each instance. #526 removed the elaborator's evaluator. All
  15 sub-issues of #481 are closed ([`docs/elaboration-coverage.md`](docs/elaboration-coverage.md)).
- **Kernel groundwork** (epic #17, phase 1, two of three): the four-state value
  library `iapyx-value` (#19) and the scheduling specification (#20,
  [`docs/specs/scheduling.md`](docs/specs/scheduling.md)).
- **The facts and design notes of the later epics**: the VPI surface cocotb
  uses (#22, [`docs/vpi.md`](docs/vpi.md)), the cocotb profile (#23,
  [`docs/cocotb-profile.md`](docs/cocotb-profile.md)), the crossing-reduction
  note (#24, [`docs/cocotb-fast.md`](docs/cocotb-fast.md)), the benchmark
  protocol and reference baselines (#26), gate-level and SDF semantics (#27,
  [`docs/gate-level.md`](docs/gate-level.md)) and the batching note (#28,
  [`docs/batching.md`](docs/batching.md)).

Not done:

- No kernel: no intermediate representation, event queue, execution engine,
  system tasks or trace output. The annotation and compilation stages are
  *planned* in [`docs/architecture.md`](docs/architecture.md).
- No VPI layer, no SDF annotation (`iapyx::sdf` only reads the file), no
  batched runner, no iapyx performance number.
- `docs/status.md`, the pass-rate report every later change is to be measured
  by (#7, #29), is not on `main`.
- No release: the crates carry the placeholder version `0.0.0`
  ([`CONTRIBUTING.md`](CONTRIBUTING.md) §Releases).

## Now

- **Finish elaboration** (epic #12, phase 2): hierarchy, parameters, `defparam`
  and generate (#178, important); the type system, expression typing and
  constant evaluation (#179); name resolution (#180). Progress is read from
  [`docs/elaboration-coverage.md`](docs/elaboration-coverage.md),
  [`docs/typing-coverage.md`](docs/typing-coverage.md) and
  [`docs/name-resolution-coverage.md`](docs/name-resolution-coverage.md). The
  epic's measure is that the front end accepts everything the references
  accept in the conformance suite, with exceptions listed.
- **Publish the pass-rate report** (#11, important; PR #136).
- **Land the kernel architecture note** (#18; PR #47). It decides the
  execution strategy with a measured prototype, and epic #17's execution phase
  follows it.
- **Share the conformance runner's resolved inputs** with the elaboration
  harness (#249; PR #253).

## Next

- **Kernel execution** (epic #17, phase 2): the intermediate representation
  and lowering of processes and continuous assignments, the stratified event
  queue and time wheel, the execution engine per the architecture note, the
  system tasks and functions, and VCD and native trace output with selective
  dumping. Done when corpus designs with Verilog testbenches match the
  references under the comparator and start-up on the largest corpus design is
  measured in seconds. These items have no issues yet.

## Later

In the README's order:

- **cocotb compatibility** (epic #21, phase 2): the VPI implementation, a first
  bench unchanged, then every cocotb bench in the corpus, with the
  crossing-reduction mechanisms of [`docs/cocotb-fast.md`](docs/cocotb-fast.md)
  measured.
- **Gate-level and SDF** (epic #25, phase 2): annotated simulation with timing
  checks, over the tables of the SDF reader.
- **Batched regressions** (epic #25, phase 2): compile once, many stimuli per
  word, all cores, with results identical for any thread count and lane width.
- **Published results for all three benchmarks**, each as a record under
  [`docs/benchmarks.md`](docs/benchmarks.md).
- **GPU study** for gate-level and batched runs: measure, then build only if
  justified.
- **Mixed-signal simulation with capsaicin**: a later goal that shapes the
  netlist and results layers now ([`README.md`](README.md) §Scope).

## Blocked and waiting

- **#11 / PR #136** (pass-rate report): approved, and waiting on the operator
  to merge it; it changes CI workflow files.
- **#18 / PR #47** (kernel note): parked. Two reviews of the same head
  disagree, and a person has to decide whether to retry the fix pass.
- **Epic #17, phase 2**: blocked by its phase 1 (#18) and by front-end
  elaboration (#178, #179, #180).
- **Epics #21 and #25, phase 2**: blocked by the kernel (epic #17).
- **#647** (the digital side of the mixed-signal boundary): blocked by #18, by
  epic #17's phase 2 items, and by 2AMLogic/capsaicin#310 and
  2AMLogic/cosim-bridge#7.
- **#673** (a modport diagnostic): blocked by #180.

## Not planned

Each line is a rule the repository already states.

- Copying or translating code or test files from another simulator. Copyleft
  sources are read only through the spec route
  ([`CONTRIBUTING.md`](CONTRIBUTING.md), [`CLAUDE.md`](CLAUDE.md)).
- Narrowing the supported language to make an issue easier
  ([`CLAUDE.md`](CLAUDE.md) §Whole-language scope).
- A performance claim without its design, hardware, thread count, reference
  version and reproducing command, and SIMD, threading or GPU work ahead of a
  committed profile ([`docs/benchmarks.md`](docs/benchmarks.md)).
- A second netlist, waveform or results layer where capsaicin already has one
  ([`docs/architecture.md`](docs/architecture.md)).
- Keeping two constant-expression evaluators and fixing their divergences one
  by one (#481).
- Per-lane SDF corners in a batch: deferred until a measurement shows
  multi-corner regressions want it ([`docs/batching.md`](docs/batching.md) §9,
  Q4).

## Open direction questions

1. #29 says that if the cocotb profile shows Python and interface crossings
   dominate, the crossing-reduction work moves ahead of kernel speed, and epic
   #7 lists a "roadmap review against the measured profile". The profile is
   committed and reports that Python has most of the time
   ([`docs/cocotb-profile.md`](docs/cocotb-profile.md) §Summary). Has that
   review been made, and does the crossing-reduction work of
   [`docs/cocotb-fast.md`](docs/cocotb-fast.md) now order ahead of kernel
   speed work?
2. Is the execution strategy recommended in PR #47 (ship the interpreter
   first, with batching as the main speed lever) the accepted one? Until the
   note lands, should the kernel's phase 2 issues (the intermediate
   representation, the event queue, the engine) be filed, or wait for it?
3. #29 is the roadmap of record and still carries `loom:triage`. Do its week
   targets, counted from 2026-12-15, still stand as the measure of pace, or
   should they be restated now that elaboration is in progress and the kernel
   has not started?
4. #647 puts the digital side of the mixed-signal boundary inside epic #17's
   phase 2, while the README calls mixed-signal a later goal. Is #647 accepted
   there, or does it wait until after cocotb compatibility and gate-level?
5. What must be on `main` for the first release, `v0.1.0`? The release
   mechanics are written ([`CONTRIBUTING.md`](CONTRIBUTING.md) §Releases); the
   content that earns the tag is not.
