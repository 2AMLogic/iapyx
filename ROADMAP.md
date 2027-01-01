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

Status as of 2026-12-28, `main` @ `bc0db75e`. This file orders the work. It is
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
- **Conformance and differential infrastructure** (epic #7, phase 1): the
  conformance runner (#8, [`tools/conformance`](tools/conformance/README.md)),
  a corpus of 33 pinned designs (#9,
  [`corpus/manifest.toml`](corpus/manifest.toml)), the result comparator (#10,
  [`docs/comparison.md`](docs/comparison.md)) and the pass-rate report (#11,
  [`docs/status.md`](docs/status.md)), the measure of every later change.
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
- **Land the kernel architecture note** (#18; PR #47). It decides the
  execution strategy with a measured prototype, and epic #17's execution phase
  follows it.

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

- **#18 / PR #47** (kernel note): parked. Doctor is no longer drawn for it:
  each of its last five reviewed heads drew a blocking verdict, and a person
  has to review it, close it or grant one more fix pass.
- **Epic #17, phase 2**: blocked by its phase 1 (#18) and by front-end
  elaboration (#178, #179, #180).
- **Epics #21 and #25, phase 2**: blocked by the kernel (epic #17).
- **#647** (the digital side of the mixed-signal boundary): blocked by #18 and
  by the kernel work of epic #17's phase 2 (the intermediate representation,
  the event queue and the engine). It also waits for `cosim-bridge` to be
  published on crates.io, which it is not yet: until then the dependency
  cannot be added.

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

## Review against the measured profile

Epic #7's phase 2 asks for a review of the roadmap against the measured
profile (#1153). This one was made on 2026-12-26. It sets the profile of
[`docs/cocotb-profile.md`](docs/cocotb-profile.md), the record of
2026-12-15, against the order and the targets that this file and #29 state,
and says what should change. It changes nothing itself: every change it
proposes is a question under [Open direction questions](#open-direction-questions).

**The rule of #29 fires.** #29 moves the crossing-reduction work ahead of
kernel speed if the profile shows Python and interface crossings dominate,
and the profile shows that they do. On the 14 verilog-axi benches with more
than a thousand clocks, Python takes 77–89% of the simulation span under
Icarus Verilog and 71–85% under Verilator, against 3–15% and 6–19% in the
kernel and 2–4% and 2–5% inside the VPI routines cocotb calls
([§Summary](docs/cocotb-profile.md#summary)). Each crossing is cheap, about
0.09–0.17 µs for a VPI call and 8–23 µs for an entry into Python under
Icarus Verilog and 16–50 µs under Verilator, but there are many: a clock
costs 18.6–44.4 calls in, 7.3–10.7 callbacks out and 6.0–7.9 entries into
Python in the mode the Icarus Verilog runner gives, and 17.7–43.5, 4.5–7.7
and 1.2–2.9 in the mode the Verilator runner gives. What the
crossing-reduction work of [`docs/cocotb-fast.md`](docs/cocotb-fast.md) cuts
is that count, so, under the rule, it should order ahead of kernel speed
work. The profile names the first of it, trusted inertial writes, the mode
the Verilator runner already gives, and says the mechanisms that remove the
bench's own entries are worth more than any kernel work after them
([§What the result implies for the roadmap](docs/cocotb-profile.md#what-the-result-implies-for-the-roadmap)).
That answers the question the note left to the profile: Python's is the
larger share, so the trusted mode and a native clock are the levers and
kernel speed is secondary
([§6](docs/cocotb-fast.md#6-order-of-work-and-what-the-profile-must-answer)).

**What that reorders.** The rule moves no milestone of this file. Every
mechanism of the note needs the kernel and its VPI layer (epic #21's build
phase is blocked by the kernel), so kernel execution (epic #17, phase 2)
stays first, and it is measured by matching the references, which the
profile does not touch. The profile gives no reason to move a week of #29
either: #29 already counts the build of epic #21 (days 8 to 20) inside the
build of epic #17 (days 5 to 20), and where the two compete for the same
days, the rule says which goes first. What moves is the work after the
kernel exists: kernel speed work, meaning work measured by the three targets
of the README, comes after the crossing-reduction work for cocotb benches.
This file does not say so yet. Under Later the crossing-reduction mechanisms
appear last, measured beside the corpus benches passing, and no kernel speed
work is named at all. The rest of the order, gate-level and SDF, batched
regressions, the published results, the GPU study and mixed-signal, the
profile does not touch: every bench of it is RTL under cocotb. Nor does any
target concern waveform dumping, which the profile finds to cost at most 4%
of the span with a full dump on.

**Which targets the profile bounds.** Of the three targets, which the
[README](README.md#targets) sets and #29 takes as its goal, the profile
bounds one, and only on a cocotb bench:

- **10x Icarus Verilog on a single RTL run.** Bounded on a cocotb bench: with
  a kernel of unlimited speed a bench is at most 1.18 times faster under
  Icarus Verilog and 1.24 under Verilator, on the bench where the kernel's
  share is largest, so the target cannot be met there from the kernel. The
  profile ran no Verilog testbench, which is all the
  [`rtl-run`](docs/benchmarks.md#benchmark-rtl-run) design set holds, so it
  bounds nothing there.
- **10x on gate-level simulation with timing.** Not measured: the profile
  has no gate-level bench, so it does not say what the kernel's share is
  there.
- **100x on a batched regression.** Not measured: no regression was run. The
  profile notes only that, for a cocotb test, the one process per test of
  the reference arrangement is mostly Python and start-up, which is the
  reference's cost and not iapyx's.

The profile measures the references only. No iapyx code runs in it; how much
each mechanism saves is measured in epic #21's build phase; and its counts
hold for cocotb 2.1.0 and are taken again when that pin moves
([§Limits](docs/cocotb-profile.md#limits)). It does not measure pace, so
question 3 below stands as it was. Of the kernel milestone's own measure,
start-up on the largest corpus design in seconds, it sees only the cocotb
benches, where both references already start in seconds and the kernel
contributes at most 0.4 ms.

**What should change.** Two things, each asked below: the order under Later,
so that for cocotb benches the crossing-reduction work leads and kernel speed
work follows it; and the single-run target, so that it says where the kernel
can earn it and what is published for a cocotb bench. One decision is already
the operator's and is not asked here: which mode iapyx's runner defaults to,
because the trusted mode changes behaviour as well as cost
([`docs/cocotb-fast.md`](docs/cocotb-fast.md#6-order-of-work-and-what-the-profile-must-answer)).

## Open direction questions

1. The review above finds the condition of #29's rule met, so by that rule
   the crossing-reduction work of [`docs/cocotb-fast.md`](docs/cocotb-fast.md)
   orders ahead of kernel speed work. This file adopts neither of the two
   changes that would write that into the plan until the operator rules:
   - **Order.** Does cocotb compatibility, under Later, lead with trusted
     inertial writes and the mechanisms iapyx builds alone, each measured as
     it lands, with kernel speed work toward the single-run target after
     them?
   - **Target.** Should the README's single-run target say it is a claim
     about Verilog testbenches? And are cocotb benches left with a ratio and
     no target, or given one of their own, in the entries per clock the
     profile counts?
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
