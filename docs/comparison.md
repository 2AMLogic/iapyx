# Comparing two simulation runs

The result comparator, [`tools/result-compare`](../tools/result-compare/README.md),
decides whether two simulation runs of one design gave the same result: a
run of iapyx against a run of a reference, or the two references against
each other. It compares three artifacts, names the first divergence and
exits non-zero:

```
result-compare --vcd reference.vcd actual.vcd --log reference.log actual.log --exit 0 0
```

| Artifact | What is compared | Where the rule comes from |
|---|---|---|
| The waveform | Two value change dumps, signal by signal at each time, with four-state values | The VCD file format of IEEE 1364-2005 clause 18 and IEEE 1800-2017 clause 21; the scheduling semantics of IEEE 1364-2005 clause 11 and IEEE 1800-2017 clause 4 |
| The output text | The `$display` output, line by line, under the normalisation list below | The display tasks of IEEE 1364-2005 clause 17.1 |
| The end of the run | The exit status of each simulator and the time at which `$finish` ran | `$finish` ends the simulation after the current time step ([`scheduling.md`](specs/scheduling.md), S29) |

A missing artifact is not compared; an unreadable or malformed one stops
the comparison with exit status 2. Exit status 1 means a divergence was
found and the first one is printed.

## The waveform rule: the end of each time step

The standard orders a time step into regions, and within the active
region it leaves the order in which the processes that are ready run to
the implementation (IEEE 1364-2005, clause 5.4.2 *Nondeterminism* and
clause 11; IEEE 1800-2017, clause 4). Two consequences follow for two
simulators that both implement the standard:

- **Intermediate values.** A signal assigned twice in one time step may
  hold its intermediate value when another process reads it, or not,
  depending on the order the implementation chose. A dump that writes
  each change as it happens shows the intermediate value; one that
  writes each signal once per time step does not. Icarus Verilog does
  the first, Verilator the second.
- **The order of changes at one time.** Two signals that change at the
  same time may be written in either order, and what the standard
  guarantees about them is only what holds once every event of that
  time has run.

The comparator therefore compares **the value each signal holds after
every change at one time has been applied**, never the sequence of
changes within that time:

> Two dumps agree when, at every time at which either dump records a
> change, every signal compared holds the same value in both once all
> the changes of that time are applied.

The [iapyx VCD writer](../iapyx/src/vcd.rs) follows this rule. It writes
each changed signal once, with its final value, when time advances or the
caller finishes the dump. Equal time stamps stay in the same step. An
explicit time with no changes is preserved, including the end of a run.

The initial checkpoint is `$dumpvars`. Calling `$dumpall` before any time
or value change schedules that initial checkpoint at time zero. A checkpoint
takes the place of ordinary changes for that step. Switching dumping on or
off replaces any pending checkpoint, so the final switch at a time wins.
`$dumpoff` records unknowns (`x` for a bit, `bx` for a vector) and leaves
parameters and events at their last dumped values, as in Icarus Verilog 13.0.
A real has no four-state digit in the real change syntax of IEEE 1364-2005
§18.2.5, so the writer uses `rNaN` as observed with Icarus Verilog 13.0.
The writer keeps tracking values while dumping is off. `$dumpon` records
the current values and resumes dumping. `$dumpall` records all values
while dumping is on.

The times compared are the union of both dumps' times. A signal holds
its last value until it changes, so a change present in one dump and
absent from the other is seen at that time as a value the other dump
does not reach, or reaches at another time. The first divergence is the
earliest such time; at that time, the first signal in the reference
dump's declaration order.

What the rule tolerates is exactly what the standard leaves open. What
it does not tolerate:

- a signal whose value differs at the end of any time step, including
  the value a design's own process observed;
- a change that one dump makes at a different time than the other;
- a signal declared in one dump and not the other (the first one is
  named), unless `--intersection` restricts the comparison to the
  signals both declare;
- a signal declared with another width, or as a real where the other
  declares bits.

