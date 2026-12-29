# The VPI surface cocotb uses

This is the fact base for running cocotb benches unchanged on iapyx: which
VPI routines, constants and behaviours cocotb depends on, how it loads into a
simulator, and the order to build them in. It is a checklist for the
implementation, not an implementation.

| | |
|---|---|
| cocotb read | tag `v2.1.0`, commit `e85fae957d5c93894740b164ea9cc6567015b954`, BSD-3-Clause, read 2026-12-15 |
| cocotb measured | 2.1.0 from PyPI, Linux x86_64 |
| Simulators run | Icarus Verilog 13.0 (stable), Verilator 5.054, the pair [`tools/oracle/pins.toml`](../tools/oracle/pins.toml) pins |
| Standard | IEEE 1800-2017, clauses 35 to 39 (the same material is clauses 20 to 23 of IEEE 1364-2005) |
| Rechecked by | `iapyx/tests/vpi_doc.rs` against `tools/vpi-trace/data/` |

cocotb is in the sources register ([`docs/sources.md`](sources.md)) as
open to all, BSD-3-Clause, so it may be read for design ideas. Everything
below is a description of behaviour written here; no code, comments or
identifiers of cocotb's own (its `gpi_*` layer, its class names) are
carried into iapyx. The identifiers in the tables are the IEEE standard's.
Icarus Verilog and Verilator were run as external programs only; their
source was not opened.

Companion document: [`docs/cocotb-fast.md`](cocotb-fast.md) designs how to
remove crossings without changing benches, building on the counts in
[Measurements](#measurements).

## Summary

cocotb's VPI shim calls **16 VPI routines** (17 in the builds for Xcelium,
VCS and Riviera/Active-HDL), registers **7 callback reasons**, asks for
**12 properties**, **2 one-to-one** and **25 one-to-many** relationships,
recognises **46 object types**, and uses **4 value formats**, **2 time
types** and **4 put flags**. It reaches all of this through one entry point,
the PLI startup array, and one environment contract.

A first bench (a clock, a timer, edges, value get and set, a read-only
phase) exercises 14 routines and 28 of the constants. That is **tier 0** of
the checklist: with the load-time contract and tier 0 alone,
`tools/vpi-trace/first-bench` passes on a simulator that implements them
correctly.

## Loading

### How cocotb gets into a simulator

The standard defines the routines, not how an application is loaded. Every
simulator has its own option for it; what follows is the chain cocotb 2.1.0
sets up, from the outside in.

1. **The runner prepares the environment.** `cocotb_tools.runner` (or the
   makefiles) sets, for the simulator process:
   `GPI_USERS=<libpython>;<cocotb package>/simulator.<ext>,initialize`,
   `PYGPI_PYTHON_BIN=<the Python running the runner>`, `PYTHONPATH=<its
   sys.path>`, `COCOTB_TEST_MODULES`, `COCOTB_TOPLEVEL`, optionally
   `COCOTB_TEST_FILTER`, `COCOTB_RESULTS_FILE`, `COCOTB_RANDOM_SEED`, and
   `GPI_EXTRA` for a second language interface. Simulators whose inertial
   writes cocotb trusts (Verilator, GHDL, NVC) also get
   `COCOTB_TRUST_INERTIAL_WRITES=1`; Icarus does not.
