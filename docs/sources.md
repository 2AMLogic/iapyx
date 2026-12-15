# Sources

The register of every external work that iapyx is written from, checked
against, run against or takes design ideas from: standards, other projects,
test suites, tools and literature. One row per source records what it is,
its licence, when that was last read from the source itself, and which of
two classes applies.

The rule for each class is in
[`CONTRIBUTING.md`](../CONTRIBUTING.md#the-one-hard-rule-written-from-scratch-and-mit-clean).
This file is the only place sources and their licences are listed. Add a
row before opening a source that is not here.

## The two classes

- **open to all.** May be read, by anyone in any session, for understanding
  and for design ideas. Cite what a design or a piece of code took from it.
  Nothing is copied or transliterated.
- **spec route only.** Run as an external program and nothing more. Its
  source is opened only on a `Spec:` issue, by a session that writes a
  specification under `docs/specs/` and no engine code.

## Reading a row

| Column | Meaning |
|---|---|
| Source | The work, with a link to its canonical home. |
| What it is | One line. |
| Licence | The SPDX identifier read from the source's own licence notice. `n/a` for a copyrighted text that is not software. |
| Access | `open to all` or `spec route only`. |
| Read on | The date the row's licence was last read from the source. Read it again before relying on a row, and update the date when you do. |
| Revision | The revision that was read for a specification. `—` when nothing was read. |
| Spec | The specification a read produced, as a link. Filled together with Revision. |

A read for a specification gets a row of its own: the source's row stays,
and the new row names the revision read and the specification it produced.

## Register

| Source | What it is | Licence | Access | Read on | Revision | Spec |
|---|---|---|---|---|---|---|
| IEEE 1364 | The Verilog hardware description language standard, IEEE 1364-2005 | n/a | open to all | 2026-12-14 | — | — |
| IEEE 1800 | The SystemVerilog language reference manual | n/a | open to all | 2026-12-14 | — | — |
| IEEE 1497 | The delay and power calculation standard, which specifies Standard Delay Format (SDF) | n/a | open to all | 2026-12-14 | — | — |
| Papers, textbooks and tool manuals | Published methods and vendor documentation | n/a | open to all | 2026-12-14 | — | — |
| [slang](https://github.com/MikePopoloski/slang) | A SystemVerilog compiler and language services | MIT | open to all | 2026-12-15 | — | — |
| [cocotb](https://github.com/cocotb/cocotb) | A Python library for verifying RTL designs through a simulator's VPI | BSD-3-Clause | open to all | 2026-12-15 | — | — |
| [Yosys](https://github.com/YosysHQ/yosys) | An open synthesis suite for Verilog | ISC | open to all | 2026-12-15 | — | — |
| [sv-tests](https://github.com/chipsalliance/sv-tests) | A test suite that checks compliance with the SystemVerilog standard | ISC | open to all | 2026-12-15 | — | — |
| [capsaicin](https://github.com/2AMLogic/capsaicin) | The sibling circuit simulator; the netlist, waveform and results layers are shared with it where they overlap | MIT | open to all | 2026-12-15 | — | — |
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | An open-source Verilog simulator; a reference oracle | GPL-2.0-or-later | spec route only | 2026-12-15 | — | — |
| [ivtest](https://github.com/steveicarus/ivtest) | Icarus Verilog's regression test suite; the repository is archived and calls itself obsolete | GPL-2.0 | spec route only | 2026-12-15 | — | — |
| [GTKWave](https://github.com/gtkwave/gtkwave) | A waveform viewer for VCD, FST and other dump formats | GPL-2.0 | spec route only | 2026-12-15 | — | — |
| [Verilator](https://github.com/verilator/verilator) | An open-source SystemVerilog simulator and lint system; a reference oracle | LGPL-3.0 or Artistic-2.0, per its own notice | spec route only | 2026-12-14 | — | — |
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | Read for the scheduling specification: the four-state, event-driven oracle | GPL-2.0-or-later | spec route only | 2026-12-15 | `v13_0`, commit `dfeee909ed9f20b4870dd93423156c0170c0e1ff` | [scheduling.md](specs/scheduling.md) |
| [Verilator](https://github.com/verilator/verilator) | Read for the scheduling specification: the compiled, two-state oracle | LGPL-3.0 or Artistic-2.0, per its own notice | spec route only | 2026-12-15 | `v5.050`, commit `848d926ebd4addacacd294dc84e35d9d4ae8078c` | [scheduling.md](specs/scheduling.md) |

The rows dated 2026-12-14 carry the day their facts were first written
down in `CONTRIBUTING.md`: the four with no licence to read, and Verilator,
whose dual licence comes from its own notice. The rows dated 2026-12-15 were
checked that day against GitHub's licence detection for the repository
linked. The two rows with a revision record the day their source's licence
notice was read for the scheduling specification; Icarus Verilog's notice
offers version 2 of the GNU General Public License or, at the option, any
later version, so its row carries the identifier with that option. The
oracle binaries were the ones reporting `Icarus Verilog version 13.0
(stable) (v13_0)` and `Verilator 5.050 2026-07-01`.

## Checking a row

Read the licence from the source itself, never from memory or from this
table. For a project on GitHub one request returns the licence detected in
the repository:

```sh
gh api repos/<owner>/<repo> --jq .license.spdx_id
```

Where a project offers a choice of licences, its own notice is the
authority and the detection reports `NOASSERTION`.

## Not in this register

A crate from crates.io is not listed: its licence is checked where it is
declared, under the dependency rule in `CONTRIBUTING.md`. Design and test
files fetched to be simulated are not listed either. They are pinned, their
licence is recorded where they are fetched, and a GPL test file is never
committed here.