The same-time differences the two references show are written down in
[`scheduling.md`](specs/scheduling.md), sections S5 to S13 and S19 to
S22: the order processes start at time zero, the order among waiters on
one event, the order non-blocking updates wake processes, how far
combinational logic propagates per active event, and glitches within
one pass. All of them are differences the rule above compares away when
the end of the time step agrees, and none when it does not.

### A two-state run beside a four-state one

The standard gives a variable that nothing has assigned the value `x`,
and an `x` that reaches a gate output stays `x`. A two-state simulator
has no `x`: Verilator reads every unknown bit as `0`, so each design
starts with a difference at time 0 between it and a four-state
simulator, and a bus that settles bit by bit differs again while any
bit is unknown. `--known-only` compares a signal only at the times the
reference value has no `x` or `z` bit; at a time when the reference
holds an unknown bit, the actual is not compared. It is the option for
a two-state run against a four-state one, and `tools/corpus/corpus
compare` passes it unless asked to be strict. A comparison of two
four-state runs leaves it off, and unknown values are compared like any
other.

### Time units

Two dumps may declare different `$timescale`s. Every time is converted
to femtoseconds before the two are merged, so `#5000` in a dump at 1 ps
and `#5` in one at 1 ns are the same time. A divergence is printed in
the reference dump's own ticks and timescale (`25000 (1ps)`), or in
femtoseconds when the reference's ticks do not divide it.

## Reading a dump

The reader is written from the format description of IEEE 1364-2005
clause 18: the layout of clause 18.2.3 (a declaration part, then the
value changes), the keyword commands of clause 18.2.4 (`$timescale`,
`$scope`, `$upscope`, `$var`, `$comment`, `$enddefinitions`) and the
value changes of clause 18.2.5 (scalars, vectors and real numbers), with
the string value change of IEEE 1800. Beyond the letter of the format,
it reads what the two references write, observed on dumps produced by
the pinned versions:

- **Tokens, not lines.** A keyword and its words may share a line or
  sit on lines of their own; Verilator writes `$version Generated by
  VerilatedVcd $end` on one line, Icarus one word per line.
- **Scope types.** The type word of `$scope` (`module`, `begin`,
  `fork`, `task`, `function`) is read and not interpreted; a signal's
  name is its scope path joined with dots.
- **The index after a name.** A `$var` may carry a range after the
  name (`q [3:0]`) and, with port dumping, more words; the name is the
  word before them.
- **One code, several names.** A net seen under two names (a port and
  the net connected to it) is declared twice under one identifier code;
  a change on the code changes both.
- **A short vector.** A vector shorter than its declared width is padded
  on its left: with its leading `x` or `z` when it starts with one, and
  with `0` otherwise. Icarus drops leading zeros and collapses a leading
  run of `x` or `z` to one character (`8'bxxxx_xxxx` is written `bx`,
  `4'b00x1` as `b0x1`, `4'b0001` as `b1`); Verilator writes the full
  width. A vector wider than its declaration is refused.
- **Dump blocks.** `$dumpvars`, `$dumpall`, `$dumpon` and `$dumpoff`
  are read as the value changes they contain. Icarus writes the
  parameters in a `$dumpall` before its first time marker; a value
  written before the first time is read at time 0.
- **Reals and strings.** A real is compared by its value, so `r1.50`
  and `r1.5` agree; a string by its text.

What is refused, with the line and column: the extended format's
upper-case `X` and `Z` (the four-state format writes them lower-case),
a keyword the reader does not know, a time earlier than the one before
it, a value change for an undeclared code, a variable declared twice
under one path, and a dump with no `$timescale`.

## The normalisation list for output text

Two logs are compared line by line after the normalisations that are on
by default have been applied to both. Each entry names what it removes
and why that is not the design's output.

