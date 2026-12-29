# Extended VCD

[`iapyx::evcd`](../iapyx/src/evcd.rs) writes the port dumps of `$dumpports`
(IEEE 1800-2017 §21.7). The caller gives each bit of a port the value and
strength driven from outside the module (the standard's input, the test
fixture) and from inside it (its output, the device under test). Running the
system tasks and connecting the writer to the kernel are still planned.

## No differential test

The pinned references do not write the format, so no differential test is
possible. Probed on 2026-12-29 with a three-port module and
`$dumpports(u, "p.evcd")`:

- Icarus Verilog 13.0 stops at run time:
  `SORRY: task $dumpports() is not currently implemented.`
- Verilator 5.054 (`--binary --timing --trace-vcd`) writes a four-state VCD
  (`$var wire`, no port states or strengths) into the named file.

## What the writer takes from the standard

Checked against IEEE 1800-2017; the tests in `iapyx/tests/evcd.rs` cite the
same subclauses. The subclauses on extended VCD print their examples and
state lists without table or example numbers, so they are cited by
subclause. The rules of the four-state format apply where §21.7.3 and
§21.7.4 say nothing (§21.7.3).

| Behaviour | Subclause |
|---|---|
| The `$date`, `$version` and `$timescale` header sections; `$version` holds the simulator's version and the `$dumpports` commands | §21.7.4.1 |
| One `$scope module` with the full path of the module | §21.7.4.2 (example) |
| `$var port <size> <n name $end`: size `1` or `[msb:lsb]` as declared, identifier codes from `<0` upwards in port order, a concatenated port as separate entries | §21.7.4.2 |
| The record `p<state> <0 strength> <1 strength> <identifier>` | §21.7.4.1, §21.7.4.3 |
| The state characters and the strength levels 0 to 7 | §21.7.4.3, §21.7.4.3.1 |
| Two active sides: strengths 5 to 7 are strong and 1 to 4 weak. Equal values in one range give `0` or `1` with the stronger strength. A strong input against a weak output gives `d` or `u` with the input's strength, the reverse `l` or `h` with the output's | §21.7.4.3.2 |
| Only the ports that change value in a time step are listed | §21.7.4.1 |
| The sections `$dumpports`, `$dumpportsoff`, `$dumpportson` and `$dumpportsall`, each closed by `$end` | §21.7.4.1 |
| Dumping starts at the end of the time step of `$dumpports` | §21.7.3.1 |
| `$dumpportsoff` records every port as `X` and suspends changes; `$dumpportson` records every port; each is ignored if dumping is already in that state | §21.7.3.2 |
| `$dumpportsall` records every port, changed or not | §21.7.3.3 |
| `$dumpportslimit` takes a size in bytes, stops the dump there and leaves a comment | §21.7.3.4 |
| `$dumpportsflush` empties the simulator's buffer into the file | §21.7.3.5 |
| `$vcdclose #<time> $end` with the final simulation time | §21.7.3.6.1 |

The example of §21.7.4.4 and the two of §21.7.4.2 are tests.

## Choices of this writer

The clause does not settle these.

- **Vectors.** A record holds one state character and one strength digit per
  bit in each field, most significant first, never shortened. The clause
  gives the syntax of one character and one strength each, and its
  examples are scalars. The vector form follows "Capturing Port Driver Data"
  in the ModelSim User's Manual 10.1c (see [sources.md](sources.md)).
- **A vector of one bit**, `[0:0]`, keeps its index as its size.
- **Conflicts.** Two sides of different values in one range are `A`, `a`,
  `B`, `b`, `C`, `c` or `?`, each strength component the stronger of the two
  sides'. Across ranges the rule for `d`, `u`, `l` and `h` is applied whether
  or not the values agree. A strong side of unknown value has no such
  character and is `N` or `X`. A side is strong if either of its strengths is.
- A port that nothing drives is `Z`, `T` or `F` for an input, an output or an
  inout; one tri-stated from both sides is `f`.
- The strengths of the `X` that `$dumpportsoff` records are `6 6`.
- **Calls in one time step.** Each effective `$dumpportsoff` and
  `$dumpportson` writes its own section, in call order, after the section
  already pending. A section other than `$dumpportsoff` shows the values at
  the end of the step. A `$dumpportsall` in a step that already has a section
  adds none.
- `$dumpportsall` is ignored while dumping is off.
- A time given to the writer is written even if no port changed.
- `$dumpportslimit` counts every byte of the file. The step that would pass
  the limit is replaced by `$comment dump limit reached $end`, and nothing
  more is dumped but the `$vcdclose` of the end of the run.
- `$dumpportsflush` flushes the committed steps. §21.7.3.5 speaks of writing
  all port values; the step at the present time stays open, so that its
  values are final when written. It does not add a checkpoint.

## Left to the caller

The writer writes one file and does not execute tasks. The default file name
`dumpports.vcd`, the scope list, the rules on repeated `$dumpports` calls
(§21.7.3.1), ignoring a control task whose file name matches none
(§21.7.3.7) and applying a task with no file name to every file belong to
the code that runs the tasks. So does counting only primitives, continuous
assignments and procedural continuous assignments as drivers (§21.7.4.3.2).

A port of type `real` cannot be declared. §21.7.4.1 mentions the format of a
real number, but the value syntax of §21.7.4.3 has no record for one.
