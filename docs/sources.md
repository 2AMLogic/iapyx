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
| Revision | The revision of the source that was read for a specification. The oracle binaries the tests run are pinned separately, in [`tools/oracle/pins.toml`](../tools/oracle/pins.toml), and a row says when the two differ. `—` when nothing was read. |
| Spec | The specification a read produced, as a link. Filled together with Revision. |

A read for a specification gets a row of its own: the source's row stays,
and the new row names the revision read and the specification it produced.

## Register

| Source | What it is | Licence | Access | Read on | Revision | Spec |
|---|---|---|---|---|---|---|
| IEEE 1364 | The Verilog hardware description language standard, IEEE 1364-2005 | n/a | open to all | 2026-12-28 | — | — |
| IEEE 1800 | The SystemVerilog language reference manual | n/a | open to all | 2026-12-28 | — | — |
| IEEE 1497 | The delay and power calculation standard, which specifies Standard Delay Format (SDF) | n/a | open to all | 2026-12-14 | — | — |
| [Standard Delay Format Specification, Version 3.0](http://web.archive.org/web/2015id_/http://www.eda.org/sdf/sdf_3.0.pdf) | Open Verilog International, May 1995; the SDF text that `iapyx::sdf` follows, read from the Internet Archive copy of the eda.org file | n/a | open to all | 2026-12-25 | — | — |
| [Standard Delay Format Specification, Version 2.1](http://web.archive.org/web/20100326105926id_/http://www.vhdl.org:80/sdf/sdf_2.1.pdf) | Open Verilog International, February 1994; `NETDELAY` in `iapyx::sdf`, read from the Internet Archive copy of the vhdl.org file | n/a | open to all | 2026-12-25 | — | — |
| [IEEE P1497 draft, V0.10](http://web.archive.org/web/20100326105622id_/http://www.vhdl.org:80/sdf/sdf_1497_draft_0.10.pdf) | An unapproved draft of the IEEE SDF standard, dated 7 June 2000, from the SDF working group's public site; `LABEL` and `NETDELAY` in `iapyx::sdf`, read from the Internet Archive copy | n/a | open to all | 2026-12-25 | — | — |
| [ModelSim User's Manual 10.1c](https://web.archive.org/web/2020id_/https://www.microsemi.com/document-portal/doc_download/131619-modelsim-user) | A simulator vendor's manual (Mentor Graphics); the vector records of extended VCD that `iapyx::evcd` follows where IEEE 1800-2017 §21.7 is silent, read from the Internet Archive copy | n/a | open to all | 2026-12-29 | — | — |
| Papers, textbooks and tool manuals | Published methods and vendor documentation | n/a | open to all | 2026-12-14 | — | — |
| Published standards-committee material | Reflector threads, Mantis items and working-group drafts that a standards committee has published, the record of what a clause was meant to mean; one circulated only inside a working group is not covered | n/a | open to all | 2026-12-22 | — | — |
| [sv-bc reflector thread 9366](https://accellera.org/images/eda/sv-bc/9366.html) | The thread on Mantis 2611, package and class lookup, cited as background by PR #782 for its reading of §23.7.1 | n/a | open to all | 2026-12-22 | — | — |
| [SystemVerilog merged BNF, 8 March 2002](https://accellera.org/images/eda/vlog-pp/att-0308/02-SystemVerilog_merged_BNF_08-MAR-02.txt) | A grammar the Accellera vlog-pp committee published, merging that of IEEE 1364-2001 with the first of SystemVerilog; cited for the null item of a generate construct in [elaboration-coverage.md](elaboration-coverage.md) | n/a | open to all | 2026-12-23 | — | — |
| [slang](https://github.com/MikePopoloski/slang) | A SystemVerilog compiler and language services | MIT | open to all | 2026-12-22 | — | — |
| [Verible](https://github.com/chipsalliance/verible) | Verilog and SystemVerilog developer tools; its grammar transcribes Annex A | Apache-2.0 | open to all | 2026-12-23 | — | — |
| [cocotb](https://github.com/cocotb/cocotb) | A Python library for verifying RTL designs through a simulator's VPI | BSD-3-Clause | open to all | 2026-12-15 | — | — |
| [Yosys](https://github.com/YosysHQ/yosys) | An open synthesis suite for Verilog | ISC | open to all | 2026-12-15 | — | — |
| [sv-tests](https://github.com/chipsalliance/sv-tests) | A test suite that checks compliance with the SystemVerilog standard | ISC | open to all | 2026-12-15 | — | — |
| [capsaicin](https://github.com/2AMLogic/capsaicin) | The sibling circuit simulator; the netlist, waveform and results layers are shared with it where they overlap | MIT | open to all | 2026-12-15 | — | — |
| [capsaicin](https://github.com/2AMLogic/capsaicin) | Read for the note on the elaborated design: its netlist layer, compared concern by concern with the representation | MIT | open to all | 2026-12-16 | `main`, commit `dc8a5c34e2975647d6fd555539a63dfec8b12896` | [elaborated-design.md](elaborated-design.md) |
| Open-PDK standard-cell libraries: sky130, gf180mcu, IHP SG13G2 | Verilog models and Liberty views of open process design kits; counted for constructs, never copied into this repository | Apache-2.0 | open to all | 2026-12-15 | — | — |
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | An open-source Verilog simulator; a reference oracle | GPL-2.0-or-later | spec route only | 2026-12-15 | — | — |
| [ivtest](https://github.com/steveicarus/ivtest) | Icarus Verilog's regression test suite; the repository is archived and calls itself obsolete | GPL-2.0 | spec route only | 2026-12-15 | — | — |
| [GTKWave](https://github.com/gtkwave/gtkwave) | A waveform viewer for VCD, FST and other dump formats | GPL-2.0 | spec route only | 2026-12-15 | — | — |
| [Verilator](https://github.com/verilator/verilator) | An open-source SystemVerilog simulator and lint system; a reference oracle | LGPL-3.0 or Artistic-2.0, per its own notice | spec route only | 2026-12-14 | — | — |
| [Icarus Verilog](https://github.com/steveicarus/iverilog) | Read for the scheduling specification: the four-state, event-driven oracle | GPL-2.0-or-later | spec route only | 2026-12-15 | `v13_0`, commit `dfeee909ed9f20b4870dd93423156c0170c0e1ff` | [scheduling.md](specs/scheduling.md) |
| [Verilator](https://github.com/verilator/verilator) | Read for the scheduling specification: the compiled, two-state oracle, observed at the revision read, which is earlier than the pinned Verilator 5.054 | LGPL-3.0 or Artistic-2.0, per its own notice | spec route only | 2026-12-15 | `v5.050`, commit `848d926ebd4addacacd294dc84e35d9d4ae8078c` | [scheduling.md](specs/scheduling.md) |

The rows dated 2026-12-14 carry the day their facts were first written
down in `CONTRIBUTING.md`. They include standards and manuals with no licence
to read and Verilator, whose dual licence comes from its own notice. The rows
dated 2026-12-15 were checked that day against GitHub's licence detection for
the repository linked. Verible's licence file was read on 2026-12-16, with
slang's, for the comparison of `randsequence` grammar in
[`syntax.md`](syntax.md), on 2026-12-18 for the comparison of the
configuration grammar in the same document and, with slang's again, for the
methods of a string that write it that
[`typing-coverage.md`](typing-coverage.md) cites slang on, and on
2026-12-20 with slang's for the statement that opens with `(` in
[`syntax.md`](syntax.md). Verible's was read again on 2026-12-23, at
`877f60da`, for the instantiation of a user-defined primitive in the same
document: its grammar there reads a primitive's instance as any
instantiation and holds no `delay2`, and it carries no section numbers of
Annex A. slang's licence file was read again on 2026-12-22, for the
methods of an associative array with the wildcard index type that
[`typing-coverage.md`](typing-coverage.md) cites slang on.
The
three rows with a revision record when the licence notices were read for
the scheduling specification and the elaborated design note. Icarus
Verilog's notice offers version 2 of the GNU General Public License or,
at the option, any later version, so its row carries the identifier with
that option. The
oracle binaries are the ones [`tools/oracle/pins.toml`](../tools/oracle/pins.toml)
pins, which on 2026-12-15 reported `Icarus Verilog version 13.0 (stable)
(v13_0)` and `Verilator 5.054 2026-11-01`. A version named in this register
or in a README as a run of a simulator is checked against the pin by the
tests under `tools/oracle/tests`.

## Checking a row

Read the licence from the source itself, never from memory or from this
table. For a project on GitHub one request returns the licence detected in
the repository:

```sh
gh api repos/<owner>/<repo> --jq .license.spdx_id
```

Where a project offers a choice of licences, its own notice is the
authority and the detection reports `NOASSERTION`.

## Standards-committee material

Standards-committee material is a reflector thread, a Mantis item or a
working-group draft. The class row in the register covers one its
committee has published: archived where anyone can read it, without
membership or credentials. Whether an item is published is checked at its
own source, item by item. A published item is a text, not software, so it
is `open to all`: read for what a clause was meant to mean and cited
where a design relies on that reading; nothing is copied.

A draft circulated only inside a working group, or any other item its
committee has not published, is not covered by the class row or by any
other row here. It is a source that is not in this register, so the rule
at the top of this file applies: add a row before opening it, with the
terms it was circulated under read from its source.

A published thread, item or draft that a tracked document or a pull
request's description cites gets a row of its own beside the class row,
as a paper cited from [`batching.md`](batching.md) gets one below. That
row's licence and date are read at the item's own source, as
[Checking a row](#checking-a-row) says, and are not carried over from the
class row or from another item's row. The class row's `n/a` says only
that the material is text, not software.

Thread 9366 was the first item read, on 2026-12-22, and the class row
carries that date. Its page in the sv-bc archive answered without
credentials and carried no licence notice, and accellera.org, the site
hosting it, reserved all rights. So that thread is published, its text is
copyrighted and grants nothing for reuse, and its row's licence is `n/a`.
Those observations are about thread 9366 and no other item.

## Not in this register

A crate from crates.io is not listed: its licence is checked where it is
declared, under the dependency rule in `CONTRIBUTING.md`. Design and test
files fetched to be simulated are not listed either. They are pinned, their
licence is recorded where they are fetched, and a GPL test file is never
committed here.

## Literature

The literature rows use their own columns. **Read** says how far the
source was read: the full text, or only the abstract and the bibliographic
record. A claim in our documents about a source goes no further than that.
**Access** is `Open` for every row here: papers, preprints and
documentation, none of them simulator source.

Rows are cited from [`batching.md`](batching.md) as `[S1]`, `[S2]` and so on.

| ID | Source | What it contributes | Licence | Read | Access |
|---|---|---|---|---|---|
| S1 | R. E. Bryant, "Data parallel switch-level simulation", ICCAD-89, IEEE, pp. 354–357. [doi:10.1109/iccad.1988.122527](https://doi.org/10.1109/iccad.1988.122527) | Simulating a circuit over many test sequences at once: bit parallelism of machine words on a conventional machine, and one test per processor on an SIMD machine | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S2 | R. E. Bryant, "A survey of switch-level algorithms", IEEE Design & Test of Computers 4(4):26–40, 1987. [doi:10.1109/mdt.1987.295146](https://doi.org/10.1109/mdt.1987.295146) | The switch-level model S1 simulates with | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S3 | Z. Barzilai, J. L. Carter, B. K. Rosen and J. D. Rutledge, "HSS: a high-speed simulator", IEEE Transactions on Computer-Aided Design of Integrated Circuits and Systems 6(4):601–617, 1987. [doi:10.1109/tcad.1987.1270308](https://doi.org/10.1109/tcad.1987.1270308) | Compiled gate-level simulation of 16 or 32 test patterns in parallel; the cost of the unknown value | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S4 | S. Ramprasath, "Exhaustive bit-parallel simulation using SIMD extensions", arXiv:2612.07223, 2026. A tutorial, not peer-reviewed. <https://arxiv.org/abs/2612.07223> | A bit-parallel simulator on 64-bit and 128/256/512-bit SIMD registers: lanes, words and blocks; bit-sliced arithmetic and population counts | arXiv preprint; see the record | 2026-12-15, abstract and record | Open |
| S5 | N. Kai, R. Nishinohara and H. Koide, "A SIMD parallelization method for an application for LSI logic simulation", 2012 41st International Conference on Parallel Processing Workshops (ICPPW), IEEE, pp. 375–381. [doi:10.1109/icppw.2012.54](https://doi.org/10.1109/icppw.2012.54) | Vectorising a netlist's own evaluation on a SIMD processor: the structural axis | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S6 | D. B. Armstrong, "A deductive method for simulating faults in logic circuits", IEEE Transactions on Computers C-21(5):464–471, 1972. [doi:10.1109/t-c.1972.223542](https://doi.org/10.1109/t-c.1972.223542) | Deductive fault simulation, expected to be faster than the parallel fault simulators of the day at the price of much more memory | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S7 | E. G. Ulrich and T. E. Baker, "Concurrent simulation of nearly identical digital networks", Computer 7(4):39–44, 1974. [doi:10.1109/mc.1974.6323496](https://doi.org/10.1109/mc.1974.6323496). Reprinted in *Papers on Twenty-five Years of Electronic Design Automation*, ACM, 1988, pp. 318–323. [doi:10.1145/62882.62918](https://doi.org/10.1145/62882.62918) | Concurrent simulation: a fault-free network and its faulty variants have activity sequences that are often identical, and are run together | n/a (paper; cited only) | 2026-12-15, partial abstract and record | Open |
| S8 | E. B. Eichelberger, "Hazard detection in combinational and sequential switching circuits", IBM Journal of Research and Development 9(2):90–99, 1965. [doi:10.1147/rd.92.0090](https://doi.org/10.1147/rd.92.0090) | Ternary algebra for hazard detection: the unknown value in logic simulation | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S9 | Z. Wang and P. M. Maurer, "LECSIM: a levelized event driven compiled logic simulation", 27th ACM/IEEE Design Automation Conference (DAC '90), pp. 491–496. [doi:10.1145/123186.123349](https://doi.org/10.1145/123186.123349) | The measured ratio between levelized compiled and levelized event-driven evaluation | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S10 | Shriver and Sakallah, "Ravel: assigned-delay compiled-code logic simulation", IEEE/ACM International Conference on Computer-Aided Design (ICCAD-92), pp. 364–368. [doi:10.1109/iccad.1992.279346](https://doi.org/10.1109/iccad.1992.279346) | Compiled code with assigned delays, by a waveform algebra for synchronous circuits | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S11 | Y. Zhang, H. M. Ren and B. Khailany, "Opportunities for RTL and gate level simulation using GPUs", ICCAD '20: IEEE/ACM International Conference on Computer-Aided Design, ACM, pp. 1–5. [doi:10.1145/3400302.3415773](https://doi.org/10.1145/3400302.3415773) | An oblivious two-value cycle-based gate-level simulator on GPUs, built from machine-learning framework APIs | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S12 | G. F. Pfister, "The IBM Yorktown simulation engine", Proceedings of the IEEE 74(6):850–860, 1986. [doi:10.1109/proc.1986.13558](https://doi.org/10.1109/proc.1986.13558) | Hardware parallelism for gate-level simulation | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S13 | K. M. Chandy and J. Misra, "Distributed simulation: a case study in design and verification of distributed programs", IEEE Transactions on Software Engineering SE-5(5):440–452, 1979. [doi:10.1109/tse.1979.230182](https://doi.org/10.1109/tse.1979.230182) | Conservative synchronisation: deadlock avoided without global control | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S14 | D. R. Jefferson, "Virtual time", ACM Transactions on Programming Languages and Systems 7(3):404–425, 1985. [doi:10.1145/3916.3988](https://doi.org/10.1145/3916.3988) | Optimistic synchronisation: Time Warp, lookahead and rollback by antimessages | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S15 | R. M. Fujimoto, "Parallel discrete event simulation", Communications of the ACM 33(10):30–53, 1990. [doi:10.1145/84537.84545](https://doi.org/10.1145/84537.84545) | Survey of parallel discrete event simulation; vectorisation gave little benefit for single runs | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S16 | L. Soule and A. Gupta, "Parallel distributed-time logic simulation", IEEE Design & Test of Computers 6(6):32–48, 1989. [doi:10.1109/54.41672](https://doi.org/10.1109/54.41672) | Chandy–Misra for logic, with deadlocks classified by circuit structure | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S17 | M. J. Chung and Y. Chung, "Efficient parallel logic simulation techniques for the Connection Machine", Supercomputing '90, IEEE, pp. 606–614. [doi:10.1109/superc.1990.130076](https://doi.org/10.1109/superc.1990.130076) | A global-clock schedule, a hybrid with Chandy–Misra and a lookahead variant, compared with Time Warp | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S18 | S. C. Seth, L. Gowen, M. Payne and D. Sylwester, "Logic simulation using an asynchronous parallel discrete-event simulation model on a SIMD machine", 7th International Conference on VLSI Design, IEEE, 1994, pp. 29–32. [doi:10.1109/icvd.1994.282635](https://doi.org/10.1109/icvd.1994.282635) | Conservative logic simulation on the CM-2: reducing message traffic cost more than it saved | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S19 | H. Avril and C. Tropper, "Clustered time warp and logic simulation", 9th Workshop on Parallel and Distributed Simulation (PADS '95), pp. 112–119. [doi:10.1109/pads.1995.404310](https://doi.org/10.1109/pads.1995.404310) | Time Warp between clusters, sequential within; checkpoint memory against speed | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S20 | D. Kim, M. J. Ciesielski, K. Shim and S. Yang, "Temporal parallel gate-level timing simulation", 2008 IEEE International High Level Design Validation and Test Workshop, pp. 111–116. [doi:10.1109/hldvt.2008.4695886](https://doi.org/10.1109/hldvt.2008.4695886) | Partitioning one simulation run in time | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S21 | D. Chatterjee, A. DeOrio and V. Bertacco, "Event-driven gate-level simulation with GP-GPUs", 46th Annual Design Automation Conference (DAC '09), ACM, pp. 557–562. [doi:10.1145/1629911.1630056](https://doi.org/10.1145/1629911.1630056) | Event-driven gate-level simulation on a GPU, with netlist partitioning | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S22 | D. Chatterjee, A. DeOrio and V. Bertacco, "Gate-level simulation with GPU computing", ACM Transactions on Design Automation of Electronic Systems 16(3):1–26, 2011. [doi:10.1145/1970353.1970363](https://doi.org/10.1145/1970353.1970363) | The journal version of S21 | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S23 | Y. Zhang, H. Ren, A. Sridharan and B. Khailany, "GATSPI: GPU accelerated gate-level simulation for power improvement", 59th ACM/IEEE Design Automation Conference (DAC '22), pp. 1231–1236. [doi:10.1145/3489517.3530601](https://doi.org/10.1145/3489517.3530601). Preprint: arXiv:2203.06117. <https://arxiv.org/abs/2203.06117> | Delay-aware gate-level simulation on GPUs with SDF conditional delays, for power estimation | n/a (paper; cited only) | 2026-12-15, preprint abstract and record | Open |
| S24 | W. Fang, Y. Fu, J. Gao, L. Guo, G. Gutin and X. Zhang, "Acceleration of timing-aware gate-level logic simulation through one-pass GPU parallelism", IEEE Transactions on Computers 74(8):2675–2686, 2025. [doi:10.1109/tc.2025.3569135](https://doi.org/10.1109/tc.2025.3569135). Preprint: arXiv:2304.13398. <https://arxiv.org/abs/2304.13398> | Four-value, timing-aware gate-level simulation with waveform-based GPU parallelism | n/a (paper; cited only) | 2026-12-15, preprint abstract and record | Open |
| S25 | D.-L. Lin, H. Ren, Y. Zhang, B. Khailany and T.-W. Huang, "From RTL to CUDA: a GPU acceleration flow for RTL simulation with batch stimulus", Proceedings of the 51st International Conference on Parallel Processing (ICPP '22), ACM, pp. 1–12. [doi:10.1145/3545008.3545091](https://doi.org/10.1145/3545008.3545091) | RTL transpiled to CUDA kernels that each simulate a partition across many stimuli at once | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S26 | Z. Guo, Y. Zhang, R. Wang, Y. Lin and H. Ren, "GEM: GPU-accelerated emulator-inspired RTL simulation", 2025 62nd ACM/IEEE Design Automation Conference (DAC), IEEE, pp. 1–7. [doi:10.1109/dac63849.2025.11132713](https://doi.org/10.1109/dac63849.2025.11132713) | A virtual VLIW mapping that avoids thread divergence under SIMT | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S27 | J. Tong, L. Chang, U. Y. Ogras and T.-W. Huang, "BatchSim: parallel RTL simulation using inter-cycle batching and task graph parallelism", 2024 IEEE Computer Society Annual Symposium on VLSI (ISVLSI), pp. 789–793. [doi:10.1109/isvlsi61997.2024.00155](https://doi.org/10.1109/isvlsi61997.2024.00155) | Batching cycles on a CPU so threads have enough work | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S28 | A. Şen, B. Akşanlı, M. Bozkurt and M. Mert, "Parallel cycle based logic simulation using graphics processing units", 2010 Ninth International Symposium on Parallel and Distributed Computing (ISPDC), IEEE, pp. 71–78. [doi:10.1109/ispdc.2010.26](https://doi.org/10.1109/ispdc.2010.26) | Cycle-based simulation of AND-inverter graphs on GPUs | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S29 | L. Chen, D. Zhao, Z. Yu, N. Sun and Y. Bao, "GSIM: accelerating RTL simulation for large-scale designs", 2025 62nd ACM/IEEE Design Automation Conference (DAC), IEEE, pp. 1–7. [doi:10.1109/dac63849.2025.11133142](https://doi.org/10.1109/dac63849.2025.11133142). Preprint: arXiv:2508.02236. <https://arxiv.org/abs/2508.02236> | Single-stimulus RTL simulation speed-ups at supernode, node and bit level | n/a (paper; cited only) | 2026-12-15, preprint abstract and record | Open |
| S30 | I. Gavier, J. B. Russell, D. Patel, E. A. Rietman and H. T. Siegelmann, "Neural network compiler for parallel high-throughput simulation of digital circuits", 2023 IEEE International Parallel and Distributed Processing Symposium (IPDPS), pp. 613–623. [doi:10.1109/ipdps54959.2023.00067](https://doi.org/10.1109/ipdps54959.2023.00067) | Digital circuits compiled to neural-network operations for high-throughput simulation on GPUs | n/a (paper; cited only) | 2026-12-15, abstract and record | Open |
| S31 | G. Burghoorn, I. Buhan and L. Batina, "Vogls: a fast interactive full-timing simulator for pre-silicon power side-channel analysis", arXiv:2607.15782, 2026. <https://arxiv.org/abs/2607.15782> | Running setup once and forking the simulation at a point of interest, for many short runs with small input variants | arXiv preprint; see the record | 2026-12-15, abstract and record | Open |
| S32 | cocotb documentation, stable build reporting 2.1.0.dev3+re85fae95. <https://docs.cocotb.org/en/stable/> | Test discovery and selection (`COCOTB_TEST_MODULES`, `COCOTB_TEST_FILTER`, `COCOTB_TESTCASE`, `COCOTB_LIST_TESTS`, `COCOTB_RANDOM_SEED`), the `RegressionManager` and the engine callbacks cocotb schedules from | BSD-3-Clause | 2026-12-15, the library reference page | Open |
| S33 | S. Vigna, `splitmix.c`, the C statement of SplitMix64 (G. L. Steele Jr., D. Lea and C. H. Flood, "Fast splittable pseudorandom number generators", OOPSLA 2014, [doi:10.1145/2714064.2660195](https://doi.org/10.1145/2714064.2660195)). <https://prng.di.unimi.it/splitmix.c> | The constants and mixing steps of the `$urandom` generator; no code copied | Public domain dedication with a permissive fallback grant, in the file header | 2026-12-29, the file header | Open |
