# Gate-level timing and SDF semantics

Design note for epic #25 (gate-level timing and batched regressions), phase 1.
It records what IEEE 1364 and IEEE 1497 require of a simulator that annotates
a gate-level netlist, and which of those constructs the open-PDK standard-cell
libraries actually contain. iapyx can [read SDF](#sdf-reader-coverage),
[annotate a design](#annotation), [select module path delays and filter
pulses](#path-delay-evaluation), [evaluate timing
checks](#timing-check-coverage), and [evaluate user-defined primitive
tables](user-defined-primitives.md). Running `$sdf_annotate` and applying the
delays and timing checks during simulation are future kernel work.

## Sources and editions

| Source | What was read | Used for |
|---|---|---|
| IEEE Std 1364-2001, *Verilog hardware description language* | Clauses 3.7, 4.3, 5, 6.1, 7, 8, 12.1, 14, 15, 16, 17.2.9 | Specify blocks, timing checks, SDF annotation, gate and net delays |
| [IEEE Std 1800-2017, *SystemVerilog*](https://ieeexplore.ieee.org/document/8299595) | Clauses 30 and 31 | Path delays, pulse filtering and timing check evaluation, including window boundaries, conditioned events and notifiers |
| Open Verilog International, *Standard Delay Format Specification, Version 3.0*, May 1995 | Chapters 2 to 4 | SDF file anatomy and the meaning of each SDF entry; this is the text IEEE Std 1497 standardised |
| `google/skywater-pdk-libs-sky130_fd_sc_hd` at `ac7fb61f06e6470b94e8afdf7c25268f62fbd7b1` | `cells/**/*.v`, `models/**/*.v`, `cells/**/*tt_025C_1v80.lib.json` | Census |
| `fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_sc_mcu7t5v0` at `0ef8889a8df0acf959683fbe73013f342a2206a2` | `cells/**/*.v`, `models/**/*.v`, `cells/**/*tt_025C_5v00.lib` | Census |
| `fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_sc_mcu9t5v0` at `02b7af3f8d88c0b014d9af3db6a17f02aa983305` | same views as the 7-track library | Census |
| `IHP-GmbH/IHP-Open-PDK` at `e73adb4045731ddec21634146d536380057f6a26` | `ihp-sg13g2/libs.ref/sg13g2_stdcell/verilog/*.v`, `lib/sg13g2_stdcell_typ_1p20V_25C.lib` | Census |

The three libraries are Apache-2.0. They were only counted; no model text
is copied here or into the tool.

Two edition caveats, so a reader can re-check every citation:

- Clause numbers for Verilog are those of the **2001** edition. The 2005
  edition renumbers clauses after 3 because it moves scheduling semantics
  forward; that renumbering was not checked here, so the note does not quote
  2005 numbers.
- The IEEE editions of SDF (1497-1999 and 1497-2001) were not at hand. SDF
  is cited by chapter and heading of the SDF 3.0 specification instead.
  IEEE 1364-2001 clause 16 describes the same constructs in IEEE wording and
  is cited where it applies.

## What a timed gate-level netlist is made of

A gate-level run has three parts, and the libraries split them the same way:

1. **Verilog cell models.** Each cell is a module whose function is gate
   primitives, user-defined primitives (UDPs) or `assign` statements, plus a
   `specify` block. The specify block lists the module paths and the timing
   checks with placeholder limits. Every path delay and every limit in all
   three libraries is a stand-in (`0`, `1.0` or `0:0:0`).
2. **Liberty timing views.** One `timing()` group per arc, with the
   characterised tables. The models never read them.
3. **SDF**, generated from the Liberty views by the timing tool in the flow
   and given to the simulator, which replaces the placeholders by matching
   names, edges and conditions (1364-2001 §16.2).

The census shows the consequence: none of the three repositories contains an
SDF file, and none of their models calls `$sdf_annotate`. Both come from the
flow. The gf180mcu standard-cell library called `gf180mcu_fd_sc_hd` was not
reachable on 2026-12-15; the two libraries the PDK build currently assembles
(`gf180mcu_fd_sc_mcu7t5v0` and `gf180mcu_fd_sc_mcu9t5v0`) were counted
instead. Their models are generated from one template, so their counts are
identical.

## Delay models

**Module paths.** A module path is declared in a specify block (§14.1) and
connects an input to an output. A parallel connection `=>` covers one
input; a full connection `*>` connects every input in its list to every
output (§14.2.5). A path may carry an edge (§14.2.3) and a data-source
expression such as `(posedge CLK => (Q : D))`, which says the delay applies
when `Q` changes because `D` was sampled. A path may be guarded by a
state condition `if (...)` or by `ifnone` for the residual case (§14.2.4),
and `+` or `-` before `=>` makes it sensitive to the polarity of the output
transition (§14.2.7).

**Path delay values.** One, two, three, six or twelve expressions cover the
transitions of Table 47 (§14.3.1); a negative delay is treated as zero.
Delays to and from `x` follow two pessimistic rules when not given
explicitly: as fast as possible into `x`, as slow as possible out of it
(§14.3.2). Every value may be a `min:typ:max` triple (§14.3.1, §4.3); the
standard puts no ordering on the three. Which one a run uses is not fixed by
the standard: iapyx takes it as an option and records the choice with the
result.

**Choosing among paths.** When several paths drive one output, the active
paths are those whose input changed most recently and whose condition is
true; among them the smallest delay for the scheduled transition wins
(§14.3.3). This rule needs the last-transition time of every path input,
which fixes a kernel data structure: one timestamp per input terminal per
module instance.

**Path delays and primitive delays together.** Where a module has both, the
larger of the two is used for each path (§14.4). A module path output may
have only one driver in its module (§14.5).

**Primitive and net delays.** Gates, UDPs, nets and continuous assignments
take up to three values: rise, fall and turn-off (§7.14, §6.1.3). With two
values, a change to `z` or `x` takes the lesser; with three, a change to `x`
takes the smallest of the three. The default is zero. Each of the three may
itself be a triple (§7.14.1).

**SDF delay entries** (SDF 3.0 ch. 3, "Delay Entries"):

- `IOPATH` annotates one module path, with an optional edge on the input
  port; the values fill the path's placeholders by position.
- `COND` wraps an `IOPATH` with a condition; `CONDELSE` annotates the
  `ifnone` path (§16.2.1, Table 62).
- `INTERCONNECT`, `PORT` and `DEVICE` are the interconnect abstractions.
  No Verilog declaration corresponds to them: they delay a value change
  between a module output port and an input port, per source and load
  (§16.2.4). Interconnect delay therefore has to live on the net, not in a
  module.
- `ABSOLUTE` replaces the placeholder; `INCREMENT` adds to the value already
  there.
- `PATHPULSE` and `PATHPULSEPERCENT` set pulse limits only (see below).
- `RETAIN` output-retain delays appear in SDF 3.0 and are ignored by the
  Verilog annotator without a warning (§16.2.1, Table 62).

**Fewer values than transitions.** SDF may give fewer than twelve values
for a path; Table 65 (§16.6) says how they extend, for example three values
give `x -> 1` the larger of `z -> 1` and `0 -> 1`.

## Pulse handling

The standard defines pulse filtering only for **module paths** (§14.6). Two
scheduled transitions closer together than the path delay form a pulse. By
default it is rejected: this is the inertial delay model, and it is the only
pulse behaviour the three libraries ask for, because none of them uses any
of the controls below.

Two limits per transition delay shape the filter: the rejection limit
(r-limit) and the error limit (e-limit), with `e >= r`. A pulse of width `w`
is rejected when `w < r`, becomes `x` when `r <= w < e`, and passes when
`w >= e`. By default both equal the delay.

- `PATHPULSE$` specparams set the limits per module path or per module
  (§14.6.1). Invocation options set them as percentages of every path delay
  (§14.6.2). SDF annotation sets them per transition (§14.6.3, §16.5): an
  `IOPATH` whose value list has empty delay slots annotates limits only, and
  an `INCREMENT` that would make a limit negative clamps it to 0. SDF wins
  over `PATHPULSE$`, which wins over the invocation options.
- `pulsestyle_ondetect` moves the transition to `x` forward to the moment
  the pulse is detected, instead of the leading edge's scheduled time
  (§14.6.4.1). The default is `pulsestyle_onevent`.
- With unequal rise and fall delays a pulse's trailing edge can be scheduled
  before its leading edge. By default the leading edge is cancelled and
  nothing appears at the output. `showcancelled` schedules an `x` for that
  interval instead (§14.6.4.2).

Gates, UDPs and continuous assignments get no such clause. Their delays are
the three-value delays of §7.14 and their events go through the stratified
queue (§5.3); a simulator's cancellation of a pending primitive update is
its own choice and has to be fixed and tested as such. The words *inertial*
and *transport* occur in 1364-2001 only in §14.6 and as delay modes of the
VPI `vpi_put_value` routine (`vpiInertialDelay`, `vpiTransportDelay`,
`vpiPureTransportDelay`), so "transport" is not an HDL construct and this
note does not use the term for anything in a model.

For the kernel this means every module path output carries at most one
pending transition plus the limits of the delay that scheduled it; a new
transition is compared against the pending one before it is queued.

## Timing checks and notifiers

A timing check lives in a specify block, looks like a system task and is not
one (§15.1). Each check has a reference event and a data event; the
*timestamp* event records a time and the *timecheck* event evaluates the
check against it.

- Stability-window checks: `$setup`, `$hold`, `$setuphold`, `$removal`,
  `$recovery`, `$recrem` (§15.2). A transition of the data event inside the
  window around the reference edge is a violation.
- Clock and control checks: `$skew`, `$timeskew`, `$fullskew`, `$width`,
  `$period`, `$nochange` (§15.3).
- A timing-check event may carry an edge (`posedge`, `negedge` or
  `edge [01, 0x, ...]`, §15.4) and a condition written after `&&&`
  (§15.6). The event only counts when the condition is true; the condition
  may use `===` and `!==` against a scalar constant.
- **Notifier.** Every check takes an optional `reg` that the simulator
  toggles on a violation: `x -> 0`, `0 -> 1`, `1 -> 0`, `z -> z`
  (§15.5, Table 61). The models use it: a UDP whose notifier input changes
  drives its output to `x`, so a violated flop goes unknown until reset.
  §15.5.1 lists what the model must do for that to be accurate.
- **Negative checks.** `$setuphold` and `$recrem` accept a negative limit
  and extra arguments: a stamptime condition, a checktime condition, and
  *delayed* reference and data signals (§15.8). The delayed signals are
  internal nets that carry the reference and data after the cell's own
  delays; sky130 and IHP pass them, so the engine must evaluate the check on
  the delayed signals while the model stays on the real ones.
- Vector signals in checks are covered by §15.7; none of the libraries uses
  them.

**SDF timing checks** (SDF 3.0 ch. 3, "Timing Check Entries") map onto the
Verilog checks by Table 63 (§16.2.2): `SETUP` to `$setup` or the setup
value of `$setuphold`, `HOLD` likewise, `SETUPHOLD` to `$setup` with its
first value, to `$hold` with its second and to both values of `$setuphold`;
`RECOVERY` to `$recovery` or the recovery value of `$recrem`, `REMOVAL`
likewise, `RECREM` to `$recovery`, `$removal` and `$recrem` in the same
way; `WIDTH`, `PERIOD`, `SKEW` to their checks.
The SDF entry annotates every Verilog check of that type between the same
two terminals **unless** it carries an edge or a condition, in which case
the edge and condition must match exactly, including the text of the
condition. Whether the Liberty `when` strings and the model's `&&&`
conditions agree text for text is not measured by the census; the engine
must apply the exact-match rule as written.

## Annotation

`$sdf_annotate` (§17.2.9) loads a file into the annotator, which works cell
instance by cell instance (§16.1):

- It warns about any value it cannot annotate, ignores everything unrelated
  to Verilog timing without a warning, which is the whole `TIMINGENV`
  section, and leaves every timing value the file does not mention unchanged.
- It matches `IOPATH` to specify paths by port names and condition, timing
  checks by type, terminals, edges and conditions, `LABEL` to specparams
  (§16.2.1 to §16.2.3), and interconnect entries to ports (§16.2.4).
- Several annotations may apply to one instance and several files to one
  design (§16.3, §16.4); the later one wins where they overlap.

An SDF file (SDF 3.0 ch. 3, "SDF File Content") has a header
(`SDFVERSION`, `DESIGN`, `DATE`, `VENDOR`, `PROGRAM`, `VERSION`, `DIVIDER`,
`TIMESCALE`, `VOLTAGE`, `PROCESS`, `TEMPERATURE`), then `CELL` entries, each
with a `CELLTYPE`, an `INSTANCE` and any of a `DELAY`, a `TIMINGCHECK` and
a `TIMINGENV` section. A Verilog annotator needs the first two; `TIMINGENV`
carries constraints for synthesis and is ignored.

### What is built

[`iapyx::sdf::annotate`](../iapyx/src/sdf/annotate.rs) takes the result of
`iapyx::elab::elaborate_for_sdf`, the tables from the SDF reader, the
instance to annotate and the `min:typ:max` corner. It returns an
`Annotation` with the delays of all twelve transitions of every module
path and interconnect, the pulse limits of each path, the limits of each
timing check and the value of each annotated specparam. Times are in
femtoseconds at the selected corner. Entries that match nothing produce a
warning.

`elaborate_for_sdf` takes the same parsed files and optional top as
`elaborate`. Its result keeps the hierarchy and the specify expressions
beside the design so several files or corners can use the same elaboration.
Each `annotate` call starts with the declared values. After the last call,
`into_elaborated()` releases those inputs and returns the design and its
diagnostics. Ordinary `elaborate` releases the parse trees before it returns.

The matching rules below give the clause each follows. The tests are in
`iapyx/tests/sdf_annotate.rs`.

- **Cells.** The cell without an `INSTANCE` path is the instance the file is
  applied at and the paths of the others start there; `INSTANCE *` is every
  instance of the cell type below it (SDF 3.0 §3-9, §3-10, §3-11). An
  instance of another type than `CELLTYPE` names is reported (§3-9). Cells
  apply in file order and the later entry wins where two meet (§3-8).
- **`IOPATH`** matches a module path by its input port, its output port, its
  edge and its condition (SDF 3.0 §3-19, §3-20; IEEE 1364-2001 §16.2.1,
  Table 62). Without a `COND` it annotates every path between the ports, the
  conditional ones too; a `COND` annotates the `if` paths whose expression
  it spells the same, white space apart, and a `CONDELSE` the `ifnone` path.
  A port with a bit or part select matches the terminals that share a bit
  with it, and both ends of an entry belong to one arc of the path, the
  corresponding bits of a parallel (`=>`) one. An entry that selects some
  arcs of a path leaves the others as they are; the `Annotation` holds those
  arcs apart. Without an edge it matches any path between the ports; with an edge it
  matches an edge-sensitive path of that edge, or one that names no edge,
  and no simple path. `01`, `0z` and `z1` read as `posedge`, `10`, `1z` and
  `z0` as `negedge` (IEEE 1364-2005 §9.7.3). A path of several terminals
  matches when the input is among its sources and the output among its
  destinations.
- **Values.** `ABSOLUTE` replaces and `INCREMENT` adds (SDF 3.0 §3-15); a
  null `delval`, or a null member of a triple at the corner, changes nothing
  (§3-17, §3-18); a file that mixes single values with triples is reported
  once (§3-18). One, two, three, six and twelve values spread over the
  twelve transitions by the table of §3-17 (with two, `X→Z` takes the
  greater and `Z→X` the lesser), four or five as six and seven to
  eleven as twelve with the last left out. A value the design declares
  spreads by Table 30-2 of IEEE 1800 §30.5.1 and is read in its module's
  time unit, rounded to its precision; a module without a time scale is read
  in seconds. It is the value elaboration's constant evaluator gives under
  the corner's selection; one with an `x` or `z` bit is unknown.
- **Pulse limits.** A `delval` with limits sets the rejection and the error
  limit of its transitions (SDF 3.0 §3-18); `PATHPULSE` sets both for every
  transition of the paths between two ports, or of every path (§3-12), and
  `PATHPULSEPERCENT` gives both as a percentage of the delay of the
  transition that ended the pulse (§3-14), kept apart because a later entry
  may still change the delay. The two limits are independent: an empty slot
  keeps its limit, and a limit given to one transition leaves the others. An `INCREMENT` that would make a limit
  negative clamps it to zero (IEEE 1364-2001 §16.5); it adds to the limit
  as it was, a percentage of the delay as it was. Without a limit the limit
  is the delay.
- **Timing checks** match by type, terminals, edges and conditions (SDF 3.0
  §3-27, §3-28; IEEE 1364-2001 §16.2.2, Table 63). The data port of `SETUP`,
  `HOLD` and `SETUPHOLD` is the data event and their clock the reference
  event; the control port of `RECOVERY`, `REMOVAL` and `RECREM` is the
  reference event and their clock the data event; the stamp port of `SKEW` and the
  control port of `NOCHANGE` are the reference event. `SETUP` and `HOLD`
  also give the setup and the hold limit of `$setuphold`, `RECOVERY` and
  `REMOVAL` those of `$recrem`; a `SETUPHOLD` gives its first value to
  `$setup` and its second to `$hold`, and both to `$setuphold`, a `RECREM`
  its first to `$recovery`, its second to `$removal` and both to `$recrem`,
  so one entry annotates a cell that declares the combined check, the
  separate ones or both, and a null value leaves the separate check's
  limit. An edge or a `COND` the entry carries must be
  the check's own, and one it does not carry matches any (a `posedge` or a
  `negedge` also meets an edge list all of whose transitions rise, or
  fall), for the separate checks as for the combined one; `SCOND` and
  `CCOND` match the timestamp and the timecheck condition of `$setuphold`
  and `$recrem` and take precedence over a `COND` on a port (§3-27). Only
  those two checks have such a condition, so an entry with a `SCOND` or a
  `CCOND` does not annotate `$setup`, `$hold`, `$recovery` or `$removal`.
  A negative value is given to `$setuphold` and `$recrem`, which take one;
  a separate check takes no negative limit, keeps its own and is named in a
  warning. A `SETUPHOLD` or `RECREM` whose two limits do not sum to more
  than zero is reported (§3-30, §3-33), a `NOCHANGE` without an edge on its
  control port too (§3-35). A limit is always replaced.
- **Interconnect.** `INTERCONNECT` matches its source port, an output or a
  bidirectional port or an input port of the cell itself, and its load port,
  an input or a bidirectional port, on a net the port connections make one
  (SDF 3.0 §3-22); `PORT` is a delay at the load alone and `NETDELAY` one
  over a net or a port. A net is followed through names, selects with
  constant bounds and concatenations, not through `assign`. A name is looked
  up in the scope its path reaches, a generate block included. An
  interconnect starts with no delay and keeps the pulse limits of its
  `delval`s. `PORT` with
  `INTERCONNECT` on one port, and `DEVICE` with `IOPATH`, are reported once
  per port (§3-23). `DEVICE` annotates every path of the instance that ends
  at the port it names.
- **`LABEL`** annotates the specparam of its name (IEEE 1364-2001 §16.2.3);
  a value of one is required. `LABEL` entries are read before all others, so
  an explicit delay or limit wins. A delay, limit, threshold or `PATHPULSE$`
  limit that reads an annotated specparam, directly or through other
  specparams, is evaluated again at the corner by elaboration's constant
  reader, with the annotated values in place of the declared ones; so is the
  value an `INCREMENT` adds to when the specparam depends on an annotated
  one. An annotated value is a time in the unit of its module: a real where
  the specparam was declared as one or the value has a fraction, else an
  integer, converted to the range the specparam declares. An expression that
  then has no value is unknown, with a warning. An increment with no known
  sum leaves its specparam unknown until another label replaces it.
  `TIMINGENV` and `RETAIN` are ignored without a warning (IEEE 1364-2001
  §16.2.1, Table 62).

Not annotated, and reported as a warning at the entry: a `DEVICE` on an
instance without module paths, such as a gate primitive, and a `NETDELAY` on
a net of a module that declares none; the kernel that applies these has not
landed.

What the reference shows (`iapyx/tests/sdf_annotate.rs`, Icarus Verilog
13.0 with `-gspecify -ginterconnect`): the rise and the fall through an
interconnect agree with the annotated delays, 31 ps and 36 ps in the test.
Icarus applies the delay of no `COND` or `CONDELSE` `IOPATH` to an `if` or an
`ifnone` path, where the standard annotates them (SDF 3.0 §3-20); it applies
an `IOPATH` without an edge to a path of any edge and refuses one with an
edge against a simple path, as the standard reads; and it reports the
timing checks as unsupported, so the checks rest on the clause-cited tests.

The PDK flows add the `$sdf_annotate` call and generate the SDF; the SDF a
simulator sees for these libraries therefore has the shape the Liberty views
imply: `IOPATH` for every `combinational`, `rising_edge`, `falling_edge`
and three-state arc, a `COND` wherever the arc has a `when`, and the
`SETUP`, `HOLD`, `SETUPHOLD`, `RECOVERY`, `REMOVAL`, `RECREM` and `WIDTH`
entries listed under Liberty in the census.

## Census of the open-PDK cell libraries

Counts are occurrences, with the number of files containing each construct
in parentheses. Verilog counts are lexical: a construct is counted when its
keyword or operator appears outside comments, after no preprocessing, so a
block guarded by `ifdef FUNCTIONAL` counts.
Gate primitives are counted only where the keyword is followed by an
instantiation (optional strength, delay and instance name, then `(`), so the
`or` of an event control is not counted. The Liberty rows count one typical
corner per library, read in the Liberty text of gf180mcu and IHP and in the
JSON form of the sky130 views. The `related_pin`, `when` and `three_state`
rows are scoped to the group that encloses each occurrence: `related_pin`
and `when` inside `timing()` groups, where they describe an arc,
`three_state` inside `pin()` groups, and the remaining `related_pin` and
`when`, which Liberty also writes in `internal_power()` and
`leakage_power()` groups, in rows of their own. The `timing()` groups row
counts arcs; every arc in these libraries names one `related_pin`. The
`timing_type` and `timing_sense` rows are attributes of `timing()` groups
only. The edge-sensitive UDP row counts parenthesised edge pairs such
as `(01)`; the single-symbol shorthands `r f p n *` (§8.4) are not counted,
so it is a floor. Recorded on 2026-12-15 with
`tools/timing-census`, which scans the four checkouts laid out as
`$IAPYX_TIMING_CENSUS_ROOT/{sky130,gf7,gf9,ihp}`:

```sh
git clone --depth 1 --filter=blob:none --sparse https://github.com/google/skywater-pdk-libs-sky130_fd_sc_hd sky130
git clone --depth 1 --filter=blob:none --sparse https://github.com/fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_sc_mcu7t5v0 gf7
git clone --depth 1 --filter=blob:none --sparse https://github.com/fossi-foundation/globalfoundries-pdk-libs-gf180mcu_fd_sc_mcu9t5v0 gf9
git clone --depth 1 --filter=blob:none --sparse https://github.com/IHP-GmbH/IHP-Open-PDK ihp
git -C sky130 sparse-checkout set --no-cone '/cells/**/*.v' '/models/**/*.v' '/cells/**/*.lib.json'
git -C gf7 sparse-checkout set --no-cone '/cells/**/*.v' '/models/**/*.v' '/cells/**/*.lib'
git -C gf9 sparse-checkout set --no-cone '/cells/**/*.v' '/models/**/*.v' '/cells/**/*.lib'
git -C ihp sparse-checkout set --no-cone '/ihp-sg13g2/libs.ref/sg13g2_stdcell/verilog/*' '/ihp-sg13g2/libs.ref/sg13g2_stdcell/lib/*'
git -C sky130 checkout ac7fb61f06e6470b94e8afdf7c25268f62fbd7b1
git -C gf7 checkout 0ef8889a8df0acf959683fbe73013f342a2206a2
git -C gf9 checkout 02b7af3f8d88c0b014d9af3db6a17f02aa983305
git -C ihp checkout e73adb4045731ddec21634146d536380057f6a26
cargo run -q -p timing-census -- recorded "$IAPYX_TIMING_CENSUS_ROOT"
IAPYX_TIMING_CENSUS_ROOT="$IAPYX_TIMING_CENSUS_ROOT" cargo test -p timing-census --test doc_table -- --ignored
```

The last line fails if the table below no longer matches the libraries at
the pinned revisions.

<!-- timing-census:begin -->
| Construct | Reference | sky130_fd_sc_hd | gf180mcu_fd_sc_mcu7t5v0 | gf180mcu_fd_sc_mcu9t5v0 | ihp-sg13g2 |
|---|---|---:|---:|---:|---:|
| **Verilog models scanned** | | | | | |
| Verilog files scanned | - | 2310 | 1218 | 1218 | 2 |
| `module` definitions | 1364-2001 §12.1 | 2406 (1970 files) | 1512 (1214 files) | 1512 (1214 files) | 84 (1 file) |
| **Specify blocks and module paths (IEEE 1364-2001 clause 14)** | | | | | |
| `specify` blocks | 1364-2001 §14.1 | 154 (154 files) | 687 (687 files) | 687 (687 files) | 84 (1 file) |
| `specparam` declarations | 1364-2001 §3.11.3 | 3 (1 file) | 0 | 0 | 0 |
| module paths, all kinds | 1364-2001 §14.2 | 1047 (153 files) | 6642 (633 files) | 6642 (633 files) | 267 (1 file) |
| parallel connection paths (`=>`) | 1364-2001 §14.2.5 | 1047 (153 files) | 6642 (633 files) | 6642 (633 files) | 267 (1 file) |
| full connection paths (`*>`) | 1364-2001 §14.2.5 | 0 | 0 | 0 | 0 |
| edge-sensitive paths | 1364-2001 §14.2.3 | 75 (31 files) | 612 (216 files) | 612 (216 files) | 52 (1 file) |
| data-source suffix (`out : data`, `+:`, `-:`) | 1364-2001 §14.2.3 | 83 (31 files) | 612 (216 files) | 612 (216 files) | 52 (1 file) |
| polarity-sensitive paths (`+=>`, `-=>`, `+:`, `-:`) | 1364-2001 §14.2.7 | 1011 (144 files) | 0 | 0 | 46 (1 file) |
| state-dependent paths (`if`) | 1364-2001 §14.2.4 | 747 (61 files) | 4806 (297 files) | 4806 (297 files) | 70 (1 file) |
| `ifnone` paths | 1364-2001 §14.2.4 | 0 | 1035 (324 files) | 1035 (324 files) | 34 (1 file) |
| path delays with one value | 1364-2001 §14.3.1 | 22 (14 files) | 0 | 0 | 267 (1 file) |
| path delays with two values (rise, fall) | 1364-2001 §14.3.1 | 1021 (152 files) | 6642 (633 files) | 6642 (633 files) | 0 |
| path delays with three values (rise, fall, turn-off) | 1364-2001 §14.3.1 | 0 | 0 | 0 | 0 |
| path delays with six or twelve values | 1364-2001 §14.3.1 | 4 (4 files) | 0 | 0 | 0 |
| min:typ:max delay triples | 1364-2001 §14.3.1, 4.3 | 1047 (153 files) | 0 | 0 | 0 |
| `PATHPULSE$` specparams | 1364-2001 §14.6.1 | 0 | 0 | 0 | 0 |
| `pulsestyle_ondetect` / `pulsestyle_onevent` | 1364-2001 §14.6.4.1 | 0 | 0 | 0 | 0 |
| `showcancelled` / `noshowcancelled` | 1364-2001 §14.6.4.2 | 0 | 0 | 0 | 0 |
| **Timing checks (IEEE 1364-2001 clause 15)** | | | | | |
| `$setup` | 1364-2001 §15.2.1 | 0 | 1188 (162 files) | 1188 (162 files) | 0 |
| `$hold` | 1364-2001 §15.2.2 | 0 | 1188 (162 files) | 1188 (162 files) | 0 |
| `$setuphold` | 1364-2001 §15.2.3 | 128 (33 files) | 0 | 0 | 55 (1 file) |
| `$removal` | 1364-2001 §15.2.4 | 0 | 252 (108 files) | 252 (108 files) | 0 |
| `$recovery` | 1364-2001 §15.2.5 | 0 | 252 (108 files) | 252 (108 files) | 0 |
| `$recrem` | 1364-2001 §15.2.6 | 22 (18 files) | 0 | 0 | 14 (1 file) |
| `$skew` | 1364-2001 §15.3.1 | 0 | 0 | 0 | 0 |
| `$timeskew` | 1364-2001 §15.3.2 | 0 | 0 | 0 | 0 |
| `$fullskew` | 1364-2001 §15.3.3 | 0 | 0 | 0 | 0 |
| `$width` | 1364-2001 §15.3.4 | 82 (33 files) | 2358 (162 files) | 2358 (162 files) | 39 (1 file) |
| `$period` | 1364-2001 §15.3.5 | 0 | 540 (108 files) | 540 (108 files) | 0 |
| `$nochange` | 1364-2001 §15.3.6 | 0 | 0 | 0 | 0 |
| timing checks with a notifier argument | 1364-2001 §15.5 | 232 (33 files) | 5778 (162 files) | 5778 (162 files) | 108 (1 file) |
| conditioned events (`&&&`) | 1364-2001 §15.6 | 80 (32 files) | 7416 (162 files) | 7416 (162 files) | 0 |
| `edge [ ]` edge-control specifiers | 1364-2001 §15.4 | 0 | 0 | 0 | 0 |
| delayed reference or data arguments | 1364-2001 §15.8 | 150 (33 files) | 0 | 0 | 69 (1 file) |
| **Gate, switch, net and UDP constructs (IEEE 1364-2001 clauses 3, 6, 7, 8)** | | | | | |
| logic gate primitives (`and` ... `notif1`) | 1364-2001 §7.2-7.4 | 1693 (613 files) | 10267 (648 files) | 10267 (648 files) | 238 (1 file) |
| gate primitives with a `#` delay | 1364-2001 §7.1.3, 7.14 | 0 | 0 | 0 | 0 |
| MOS, CMOS and bidirectional switch primitives | 1364-2001 §7.5-7.7 | 0 | 0 | 0 | 0 |
| `pullup` / `pulldown` sources | 1364-2001 §7.8 | 9 (5 files) | 0 | 0 | 0 |
| drive strength specifications | 1364-2001 §7.1.2, 7.9 | 0 | 6 (3 files) | 6 (3 files) | 4 (1 file) |
| continuous assignments with a `#` delay | 1364-2001 §6.1.3 | 0 | 0 | 0 | 0 |
| net declarations with a `#` delay | 1364-2001 §6.1.3, 7.14 | 0 | 0 | 0 | 0 |
| `supply0` / `supply1` nets | 1364-2001 §3.7.5 | 3709 (924 files) | 0 | 0 | 0 |
| `tri0` / `tri1` / `trireg` nets | 1364-2001 §3.7.3, 3.7.4 | 0 | 0 | 0 | 0 |
| `wand` / `wor` / `triand` / `trior` nets | 1364-2001 §3.7.2 | 0 | 0 | 0 | 0 |
| user-defined primitives | 1364-2001 §8.1 | 23 (23 files) | 4 (4 files) | 4 (4 files) | 17 (1 file) |
| edge-sensitive UDP table rows | 1364-2001 §8.4 | 90 (11 files) | 14 (2 files) | 14 (2 files) | 125 (1 file) |
| **SDF annotation (IEEE 1364-2001 clauses 16 and 17.2.9; IEEE 1497)** | | | | | |
| `$sdf_annotate` calls | 1364-2001 §17.2.9 | 0 | 0 | 0 | 0 |
| SDF files scanned | - | 0 | 0 | 0 | 0 |
| `DELAYFILE` | SDF 3.0 ch. 3, 4 | 0 | 0 | 0 | 0 |
| `ABSOLUTE` delays | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `INCREMENT` delays | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `IOPATH` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `COND` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `CONDELSE` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `RETAIN` output retain delays | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `INTERCONNECT` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `PORT` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `NETDELAY` | SDF 2.1 ch. 3 | 0 | 0 | 0 | 0 |
| `DEVICE` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `PATHPULSE` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `PATHPULSEPERCENT` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `TIMINGCHECK` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `SETUP` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `HOLD` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `SETUPHOLD` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `RECOVERY` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `REMOVAL` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `RECREM` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `WIDTH` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `PERIOD` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `SKEW` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `NOCHANGE` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `TIMINGENV` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| `PATHCONSTRAINT` | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| min:typ:max value triples | SDF 3.0 ch. 3 | 0 | 0 | 0 | 0 |
| **Liberty timing views, the source of generated SDF** | | | | | |
| Liberty files scanned | - | 428 | 229 | 229 | 1 |
| `timing()` groups | Liberty `timing()` group | 1842 (414 files) | 3596 (211 files) | 3596 (211 files) | 384 (1 file) |
| `related_pin` in `timing()` groups | Liberty `timing()` group | 1842 (414 files) | 3596 (211 files) | 3596 (211 files) | 384 (1 file) |
| `when` in `timing()` groups | Liberty `timing()` group | 0 | 2892 (108 files) | 2892 (108 files) | 70 (1 file) |
| `three_state` in `pin()` groups | Liberty `pin()` group | 13 (13 files) | 15 (15 files) | 15 (15 files) | 6 (1 file) |
| `related_pin` in `internal_power()` groups | Liberty `internal_power()` group | 1296 (414 files) | 1911 (211 files) | 1911 (211 files) | 263 (1 file) |
| `when` in `internal_power()` groups | Liberty `internal_power()` group | 26 (13 files) | 6587 (167 files) | 6587 (167 files) | 232 (1 file) |
| `when` in `leakage_power()` groups | Liberty `leakage_power()` group | 6244 (416 files) | 2766 (213 files) | 2766 (213 files) | 637 (1 file) |
| `timing_sense` = `negative_unate` | Liberty `timing()` group | 604 (251 files) | 1414 (135 files) | 1414 (135 files) | 117 (1 file) |
| `timing_sense` = `non_unate` | Liberty `timing()` group | 91 (63 files) | 0 | 0 | 39 (1 file) |
| `timing_sense` = `positive_unate` | Liberty `timing()` group | 668 (292 files) | 718 (120 files) | 718 (120 files) | 114 (1 file) |
| `timing_type` = `clear` | Liberty `timing()` group | 38 (32 files) | 258 (24 files) | 258 (24 files) | 14 (1 file) |
| `timing_type` = `combinational` | Liberty `timing()` group | 1178 (369 files) | 1642 (175 files) | 1642 (175 files) | 202 (1 file) |
| `timing_type` = `combinational_fall` | Liberty `timing()` group | 0 | 3 (3 files) | 3 (3 files) | 0 |
| `timing_type` = `combinational_rise` | Liberty `timing()` group | 0 | 3 (3 files) | 3 (3 files) | 0 |
| `timing_type` = `falling_edge` | Liberty `timing()` group | 24 (16 files) | 12 (12 files) | 12 (12 files) | 3 (1 file) |
| `timing_type` = `hold_falling` | Liberty `timing()` group | 20 (14 files) | 30 (27 files) | 30 (27 files) | 3 (1 file) |
| `timing_type` = `hold_rising` | Liberty `timing()` group | 107 (55 files) | 90 (27 files) | 90 (27 files) | 24 (1 file) |
| `timing_type` = `min_pulse_width` | Liberty `timing()` group | 113 (69 files) | 504 (54 files) | 504 (54 files) | 30 (1 file) |
| `timing_type` = `minimum_period` | Liberty `timing()` group | 0 | 144 (36 files) | 144 (36 files) | 0 |
| `timing_type` = `non_seq_hold_rising` | Liberty `timing()` group | 12 (6 files) | 156 (12 files) | 156 (12 files) | 1 (1 file) |
| `timing_type` = `non_seq_setup_rising` | Liberty `timing()` group | 12 (6 files) | 156 (12 files) | 156 (12 files) | 1 (1 file) |
| `timing_type` = `preset` | Liberty `timing()` group | 30 (24 files) | 198 (24 files) | 198 (24 files) | 9 (1 file) |
| `timing_type` = `recovery_falling` | Liberty `timing()` group | 15 (11 files) | 24 (18 files) | 24 (18 files) | 2 (1 file) |
| `timing_type` = `recovery_rising` | Liberty `timing()` group | 29 (27 files) | 60 (18 files) | 60 (18 files) | 12 (1 file) |
| `timing_type` = `removal_falling` | Liberty `timing()` group | 15 (11 files) | 24 (18 files) | 24 (18 files) | 2 (1 file) |
| `timing_type` = `removal_rising` | Liberty `timing()` group | 29 (27 files) | 60 (18 files) | 60 (18 files) | 12 (1 file) |
| `timing_type` = `rising_edge` | Liberty `timing()` group | 67 (47 files) | 84 (36 files) | 84 (36 files) | 28 (1 file) |
| `timing_type` = `setup_falling` | Liberty `timing()` group | 20 (14 files) | 30 (27 files) | 30 (27 files) | 3 (1 file) |
| `timing_type` = `setup_rising` | Liberty `timing()` group | 107 (55 files) | 90 (27 files) | 90 (27 files) | 24 (1 file) |
| `timing_type` = `three_state_disable` | Liberty `timing()` group | 13 (13 files) | 14 (14 files) | 14 (14 files) | 3 (1 file) |
| `timing_type` = `three_state_disable_rise` | Liberty `timing()` group | 0 | 0 | 0 | 3 (1 file) |
| `timing_type` = `three_state_enable` | Liberty `timing()` group | 13 (13 files) | 14 (14 files) | 14 (14 files) | 3 (1 file) |
| `timing_type` = `three_state_enable_rise` | Liberty `timing()` group | 0 | 0 | 0 | 3 (1 file) |
<!-- timing-census:end -->

### What the census says

- **Paths.** Every path in every library is a parallel connection `=>`; no
  library uses `*>`. sky130 leans on polarity (`+=>` in almost every path)
  and state conditions without `ifnone`; gf180mcu and IHP use `if` with
  `ifnone`. All three use edge-sensitive paths with a data-source
  expression for the clock-to-output arcs of sequential cells.
- **Delay values.** sky130 writes every placeholder as a `min:typ:max`
  triple with two values; gf180mcu writes two values; IHP writes one. No
  library writes three, six or twelve, and none uses `specparam`
  indirectly except sky130's three declarations. The engine still has to
  implement every arity because SDF can annotate up to twelve (§16.6).
- **Timing checks.** gf180mcu splits setup and hold into `$setup` and
  `$hold` and guards each with `&&&` on an enable net derived from gates;
  sky130 and IHP use `$setuphold` and `$recrem` with notifier and delayed
  signals. Every timing check in all three libraries passes a notifier.
  Nothing uses `$skew`, `$timeskew`, `$fullskew` or `$nochange`.
- **Pulse control.** No `PATHPULSE$`, `pulsestyle_*` or `showcancelled`
  anywhere, so the default inertial filter applies to every path.
  `min_pulse_width` in Liberty (113, 504 and 30 arcs) becomes `WIDTH`
  checks in the generated SDF.
- **Function.** Gate primitives and UDPs carry the logic; no library uses
  switch primitives, `tri0`, `tri1`, `trireg`, `wand`, `wor`, a delay on a
  primitive, an `assign` delay or a net delay. sky130 is the only one with
  `supply0` / `supply1` nets and `pullup` sources. IHP gates its outputs on
  `VDD`/`VSS` under `USE_POWER_PINS`, a conditional outside the standard's
  timing constructs.
- **SDF and annotation.** No SDF file and no `$sdf_annotate` in any
  repository. Conditional arcs differ widely between the libraries: a
  `when` guards 2892 of the 3596 `timing()` arcs of gf180mcu (80%), 70 of
  the 384 of `ihp-sg13g2` (18%) and none of the 1842 of sky130, so `COND`
  entries are the common case in one library, a minority in another and
  absent from the third. Three-state arcs appear in all three, per the
  `three_state_enable` and `three_state_disable` rows.

## What this fixes for the engine

Ordered by what the libraries exercise, not by what the standards allow:

1. Specify blocks with `=>` paths, `if` / `ifnone` conditions, polarity,
   edge-sensitive paths with a data source, delay selection by §14.3.3,
   the inertial filter with `r = e = delay`, and min:typ:max choice by
   option.
2. `$setuphold`, `$recrem`, `$width`, `$setup`, `$hold`, `$recovery`,
   `$removal` and `$period` with notifiers, `&&&` conditions and delayed
   reference and data signals.
3. UDPs with edge-sensitive rows and a notifier column, the gate primitives
   `and` to `notif1`, `supply0` / `supply1` nets and `pullup`.
4. An SDF reader for `DELAYFILE` / `CELL` / `DELAY` with `ABSOLUTE` and
   `INCREMENT` `IOPATH` under `COND` (on 80% of gf180mcu's arcs, 18% of
   IHP's and none of sky130's, so required and common), `TIMINGCHECK` with the eight entries
   above, `INTERCONNECT` on nets, and the matching rules of §16.2; it
   warns on what it cannot annotate and ignores `TIMINGENV` and `RETAIN`.
5. Everything else in clauses 14 to 16 stays in scope under the
   whole-language rule but is not exercised by these libraries: `*>`,
   `PATHPULSE$`, `pulsestyle_*`, `showcancelled`, `edge [ ]`, the skew and
   `$nochange` checks, primitive and net delays, and `LABEL`. Each needs a
   hand-written differential test against the reference simulators.

Each item lands with differential tests against Icarus Verilog and Verilator
and the relevant conformance tests, per `CONTRIBUTING.md`.

## SDF reader coverage

`iapyx::sdf` reads a file into typed tables; [`annotate`](#annotation)
matches them against a design. The rules of the reader are those of the SDF
3.0 specification, chapter 3 ("SDF File Content") and chapter 4 ("Syntax of
SDF"), except for `NETDELAY` and
`LABEL`, whose rows name their sources. Both are read whatever `SDFVERSION`
says. The P1497 draft is unapproved: the published IEEE 1497 editions were not
read, and may differ. **Read** means the construct
is in the tables; **ignored** means it is accepted and has no effect;
**refused** means it is reported with its line and column and the reader goes
on at the next balanced entry.

| Construct | Reader | Notes |
|---|---|---|
| `DELAYFILE`, `CELL`, `CELLTYPE` | read | |
| `INSTANCE` with a path, empty or `*` | read | A cell with a missing, second or unreadable `CELLTYPE` or `INSTANCE` is refused whole |
| `SDFVERSION`, `DESIGN`, `DATE`, `VENDOR`, `PROGRAM`, `VERSION`, `PROCESS` | read | The text of the string |
| `VOLTAGE`, `TEMPERATURE` | read | The number or triple as written |
| `DIVIDER` | read | `.` (the default) or `/`; any other value leaves names unknown, so no cell is kept |
| `TIMESCALE` | read | 1, 10 or 100 of `us`, `ns` or `ps`; 1 ns without one; any other value leaves times unknown, so no cell is kept |
| `//` and `/* */` comments | read | Accepted between any two tokens |
| Identifiers, escapes and bit specifications | read | Split at the divider; an escaped character is part of the name |
| `DELAY`, `ABSOLUTE`, `INCREMENT` | read | Each definition records which of the two holds it |
| `IOPATH`, with an edge on the input port | read | All eight edge identifiers |
| `COND`, `CONDELSE` around `IOPATH` | read | The expression is checked and kept as written, with its condition label |
| `RETAIN` | ignored | Its values are read and kept apart as `ignored_retain` |
| `INTERCONNECT`, `PORT`, `DEVICE` | read | |
| Delay value lists of one to twelve | read | Empty slots and `((delay) (r-limit) (e-limit))` groups stay as written; thirteen or more are refused |
| `min:typ:max` triples | read | An omitted member stays omitted |
| `PATHPULSE` | read | Negative limits are refused |
| `PATHPULSEPERCENT` | read | Not scaled by `TIMESCALE`; a limit below 0 or above 100 is refused |
| `TIMINGCHECK` | read | |
| `SETUP`, `HOLD`, `RECOVERY`, `REMOVAL`, `WIDTH`, `PERIOD` | read | Negative limits are refused |
| `SETUPHOLD`, `RECREM`, `SKEW`, `NOCHANGE` | read | Limits may be negative |
| `COND` on a timing check port, `SCOND`, `CCOND` | read | Kept as written. The expression may be any path-condition expression, which is wider than the grammar's `timing_check_condition` |
| `TIMINGENV` with `PATHCONSTRAINT`, `PERIODCONSTRAINT`, `SUM`, `DIFF`, `SKEWCONSTRAINT`, `ARRIVAL`, `DEPARTURE`, `SLACK`, `WAVEFORM` | ignored | The section is skipped as balanced parentheses; its contents are not checked |
| Constraint entries outside `TIMINGENV` | refused | |
| `NETDELAY` in `ABSOLUTE` or `INCREMENT` | read | Not in SDF 3.0, which removed it. From OVI SDF 2.1, chapter 3 ("Delay Entries"), and IEEE P1497 draft V0.10, clause 5.4.12. The name of a net and of a port look alike, so the annotator tells them apart |
| `LABEL` with `ABSOLUTE` and `INCREMENT` | read | Not in SDF 3.0 or 2.1. From IEEE P1497 draft V0.10, clause 5.6 and Annex A. Values are scaled by `TIMESCALE`; negative ones are kept; `$` needs no escape in a name (clause 3.2.5) |

A time is held as a signed 64-bit count of femtoseconds. A value that is not
a whole number of femtoseconds, or is out of that range, is refused; it is
not rounded.

The reader leaves to the annotator the rules of the specification that
relate one value or entry to another or to the design. The annotator checks
the sum of the two limits of `SETUPHOLD` and `RECREM` being positive, the
edge that `NOCHANGE` requires on its control port, the mixing of single
numbers with triples, and the combining of `PORT` with `INTERCONNECT` or
`DEVICE` with `IOPATH` on one port ([Annotation](#annotation)). It does not
check that `RETAIN` delays increase: the Verilog annotator ignores `RETAIN`
(IEEE 1364-2001 §16.2.1, Table 62).

## Path delay evaluation

`iapyx::path_delay` holds two pure functions, over delays, condition results
and input change times that the caller resolves: `select` chooses the delay
and pulse limits of one output transition, and `schedule` gives the pending
events of an output after a new transition. The clause numbers in the module
and its tests are those of IEEE 1800-2017, which restates the rules of 1364
clause 14 in its clause 30.

| Evaluated | IEEE 1800-2017 | Compared with Icarus Verilog 13.0 |
|---|---|---|
| One, two, three, six and twelve delays for the twelve transitions, the derived `x` delays included | §30.5.1, §30.5.2 | agrees |
| A negative delay is zero | §30.5.1 | differs: a negative rise delay never arrives |
| The most recent source, then the smallest delay | §30.5.3 | agrees |
| `if` and `ifnone` with known conditions | §30.4.4 | agrees |
| An `x` or a `z` condition is true | §30.4.4.1 | differs: taken as false |
| Default limits: a pulse narrower than the delay is rejected | §30.7 | agrees |
| A third value while an edge is pending | §30.7 (not decided) | differs: the pending edge takes the new value at its old time |
| `PATHPULSE$` reject and error limits | §30.7.1 | ignored |
| `pulsestyle_ondetect` | §30.7.4.1 | ignored |
| `showcancelled` | §30.7.4.2 | ignored |

The comparison is `iapyx/tests/path_delay_differential.rs`, run by the
`oracles` workflow. It records what Icarus prints for each case that differs.
Verilator 5.054 ignores specify blocks (`SPECIFYIGN`), so it corroborates no
delay; the test fails if that changes. The cases without an agreeing
reference rest on the clause tests in `iapyx/tests/path_delay.rs`.

Where the standard leaves a choice, the functions make these:

- Active paths with the same delay and different pulse limits use the lowest
  error limit, then the lowest reject limit, whatever their order.
- A rejected pulse that ends on a third value, as 0 to 1 ended by `x`, takes
  the delay the caller gives for the change from the pending value, and
  schedules the new value by it.

Still to be done before a run uses them: the kernel (#18) that keeps the
input change times, evaluates conditions, detects the edge of an
edge-sensitive path and applies the events; resolving the delay expressions,
`min:typ:max` selection and time scales; taking the delays and limits of an
SDF `Annotation` ([Annotation](#annotation)), which holds limits per
transition where `Path` holds one pair for all of them; the global limit
percentages (§30.7.2); and the larger of path and distributed delays (§30.6).

## Timing check coverage

`iapyx::timing::evaluate` takes one elaborated check, its limits and `$width`
threshold, the timed transitions with the sampled bit of each condition and
the time up to which the run has got, and returns the violations.
`solve_delays` gives the delays that negative limits require. `toggle_notifier` gives the
notifier's next value. Nothing schedules either one: the simulation kernel
will call them. This section cites IEEE 1800-2017.

**Neither pinned reference evaluates these timing checks.** The
[reference probe](../iapyx/tests/timing/oracle_probe.v) violates `$setup`,
`$hold`, `$width` and `$period` once each, with a separate notifier for
each check. Icarus Verilog 13.0 with `-gspecify` warns that timing checks
are unsupported. Verilator 5.054 with `--timing -Wwarn-SPECIFYIGN` reports
`SPECIFYIGN`. Both print `setup=0 hold=0 width=0 period=0`.
The evaluator therefore uses hand-written clause tests in
`iapyx/tests/timing.rs` and has no differential test for violations.

| Construct | Evaluation |
|---|---|
| `$setup`, `$hold`, `$setuphold`, `$recovery`, `$removal`, `$recrem`, `$width`, `$period` | evaluated (§31.3, §31.4.4, §31.4.5) |
| `$skew`, `$timeskew`, `$fullskew` | evaluated, timer-based or event-based, with the remain-active flag (§31.4.1 to §31.4.3) |
| `$nochange` | evaluated, with offsets of either sign (§31.4.6) |
| `posedge`, `negedge`, `edge`, `edge [...]`, `z` read as `x` | evaluated (§31.5) |
| `&&&` conditions | evaluated from the low bit of the conditioning signal (§31.7) |
| Notifier | `0` and `1` toggle and `z` stays. For `x`, iapyx chooses `0` from the two values allowed by §31.6, Table 31-13 |
| Negative limits of `$setuphold` and `$recrem` | evaluated on delayed signals, with the delays from `solve_delays` (§31.9) |
| Delayed reference and data signals | their delays are computed, and the caller of `evaluate` gives their transitions. Driving them in a simulation is left to the kernel |
| Timestamp and timecheck conditions | evaluated (§31.3.3, §31.9.2) |
| Negative limits of other checks, negative thresholds | refused: the standard admits none |

The negative limits are evaluated as if the option of §31.9 that enables them
is on; `iapyx` has no option that turns it off.

With `t` the timestamp and `c` the time of the checking event, §31.3.1
and §31.3.4 put both endpoints outside the `$setup` and `$removal`
violation window (`0 < c - t < limit`). Sections 31.3.2 and 31.3.5 include
the starting endpoint for `$hold` and `$recovery` (`0 <= c - t < limit`).
Thus only the latter two can fail on simultaneous events, and a zero limit
makes each window empty. For non-negative limits, §31.3.3 and §31.3.6 give
the equivalence to the individual checks. When both limits are positive, they
also let the event that occurs second be the timecheck event and include a
simultaneous pair from either side. So for such a pair iapyx follows the order
of the listed events: data then reference is a `$setup` or `$removal`
violation, and reference then data is a `$hold` or `$recovery` violation.
The `$width` and `$period` tests use `threshold < c - t < limit` and
`c - t < limit`, respectively (§31.4.4–5).

**Negative limits.** The unit of the limits is taken as the simulation
precision. `solve_delays` takes every check of an instance, because one
delayed signal serves all of them (§31.9.1), and gives each signal the least
delay with which every negative `$setuphold` and `$recrem` has both adjusted
limits at least one. That gives the delays of the example in §31.9.2. When no
delays fit, the negative limit nearest zero becomes zero and the delays are
computed again, with a warning; a window of less than two units is such a
case. Other checks of a delayed signal get adjusted limits, clamped to zero
with a warning, and the skew checks use the undelayed signals.

**Skew checks and `$nochange`.** All three skew checks report
`c - t > limit`. A timer-based one reports at `t + limit`. `$nochange`
reports a data event at `d` with
`leading - start < d < trailing + end`, at the first time at which that is
certain.

Section 31.7 sorts the comparisons in a condition into two kinds. The
deterministic ones are `===`, `!==`, `~` and no operation at all. The
nondeterministic ones are `==` and `!=`. IEEE 1800-2017 §31.7 gives the rule
for each kind: "When comparisons are deterministic, an x value on the
conditioning signal shall not enable the timing check. For
nondeterministic comparisons, an x on the conditioning signal shall enable
the timing check." The rule follows the kind of comparison, not the value
the expression would have elsewhere: `en !== 0` is true of an `x` in an
ordinary expression, and as a timing-check condition it is still not
enabled by one. The sampled bit there is the low bit of `en`. The
quotation speaks of `x` only; treating a sampled `z` like `x` is the
evaluator's own choice.

Further points are this implementation's reading. Simultaneous enabled
transitions of the two signals of a skew check are no violation in any order,
and those of `$fullskew` leave it dormant. A reference event of a skew check
with a false condition takes effect after the data events of its time. With
a negative limit, the timestamp and timecheck conditions belong to the signals
that Tables 31-3 and 31-6 name, as the examples of §31.9.2 have it, and a
condition of either kind enables only when it is `1`. "Smallest negative
limit" of §31.9.1 is the one nearest zero. Delayed signals are shared by
checks whose terminals read the same in the elaborated design.

So are these three: an event at the time of the
checking one does not hide an earlier event from a window that leaves out its
end, whatever order the two are listed in; the opposite edge of an
`edge [...]` list on `$width` is each pair reversed; and on a vector an edge
is matched against the bits the caller gives, the least significant one.