| Normalisation | Default | What it does | Why |
|---|---|---|---|
| Line endings | on | A carriage return before a line feed is dropped | The same text written through a different pipe |
| Trailing whitespace | on | White space at the end of a line is dropped | Invisible in the text a `$display` wrote |
| Trailing blank lines | on | Empty lines at the end of the log are dropped | How many follow the last line is the simulator's choice |
| Simulator lines | on | The lines the simulators print themselves are dropped (the list is below) | They are the simulator's output, not the design's |
| `--ignore-line <text>` | off | Every line containing `<text>` is dropped | For a line the design prints that the run makes differ: a build path, a wall-clock time |
| `--replace <from>=<to>` | off | `<from>` becomes `<to>` in every line | The same, for a word inside a line |
| `--no-normalise` | off | Every default entry is switched off | To compare the logs byte for byte |

The simulator lines are those Icarus Verilog 13.0 and Verilator 5.054
print around a dump file and a `$finish`:

| Line contains | Printed by | What it is |
|---|---|---|
| `VCD info:` | Icarus | The dump file was opened |
| `$finish called at ` | Icarus | Its `$finish` message, with the time |
| `: Verilog $finish` | Verilator | Its `$finish` message, with the file and line |
| `SDF WARNING:` | Icarus | A part of an SDF file it did not apply, or a file it could not open |
| `- Verilator:` | Verilator | The lines of its simulation report |
| `- S i m u l a t i o n` | Verilator | The report's banner |

A `$display` that happens to print one of these is dropped too;
`--no-simulator-lines` keeps every line when that matters. A time the
design prints with `$time` is never normalised: it is the design's
output, and a difference in it is a divergence to explain, not to hide.
The first differing line is named by its number in the reference, with
both lines; a log that ends early is named as `the end of the log`.

## The end of the run

**Exit status** is given with `--exit <reference> <actual>`; two
different statuses are a divergence. The corpus tool passes the status
each simulator returned.

**The `$finish` time** is read from both logs when `--log` is given.
Icarus Verilog 13.0 prints `<file>:<line>: $finish called at <time>
(<multiplier><unit>)`, the time counted in the simulation's precision
(`1100 (10ps)` and `110 (100ps)` are both 11 ns, and the multiplier is
part of the reading), and Verilator 5.x prints `- Verilator: $finish at
<time><unit>;`; the two are compared as times, so `82000 (1ps)` and
`82ns` agree. A log that prints it in one run and not the other is a
divergence; when neither prints it, the time is not compared. The end
of a dump is compared in any case: the last time at which anything
changes is a time like any other.

## What the references do with the corpus designs

[`tools/corpus/corpus compare`](../tools/corpus/README.md) runs a design
of [`corpus/manifest.toml`](../corpus/README.md) under both references
and compares the two runs with the rules above: `--known-only` unless
`--strict`, every artifact, every divergence. A Verilog testbench runs
under a dump wrapper written in this repository; a cocotb bench runs
unchanged while each reference writes a dump
([`tools/corpus/README.md`](../tools/corpus/README.md)). A design
**compares equal** when the comparator finds no divergence; with
`--intersection` it says so for the signals both dumps declare. The
record:

| | |
|---|---|
| Date | 2026-12-15 |
| Host | Intel Xeon Platinum 8488C, 16 hardware threads shared with other jobs, 61 GiB, Ubuntu 24.04.4 on Linux 7.0.0-1018-aws |
| Threads | 1 for every simulation; the Verilator model builds with `-j 2` |
| References | Icarus Verilog 13.0 and Verilator 5.054, the pinned builds of `tools/oracle/pins.toml`; cocotb 2.1.0 for the cocotb benches |
| Commands | The two below, each once plain and once with `--intersection` |

```sh
tools/corpus/corpus compare picorv32-ez sqrt-pipelined mulacc-pipelined crc32-stream \
    gate-counter gate-shift gate-johnson gate-bank --json
tools/corpus/corpus compare cocotb-adder cocotb-dff cocotb-counter cocotb-matrix-multiplier \
    axil-ram axil-register axil-adapter axil-cdc axis-register axis-adapter axis-rate-limit \
    axi-cdma axi-dma-rd eth-axis-rx eth-axis-tx axi-fifo axi-register axi-adapter axi-ram \
    --python venv/bin/python --json
```

