# Where cocotb benches spend their time

The profile of epic #21. It measures where the wall time of a cocotb bench
goes under the pinned reference simulators, between the simulator kernel,
the interface crossings, the Python interpreter and waveform dumping, and
how many crossings each simulated clock costs. The benches are the cocotb
benches of the [design corpus](../corpus/README.md), run unchanged with
[`tools/cocotb-profile`](../tools/cocotb-profile/README.md). Every table
below is computed from the committed samples by that tool, and a test fails
when this document and the samples disagree. It is a measurement of the
references, not of iapyx: no iapyx code runs in it, and no ratio with iapyx
is claimed.

## Summary

1. **Python has most of the time.** On the 14 verilog-axi benches with more than a
   thousand clocks, Python takes 77–89% of the
   simulation span under Icarus Verilog and 71–85%
   under Verilator, of which the first entry is
   1–26% and
   1–35%. The simulator kernel takes 3–15%
   and 6–19%; the VPI routines that cocotb calls,
   2–4% and 2–5%.
   Per clock that is 50.9–220.7 µs of Python against
   2.56–16.26 µs of kernel under Icarus
   Verilog, 23.7–189.0 µs against
   5.32–13.93 µs under Verilator.
2. **Crossings per clock.** Under Icarus Verilog, in the mode its runner
   gives, each clock costs 18.6–44.4 VPI calls in,
   7.3–10.7 callbacks out and
   6.0–7.9 entries into Python. Under Verilator,
   whose runner trusts inertial writes, 17.7–43.5
   calls in, 4.5–7.7 callbacks out and
   1.2–2.9 entries into Python. A VPI call
   costs about 0.09–0.17 µs; an
   entry into Python costs 8–23 µs under
   Icarus Verilog and 16–50 µs under Verilator.
3. **A short bench is start-up.** The three cocotb examples spend
   82–85% of their span under Icarus Verilog and 79–87% under Verilator in
   the first entry into Python, where cocotb imports the test modules and
   discovers the tests, and 39–48 ms
   before that in starting the interpreter and importing cocotb. The AXI
   benches spend 1–26% there.
4. **Waveform dumping is small next to Python.** With a full dump of the
   design switched on, the kernel grows by at most 4% of the span,
   and on most of the benches the difference is within their run-to-run spread.

## Record

