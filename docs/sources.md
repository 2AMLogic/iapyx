# Sources register

Every external source this project reads, runs or cites has a row here:
what it is, its licence, how it may be used, the revision read, the date
it was read, and what it produced. The rules behind the *Access* column
are in [`CONTRIBUTING.md`](../CONTRIBUTING.md): permissively licensed
sources and the IEEE standards may be read by any session; Icarus
Verilog, `ivtest`, GTKWave and Verilator are run as external programs
by anyone, and their source is opened only by a session working a
`Spec:` issue, which writes a specification under
[`docs/specs/`](specs/) and no engine code.

## Readings

| Source | What it is | Licence | Access | Revision read | Read on | Produced |
|---|---|---|---|---|---|---|
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | reference simulator; the four-state oracle | GPL-2.0-or-later | run freely; source only through a `Spec:` issue | `v13_0`, commit `dfeee909ed9f20b4870dd93423156c0170c0e1ff` | 2026-12-15 | [`specs/scheduling.md`](specs/scheduling.md) |
| [Verilator](https://github.com/verilator/verilator) | reference simulator; the compiled, two-state oracle | LGPL-3.0-only OR Artistic-2.0 | run freely; source only through a `Spec:` issue | `v5.050`, commit `848d926ebd4addacacd294dc84e35d9d4ae8078c` | 2026-12-15 | [`specs/scheduling.md`](specs/scheduling.md) |

The oracles that produced the observed results in the specifications
were the installed binaries reporting `Icarus Verilog version 13.0
(stable) (v13_0)` and `Verilator 5.050 2026-07-01`, which correspond to
the revisions above.