Twenty-seven designs were compared: every design of the corpus that
completes under both references, the eight with a Verilog testbench and
the nineteen with a cocotb bench. Eleven compare equal with
`--intersection`; every other difference is recorded below with its
cause.

### The eight designs with a Verilog testbench

The wrapper instantiates the testbench as `iapyx_top.tb_i` and dumps
from it.

| Design | Outcome | The difference, and why |
|---|---|---|
| `picorv32-ez` | differs; **equal** with `--intersection` (275 signals, 2201 time steps, 0 to 11000000 ps, 272 log lines, `$finish` at 11 us) | Only the signal set differs: Verilator declares the 32 words of the `cpuregs` array and three more signals that Icarus's dump does not carry. Icarus does not write unpacked arrays; nothing simulated differs. |
| `sqrt-pipelined` | differs | Icarus declares three integers of generate loops (`mask_4[0].i`, `mask_4[1].i`, `pipeline[0].i`) that Verilator does not; with `--intersection`, the parameter `OUTPUT_BITS` is 33 bits in the Icarus dump and 32 in Verilator's (the first cause of the cocotb table below). Both dumps end at 10060000 ps; the `$finish` time prints as `10060000 (1ps)` and as `10us`, which agrees within the rounding of Verilator's print. |
| `mulacc-pipelined` | differs; **equal** with `--intersection` (42 signals, 120357 time steps, 1 log line, `$finish` at 402 us) | Only the signal set differs: the static variable of the testbench's `xorshift` function is `tb_i.xorshift.x` in the Icarus dump and `tb_i.xorshift__Vstatic__x` in Verilator's. |
| `crc32-stream` | differs; **equal** with `--intersection` (36 signals, 223912 time steps, 1 log line, `$finish` at 746 us) | Only the signal set differs: the static variables of the `xorshift` function and of the `crc_byte` task, named `tb_i.xorshift.x`, `tb_i.crc_byte.d`, `tb_i.crc_byte.fb` and `tb_i.crc_byte.i` by Icarus and `xorshift__Vstatic__x`, `crc_byte__Vstatic__fb` and `crc_byte__Vstatic__i` by Verilator. |
| `gate-counter` | differs | `iapyx_top.tb_i.uut.d` at 30000 ps: Icarus `0000`, Verilator `0001`; the first log line is `180 ps q=xxxx tc=0` against `35000 ps q=0001 tc=0`. Verilator 5.054 does not annotate SDF ([`corpus/README.md`](../corpus/README.md)), so its outputs change at the clock edge where Icarus's change a delay later; and its two-state start reads `xxxx` as `0000`. |
| `gate-shift` | differs | `iapyx_top.tb_i.uut.d` at 30000 ps: `0000` against `1010`; `5090 ps q=0000 ends=x q0n=x` against `35000 ps q=1010 ends=1 q0n=1`. The same two causes. |
| `gate-johnson` | differs | `iapyx_top.tb_i.q` at 35000 ps: `0000` against `0001`; `5090 ps q=0000 any_low=x` against `35000 ps q=0001 any_low=1`. The same two causes. |
| `gate-bank` | differs | With `--intersection`, `iapyx_top.tb_i.uut.d9` at 35200 ps: `0000` against `0001`; the first log line is `5090 ps q[3:0]=0000` against `45000 ps q[3:0]=0001`. The same two causes; the signal set differs as in `mulacc-pipelined`. |

No divergence among the eight is a same-time ordering difference: at
every time step the end-of-time-step rule found either agreement or a
value that one reference reaches at another time, and each of those is
one of the causes above (dump coverage, and SDF annotation with the
two-state start). The gate-level differences are the ones the corpus
was built to show; iapyx's own SDF annotation is measured against the
Icarus log.

### The nineteen designs with a cocotb bench