2. **The simulator loads the shim** `libcocotbvpi_<simulator>.so` (from the
   cocotb package's `libs/` directory) with its VPI application option, and
   looks in it for the exported array `vlog_startup_routines`, a
   NULL-terminated array of functions from PLI 1.0 that the simulator calls
   in order before simulation starts. Simulators that cannot find the array
   call the exported function `vlog_startup_routines_bootstrap` instead,
   which does the same.
3. **The startup function defers to start of simulation.** It registers a
   `cbStartOfSimulation` callback and a `cbEndOfSimulation` callback with
   `vpi_register_cb` and returns. Each `vpi_register_cb` must return a
   non-NULL handle or cocotb aborts the simulation. Nothing else happens
   in the startup function (one vendor build checks `vpi_get_vlog_info`
   there to tell compilation from simulation).
4. **GPI libraries are loaded.** cocotb reads `GPI_EXTRA`
   (`<lib>:<entry>` pairs, comma-separated, each entry called once; a VPI
   implementation is added there by its exported `cocotbvpi_entry_point`)
   and `GPI_USERS` (`;`-separated `<lib>` or `<lib>,<function>`; each
   library is opened with `dlopen`, each function called). The default
   `GPI_USERS` opens libpython first, then the `cocotb.simulator` extension
   module and calls its `initialize`, which starts the Python interpreter
   named by `PYGPI_PYTHON_BIN`.
5. **At `cbStartOfSimulation` the tests run.** cocotb imports the Python
   entry points named by `PYGPI_USERS` (by default: coverage, logging,
   package initialisation, the regression manager), then `COCOTB_TEST_MODULES`.
   The first VPI calls it makes are `vpi_get(vpiTimePrecision)`,
   `vpi_get_vlog_info` and `vpi_get_time`. The whole test suite then runs
   *inside* the start-of-simulation callback: every time a coroutine awaits,
   cocotb registers the next callback with `vpi_register_cb` and returns 0
   to the simulator.
6. **The simulation ends from Python.** When the regression finishes, cocotb
   writes its results file, removes the end-of-simulation callback and calls
   `vpi_control(vpiFinish, vpiDiagTimeLoc)`. The simulator finishes after
   control returns to it. If the event queue empties first, the simulator
   calls the `cbEndOfSimulation` callback and cocotb reports that the
   simulation ended prematurely.

`GPI_DEBUG` and `GPI_LOG_LEVEL` (and `PYGPI_DEBUG`) switch cocotb's own
trace logging; `GPI_DEBUG` also makes the shim call `vpi_chk_error` after
almost every VPI call.

### The simulator options cocotb 2.1.0 uses

| Simulator | Load option given to the simulator | Entry cocotb relies on |
|---|---|---|
| Icarus Verilog | `vvp -m <libcocotbvpi_icarus.so>` | `vlog_startup_routines` |
| Verilator | model linked with `-lcocotbvpi_verilator`, `--vpi` | `vlog_startup_routines` |
| Questa, ModelSim | `vsim -pli <libcocotbvpi_modelsim.so>` | `vlog_startup_routines` |
| VCS | `vcs -load <libcocotbvpi_vcs.so>` | `vlog_startup_routines` |
| Xcelium | `xrun -loadvpisim <lib>:vlog_startup_routines_bootstrap` | the bootstrap function |
| Riviera-PRO, Active-HDL | `asim -pli <libcocotbvpi_aldec.so>` | `vlog_startup_routines` |
| DSim | `dsim -pli_lib <libcocotbvpi_dsim.so>` | `vlog_startup_routines` |

The libraries differ only by compile-time simulator macros (`ICARUS`,
`VERILATOR`, `MODELSIM`, `IUS`, `VCS`, `ALDEC`, `GHDL`) that switch the
workarounds listed under [Behaviour](#behaviour-cocotb-relies-on). A build
with none of them set takes the plain, standard-conforming path.

### What iapyx will offer

1. **A VPI application option.** `iapyx` runs a compiled design with
   `--vpi <library>` (repeatable). Each library is opened with `dlopen`
   before start of simulation, and iapyx calls the functions of its
   exported `vlog_startup_routines` array in order, or its exported
   `vlog_startup_routines_bootstrap` when the array is absent. This is the
   Icarus and Verilator convention, so no cocotb change is needed to load.
2. **The routines as C symbols.** iapyx exports the routine table below from
   the simulation executable with the `vpi_user.h` ABI (`vpiHandle` an
   opaque pointer, `PLI_INT32` a 32-bit `int`, the structures in the order
   the header declares them), so the shim's imports bind the way they do to
   `vvp` and to a Verilator model.
3. **An identity.** `vpi_get_vlog_info` reports product `iapyx`, iapyx's
   version, and the simulation executable's `argc`/`argv`, which is how
   `cocotb.SIM_NAME`, `cocotb.SIM_VERSION` and `cocotb.plusargs` are filled.
4. **A launcher.** A bench is launched through iapyx's Python side, with a
   runner that builds with iapyx and sets the environment of step 1 exactly
   as `cocotb_tools.runner` does, then runs `iapyx <design> --vpi <shim>`.
   Until cocotb ships an iapyx runner, this lives in iapyx's repository; a
   `get_runner("iapyx")` upstream is the end state. The bench itself does
   not change: the test module and the design are the same files, and
   naming iapyx in place of another simulator is the only edit to a runner
   script or makefile, as it is for any simulator.
5. **The plain shim path.** The launcher loads cocotb's VPI shim built
   from the pinned cocotb source with no simulator macro, so iapyx gets the
   standard-conforming path and none of the vendor workarounds. In the 2.1.0
   wheel, `libcocotbvpi_dsim.so` is such a build and serves until iapyx
   builds its own.

Two decisions are left to the implementation issues: whether iapyx's
launcher sets `COCOTB_TRUST_INERTIAL_WRITES` (it removes one simulator-to-
Python crossing per write and one per clock edge, and it is safe only if
inertial writes behave as in [W3](#behaviour-cocotb-relies-on)), and the
exact spelling of the `--vpi` option.

## Checklist

Tiers are cumulative. **L** is the load-time contract: the entry symbols
and the C ABI of `vpi_user.h`. **0** is the surface of the first bench,
measured with `tools/vpi-trace` on Icarus Verilog and Verilator (the test
asserts tier 0 is exactly that union). **1** is what the rest of a bench
needs, **2** is needed only by optional or vendor-specific cocotb paths, and
**-** marks names cocotb references without depending on them. Tick the
status box as each row lands. The standard reference for every row is IEEE
1800-2017 clause 36 (routine), 37 (routine semantics), 38 (data types and
callback reasons) or 39 (object model).

### Routines

| Status | Symbol | What cocotb does with it | Tier |
|---|---|---|---|
| [ ] | `vpi_register_cb` | registers every callback: the two simulation callbacks at load, then one per awaited trigger and per scheduled write. A NULL return aborts. | 0 |
| [ ] | `vpi_remove_cb` | cancels a pending trigger and removes a value-change callback once it fired; the Verilator build also removes every one-shot callback after it fires. A failed removal is tolerated: cocotb then ignores that callback if it fires. | 0 |
| [ ] | `vpi_iterate` | roots (NULL reference), packages (NULL reference), members of a scope, members of a package, the ranges of a vector; NULL means "no such relationship here" | 0 |
| [ ] | `vpi_scan` | next object of an iterator; NULL ends the iteration and frees the iterator | 0 |
| [ ] | `vpi_free_object` | frees an iterator abandoned before it was exhausted, and handles that could not be turned into objects | 0 |
| [ ] | `vpi_handle` | left and right bound of a range, one-to-one | 0 |
| [ ] | `vpi_handle_by_name` | every child lookup: a full hierarchical name built by cocotb, with a NULL scope; NULL for a missing name | 0 |
| [ ] | `vpi_get` | integer properties (table below) | 0 |
| [ ] | `vpi_get_str` | string properties (table below) | 0 |
| [ ] | `vpi_get_value` | reads a value in binstr, int, real or string form | 0 |
| [ ] | `vpi_put_value` | deposits, forces, releases | 0 |
| [ ] | `vpi_get_time` | current time as `vpiSimTime`, called for every timing query from Python | 0 |
| [ ] | `vpi_get_vlog_info` | product, version, `argc`/`argv` at start of simulation | 0 |
| [ ] | `vpi_control` | `vpiFinish` at the end of the regression | 0 |
| [ ] | `vpi_handle_by_index` | an element of an array, vector or string by index, with a fallback to the element's full name for multi-dimensional arrays | 1 |
| [ ] | `vpi_release_handle` | called after a callback fires only by the Xcelium, VCS and Riviera/Active-HDL builds | 2 |
| [ ] | `vpi_chk_error` | called after almost every routine, only when `GPI_DEBUG` is set, to log the last error | 2 |

### Callback reasons

cocotb registers all callbacks with `time->type = vpiSimTime` and zero
time, except value changes. Its callback function returns 0, or non-zero
when Python failed, which cocotb treats as end of simulation.

| Status | Symbol | How cocotb registers it | Tier |
|---|---|---|---|
| [ ] | `cbStartOfSimulation` | `obj` NULL, no value; the whole regression runs inside it | 0 |
| [ ] | `cbEndOfSimulation` | `obj` NULL, no value; removed by cocotb before it finishes the simulation itself | 0 |
| [ ] | `cbAfterDelay` | `time` holds the delay in simulation precision units as two 32-bit halves; one-shot. Fires for `Timer` and for the C++ clock | 0 |
| [ ] | `cbReadWriteSynch` | `obj` NULL; one-shot, registered to apply writes that Python queued (see W5) | 0 |
| [ ] | `cbReadOnlySynch` | `obj` NULL; one-shot, fires for `ReadOnly` | 0 |
| [ ] | `cbValueChange` | `obj` is the signal, `time->type` is `vpiSuppressTime`, `value->format` is `vpiIntVal`; stays armed until cocotb removes it | 0 |
| [ ] | `cbNextSimTime` | `obj` NULL; one-shot, fires for `NextTimeStep` | 1 |
| [ ] | `cbAtStartOfSimTime` | named in a diagnostic string table only; never registered | - |

### Properties

Read with `vpi_get` (integer) or `vpi_get_str` (string); the two routines
are listed per row.

| Status | Symbol | Routine | What cocotb reads from it | Tier |
|---|---|---|---|---|
| [ ] | `vpiType` | both | the object type, as a number and as its name (the name goes into log messages that are always evaluated) | 0 |
| [ ] | `vpiSize` | `vpi_get` | bits of a net or variable, elements of an array | 0 |
| [ ] | `vpiVector` | `vpi_get` | true when the object has a range (so it can be indexed) | 0 |
| [ ] | `vpiTimePrecision` | `vpi_get` | the simulation precision exponent (−3 for nanoseconds), with a NULL handle, first call of the regression | 0 |
| [ ] | `vpiName` | `vpi_get_str` | local name, used to build keys during iteration | 0 |
| [ ] | `vpiFullName` | `vpi_get_str` | hierarchical name of roots and packages | 0 |
| [ ] | `vpiConstType` | `vpi_get` | sub-type of a parameter or constant | 1 |
| [ ] | `vpiSigned` | `vpi_get` | signedness, exposed as `handle.signed` | 1 |
| [ ] | `vpiPacked` | `vpi_get` | whether an enum, struct or union is packed | 1 |
| [ ] | `vpiDefName` | `vpi_get_str` | definition (module) name | 1 |
| [ ] | `vpiDefFile` | `vpi_get_str` | source file of the definition | 1 |
| [ ] | `vpiDecConst` | result of `vpi_get(vpiConstType)` | mapped to a logic array | 1 |
| [ ] | `vpiBinaryConst` | result of `vpi_get(vpiConstType)` | mapped to a logic array | 1 |
| [ ] | `vpiOctConst` | result of `vpi_get(vpiConstType)` | mapped to a logic array | 1 |
| [ ] | `vpiHexConst` | result of `vpi_get(vpiConstType)` | mapped to a logic array | 1 |
| [ ] | `vpiIntConst` | result of `vpi_get(vpiConstType)` | mapped to a logic array | 1 |
| [ ] | `vpiRealConst` | result of `vpi_get(vpiConstType)` | mapped to a real | 1 |
| [ ] | `vpiStringConst` | result of `vpi_get(vpiConstType)` | mapped to a string | 1 |
| [ ] | `vpiUndefined` | result of `vpi_get(vpiConstType)` | accepted as "logic array" only by the Xcelium build | - |
| [ ] | `vpiNotice` | `s_vpi_error_info.level` | severity read by `vpi_chk_error` under `GPI_DEBUG` | 2 |
| [ ] | `vpiWarning` | `s_vpi_error_info.level` | severity read by `vpi_chk_error` under `GPI_DEBUG` | 2 |
| [ ] | `vpiError` | `s_vpi_error_info.level` | severity read by `vpi_chk_error` under `GPI_DEBUG` | 2 |
| [ ] | `vpiSystem` | `s_vpi_error_info.level` | severity read by `vpi_chk_error` under `GPI_DEBUG` | 2 |
| [ ] | `vpiInternal` | `s_vpi_error_info.level` | severity read by `vpi_chk_error` under `GPI_DEBUG` | 2 |

### Relationships

Passed as the first argument of `vpi_handle` (one-to-one) or `vpi_iterate`
(one-to-many). Fourteen further one-to-many relationships are named after
the object type they enumerate and are listed with it in the next table.

| Status | Symbol | Routine | What cocotb enumerates | Tier |
|---|---|---|---|---|
| [ ] | `vpiLeftRange` | `vpi_handle` | left bound of a vector, or of a range object | 0 |
| [ ] | `vpiRightRange` | `vpi_handle` | right bound of a vector, or of a range object | 0 |
| [ ] | `vpiInstance` | `vpi_iterate` | with a NULL reference: every top-level instance, to find packages | 0 |
| [ ] | `vpiRange` | `vpi_iterate` | the range declarations of a vector; cocotb takes the first and falls back to the two handles above when the result is NULL | 0 |
| [ ] | `vpiInternalScope` | `vpi_iterate` | nested scopes and generate blocks of a scope | 1 |
| [ ] | `vpiVariables` | `vpi_iterate` | all variables of a scope, in one list | 1 |
| [ ] | `vpiNamedEvent` | `vpi_iterate` | named events of a scope | 1 |
| [ ] | `vpiNamedEventArray` | `vpi_iterate` | named event arrays of a scope | 1 |
| [ ] | `vpiPrimitive` | `vpi_iterate` | gates of a scope | 1 |
| [ ] | `vpiPrimitiveArray` | `vpi_iterate` | gate arrays of a scope | 1 |
| [ ] | `vpiMember` | `vpi_iterate` | the members of a structure | 1 |
| [ ] | `vpiDriver` | `vpi_iterate` | drivers of a net; no cocotb 2.1 Python API uses it | 2 |
| [ ] | `vpiLoad` | `vpi_iterate` | loads of a net or variable; no cocotb 2.1 Python API uses it | 2 |

### Object types

Values cocotb accepts from `vpi_get(vpiType)` and what it makes of them.
**Report only types from this table**: a type outside it is logged as
"not able to map" and the object is dropped, so for example SystemVerilog
`logic` and `bit` variables must be reported as `vpiBitVar` or
`vpiPackedArrayVar` (Icarus Verilog also reports `vpiBitVar`), never as
`vpiLogicVar`. "Also iterates" marks the fourteen types whose name cocotb
also passes to `vpi_iterate` to enumerate them under a scope.

| Status | Symbol | cocotb treats it as | Also iterates | Tier |
|---|---|---|---|---|
| [ ] | `vpiModule` | a scope; with a NULL reference, the root list | yes | 0 |
| [ ] | `vpiNet` | a logic value (nets) | yes | 0 |
| [ ] | `vpiReg` | a logic value (variables) | yes | 0 |
| [ ] | `vpiPackage` | a scope whose members are reached as `name::member` | no | 0 |
| [ ] | `vpiParameter` | a constant, read-only | yes | 0 |
| [ ] | `vpiNetBit` | one bit of a net | yes | 1 |
| [ ] | `vpiRegBit` | one bit of a variable | no | 1 |
| [ ] | `vpiBitVar` | a logic value | no | 1 |
| [ ] | `vpiPackedArrayVar` | a logic array | no | 1 |
| [ ] | `vpiPackedArrayNet` | a logic array | no | 1 |
| [ ] | `vpiVarSelect` | a logic value or array | no | 1 |
| [ ] | `vpiBitSelect` | a logic value or array | no | 1 |
| [ ] | `vpiEnumNet` | an enumeration | no | 1 |
| [ ] | `vpiEnumVar` | an enumeration | no | 1 |
| [ ] | `vpiIntNet` | an integer | no | 1 |
| [ ] | `vpiIntVar` | an integer | no | 1 |
| [ ] | `vpiIntegerNet` | an integer | no | 1 |
| [ ] | `vpiIntegerVar` | an integer | yes | 1 |
| [ ] | `vpiByteNet` | an integer | no | 1 |
| [ ] | `vpiByteVar` | an integer | no | 1 |
| [ ] | `vpiShortIntNet` | an integer | no | 1 |
| [ ] | `vpiShortIntVar` | an integer | no | 1 |
| [ ] | `vpiLongIntNet` | an integer | no | 1 |
| [ ] | `vpiLongIntVar` | an integer | no | 1 |
| [ ] | `vpiRealNet` | a real | yes | 1 |
| [ ] | `vpiRealVar` | a real | yes | 1 |
| [ ] | `vpiStringVar` | a byte string | no | 1 |
| [ ] | `vpiStructNet` | a structure (packed ones as a logic array) | yes | 1 |
| [ ] | `vpiStructVar` | a structure (packed ones as a logic array) | yes | 1 |
| [ ] | `vpiUnionNet` | a union (packed ones as a logic array) | no | 1 |
| [ ] | `vpiUnionVar` | a union (packed ones as a logic array) | no | 1 |
| [ ] | `vpiNetArray` | an array of nets | yes | 1 |
| [ ] | `vpiRegArray` | an array of variables | yes | 1 |
| [ ] | `vpiMemory` | an unpacked array; cocotb iterates its words | yes | 1 |
| [ ] | `vpiMemoryWord` | one element of an unpacked array | yes | 1 |
| [ ] | `vpiConstant` | a constant, read-only | no | 1 |
| [ ] | `vpiGenScope` | a generate block, as a scope | no | 1 |
| [ ] | `vpiGenScopeArray` | a generate loop; cocotb turns it into a pseudo-scope named without the index | no | 1 |
| [ ] | `vpiPort` | a scope-like object | no | 1 |
| [ ] | `vpiInterface` | a scope | no | 1 |
| [ ] | `vpiInterfaceArray` | an array | no | 1 |
| [ ] | `vpiGate` | a scope-like object | no | 1 |
| [ ] | `vpiSwitch` | a scope-like object | no | 1 |
| [ ] | `vpiPrimTerm` | a scope-like object | no | 1 |
| [ ] | `vpiUnknown` | "drop this object"; never return it for an object cocotb should see | no | 1 |
| [ ] | `vpiInterconnectNet` | a logic value; Verilog-AMS interconnect, defined by cocotb for Xcelium | no | 2 |
| [ ] | `vpiInterconnectArray` | an array; Verilog-AMS interconnect, defined by cocotb for Xcelium | no | 2 |

### Values, time, flags and control

How each value format converts is in [`vpi-values.md`](vpi-values.md).

| Status | Symbol | Where cocotb uses it | Tier |
|---|---|---|---|
| [ ] | `vpiBinStrVal` | `vpi_get_value` and `vpi_put_value`: a string of `0`, `1`, `x`, `z`, MSB first, one character per bit; the form every logic value crosses in. cocotb upper-cases what it reads and passes Python's spelling when it writes, so puts can carry upper-case `X` and `Z` | 0 |
| [ ] | `vpiIntVal` | `vpi_get_value` for range bounds and integer values, `vpi_put_value` for integers and the C++ clock, and the format cocotb sets on value-change callbacks without reading it | 0 |
| [ ] | `vpiSimTime` | the time type of every callback and of `vpi_get_time`: a 64-bit count of precision units in two 32-bit halves | 0 |
| [ ] | `vpiSuppressTime` | the time type of value-change callbacks | 0 |
| [ ] | `vpiRealVal` | `vpi_get_value` and `vpi_put_value` for reals | 1 |
| [ ] | `vpiStringVal` | `vpi_get_value` and `vpi_put_value` for strings, as a NUL-terminated byte array | 1 |
| [ ] | `vpiInertialDelay` | the flag of every deposit: inertial, zero delay, `time` pointing at a zero `s_vpi_time` | 0 |
| [ ] | `vpiNoDelay` | immediate writes (`Immediate` in Python): `time` is NULL and the new value must be readable when the call returns | 1 |
| [ ] | `vpiForceFlag` | `Force` and `Freeze` in Python | 1 |
| [ ] | `vpiReleaseFlag` | `Release` in Python; cocotb passes the current value it just read | 1 |
| [ ] | `vpiFinish` | the operation of `vpi_control` at the end of the regression | 0 |
| [ ] | `vpiDiagTimeLoc` | the diagnostic level cocotb passes to `vpi_control`; defined by cocotb for simulators whose header lacks it | 0 |
| [ ] | `vpiDiagNone` | defined by cocotb, never passed | - |
| [ ] | `vpiDiagTimeLocCPUMem` | defined by cocotb, never passed | - |

### C types and load-time symbols

| Status | Symbol | What it is | Tier |
|---|---|---|---|
| [ ] | `vpiHandle` | the opaque handle type every routine passes; handles returned by `vpi_scan` and `vpi_handle_by_name` must stay valid for the whole simulation | L |
| [ ] | `PLI_INT32` | the `int` of properties, types, flags and callback reasons | L |
| [ ] | `s_vpi_time` | `type`, then the `high` and `low` halves | L |
| [ ] | `s_vpi_value` | `format`, then the union cocotb reads as `integer`, `real` or `str` | L |
| [ ] | `s_cb_data` | `reason`, `cb_rtn`, `obj`, `time`, `value`, `index`, `user_data`; `user_data` carries cocotb's own pointer and `index` is 0 | L |
| [ ] | `p_cb_data` | pointer to the above, the argument of the callback routine | L |
| [ ] | `s_vpi_vlog_info` | in order: `argc`, `argv`, `product`, `version`; filled by `vpi_get_vlog_info` | L |
| [ ] | `s_vpi_error_info` | in order: `state`, `level`, `message`, `product`, `code`, `file`, `line`; cocotb logs level, file, line and message | 2 |
| [ ] | `vlog_startup_routines` | the exported, NULL-terminated array of startup functions iapyx calls after loading a VPI application | L |
| [ ] | `vlog_startup_routines_bootstrap` | the exported function iapyx calls instead when a library has no array | L |
| [ ] | `cocotbvpi_entry_point` | the symbol `GPI_EXTRA` names to add the VPI implementation in mixed-language runs; not used with iapyx | L |

## Behaviour cocotb relies on

The symbol list is the small half. These are the semantics the calls
assume; each one is an acceptance item for the implementation, and the ones
marked **oracle** are where Icarus Verilog and Verilator were seen to
differ, to be settled by the standard and recorded.

**W1. Handles live as long as the simulation.** cocotb keeps every handle
from `vpi_scan`, `vpi_handle`, `vpi_handle_by_name` and
`vpi_handle_by_index` until the end and never frees it. A later
`vpi_scan`, a removed callback or the end of an iteration must not
invalidate an earlier handle. Only iterators it abandons early are freed,
with `vpi_free_object`.

**W2. Iterators end cleanly.** `vpi_iterate` returns NULL for a
relationship an object does not have: cocotb tries up to seventeen
relationships per scope in a fixed order and stops at the first that
returns an iterator. `vpi_scan` returns NULL at the end and the iterator is
then gone: cocotb never frees an exhausted iterator.

**W3. A deposit is an inertial, zero-delay write.** `vpi_put_value` with
`vpiInertialDelay` and a zero time takes effect in the current time step,
after the current callback returns and before the read-only phase, and a
later write wins. On Icarus cocotb does not trust this: it queues deposits
in Python and performs them from a `cbReadWriteSynch` callback it registers
for that purpose, one crossing into Python per batch of writes. On Verilator
it does trust it (`COCOTB_TRUST_INERTIAL_WRITES`), writes at once, and also
drives clocks from C++ (see [Cost of a crossing](#cost-of-a-crossing), and
`docs/cocotb-fast.md` for where in a time step each write lands).

**W4. An immediate write is immediate.** After `vpi_put_value` with
`vpiNoDelay` returns, `vpi_get_value` on the same object returns the new
value, also from within the same callback.

**W5. The read-write phase accepts writes; the read-only phase does not.**
`cbReadWriteSynch` callbacks must be allowed to call `vpi_put_value` for
the current time step. cocotb refuses writes from Python in the read-only
phase itself, so the simulator only has to deliver `cbReadOnlySynch` after
all events of the time step, with values stable.

**W6. Value-change callbacks are recurring and value-blind.** cocotb
registers one `cbValueChange` per awaited edge and re-reads the signal with
`vpi_get_value(vpiBinStrVal)` in the callback: a rising edge is a new value
of exactly `1`, a falling edge exactly `0`, whatever the old value was
(`x` to `1` fires). When the value does not match, the callback must stay
armed and fire again on the next change; when it matches, cocotb removes it
with `vpi_remove_cb`. So `cbValueChange` must fire on every change of the
object, including changes between `x`, `z` and driven values, and
`vpi_remove_cb` on it must succeed.

**W7. One-shot callbacks free themselves.** After a `cbAfterDelay`,
`cbReadWriteSynch`, `cbReadOnlySynch`, `cbNextSimTime`, `cbStartOfSimulation`
or `cbEndOfSimulation` callback fires, cocotb does not release its handle
(its source notes that the standard releases a one-shot callback's handle
when it fires; confirm the clause when implementing). Removing one before
it fires must prevent it from firing. **Oracle:** the Verilator build also
calls `vpi_remove_cb` on every one-shot after it fires (23 calls in the
first bench, where the Icarus build makes 6), so removing a fired callback
must succeed there. None of them may be delivered twice: cocotb frees its
callback object after delivering it.

**W8. `cbAfterDelay` time is a delay.** The `s_vpi_time` of the
registration is the delay from now in simulation precision units, split
into `high` and `low` 32-bit halves; `Timer(25, "ns")` at 1 ps precision
registers 25000. The callback fires at the start of that time step, before
any event of the step, and writes from it land in the same step (W3).

**W9. `cbNextSimTime` fires at the start of the next time step**, and
`cbReadOnlySynch` after the last event of the current one; neither may
re-arm itself.

**W10. Names are resolved from the root.** Every `vpi_handle_by_name` call
has a NULL scope and a full hierarchical name that cocotb builds itself:
`top.child`, `top.block[3].signal` for generate loops and arrays,
`package::name` and `package::name::member` for packages. A missing name
returns NULL and nothing else is required; cocotb then tries the
generate-block fallback of W11. **Oracle:** Icarus Verilog 13.0 does not
find `string` variables by name this way, so a bench using them fails
there; Verilator 5.054 was not measured for it.

**W11. Generate loops without an array object.** Some simulators have no
`vpiGenScopeArray` object for a loop. When a name lookup fails, cocotb
iterates `vpiInternalScope` of the parent and compares labels without
their `[index]` suffix; if a block matches, it treats the parent as the
loop. In the runs measured under Icarus Verilog this was the only path
that called `vpi_free_object`.

**W12. Vector bounds.** cocotb reads a vector's range from
`vpi_iterate(vpiRange)`, taking the first range and freeing the rest; if
that returns NULL it falls back to `vpi_handle(vpiLeftRange)` and
`vpi_handle(vpiRightRange)` on the vector itself; if those are NULL too it
guesses `[0:size-1]`. Bounds are read with `vpi_get_value(vpiIntVal)` and
are signed. **Oracle:** Verilator 5.054 returns the iterator; Icarus
13.0 returns NULL for every `vpi_iterate(vpiRange)` (212 of 212 measured),
so the fallback is the path the Icarus reference exercises. iapyx should
implement the iterator (the standard's route) and the fallback costs
nothing.

**W13. Sizes.** `vpiSize` is the bit count of a net or variable and the
element count of an unpacked array; `vpiVector` is true for anything with
a range. cocotb derives a vector's length from both and indexes it with
`vpi_handle_by_index`.

**W14. Time and precision.** `vpi_get_time` fills `high` and `low` with
the current time in precision units; `vpi_get(vpiTimePrecision, NULL)`
returns the precision as an exponent of seconds, which cocotb clamps to
[−15, 2] and uses to convert every `Timer` and `Clock` argument. cocotb
queries the time several times per trigger (10 `vpi_get_time` calls in the
first bench), so it must be cheap.

**W15. The callback return value.** cocotb's callback returns 0 normally
and non-zero when Python raised; it then asks the simulator to finish.
A non-zero return needs no other action from the simulator.

**W16. Finishing.** `vpi_control(vpiFinish, vpiDiagTimeLoc)` must end the
simulation only after control returns from the callback, so that cocotb's
results file is complete when the process exits. cocotb removes its
`cbEndOfSimulation` callback first, so an intentional finish produces no
end-of-simulation callback. If the simulator runs out of events instead,
the `cbEndOfSimulation` callback must fire, and a callback registered at
load time must survive until then.

**W17. `vpi_register_cb` never returns NULL** for the reasons in the table,
and a handle from it is distinct from every object handle: cocotb passes
it back only to `vpi_remove_cb`.

**W18. Re-entrancy on immediate writes.** cocotb's source records that
Icarus Verilog, Xcelium and Questa fire value-change callbacks *inside*
`vpi_put_value(.., vpiNoDelay)` for the written object, and it queues such
re-entrant callbacks; other simulators fire them after the write returns.
Either is accepted. **Oracle:** not measured here; the tracer sees the
nested call when it is driven from a bench that awaits an edge of a signal
it writes immediately.

**W19. Products identify themselves.** cocotb special-cases one product
name: with `Icarus Verilog` it discovers every member of a package eagerly,
because named access to package members does not work there. iapyx must
support `vpi_handle_by_name("pkg::member", NULL)` and should report
`iapyx` as its product.

**W20. Types outside the table are dropped, not fatal.** An object whose
`vpi_get(vpiType)` is not in the object-type table is skipped with a
warning, and iteration continues. `vpi_get_str(vpiType)` must still return
a name for it, because cocotb formats that name into a log message.

## Object lookup

`iapyx::vpi::Lookup` answers name lookup, iteration and static properties
over an elaborated design. It is read-only safe Rust: no C ABI, callbacks,
time or values, so no checklist row above is ticked by it.
`iapyx/tests/vpi_lookup.rs` asserts what follows.

**Names.** A name without a reference starts at a root; with one, it starts
in that scope and does not search upward. An index selects an element of an
instance array or an iteration of a generate loop, and an unnamed generate
block is `genblk<n>`. The last name, of a net or a variable, may be followed
by indices and a part select, described under *Selections* below. A missing
name is `None`.

**Order.** An iteration yields instances, then generate blocks, then
objects. Objects are in declaration order; instances and generate blocks are
in the order elaboration builds them. The same input gives the same
sequence.

**Types.**

- Module and interface instances are `vpiModule` and `vpiInterface`, gates
  and switches `vpiGate` and `vpiSwitch`. Instance and generate arrays have
  no array object; their elements are listed one by one (W11).
- A retained interface instance is a `vpiInterface` scope with its
  declarations. Elaboration still reports the interface as not fully
  elaborated, and modports and interface ports are not there.
- Only a generate block is `vpiGenScope`.
- Four-state vector nets are `vpiNet` and net arrays `vpiNetArray`. A net of
  `integer`, `int`, `byte`, `shortint`, `longint`, `real` or `realtime` is
  `vpiIntegerNet`, `vpiIntNet`, `vpiByteNet`, `vpiShortIntNet`,
  `vpiLongIntNet` or `vpiRealNet`. IEEE 1800-2017 §6.7.1 allows only the
  `integer` one of these without a `nettype`; elaboration accepts the rest.
  The numbers of those that IEEE 1800-2017 does not list are the ones in the
  `sv_vpi_user.h` cocotb 2.1.0 ships. `reg` and `logic` are
  `vpiReg`, the number `vpiLogicVar` shares; `bit`, the integer types, `real`,
  `realtime` and `string` have their own variable types. A variable with
  unpacked dimensions is `vpiRegArray` (IEEE 1800-2017 §37.10 detail 4).
- The design keeps a structure, union or enumeration as its bits, so one is
  reported by its element type and not as `vpiStructVar` or `vpiEnumVar`.
- No type is reported for a program, a user-defined primitive, a block of
  statements, a task or function, an event, a specparam, a type parameter, a
  `time` or `shortreal` variable or net, or a `bit` net. Each can still be found by name, its type is
  `Unavailable::Unsupported`, and no iteration yields it. A variable in a
  block of statements is therefore reached by name only.

**Properties.** A property an object does not have is
`Unavailable::Inapplicable`, and one the lookup does not give yet is
`Unavailable::Unsupported`. `vpiVector` and `vpiSigned` of an array are those
of its element. `vpiRange` yields the unpacked dimensions of an array and
else the packed ones; the direct bounds are the first of these, and for an
integer type, which declares none, those of its bits. The design-wide
precision is the finest that any `` `timescale ``, `timeunit` or
`timeprecision` of the sources gives (IEEE 1800-2017 §3.14.3), and 1 ps when
none does.

**Where Icarus Verilog 13.0 differs**, seen with a VPI application on
2026-12-28; the lookup follows the standard.

| Query | iapyx | Icarus Verilog | IEEE 1800-2017 |
|---|---|---|---|
| `vpiVector` of an array of vectors | true | false | §37.16 detail 25, said of array nets |
| type of a variable array | `vpiRegArray` | `vpiMemory` | §37.10 detail 4 |
| `vpiSize` of a `real` variable | inapplicable | 1 | §37.17 detail 9 leaves it undefined |
| bounds of a scalar | inapplicable | `[0:0]` | §37.16 detail 23 gives bounds of a packed dimension, which it has not |
| full name through an escaped identifier | spelled as written, `top.\esc.net ` | backslash dropped, `top.esc.net` | §5.6.1 covers the identifier, not the joined path |

### Selections

`Lookup::index` takes one index of the leftmost dimension that is left, the
unpacked dimensions before the packed ones, and `Lookup::multi_index` a list
of them (IEEE 1800-2017 §38.19 and §38.20). An element of an integer type
has one more dimension, its bits `[n-1:0]` (§7.4.1). `Lookup::find` reads
the same indices from a name, `top.grid[1][2]`, and at its end one part
select `[left:right]` with decimal bounds, whose direction must be that of
the dimension (§11.5.1), `bus[5:2]` of `reg [7:0] bus` and `asc[2:5]` of
`reg [0:7] asc`. Indexed part selects (`+:`, `-:`) are not read.

`None` is the answer for an index or a bound out of the dimension, one index
too many, a reversed part select, a part select while unpacked dimensions
are left, anything after a part select, and an index of a scalar, a `real`
word, a `string`, a parameter, a specparam, an event, a range or a scope.
Selections of a `string` are not there because its characters exist only in a
run.

| Selection | Type | `vpiSize` | `vpiParent` | IEEE 1800-2017 |
|---|---|---|---|---|
| unpacked dimensions left | `vpiNetArray`, `vpiRegArray` | elements left | the array | §37.16 detail 21, §37.17 details 9 and 26 |
| a word or a packed slice | that of a scalar or a vector of the element | bits left | the array for a word, the word for a slice | §37.17 detail 26 |
| a bit of a net | `vpiNetBit` | 1 | the word or the net | §37.16 details 10 and 21 |
| a bit of a variable | `vpiRegBit` | 1 | the word or the variable | §37.17 details 9, 19 and 26 |
| a part select | `vpiPartSelect` | its width, times any packed dimensions inside | what it selects from | §37.59 detail 10 |

- `vpiParent` is not always the selection one index shorter. §37.17 detail 26
  gives the largest containing packed array, else the largest containing
  unpacked array, so the parent of `grid[1][2]` is `grid`, that of
  `grid[1][2][0]` is `grid[1][2]` and that of `pk[3][0]` is `pk`. A whole
  object has none here.
- `vpiName` and `vpiFullName` are the object's followed by the indices,
  `mem[3]` and `top.mem[3]`, and `find` reads both back.
- `vpiVector` of an array slice or a word is that of the element, of a packed
  slice and a part select true, and of a bit false (§37.17 detail 20).
  `vpiSigned` of an array slice or a word is that of the declaration; a
  packed slice, a bit and a part select are unsigned (§7.4.1 and §11.8.1).
- The bounds and `vpiRange` are what is left: the unpacked dimensions, else
  the declared packed ones. A part select has its own bounds and no
  `vpiRange`, and a bit has neither.
- A word, a packed slice, a part select and a bit take a `cbValueChange`; a
  slice with unpacked dimensions left does not. The registry delivers for the
  handle its caller names as changed; which selections a write changes is for
  the simulation to say.

**What the references answer**, recorded on 2026-12-29 by
[`tools/vpi-index`](../tools/vpi-index/README.md) in its `data/` directory.
Verilator 5.054 was built with `--public-flat-rw`, which reports every net as
a `reg`.

Where both references and iapyx agree: a word of a one-dimensional memory is
found by name and by `vpi_handle_by_index`, with the object as its parent; an
index out of bounds is NULL; a bit of a vector is found by
`vpi_handle_by_index`, with size 1; a scalar has no index; a word takes a
`cbValueChange`.

Unsupported by Icarus Verilog 13.0:

| Query | Answer |
|---|---|
| `vpi_handle_by_multi_index` | the routine is not there |
| a bit, or a part select, by name | NULL |
| any selection of an array of two dimensions, `grid[1]` or `grid[1][2]` | NULL |
| a word, by name, of `flags`, `words` or `mixed[-2]` | NULL |
| `cbValueChange` on a bit found by index | refused |

Where Icarus Verilog 13.0 differs:

| Query | iapyx | Icarus Verilog |
|---|---|---|
| type of a word of a variable array | `vpiReg` | `vpiMemoryWord`, which §37.20 replaces by `vpiReg` |
| `vpiVector` of that word | true | false |
| `vpiRange` of that word | its packed range | nothing |

Unsupported by Verilator 5.054: it has no type for a bit or a part select of
its own, and reports both as `vpiReg`.

Where Verilator 5.054 differs:

| Query | iapyx | Verilator |
|---|---|---|
| `vpiName` of a selection | `mem[3]` | `mem` |
| type of a bit | `vpiRegBit`, `vpiNetBit` | `vpiReg` |
| `vpiRange` of a bit | nothing | `[0:0]` |
| `vpiParent` of `mem[3][7]` and `grid[1][2][0]` | the word | the array (§37.17 detail 26 gives the word) |
| `vpiSigned` of a bit of `reg signed` | false | true |
| `bus[5:2]` | a `vpiPartSelect` of bounds 5 and 2 | size 4, but the full name, bounds and range of `bus` |
| `bus[2:5]` of `reg [7:0] bus` | NULL (§11.5.1) | the same as `bus[5:2]` |

## Handles and callbacks

`iapyx::vpi::handles` and `iapyx::vpi::callbacks` are safe Rust with no C
ABI, so no checklist row above is ticked by them. There is no kernel yet:
`iapyx/tests/vpi_callbacks.rs` drives the registry with a synthetic sequence
of points.

**Handles.** One table issues the handles of design objects, iterators and
callbacks, and resolves each only as what it is. An object has one handle,
valid for the whole simulation (W1); freeing it does nothing. An iterator is
freed by the scan that finds its end, or by `vpi_free_object` (W2). The
storage of a freed iterator or callback is reused under a new generation, so
an old handle answers `Freed` and never names the new entry.

**Removal.** Removing a pending callback prevents its delivery, also when it
is already due. Removing a callback that has fired, or removing one a second
time, succeeds as `NotPending` and changes nothing (W7). The registry does not
remember which of the two ended a callback.

**Order.** The caller reaches the points of a time step in this order, and may
repeat the events and the two points between them:

| Point | Delivered |
|---|---|
| start of a later time step (`advance`) | `cbNextSimTime` |
| delays ending now | `cbAfterDelay`, by end time and then registration |
| events of the design | `cbValueChange` of each changed object |
| read-write synchronisation | `cbReadWriteSynch` |
| after the last event | `cbReadOnlySynch` |
| no event and no delay left, or a finish | `cbEndOfSimulation` (W16) |

Callbacks of one reason due together are delivered in registration order. A
callback registered while its own point is being delivered waits for that
point to be reached again, so the events the earlier callbacks caused can run
first. A `cbNextSimTime` alone makes no further time step. A delay is a 64-bit
count from now (W8); one that would end after the last 64-bit time never
fires.

**Registration by phase.** "Same step" means the next time the caller reaches
that point before the time advances.

| Registered from | `cbAfterDelay` of zero | `cbReadWriteSynch` | `cbReadOnlySynch` | `cbNextSimTime` |
|---|---|---|---|---|
| start of simulation, start of a step, a delay, a value change | same step | same step | same step | next step |
| read-write synchronisation | same step, leading back to events | same step | same step | next step |
| read-only synchronisation | error `ReadOnlyPhase` | error `ReadOnlyPhase` | same step | next step |

In the read-only phase `Registry::writes_allowed` is false. The two errors and
that answer follow IEEE 1800-2017 §38.36.2 (`cbReadOnlySynch` allows no value
to be written and no event to be scheduled before the next one already
scheduled) and §4.4.2.9 (no new value change in the current time slot once the
Postponed region is reached). `cbReadOnlySynch` and `cbNextSimTime`
schedule no work in the step and stay legal. A positive delay is legal in
every phase.

**What the references do**, recorded on 2026-12-29 with the pinned Icarus
Verilog 13.0 and Verilator 5.054 by `tools/vpi-order/run.sh`; the output is in
`tools/vpi-order/data/`. A Verilated model delivers nothing by itself: the
main program decides which reason is due. The probe's main loop follows the
order of `share/lib/verilator/verilator.cpp` of cocotb v2.1.0, so the order
*between* reasons in the Verilator column is cocotb's.

| Case | Icarus Verilog | Verilator | iapyx |
|---|---|---|---|
| `cbNextSimTime` and `cbAfterDelay` at one step, either registered first | `cbNextSimTime` first | `cbNextSimTime` first (the main loop's choice) | the same |
| ties of `cbStartOfSimulation`, `cbEndOfSimulation`, `cbValueChange`, `cbNextSimTime` | reverse of registration | registration | registration |
| ties of `cbAfterDelay`, `cbReadWriteSynch`, `cbReadOnlySynch` | registration | registration | registration |
| `cbNextSimTime` registered during the start of a step | next step | next step | next step |
| `cbAfterDelay` of zero, from a delay or a read-write callback | same step | next step | same step |
| `cbReadWriteSynch` from a `cbReadWriteSynch` | same step | next step | same step |
| `cbReadOnlySynch` from a `cbReadOnlySynch` | same step | next step | same step |
| `cbReadWriteSynch` or a zero delay from a `cbReadOnlySynch` | a handle, then `SCHEDULER ERROR` and no delivery | a handle, delivered in the next step | typed error |

IEEE 1800-2017 §38.36 gives no order between callbacks of one reason, as far
as this project knows it, so the second row is a free choice. Where a zero delay or a synchronisation asks for the current
time, iapyx delivers in the current step (§38.36.2).

## Measurements

Environment: Linux x86_64 on an Intel Xeon Platinum 8488C, cocotb 2.1.0
from PyPI, Icarus Verilog 13.0 (stable), Verilator 5.054 (the pinned pair,
built by [`tools/oracle`](../tools/oracle/README.md)), single thread; call
counts, not timings. The counts were taken on 2026-12-15 and none
changed from the previous record. The tracer and the exact commands
are in [`tools/vpi-trace`](../tools/vpi-trace).

### The first bench

`tools/vpi-trace/first-bench`: a 4-bit counter behind a reset, a 10 ns
clock, a 25 ns timer, four awaited rising edges, value get and set on a
scalar and a vector, one read-only phase. 160 VPI calls under Icarus
Verilog, 154 under Verilator; the bench passes on both. The per-call-kind
counts are committed as `tools/vpi-trace/data/first-bench-calls.txt` and
are what the test equates with tier 0.

### Cost of a crossing

From the ordered first-bench trace. "Crossings" counts calls from the
simulator into Python.

| Bench operation | VPI calls | Crossings | Under |
|---|---|---|---|
| first access of a scalar handle (`dut.rst_n`) | 1 `vpi_handle_by_name`, 7 `vpi_get`, 1 `vpi_get_str` | 0 | both |
| first access of a vector handle | as above plus 1 `vpi_iterate`, 2 `vpi_handle`, 2 `vpi_get_value` | 0 | Icarus |
| | as above plus 1 `vpi_iterate`, 1 `vpi_scan`, 1 `vpi_free_object`, 2 `vpi_handle`, 2 `vpi_get_value` | 0 | Verilator |
| read a value (`sig.value`) | 1 `vpi_get_value` | 0 | both |
| deposit a value (`sig.value = v`) | 1 `vpi_put_value` | 0 | Verilator |
| | 1 `vpi_register_cb(cbReadWriteSynch)`, then 1 `vpi_put_value` in its callback | 1 | Icarus |
| `await Timer(d)` | 1 `vpi_register_cb(cbAfterDelay)` | 1 when it fires | both |
| `await RisingEdge(sig)` | 1 `vpi_register_cb(cbValueChange)`, 1 `vpi_get_value` per change of the signal (the edge test is in C), 1 `vpi_remove_cb` when it fires | 1 when it fires | both |
| one clock period, C++ clock | 2 `vpi_put_value`, 2 `vpi_register_cb(cbAfterDelay)` | 0 | Verilator |
| one clock period, Python clock | 2 `vpi_put_value`, 2 `vpi_register_cb(cbAfterDelay)`, 2 `vpi_register_cb(cbReadWriteSynch)` | 4 | Icarus |
| `get_sim_time()` | 1 `vpi_get_time` | 0 | both |
| start of simulation, up to the first signal access | 2 `vpi_register_cb`, 5 `vpi_get`, 1 `vpi_get_vlog_info`, 6 `vpi_get_time`, 3 `vpi_iterate`, 5 `vpi_scan`, 5 `vpi_get_str` | 1 (the start-of-simulation callback) | Icarus |

The last row includes the discovery of a package at the root; Verilator
found none, so it makes 3 `vpi_get`, 2 `vpi_get_str`, 2 `vpi_iterate` and
4 `vpi_scan` there.

The difference between the simulators is one environment variable:
with `COCOTB_TRUST_INERTIAL_WRITES` set (Verilator), deposits go straight
to `vpi_put_value` and clocks run in C++; without it (Icarus), every
deposit costs a `cbReadWriteSynch` round trip and every clock edge a
`cbAfterDelay` one. That is the largest single crossing in a clocked
bench. [`docs/cocotb-fast.md`](cocotb-fast.md) builds on these counts:
it tabulates the same traffic per bench operation, fixes where in a
time step each trigger returns, and designs the mechanisms that remove
crossings without changing benches; the wall-time cost of a crossing is
the profile's to measure (issue #23).

### Wider surface

29 of cocotb's own test modules, run under Icarus Verilog with the tracer
(about 35 000 VPI calls), plus a feature bench that uses discovery
iteration, arrays, generate loops, parameters, reals, integers, enums,
`NextTimeStep`, `ReadWrite`, `FallingEdge`, `ValueChange`, force, freeze,
release and immediate writes. What they add over the first bench:

| Added by | Call kinds first seen |
|---|---|
| feature bench | `vpi_handle_by_index`; `cbNextSimTime`; `vpi_iterate` over `vpiInternalScope`, `vpiNet`, `vpiNetArray`, `vpiReg`, `vpiRegArray`, `vpiMemory`, `vpiIntegerVar`, `vpiRealVar`, `vpiRealNet`, `vpiStructVar`, `vpiStructNet`, `vpiVariables`, `vpiNamedEvent`, `vpiNamedEventArray`, `vpiPrimitive`, `vpiPrimitiveArray`; `vpi_get(vpiConstType)`; `vpi_get_str(vpiDefName)`, `vpi_get_str(vpiDefFile)`; `vpiRealVal`; `vpiNoDelay`, `vpiForceFlag`, `vpiReleaseFlag`; object types `vpiGenScope`, `vpiParameter`, `vpiNetArray`, `vpiRealVar`, `vpiNetBit` |
| cocotb's tests | `vpi_free_object` (the generate fallback); `vpi_get(vpiSigned)`; object types `vpiMemoryWord`, `vpiMemory`, `vpiBitVar` |

Never observed under Icarus Verilog, known from the source only:
`vpi_get(vpiPacked)` (enums and packed structs), `vpiStringVal` (string
variables, see W10), `vpi_iterate` over `vpiNetBit`, `vpiMemoryWord`,
`vpiMember`, `vpiDriver`, `vpiLoad`, and everything in tier 2.

### What the two oracles disagree on

| | Icarus Verilog 13.0 | Verilator 5.054 |
|---|---|---|
| type reported for `wire` | `vpiNet` | `vpiReg` (the runner's `--public-flat-rw` turns nets into variables) |
| `vpi_iterate(vpiRange)` on a vector | NULL (W12) | an iterator |
| packages found at the root | yes | none |
| `vpi_remove_cb` after a one-shot fired | value changes only | every callback (W7) |
| inertial writes trusted by cocotb | no | yes |

The first three are observations to keep in mind when a differential test
disagrees; none changes what iapyx must implement, because cocotb handles
both behaviours and iapyx takes the standard's route (the iterator).
The last two are properties of cocotb's builds, not of the simulators.

## Reproducing

```sh
git clone https://github.com/cocotb/cocotb && git -C cocotb checkout v2.1.0
uv venv venv -p 3.12 && uv pip install --python venv/bin/python cocotb==2.1.0 patchelf
tools/oracle/oracle ensure                               # the pinned Icarus Verilog and Verilator
export PATH="$PWD/tools/oracle:$PATH"                    # put them first on PATH
tools/vpi-trace/inventory.py cocotb                       # the identifier inventory
SIM=icarus    tools/vpi-trace/trace.sh cocotb venv /tmp/trace-icarus
SIM=verilator tools/vpi-trace/trace.sh cocotb venv /tmp/trace-verilator
tools/vpi-trace/aggregate.py --calls icarus=/tmp/trace-icarus/trace.log verilator=/tmp/trace-verilator/trace.log
cargo test --test vpi_doc                                 # docs/vpi.md against both
```

`trace.sh` installs the tracer into the venv it is given, so use a
throwaway one. To trace another bench, pass its directory, test module and
top level as the last three arguments.

## Open questions

- **Verilator beyond the first bench.** Only the first bench was traced
  under Verilator. The feature bench and cocotb's tests were not, so the
  Verilator column of the oracle table is short.
- **String variables (W10) and re-entrancy (W18)** were not exercised.
  Both need a bench written for them.
- **SystemVerilog object types.** The oracles report `wire` and `reg` as
  `vpiNet` and `vpiReg`; what each reports for `logic`, `bit`, `int` and
  `enum` was not measured. It decides which object types a
  SystemVerilog first bench needs, and confirms the object-type table's
  warning about `vpiLogicVar`.
- **cocotb `master`** after 2.1.0 was not read; the pin is the release.