The fields are those of [`docs/benchmarks.md`](benchmarks.md#a-number-is-published-only-as-a-record).
There is no iapyx side to compare with yet, so the result is the split
itself and no ratio is given, and this is not a row of that document's
results table.

| Field | What this profile records |
|---|---|
| Design | The 19 cocotb benches of the corpus that complete under both references: cocotb's adder, simple_dff, first_steps and matrix_multiplier examples (BSD-3-Clause), and 15 AXI and Ethernet modules of `alexforencich/verilog-axi` at `516bd5d` (MIT); each at the pin and revision of [`corpus/manifest.toml`](../corpus/manifest.toml) |
| Stimulus | Each design's own cocotb bench, unmodified: `tools/corpus/requirements.txt` pins cocotb 2.1.0, pytest 9.2.0, cocotbext-axi 0.1.28 and cocotb-test 0.3.0 |
| Hardware | Intel Xeon Platinum 8488C, 8 cores and 16 hardware threads shared with other jobs (a KVM guest), 61 GiB, Ubuntu 24.04.4 on Linux 7.0.0-1018-aws, the kind of machine behind the B1 records of `docs/benchmarks.md`; no CPU frequency governor is exposed to the job, and the load average was 3 to 4 before the runs |
| Toolchain | No iapyx code. The profiler: C compiled by `cc` 13.3.0 with `-O2`; its Python half and the benches on CPython 3.12.12 |
| Reference | Icarus Verilog: `Icarus Verilog version 13.0 (stable) (v13_0)`; Verilator: `Verilator 5.054 2026-11-01 rev vUNKNOWN-built20261215`; both built by `tools/oracle/oracle ensure` from `tools/oracle/pins.toml`, with the options each entry's recipe and `cocotb_tools.runner` give |
| Threads | One thread for every simulation; the Verilator model is built with `-j 2` |
| Command | `tools/cocotb-profile/cocotb_profile.py run --ci --sim icarus --repeat 3 --python venv/bin/python --out results`, then the same with `--sim verilator`, then the five benches of the wave set with `--waves`; `report` prints the tables; the full sequence is under [Reproducing](#reproducing) |
| Timed span | Wall: the simulator process, from the call that starts it to its exit, compilation excluded. Span: from the first callback the simulator makes into cocotb to cocotb's last activity. Start-up: from the profiler's load to that first callback |
| Samples | Three simulator processes per bench, no warm-up discarded; the median of each quantity, with the smallest and largest wall beside it |
| Result | The split of the span into kernel, calls in, callbacks out and Python, and the crossings per clock, for every bench: the tables under [Results](#results) |
| Date | 2026-12-15 |

## Method

**The classes.** The span of a bench is divided into four disjoint parts, each
a set of intervals on the simulator process's timeline:

- **Kernel.** The simulator runs with no cocotb code in progress: its event
  queue, evaluation and, when a dump is on, waveform dumping.
- **Calls in.** A VPI routine that cocotb called is executing in the
  simulator: the whole body of the routine, whoever in cocotb called it.
- **Callbacks out.** The simulator has called the callback function cocotb
  registered, and cocotb's C and C++ layers are running: its VPI shim, its
  GPI layer and the Python binding, outside Python and outside VPI routines.
  This includes the callbacks cocotb filters without telling Python, such as
  a value change that is not the edge a trigger waits for.
- **Python.** The GPI layer has called a function in Python and that function
  is running: the interpreter on cocotb's scheduler and on the bench, and the
  C extension code they call, outside VPI routines.

Calls in are nested in callbacks, and Python in both, so each class takes the
nested time off and the four add up to the span. The tables show Python in
two parts, the first entry and the rest, because the first entry is a cost a
bench pays once. Two more intervals complete
the wall: **start-up**, from the profiler's load to the first callback, in
which the simulator loads cocotb's shim, cocotb starts the embedded
interpreter and imports its own modules and registers with the simulator; and
the exit, in which cocotb writes its results and the interpreter shuts down.
The **first entry** is the first function the GPI layer calls in Python; it
is where cocotb imports the test modules and discovers the tests.

**How it is measured.** The tool sits between cocotb's shim and the simulator
the way [`tools/vpi-trace`](../tools/vpi-trace/README.md) does: a copy of the
shim has its `vpi_*` imports renamed, and the profiler defines them, times
each call and forwards it. `vpi_register_cb` hands the simulator a callback
function of the profiler's, which times cocotb's handler around the call. In
Python, a `.pth` file in the venv wraps the functions cocotb hands to the GPI
layer, so every call from the simulator into Python is timed from Python, and
the profiler is told when Python is entered and left, to attribute the VPI
calls made from Python. All times are read from `CLOCK_MONOTONIC`, the clock
of Python's `time.monotonic()`, so the runner's own stamps lie on the same
line. The profiler makes no VPI call of its own during a bench: the simulator
time a timer fires at is placed from the clock, and the clock's edges are
counted by one value-change callback the profiler registers on the clock
signal at the first callback cocotb receives.

**What is counted.** A clock is a change of the clock signal to 1, from 0 or
from X or Z. The clock is the first of `clk`, `clk_i` and `clock` that is a
signal of the toplevel cocotb was given; `axil-cdc`, with two clocks named
otherwise, and `cocotb-adder`, with none, have no clock and no crossings per
clock. Calls in count every VPI routine cocotb calls, callbacks out every
call of cocotb's callback function, into Python every function the GPI layer
calls in Python. cocotb queues a callback that arrives while its handler is
reacting and runs it before returning, so one call of the handler is one
visit, whatever the simulator did meanwhile.

**Waveform dumping** is measured by running the same benches with the
runner's `waves` on, the way a user switches it on: cocotb's dump module
writes an FST file of the whole design under Icarus Verilog, and the model is
built with `--trace` under Verilator. Dumping happens in the kernel, so the
dump's cost is the difference of the kernel with the dump on and off.

## Results under Icarus Verilog 13.0

Under Icarus Verilog 13.0 the 14 verilog-axi benches with more than a thousand clocks spend 77–89% of the span in Python, 3–15% in the kernel and 2–4% inside VPI routines. cocotb's matrix multiplier is the heaviest bench per clock, at 63 calls in and 394 µs of Python a clock, with 28% of its span in the kernel.

### Time

Shares of the simulation span, Python in its two parts; the wall is the median of three samples with the smallest and largest beside it.

<!-- profile:split -->
| Bench | Lines | Clocks | Wall (s) | Wall min–max (s) | Start-up (s) | Span (s) | Kernel | Calls in | Callbacks out | Python | First entry |
|---|---|---|---|---|---|---|---|---|---|---|---|
| cocotb-dff | 15 | 12 | 0.378 | 0.333–0.412 | 0.043 | 0.331 | 0% | 0% | 14% | 0% | 84% |
| cocotb-adder | 16 | - | 0.332 | 0.317–0.342 | 0.039 | 0.286 | 0% | 0% | 15% | 0% | 85% |
| cocotb-counter | 30 | 168 | 0.304 | 0.298–0.321 | 0.048 | 0.243 | 0% | 0% | 15% | 3% | 82% |
| cocotb-matrix-multiplier | 60 | 9020 | 5.341 | 4.416–5.360 | 0.048 | 5.273 | 28% | 2% | 2% | 64% | 3% |
| axil-ram | 183 | 7196 | 1.596 | 1.457–1.605 | 0.059 | 1.526 | 7% | 2% | 6% | 66% | 19% |
| axis-rate-limit | 260 | 47342 | 3.178 | 3.163–3.221 | 0.040 | 3.129 | 12% | 3% | 7% | 72% | 7% |
| axis-register | 280 | 22031 | 2.063 | 1.639–2.488 | 0.041 | 2.008 | 6% | 3% | 7% | 71% | 12% |
| axis-adapter | 327 | 21774 | 1.878 | 1.716–1.911 | 0.040 | 1.825 | 3% | 3% | 7% | 74% | 12% |
| axi-ram | 373 | 522819 | 38.485 | 38.206–39.097 | 0.038 | 38.436 | 14% | 3% | 5% | 78% | 1% |
| eth-axis-rx | 405 | 276757 | 19.549 | 19.154–20.034 | 0.041 | 19.498 | 13% | 4% | 6% | 75% | 2% |
| eth-axis-tx | 409 | 276901 | 18.194 | 17.542–18.433 | 0.038 | 18.144 | 13% | 4% | 6% | 75% | 3% |
| axil-cdc | 613 | - | 2.862 | 2.821–3.142 | 0.035 | 2.818 | 6% | 3% | 6% | 77% | 7% |
| axi-dma-rd | 692 | 5629 | 0.881 | 0.863–0.934 | 0.039 | 0.832 | 9% | 2% | 7% | 56% | 26% |
| axil-adapter | 795 | 9207 | 1.573 | 1.522–1.588 | 0.039 | 1.523 | 7% | 3% | 5% | 71% | 14% |
| axi-cdma | 798 | 27946 | 2.981 | 2.932–2.987 | 0.038 | 2.934 | 15% | 3% | 5% | 70% | 7% |
| axil-register | 1087 | 4869 | 1.258 | 1.256–1.354 | 0.038 | 1.210 | 4% | 2% | 5% | 71% | 18% |
| axi-fifo | 1182 | 413604 | 43.936 | 42.584–50.057 | 0.039 | 43.890 | 8% | 4% | 4% | 84% | 1% |
| axi-register | 1545 | 408456 | 44.703 | 42.032–45.816 | 0.039 | 44.652 | 9% | 3% | 4% | 83% | 1% |
| axi-adapter | 1789 | 338654 | 38.486 | 38.188–38.830 | 0.039 | 38.436 | 14% | 3% | 4% | 78% | 1% |

### Crossings

Crossings per simulated clock, and what each costs.

<!-- profile:crossings -->
| Bench | Clocks | Calls in | Per clock | Callbacks out | Per clock | Into Python | Per clock | µs per call in | µs per entry |
|---|---|---|---|---|---|---|---|---|---|
| cocotb-dff | 12 | 212 | 17.7 | 83 | 6.9 | 70 | 5.8 | 0.28 | 24.62 |
| cocotb-adder | - | 134 | - | 25 | - | 24 | - | 0.39 | 61.50 |
| cocotb-counter | 168 | 1415 | 8.4 | 803 | 4.8 | 755 | 4.5 | 0.15 | 10.63 |
| cocotb-matrix-multiplier | 9020 | 565543 | 62.7 | 68464 | 7.6 | 61623 | 6.8 | 0.20 | 56.51 |
| axil-ram | 7196 | 186282 | 25.9 | 59979 | 8.3 | 47862 | 6.7 | 0.17 | 21.63 |
| axis-rate-limit | 47342 | 879350 | 18.6 | 344234 | 7.3 | 283670 | 6.0 | 0.12 | 8.24 |
| axis-register | 22031 | 462562 | 21.0 | 166071 | 7.5 | 137264 | 6.2 | 0.14 | 10.81 |
| axis-adapter | 21774 | 451598 | 20.7 | 162349 | 7.5 | 133965 | 6.2 | 0.14 | 10.44 |
| axi-ram | 522819 | 9749913 | 18.6 | 3945383 | 7.5 | 3258455 | 6.2 | 0.12 | 9.47 |
| eth-axis-rx | 276757 | 5783149 | 20.9 | 2166898 | 7.8 | 1765584 | 6.4 | 0.13 | 8.62 |
| eth-axis-tx | 276901 | 5741182 | 20.7 | 2038035 | 7.4 | 1697663 | 6.1 | 0.12 | 8.35 |
| axil-cdc | - | 815940 | - | 331362 | - | 278406 | - | 0.11 | 8.08 |
| axi-dma-rd | 5629 | 142297 | 25.3 | 45767 | 8.1 | 36692 | 6.5 | 0.13 | 13.09 |
| axil-adapter | 9207 | 289395 | 31.4 | 83497 | 9.1 | 65006 | 7.1 | 0.13 | 17.23 |
| axi-cdma | 27946 | 628661 | 22.5 | 232657 | 8.3 | 184516 | 6.6 | 0.12 | 11.51 |
| axil-register | 4869 | 215989 | 44.4 | 52279 | 10.7 | 38580 | 7.9 | 0.13 | 22.91 |
| axi-fifo | 413604 | 11147672 | 27.0 | 3584424 | 8.7 | 2811627 | 6.8 | 0.14 | 13.56 |
| axi-register | 408456 | 10907304 | 26.7 | 3541372 | 8.7 | 2777619 | 6.8 | 0.13 | 13.81 |
| axi-adapter | 338654 | 9216456 | 27.2 | 2917074 | 8.6 | 2293551 | 6.8 | 0.13 | 13.51 |

### Calls in, by routine

Over every bench of this simulator, the mean per call of each routine.

<!-- profile:routines -->
| Routine | Calls | Share of calls | µs per call | Share of calls-in time |
|---|---|---|---|---|
| `vpi_get_value` | 23619905 | 41% | 0.14 | 43% |
| `vpi_put_value` | 13676580 | 24% | 0.15 | 28% |
| `vpi_register_cb` | 15880853 | 28% | 0.11 | 24% |
| `vpi_remove_cb` | 3876365 | 7% | 0.08 | 4% |
| `vpi_get_time` | 136952 | 0% | 0.06 | 0% |
| `vpi_handle_by_name` | 43 | 0% | 55.90 | 0% |
| `vpi_iterate` | 897 | 0% | 0.68 | 0% |
| `vpi_get` | 8324 | 0% | 0.05 | 0% |
| `vpi_get_str` | 2941 | 0% | 0.10 | 0% |
| `vpi_scan` | 1473 | 0% | 0.07 | 0% |
| `vpi_handle` | 1170 | 0% | 0.07 | 0% |
| `vpi_control` | 19 | 0% | 0.43 | 0% |
| `vpi_handle_by_index` | 92 | 0% | 0.06 | 0% |
| `vpi_get_vlog_info` | 19 | 0% | 0.24 | 0% |
| `vpi_chk_error` | 0 | 0% | - | 0% |
| `vpi_free_object` | 0 | 0% | - | 0% |

### Callbacks out, by reason

Over every bench of this simulator. Into Python counts the callbacks during which Python was entered at least once.

<!-- profile:reasons -->
| Simulator | Reason | Callbacks out | Into Python | µs per callback |
|---|---|---|---|---|
| **icarus** | | | |
| | `cbValueChange` | 7743481 | 3874524 | 15.83 |
| | `cbReadWriteSynch` | 7095796 | 7095796 | 3.60 |
| | `cbAfterDelay` | 4901812 | 4901812 | 9.51 |
| | `cbReadOnlySynch` | 6842 | 6842 | 277.36 |
| | `cbEndOfSimulation` | 19 | 0 | 2.44 |
| | `cbStartOfSimulation` | 19 | 19 | 258465.00 |

### Waveform dumping

The same benches with the runner's waveform dumping on: a full dump under the toplevel. Dumping is kernel time, so dumping is the difference of the kernel, in seconds and as a share of the span with the dump on. A negative difference is the run-to-run spread of that bench, larger than the dump.

<!-- profile:waves -->
| Bench | Kernel, no dump (s) | Kernel, dump on (s) | Dumping (s) | Share of span, dump on |
|---|---|---|---|---|
| cocotb-counter | 0.000 | 0.001 | 0.001 | 1% |
| cocotb-matrix-multiplier | 1.492 | 1.109 | −0.384 | −11% |
| axil-ram | 0.100 | 0.095 | −0.004 | 0% |
| axis-register | 0.128 | 0.127 | −0.001 | 0% |
| axi-cdma | 0.454 | 0.590 | 0.136 | 4% |

### The design note's other two questions

Timers by the simulation time they fire at; the names cocotb asks for. A bench whose clock was not found has no timer figures.

<!-- profile:answers -->
| Bench | Timers | At one time, at most | Names asked | Distinct names |
|---|---|---|---|---|
| cocotb-dff | 24 | 4 | 3 | 3 |
| cocotb-adder | - | - | 3 | 3 |
| cocotb-counter | 366 | 8 | 6 | 6 |
| cocotb-matrix-multiplier | 20031 | 3 | 11 | 11 |
| axil-ram | 14919 | 3 | 1 | 1 |
| axis-rate-limit | 94715 | 3 | 1 | 1 |
| axis-register | 44077 | 3 | 1 | 1 |
| axis-adapter | 43045 | 3 | 1 | 1 |
| axi-ram | 1046197 | 3 | 2 | 2 |
| eth-axis-rx | 553519 | 3 | 1 | 1 |
| eth-axis-tx | 553807 | 3 | 1 | 1 |
| axil-cdc | - | - | 2 | 2 |
| axi-dma-rd | 11263 | 3 | 1 | 1 |
| axil-adapter | 18941 | 3 | 1 | 1 |
| axi-cdma | 55897 | 3 | 1 | 1 |
| axil-register | 10441 | 3 | 1 | 1 |
| axi-fifo | 828585 | 3 | 2 | 2 |
| axi-register | 816917 | 3 | 2 | 2 |
| axi-adapter | 679159 | 3 | 2 | 2 |


## Results under Verilator 5.054

Under Verilator 5.054 the 14 verilog-axi benches with more than a thousand clocks spend 71–85% of the span in Python, 6–19% in the kernel and 2–5% inside VPI routines. cocotb's matrix multiplier is the heaviest bench per clock, at 64 calls in and 310 µs of Python a clock, with 4% of its span in the kernel.

### Time

Shares of the simulation span, Python in its two parts; the wall is the median of three samples with the smallest and largest beside it.

<!-- profile:split -->
| Bench | Lines | Clocks | Wall (s) | Wall min–max (s) | Start-up (s) | Span (s) | Kernel | Calls in | Callbacks out | Python | First entry |
|---|---|---|---|---|---|---|---|---|---|---|---|
| cocotb-dff | 15 | 12 | 0.342 | 0.341–0.448 | 0.043 | 0.295 | 0% | 0% | 14% | 0% | 87% |
| cocotb-adder | 16 | - | 0.359 | 0.317–0.438 | 0.040 | 0.311 | 0% | 0% | 13% | 0% | 86% |
| cocotb-counter | 30 | 168 | 0.293 | 0.277–0.298 | 0.043 | 0.234 | 0% | 0% | 18% | 3% | 79% |
| cocotb-matrix-multiplier | 60 | 8980 | 3.138 | 2.899–3.312 | 0.050 | 3.079 | 4% | 3% | 3% | 85% | 6% |
| axil-ram | 183 | 7201 | 0.936 | 0.917–0.967 | 0.035 | 0.892 | 7% | 2% | 8% | 58% | 25% |
| axis-rate-limit | 260 | 47342 | 1.617 | 1.610–1.621 | 0.035 | 1.570 | 16% | 5% | 8% | 59% | 13% |
| axis-register | 280 | 21741 | 1.048 | 1.038–1.075 | 0.035 | 1.004 | 12% | 4% | 8% | 55% | 21% |
| axis-adapter | 327 | 21619 | 1.051 | 1.021–1.069 | 0.036 | 1.006 | 13% | 4% | 8% | 55% | 20% |
| axi-ram | 373 | 522305 | 22.396 | 22.055–23.574 | 0.036 | 22.350 | 17% | 4% | 5% | 72% | 1% |
| eth-axis-rx | 405 | 276757 | 10.689 | 10.650–10.818 | 0.038 | 10.637 | 19% | 5% | 5% | 66% | 4% |
| eth-axis-tx | 409 | 276901 | 9.344 | 9.010–10.768 | 0.035 | 9.299 | 17% | 5% | 5% | 68% | 5% |
| axil-cdc | 613 | - | 2.048 | 1.997–2.067 | 0.036 | 2.002 | 24% | 4% | 5% | 57% | 10% |
| axi-dma-rd | 692 | 5629 | 0.692 | 0.690–0.693 | 0.038 | 0.644 | 7% | 2% | 9% | 47% | 35% |
| axil-adapter | 795 | 9252 | 1.289 | 1.274–1.310 | 0.036 | 1.242 | 9% | 3% | 6% | 66% | 17% |
| axi-cdma | 798 | 27946 | 2.174 | 2.151–2.205 | 0.040 | 2.127 | 13% | 3% | 5% | 68% | 11% |
| axil-register | 1087 | 4875 | 1.125 | 1.117–1.164 | 0.036 | 1.079 | 6% | 2% | 6% | 65% | 20% |
| axi-fifo | 1182 | 413627 | 31.573 | 30.429–32.039 | 0.039 | 31.524 | 15% | 4% | 3% | 78% | 1% |
| axi-register | 1545 | 408864 | 30.809 | 29.900–35.666 | 0.038 | 30.752 | 15% | 4% | 3% | 78% | 1% |
| axi-adapter | 1789 | 338593 | 26.043 | 25.977–26.360 | 0.036 | 25.996 | 15% | 4% | 3% | 77% | 1% |

### Crossings

Crossings per simulated clock, and what each costs.

<!-- profile:crossings -->
| Bench | Clocks | Calls in | Per clock | Callbacks out | Per clock | Into Python | Per clock | µs per call in | µs per entry |
|---|---|---|---|---|---|---|---|---|---|
| cocotb-dff | 12 | 192 | 16.0 | 48 | 4.0 | 13 | 1.1 | 0.32 | 70.62 |
| cocotb-adder | - | 133 | - | 14 | - | 13 | - | 0.49 | 99.11 |
| cocotb-counter | 168 | 1433 | 8.5 | 460 | 2.7 | 318 | 1.9 | 0.18 | 24.64 |
| cocotb-matrix-multiplier | 8980 | 572444 | 63.7 | 45436 | 5.1 | 20628 | 2.3 | 0.16 | 130.53 |
| axil-ram | 7201 | 180587 | 25.1 | 39188 | 5.4 | 12665 | 1.8 | 0.12 | 41.82 |
| axis-rate-limit | 47342 | 845840 | 17.9 | 215860 | 4.6 | 60615 | 1.3 | 0.09 | 15.93 |
| axis-register | 21741 | 436702 | 20.1 | 100301 | 4.6 | 28424 | 1.3 | 0.09 | 20.26 |
| axis-adapter | 21619 | 431633 | 20.0 | 99737 | 4.6 | 28264 | 1.3 | 0.09 | 20.36 |
| axi-ram | 522305 | 9260972 | 17.7 | 2418025 | 4.6 | 687003 | 1.3 | 0.10 | 24.13 |
| eth-axis-rx | 276757 | 5526042 | 20.0 | 1356148 | 4.9 | 401324 | 1.5 | 0.10 | 18.28 |
| eth-axis-tx | 276901 | 5491626 | 19.8 | 1234554 | 4.5 | 340383 | 1.2 | 0.09 | 19.44 |
| axil-cdc | - | 841609 | - | 223820 | - | 55703 | - | 0.09 | 20.98 |
| axi-dma-rd | 5629 | 133969 | 23.8 | 28146 | 5.0 | 8451 | 1.5 | 0.11 | 36.81 |
| axil-adapter | 9252 | 282753 | 30.6 | 56259 | 6.1 | 19151 | 2.1 | 0.12 | 43.61 |
| axi-cdma | 27946 | 595021 | 21.3 | 147420 | 5.3 | 45771 | 1.6 | 0.11 | 32.32 |
| axil-register | 4875 | 212150 | 43.5 | 37731 | 7.7 | 14264 | 2.9 | 0.12 | 50.32 |
| axi-fifo | 413627 | 10765834 | 26.0 | 2373434 | 5.7 | 773387 | 1.9 | 0.11 | 32.53 |
| axi-register | 408864 | 10545029 | 25.8 | 2346598 | 5.7 | 764732 | 1.9 | 0.11 | 32.22 |
| axi-adapter | 338593 | 8899769 | 26.3 | 1924693 | 5.7 | 624051 | 1.8 | 0.11 | 33.11 |

### Calls in, by routine

Over every bench of this simulator, the mean per call of each routine.

<!-- profile:routines -->
| Routine | Calls | Share of calls | µs per call | Share of calls-in time |
|---|---|---|---|---|
| `vpi_get_value` | 23621792 | 43% | 0.10 | 40% |
| `vpi_put_value` | 13682973 | 25% | 0.12 | 29% |
| `vpi_register_cb` | 8784082 | 16% | 0.11 | 17% |
| `vpi_remove_cb` | 8784044 | 16% | 0.09 | 14% |
| `vpi_get_time` | 137063 | 0% | 0.09 | 0% |
| `vpi_scan` | 2378 | 0% | 0.34 | 0% |
| `vpi_get` | 9212 | 0% | 0.07 | 0% |
| `vpi_iterate` | 1003 | 0% | 0.35 | 0% |
| `vpi_handle_by_name` | 43 | 0% | 6.73 | 0% |
| `vpi_handle` | 1420 | 0% | 0.14 | 0% |
| `vpi_get_str` | 3324 | 0% | 0.05 | 0% |
| `vpi_control` | 19 | 0% | 5.54 | 0% |
| `vpi_get_vlog_info` | 19 | 0% | 3.16 | 0% |
| `vpi_free_object` | 710 | 0% | 0.06 | 0% |
| `vpi_handle_by_index` | 92 | 0% | 0.38 | 0% |
| `vpi_chk_error` | 0 | 0% | - | 0% |

### Callbacks out, by reason

Over every bench of this simulator. Into Python counts the callbacks during which Python was entered at least once.

<!-- profile:reasons -->
| Simulator | Reason | Callbacks out | Into Python | µs per callback |
|---|---|---|---|---|
| **verilator** | | | |
| | `cbValueChange` | 7739032 | 3872308 | 14.80 |
| | `cbAfterDelay` | 4903062 | 6342 | 0.95 |
| | `cbReadOnlySynch` | 6833 | 6833 | 260.91 |
| | `cbEndOfSimulation` | 19 | 0 | 2.58 |
| | `cbStartOfSimulation` | 19 | 19 | 247278.28 |

### Waveform dumping

The same benches with the runner's waveform dumping on: a full dump under the toplevel. Dumping is kernel time, so dumping is the difference of the kernel, in seconds and as a share of the span with the dump on. A negative difference is the run-to-run spread of that bench, larger than the dump.

<!-- profile:waves -->
| Bench | Kernel, no dump (s) | Kernel, dump on (s) | Dumping (s) | Share of span, dump on |
|---|---|---|---|---|
| cocotb-counter | 0.001 | 0.001 | 0.000 | 0% |
| cocotb-matrix-multiplier | 0.117 | 0.116 | −0.001 | 0% |
| axil-ram | 0.060 | 0.065 | 0.005 | 1% |
| axis-register | 0.122 | 0.143 | 0.021 | 2% |
| axi-cdma | 0.272 | 0.304 | 0.031 | 1% |

### The design note's other two questions

Timers by the simulation time they fire at; the names cocotb asks for. A bench whose clock was not found has no timer figures.

<!-- profile:answers -->
| Bench | Timers | At one time, at most | Names asked | Distinct names |
|---|---|---|---|---|
| cocotb-dff | 24 | 4 | 3 | 3 |
| cocotb-adder | - | - | 3 | 3 |
| cocotb-counter | 366 | 8 | 6 | 6 |
| cocotb-matrix-multiplier | 19764 | 3 | 11 | 11 |
| axil-ram | 15147 | 3 | 1 | 1 |
| axis-rate-limit | 94715 | 3 | 1 | 1 |
| axis-register | 43497 | 3 | 1 | 1 |
| axis-adapter | 43253 | 3 | 1 | 1 |
| axi-ram | 1044739 | 3 | 2 | 2 |
| eth-axis-rx | 553519 | 3 | 1 | 1 |
| eth-axis-tx | 553807 | 3 | 1 | 1 |
| axil-cdc | - | - | 2 | 2 |
| axi-dma-rd | 11263 | 3 | 1 | 1 |
| axil-adapter | 19451 | 3 | 1 | 1 |
| axi-cdma | 55897 | 3 | 1 | 1 |
| axil-register | 10309 | 3 | 1 | 1 |
| axi-fifo | 825497 | 3 | 2 | 2 |
| axi-register | 818355 | 3 | 2 | 2 |
| axi-adapter | 676437 | 3 | 2 | 2 |


## What the result implies for the roadmap

**The kernel's share bounds what kernel speed can give.** The kernel is
3–15% of the span on the AXI benches under Icarus
Verilog and 6–19% under Verilator. A kernel of
unlimited speed, under the same cocotb, makes a bench at most 1/(1 − k)
times faster, where k is its kernel's share: at most
1.18 times under
Icarus Verilog and 1.24
under Verilator, on the bench where the kernel's share is largest. The
[README](../README.md#targets) target of 10x Icarus Verilog on a single RTL
run, measured on a cocotb bench, cannot come from the kernel: there the
reference's time is cocotb's, and iapyx's would be too. The target is a
claim about Verilog testbenches, gate-level timing and batched regressions,
where the kernel is most of the time. For cocotb benches, what the roadmap
gets from this profile is the crossing budget below.

**What a cocotb bench's speed is made of.** Per clock, on the AXI benches:
6.0–7.9 entries into Python at
8–23 µs
each under Icarus Verilog, 1.2–2.9 at
16–50 µs
under Verilator, and 18.6–44.4 VPI calls at about
0.12–0.17 µs. The crossings are cheap one by one;
there are many, and the Python between them is where the time goes. Two
levers follow, and both are in [`docs/cocotb-fast.md`](cocotb-fast.md):

1. **Fewer entries per clock.** The two references run the same benches in
   the two modes of the design note: Icarus Verilog's runner gives the default
   mode, 6.0–7.9 entries per clock, and
   Verilator's gives the trusted mode, 1.2–2.9.
   The same benches take 0.51–0.89 of the wall time under Verilator. Part of that is the
   simulator; the entries that the trusted mode removes are the cheap ones,
   the clock's own, so the entries that remain cost more each
   (16–50 µs
   against 8–23 µs). The trusted mode is the first thing to build,
   and the mechanisms of the design note that remove the bench's own entries
   are worth more than any kernel work after it.
2. **Less Python per entry.** An entry runs the scheduler, the bench's
   coroutine and the library code both call; the VPI routines are
   2–4% of the span, so a faster VPI is not
   where the time is. What iapyx can do alone here is to make the
   calls in cheap and correct; what it cannot do alone is make cocotb's
   Python cheaper, which is the upstream proposals of the design note.

**Start-up is the edit loop.** A cocotb example is 0.30–0.38 s
of wall time, of which 39–48 ms is the interpreter and
cocotb's imports and 199–277 ms the first entry. The
README's "start simulating in seconds" is met by either simulator already on
these benches; the kernel contributes 0.0–0.4 ms.

**The batched-regression target is not touched.** Its reference
arrangement is one process per test, and this profile says that process is
mostly Python and start-up, which is the reference's cost and not iapyx's.

## Limits

- **A shared host.** The two simulators' sets ran at the same time on a host
  shared with other jobs, with a load average of 3 to 4 before the runs; no
  governor is exposed. The absolute times carry that load and are not
  comparable with the manifest's, which were taken one bench at a time; the
  shares and the counts per clock are what this profile claims.
- **Python is more than the interpreter.** The Python class is the time
  inside functions the GPI layer calls in Python, which includes the C
  extension code those functions call: the binding and the GPI layer's
  marshalling of values. Splitting the interpreter from that code would take
  a sampling profiler, which the host does not allow an unprivileged job to
  run.
- **The measurer's own cost.** Each VPI call and callback carries two clock
  readings and a few counters; each entry into Python also a wrapper call and
  two calls into the profiler's library. A bench run with the profiler
  installed but inactive, so counted and not timed in Python, ran
  faster than the profiled run by 14% of the profiled wall (the profiled run
  is 16% longer than the inactive one) on the bench with
  the cheapest entries (`eth-axis-tx` under Icarus Verilog: 15.3 s inactive
  against 17.8 s profiled, three samples each, interleaved) and by a
  difference within the run-to-run noise on a bench with 21 µs entries
  (`axil-ram`), which puts the Python half at about 1.5 µs an entry. The C
  half's cost is two clock readings and a few counters per VPI call and per
  callback, under 3% of the wall on any bench. The Python half's cost falls on
  Python's share, so Python's share is, if anything, overstated; the C half's
  cost falls on the kernel, because the value-change callback the profiler
  registers on the clock runs with no cocotb code in progress.
- **One clock, constant.** Crossings per clock need a clock, and the timers'
  simulation time is placed from a clock of constant period; the corpus
  benches have one, and a bench with several clocks or a changing period
  gets counts but no per-clock figures or timer figures.
- **The callbacks cocotb does not hand to Python** are counted as callbacks
  out and their time as cocotb's C++ layers; which of them were filtered is
  visible only in the `into_python` count by reason.
- **Two simulators, one cocotb.** The counts are pinned to cocotb 2.1.0, as
  `docs/cocotb-fast.md`'s are; a new cocotb changes them and the tool is run
  again. Verilator's figures are for the mode its runner gives, and Icarus
  Verilog's for the mode its runner gives; the two are not the same mode.
- **Not a benchmark record.** No iapyx code runs here. When iapyx has a VPI
  layer, the same tool measures iapyx under the same benches and the record
  goes in `docs/benchmarks.md` with both sides.

## Reproducing

```sh
git clone https://github.com/cocotb/cocotb && git -C cocotb checkout v2.1.0
uv venv venv -p 3.12 && uv pip install --python venv/bin/python -r tools/corpus/requirements.txt patchelf
tools/corpus/corpus fetch
tools/oracle/oracle ensure
tools/cocotb-profile/cocotb_profile.py install venv cocotb
tools/cocotb-profile/cocotb_profile.py run --ci --sim icarus    --repeat 3 --python venv/bin/python --out results
tools/cocotb-profile/cocotb_profile.py run --ci --sim verilator --repeat 3 --python venv/bin/python --out results
tools/cocotb-profile/cocotb_profile.py run cocotb-counter cocotb-matrix-multiplier axil-ram axis-register axi-cdma --sim icarus    --waves --repeat 3 --python venv/bin/python --out results
tools/cocotb-profile/cocotb_profile.py run cocotb-counter cocotb-matrix-multiplier axil-ram axis-register axi-cdma --sim verilator --waves --repeat 3 --python venv/bin/python --out results
tools/cocotb-profile/cocotb_profile.py report results/icarus.json results/icarus-waves.json
tools/cocotb-profile/cocotb_profile.py report results/verilator.json results/verilator-waves.json
python3 -m unittest discover -s tools/cocotb-profile/tests    # this document against tools/cocotb-profile/data
```

`install` patches the venv it is given; use a throwaway one. The committed
samples are `tools/cocotb-profile/data/<sim>.json` and `<sim>-waves.json`,
one file per simulator and variant, holding every sample.
