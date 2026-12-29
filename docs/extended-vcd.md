# Extended VCD

[`iapyx::evcd`](../iapyx/src/evcd.rs) writes the port dumps of `$dumpports`
(IEEE 1800-2017 §21.7). The caller gives each bit of a port the value and
strength driven from outside the module and from inside it. Running the
system tasks and connecting the writer to the kernel are still planned.

## No differential test

The pinned references do not write the format, so no differential test is
possible. Probed on 2026-12-29 with a three-port module and
`$dumpports(u, "p.evcd")`:

- Icarus Verilog 13.0 stops at run time:
  `SORRY: task $dumpports() is not currently implemented.`
- Verilator 5.054 (`--binary --timing --trace-vcd`) writes a four-state VCD
  (`$var wire`, no port states or strengths) into the named file.

## What rests on what

The text of the clause was not opened for this writer.

From "Capturing Port Driver Data" in the ModelSim User's Manual 10.1c (see
[sources.md](sources.md)), which documents its output as that of IEEE
1364-2005, and tested by its tables in `iapyx/tests/evcd.rs`:

- the `p<state> <0 strength> <1 strength> <identifier>` record and the
  identifier codes `<0`, `<1`, ... in port order, with the type `port`;
- the state characters for input, output and unknown direction, and the
  strength levels 0 to 7;
- two driven sides: strengths 5 to 7 are strong and 1 to 4 weak, and a
  strong side hides a weak one. The manual's rules name the strong and weak
  cases without saying whether the two values must agree; the writer applies
  them either way, which gives the manual's example.

**To be checked against the clause:**

- the header: `$var port` with a size of `1` or `[msb:lsb]`, and nested
  `$scope module` sections;
- a vector record as one state character and one strength digit per bit,
  most significant first;
- the closing `$vcdclose #<time> $end`;
- the section names `$dumpports`, `$dumpportsoff`, `$dumpportson` and
  `$dumpportsall`, each closed by `$end`.

## Choices of this writer

- `$dumpportsoff` records every bit as `X` with strengths `6 6`.
- `$dumpportsall` is ignored while dumping is off, as are `$dumpportsoff`
  while off and `$dumpportson` while on.
- `$dumpportslimit` counts bytes. The step that would pass the limit is
  replaced by `$comment dump limit reached $end`, and nothing more is dumped
  but the `$vcdclose` of the end of the run.
- `$dumpportsflush` flushes the committed steps. The step at the present time
  stays open, so that each port has one record per time.
- A port that nothing drives is `Z`, `T` or `F` for an input, an output or an
  inout; one tri-stated from both sides is `f`.
