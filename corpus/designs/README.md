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
round numbers of picoseconds against a 10 ns clock, not a library's. The
modules use `timescale 1ps/1ps` and the SDF values are whole picoseconds:
Icarus scales an annotated value by the time unit of the module it lands on,
not by the SDF file's own `(TIMESCALE)` header, and rounds to that unit's
precision, so a fraction of a nanosecond against a 1 ns unit is rounded to
zero without a warning. `tools/corpus/tests/test_gates.py` fails on that.

## What the references do with them

- **Icarus Verilog 13.0**, compiled with `-gspecify -ginterconnect`, applies
  the `IOPATH` delays (for example the 80 ps clock-to-Q, visible as
  `35080 ps`), and the interconnect delays between whole nets. It reports
  the timing checks as unsupported, and an `INTERCONNECT` whose end is a
  bit-select of a vector net (`f2/q` onto `q[2]` in `gate-shift` and
  `gate-johnson`) as `SDF ERROR: Could not find intermodpath!` and skips it;
  the run still completes.
- **Verilator 5.054** ignores `$sdf_annotate` and the specify blocks
  (`SPECIFYIGN`); the entries pass `-Wno-fatal` so that it builds and runs
  the netlist without delays.

The two logs therefore differ, for three reasons: Icarus timestamps
carry the annotated delays (`35080 ps`) where Verilator's are whole clock
edges (`35000 ps`); Verilator's two-state model starts `q` at `0000` where
Icarus starts at `xxxx`; and the annotated paths make Icarus emit a
separate line for a delayed output that Verilator folds into one. That
difference is the reason the designs are in the corpus: a result comparator
has to know it, and iapyx's own SDF annotation will be measured against the
Icarus log, which now does carry delays to measure against.

## Licence

MIT, like the rest of this repository: the netlists, the gate library, the
SDF files and the testbenches are written here from the standards.
