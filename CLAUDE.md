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
  sources). When a source is not in the register,
  [`docs/sources.md`](docs/sources.md), check its licence and add the row
  in the same PR.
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

## Direction

Where this project is going, and what is next, is in [`ROADMAP.md`](ROADMAP.md).
Read it before proposing or planning work. `WORK_PLAN.md` is a generated
snapshot of the tracker, not direction.

<!-- BEGIN LOOM ORCHESTRATION -->
This repository uses [Loom](https://github.com/2AMLogic/loom) for AI-powered development orchestration — see the Loom repository for the full guide (roles, labels, worktrees, configuration). When installed, Loom also writes a locally-substituted copy of that guide to `.loom/CLAUDE.md`.

Work is coordinated through `loom:` labels on issues and pull requests, and the same roles run either under `loom-daemon` or by hand in an attended session — daemon mode is optional. Create the labels once with `.loom/scripts/sync-labels.sh` (an install ships `.github/labels.yml` but does not create the labels on the forge). A pull request ready for review carries `loom:review-requested`; Judge reviews it and applies `loom:pr` (approved) or `loom:changes-requested`; Doctor fixes a `loom:changes-requested` pull request and returns it to `loom:review-requested`. Only a `loom:pr` pull request gets merged, and always via this repo's merge script (`.loom/scripts/merge-pr.sh`) — never a raw forge merge command such as `gh pr merge`. Full state machine: `.loom/docs/label-state-machine.md`.
<!-- END LOOM ORCHESTRATION -->

<!-- BEGIN REPO-SKILLS -->
This repository has [Repo Skills](https://github.com/2AMLogic/repo) v0.29.29 installed —
general repository hygiene and environment commands invoked as `/repo:<command>`. Run
`/repo:help` for the command list, or see `.claude/skills/repo/SKILL.md` for the full
guide. Hygiene commands apply safe, reversible fixes by default and report each
change; run with `--ask` to review first, and `--prune` to allow irreversible
removals. Managed by `install.sh` — edit outside the markers only.
<!-- END REPO-SKILLS -->
