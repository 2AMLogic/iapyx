# Working in iapyx

A from-scratch MIT Rust simulator for Verilog and SystemVerilog. Read
[`README.md`](README.md) for the plan and
[`CONTRIBUTING.md`](CONTRIBUTING.md) before writing code.

## Rules for this repo

- **Licence boundary.** Never copy or translate code or test files from
  another simulator. Icarus Verilog, its `ivtest` suite, GTKWave and
  Verilator source is opened only on a `Spec:` issue, by a session that
  writes a behavioural specification under `docs/specs/` and no engine
  code; every other session works from the IEEE standards, documentation
  and those specs (`CONTRIBUTING.md` §The spec route for copyleft
  sources). When a source is not in the table there, check its licence
  and add the row in the same PR.
- **The standard decides; the references are the oracles.** Every feature
  is differentially tested against Icarus Verilog and Verilator. Where
  they disagree, cite the IEEE clause and record the disagreement.
- **No unmeasured performance claims.** A number in the README or docs
  carries its design, hardware, thread count, reference version and
  reproducing command.
- **Measure before optimizing.** SIMD, threading and GPU work follows a
  committed profile that shows where the time is.
- **Whole-language scope.** Do not narrow the supported language to make
  an issue easier; report an unsupported construct with a clear error and
  file the gap.
- **Public repo.** Nothing from a private 2AM Logic repo (designs, fleet
  figures, unreleased plans) goes into code, docs, issues or commit
  messages here.
- **Siblings first.** Netlist, waveform and results layers are shared with
  `capsaicin` where they overlap; check there before building a second
  one, and take shared code by pinned reference.