A cocotb bench names the design as the top module, so the wrapper
cannot be its root. The bench runs unchanged instead, and each
reference writes `dump.vcd`: Verilator through the trace main that
cocotb links into every model it builds, started with `--trace`;
Icarus through a second top-level module, written in this repository,
that calls `$dumpvars` on the design. Both references run the bench
with `COCOTB_RANDOM_SEED=0`. The log compared is the simulator's own
log, after `--ignore-line` for the line that names the simulator and
for the rows of cocotb's result table, which carry wall-clock times.

Plain, every one of the nineteen differs in the signal set. The model
cocotb builds of Verilator declares the top-level ports once more under
a `$rootio` scope, and, as in `picorv32-ez`, the words of unpacked
arrays that Icarus does not write. In `cocotb-matrix-multiplier` Icarus
also declares the integers of a loop inside a function
(`multiply.$ivl_for_loop0.i`) that Verilator does not. With
`--intersection`:

| Design | Outcome with `--intersection` | Cause |
|---|---|---|
| `cocotb-adder` | **equal**: 4 signals, 12 time steps, 13 log lines | |
| `cocotb-dff` | **equal**: 3 signals, 24 time steps, 10 log lines | |
| `cocotb-matrix-multiplier` | **equal**: 10 signals, 18037 time steps | |
| `axil-cdc` | **equal**: 141 signals, 97858 time steps | |
| `axis-register` | **equal**: 50 signals, 43317 time steps | |
| `axis-adapter` | **equal**: 35 signals, 45269 time steps | |
| `axis-rate-limit` | **equal**: 66 signals, 94699 time steps | |
| `axi-register` | **equal**: 337 signals, 818783 time steps | |
| `axil-register` | differs: output text, line 2533; the waveform is equal (135 signals, 9745 time steps) | 3 |
| `axi-adapter` | differs: output text, line 23548; the waveform is equal (422 signals, 676063 time steps) | 3 |
| `axi-cdma` | differs: `axi_cdma.CYCLE_COUNT_WIDTH` is 34 bits in the Icarus dump and 32 in Verilator's; output text, line 604 | 1, 3 |
| `axi-dma-rd` | differs: `axi_dma_rd.CYCLE_COUNT_WIDTH`, 34 bits against 32 | 1 |
| `eth-axis-rx` | differs: `eth_axis_rx.CYCLE_COUNT`, 34 against 32 | 1 |
| `eth-axis-tx` | differs: `eth_axis_tx.CYCLE_COUNT`, 34 against 32 | 1 |
| `axi-ram` | differs: `axi_ram.VALID_ADDR_WIDTH`, 33 against 32 | 1 |
| `axi-fifo` | differs: `axi_fifo.axi_fifo_rd_inst.ID_OFFSET`, 33 against 32 | 1, 2 |
| `cocotb-counter` | differs: output text, line 14; the waveform is equal (6 signals, 339 time steps) | 2 |
| `axil-ram` | differs: `axil_ram.VALID_ADDR_WIDTH`, 33 against 32; output text, line 1983 | 1, 4 |
| `axil-adapter` | differs: `axil_adapter.s_axil_araddr` at 36120008 ps; output text, line 2538 | 4 |

The causes:

