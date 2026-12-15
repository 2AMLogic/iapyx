# Gate-level designs written here

Three small gate-level netlists with SDF files, written in this repository so
that the corpus has a gate-level workload with timing before any external
design at a permissive licence offers one. They use a generic gate library,
[`gates.v`](gates.v), whose cells name their timing paths in specify blocks
(IEEE 1364-2005 clause 15) and so can be annotated by an SDF file
(IEEE 1497).

| Design | Cells | What it does |
|---|---|---|
| [`gate-counter`](gate-counter) | 12 | A 4-bit enabling counter with a terminal-count output |
| [`gate-shift`](gate-shift) | 10 | A 4-bit shift register with a synchronous load |
| [`gate-johnson`](gate-johnson) | 7 | A 4-bit Johnson counter with an any-low-bits output |

Each directory holds the netlist (`*_gate.v`), the SDF file (`*_gate.sdf`)
and a testbench (`*_gate_tb.v`) that annotates the SDF onto the design with
`$sdf_annotate` and prints every change of the outputs with the time it
happened. The SDF files carry interconnect delays, gate delays and, on the
flip-flops, a clock-to-Q delay and setup and width checks; the delays are
round numbers chosen to be visible at a 10 ns clock, not a library's.

## What the references do with them

- **Icarus Verilog 13.0**, compiled with `-gspecify -ginterconnect`, applies
  the interconnect delays and simulates with them; it reports the timing
  checks as unsupported.
- **Verilator 5.054** ignores `$sdf_annotate` and the specify blocks
  (`SPECIFYIGN`); the entries pass `-Wno-fatal` so that it builds and runs
  the netlist without delays.

The logs under the two references therefore differ in every timestamp. That
difference is the reason the designs are in the corpus: a result comparator
has to know it, and iapyx's own SDF annotation will be measured against the
Icarus log.

## Licence

MIT, like the rest of this repository: the netlists, the gate library, the
SDF files and the testbenches are written here from the standards.