1. **The width of a parameter in the dump.** Icarus writes a parameter
   with the width of the expression as it evaluated it, observed as the
   32 bits of an unsized number and one carry bit for each addition or
   subtraction. `LEN_WIDTH - AXI_BURST_SIZE + 1` (`CYCLE_COUNT_WIDTH`
   of `axi-cdma` and `axi-dma-rd`) and `(HDR_SIZE+BYTE_LANES-1)/BYTE_LANES`
   (`CYCLE_COUNT` of `eth-axis-rx` and `eth-axis-tx`) are 34 bits,
   `ADDR_WIDTH - $clog2(STRB_WIDTH)` (`VALID_ADDR_WIDTH` of `axil-ram`
   and `axi-ram`) is 33, and the chain of offsets in `axi-fifo`
   (`ID_OFFSET = LAST_OFFSET + 1`, `RESP_OFFSET = ID_OFFSET + ID_WIDTH`,
   ...) reaches 36. Verilator writes 32 for each. The values agree in
   the bits both declare; the comparator, which refuses a signal
   declared with another width, names the declaration and stops. To
   see past it, every parameter was renamed in copies of both dumps so
   that `--intersection` leaves it out, and the copies were compared
   the same way: `axi-ram` (90 signals, 1046467 time steps),
   `axi-cdma` (164, 55894), `axi-dma-rd` (136, 11260), `eth-axis-rx`
   (75, 553516) and `eth-axis-tx` (70, 553804) are then **equal**;
   `axi-fifo` names cause 2 and `axil-ram` cause 4.
2. **The two-state start.** Verilator reads an unknown bit as 0. In
   `cocotb-counter` the bench prints two inputs it has not driven yet,
   at 2 ns: `Logic('Z')` and `LogicArray('ZZZZZZZZ', ...)` under
   Icarus, `Logic('0')` and `LogicArray('00000000', ...)` under
   Verilator. In `axi-fifo`, `store_output` of the read FIFO is 0
   under Icarus and 1 under Verilator from 10000 ps on: its condition
   `s_axi_rready || !s_axi_rvalid` is unknown there, because
   `s_axi_rvalid` being a register that reset has not reached yet;
   Icarus does not take a branch whose condition is unknown and leaves
   the default `1'b0`, while Verilator reads the register as 0, the
   condition as true, and enters the branch.
3. **The order of the bench's lines within one time.** The stress tests
   log from a read master and a write master that run as concurrent
   tasks. When both are ready at the same simulation time, each
   reference resumes them in its own order, and the two lines they
   print at that time come out swapped: `Write data` before `Read
   data` at 23620.01 ns in `axil-register`, `Write burst` before
   `Read burst` at 8310.00 ns in `axi-cdma` and at 3288320.02 ns in
   `axi-adapter`, and `Read data` before `Write data` at 29730.01 ns
   in `axil-adapter`, in that order under Icarus and the other way
   round under Verilator. With
   the lines of each log grouped by their time stamp and each group
   compared as a set of lines, the two logs differ in nothing else:
   294 of 3434 groups are reordered in `axil-register`, 468 of 6557 in
   `axi-cdma` and 2 of 13238 in `axi-adapter`, and no group holds
   different lines. The waveform rule compares such an order away; the
   text rule compares line by line and names the first swapped pair.
4. **The stimulus after a reordering.** In `axil-ram` and `axil-adapter`
   the stress test starts sixteen workers that draw from Python's one
   random stream. Once a reference resumes two ready workers in the
   other order (`Write complete` before `Read complete` at 47200.01 ns
   in `axil-ram`), the next random numbers go to different workers and
   the bench drives a different stimulus from there on: the first
   waveform divergence is `s_axil_araddr`, an input, at 47280.008 ns
   in `axil-ram` and at 36120.008 ns in `axil-adapter`, after a
   reordering at 29730.01 ns, and the logs hold different lines from
   then on. Up to that time the two dumps agree. Each reference
   compared with itself over two runs of `axil-adapter` is equal
   (Icarus: 182 signals, 18013 time steps; Verilator: 222, 18043), so
   the difference is between the references, not within one.

The waveform of every design whose stimulus stayed the same is equal at
each time the comparator reached, and the time it stopped is one of
the four above. The two of cause 4 compare the references only up to
the moment the bench made them diverge.

## Licence boundary

The reader is written from the standard's description of the format and
from dumps the references produced when run as external programs, which
[`CONTRIBUTING.md`](../CONTRIBUTING.md) allows. Nothing is copied or
translated from the source of Icarus Verilog, Verilator or GTKWave. The
dump wrapper, the designs under `tools/result-compare/tests/designs/`
and every dump quoted in the tests are written in this repository.
