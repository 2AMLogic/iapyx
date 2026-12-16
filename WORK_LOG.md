# Work Log

Chronological record of completed work in this repository, maintained by the Guide role.

Entries are grouped by date, newest first. Each entry references the merged PR or closed issue.

<!-- Maintained automatically by the Guide triage agent. Manual edits are fine but may be overwritten. -->

## Archives

## Entries

### 2026-12-16

- **PR #187**: fix(syntax): report once the token a function or task body stopped at
- **Issue #184** (closed): A function or task body reports a token twice when a statement stopped at the token it reported
- **PR #185**: fix(syntax): report once the token a statement or case arm stopped at
- **PR #183**: feat(syntax): read checkers with their ports and items
- **PR #177**: fix(syntax): report once the token a verification item stopped at
- **PR #176**: test: pin the sequence requirement for implication antecedents
- **PR #169**: test: check CONTRIBUTING's licence list against deny.toml
- **Issue #182** (closed): The synthesizable half reports a token twice when a statement stopped at the token it reported
- **Issue #174** (closed): An implication antecedent that is a property is rejected without a record or a test
- **Issue #173** (closed): Read the checker of IEEE 1800 §17, the last unread construct of the verification half
- **Issue #168** (closed): A verification-half construct stopped at the token it reported has that token reported twice
- **Issue #167** (closed): Nothing checks that deny.toml's allow list and CONTRIBUTING.md's licence list stay identical
- **PR #155**: feat(syntax): read the verification half of IEEE 1800
- **PR #172**: fix: strip markdown emphasis before the pin-drift check matches
- **PR #170**: docs: add --all-features to the documented cargo-deny command
- **PR #163**: fix(syntax): report a stray token skipped after a good statement
- **PR #165**: chore: admit Apache-2.0 WITH LLVM-exception for Cranelift
- **Issue #16** (closed): [Epic #12] SystemVerilog grammar: classes, assertions, constraints, coverage and the testbench constructs
- **Issue #171** (closed): The pin-drift check misses an unpinned run whose version carries markdown emphasis
- **Issue #166** (closed): Licence gate: the documented local cargo-deny command omits the --all-features CI uses
- **Issue #160** (closed): A token no statement reads is skipped without a diagnostic after a good statement of a block
- **Issue #53** (closed): Admit Apache-2.0 WITH LLVM-exception, or rule it out, for the Cranelift JIT dependency
- **PR #161**: fix(syntax): report a token skipped after a good item of a body
- **PR #162**: fix(syntax): report once the token a partly read item stopped at
- **PR #159**: fix(syntax): stop item recovery at endtable and endconfig
- **Issue #157** (closed): A token no item reads is skipped without a diagnostic after a good item of a body
- **Issue #158** (closed): A bad token after a partly read primitive table entry is reported twice
- **Issue #154** (closed): A stuck UDP table entry recovers past `endtable` and `endprimitive` is reported as a table symbol
- **PR #153**: fix(syntax): measure parser progress at the next token
- **PR #150**: feat: read const casts, tagged payloads, pattern guards, wait_order
- **PR #152**: fix(syntax): read clocking modports and event as a data type
- **Issue #151** (closed): A list element that reads nothing is reported twice: progress is measured across a trivia flush
- **Issue #140** (closed): Read const casts, tagged payloads, predicate conjunctions and ordered event waits
- **Issue #147** (closed): Three IEEE 1800 forms are rejected while their coverage rows read as covered
- **PR #148**: test: probe each alternative a grammar-coverage row claims
- **PR #146**: refactor: share one by-path module loader across the tools' tests
- **PR #126**: feat: parse the synthesizable half of IEEE 1800 SystemVerilog
- **PR #138**: test: require the pinned iverilog in the syntax conformance test
- **PR #143**: test: end a hanging conformance build with --build-timeout
- **Issue #132** (closed): Nothing mechanically checks a grammar-coverage 'done' row against the standard
- **Issue #145** (closed): Share one module-loading helper across the tools' Python tests
- **Issue #15** (closed): [Epic #12] SystemVerilog grammar: declarations, types and the synthesizable constructs
- **Issue #134** (closed): The syntax conformance test prints the iverilog banner without checking the pin
- **Issue #142** (closed): test: cover the conformance runner's --build-timeout end to end

### 2026-12-15

- **PR #141**: test: stop conformance runner stub tests flaking on loaded hosts
- **PR #137**: fix: check the oracle's built version before installing it
- **PR #133**: test: share the oracle pin check between the differential suites
- **Issue #139** (closed): test flake: test_run.py timeout-sensitive cases fail on 'Test the conformance runner'
- **Issue #135** (closed): A wrong pin makes the oracle wrapper build a simulator before refusing to run it
- **Issue #127** (closed): Share the oracle-pin helpers between the differential test suites
- **PR #129**: fix(syntax): format a green tree iteratively so Debug cannot overflow
- **PR #128**: fix(preproc): report a never-closed block comment in skipped text
- **PR #124**: refactor: share the corpus fixtures between the bench and corpus tests
- **PR #123**: feat(corpus): compare cocotb benches from a dump each reference writes
- **PR #122**: test(cocotb-profile): check table delimiter rows against their headers
- **PR #120**: test: pin the syntax conformance CI step and name it in both READMEs
- **PR #97**: fix(preproc): end directives at a line break inside a block comment
- **PR #109**: feat: add cocotb bench profiler and publish where bench time goes
- **PR #119**: test(corpus): check gen.py's committed outputs against what it writes
- **PR #112**: fix(bench): fail a drifting checksum and seed gate-bank fully
- **PR #115**: refactor: share one pinned-download helper across the fetching tools
- **PR #113**: fix: install the VPI tracer by rename so uv's cache stays intact
- **PR #110**: test: run the syntax conformance test in CI and assert its buckets
- **Issue #98** (closed): iapyx-syntax: Debug of a deep GreenNode overflows the stack
- **Issue #121** (closed): preproc: an unterminated block comment in skipped conditional text is silent and drops the text it swallows
- **Issue #111** (closed): Share test fixture builders between tools/bench and tools/corpus tests
- **Issue #10** (closed): [Epic #7] Result comparator: waveforms, output text and exit status
- **Issue #118** (closed): Test that the profiler's generated markdown tables are well-formed, not just equal to the data
- **Issue #114** (closed): Record and pin the syntax conformance step added to the pinned-oracles job
- **Issue #91** (closed): iapyx-preproc: a directive's arguments should end at the first newline inside a block comment, and an unterminated one should be reported
- **Issue #23** (closed): [Epic #21] Profile: where cocotb benches spend their time
- **Issue #117** (closed): corpus: nothing pins gate-bank's committed files to gen.py's output
- **Issue #104** (closed): bench: single_run hides a checksum that varies across samples; gate-bank truncates seed out of its generator
- **Issue #107** (closed): Share one pinned-download helper across tools/oracle, tools/corpus and tools/conformance
- **Issue #108** (closed): trace.sh writes the patched cocotb shim through uv's cache and breaks later venvs
- **Issue #105** (closed): The syntax conformance test is not run by any CI job
- **PR #103**: fix(syntax): parse parenthesised path output lists and PATHPULSE$
- **Issue #84** (closed): iapyx-syntax rejects two legal specify productions: the parenthesised path-output list (A.7.4) and PATHPULSE$ pulse control specparams (A.2.4)
- **PR #106**: test: hold the Verilator strength run to the pinned-oracle gate
- **Issue #96** (closed): strength_resolution_matches_verilator escapes both the required-mode and the pins.toml check
- **PR #99**: feat: add result comparator for waveforms, output text and exit status
- **PR #102**: ci: run every pull-request gate on merge groups too
- **PR #101**: test(syntax): require files Icarus refuses only at elaboration
- **Issue #79** (closed): Conformance: separate syntax rejections from elaboration failures in accepts()
- **PR #95**: feat: add benchmark runner, three benchmarks and reference baselines
- **Issue #26** (closed): [Epic #25] Benchmark protocol and reference baselines
- **PR #100**: fix(syntax): drop green trees iteratively to avoid stack overflow
- **Issue #86** (closed): iapyx-syntax: a long valid binary chain builds a tree deep enough to overflow the stack on drop
- **PR #94**: test: require the pinned references in the differential tests
- **Issue #93** (closed): No CI job runs iapyx-preproc's differential test against the pinned references, and neither differential test checks PATH against pins.toml
- **PR #75**: feat: add Verilog-2005 lexer and parser with lossless syntax tree
- **Issue #14** (closed): [Epic #12] Lexer and parser for IEEE 1364-2005 Verilog with a lossless syntax tree
- **PR #88**: docs(preproc): fix the elsif row, record escaped identifiers
- **Issue #83** (closed): iapyx-preproc: two gaps in the crate's differential record (the `elsif` row names one reference; the escaped-identifier disagreement is missing)
- **PR #92**: fix: record Verilator runs at the pin and widen the drift check
- **Issue #85** (closed): Verilator 5.050 still recorded as a run in docs/vpi.md and three iapyx-value comments, outside the new pin-drift check
- **PR #89**: docs: re-point iapyx-preproc's differential record at Verilator 5.054
- **Issue #87** (closed): main is red: iapyx-preproc/README.md names a Verilator 5.050 run while pins.toml pins 5.054
- **Issue #13** (closed): [Epic #12] Preprocessor: macros, includes, conditionals and source maps
- **PR #81**: fix: record oracle runs at the pinned Verilator and guard the pin
- **PR #76**: feat: add Verilog preprocessor with a source map to the original text
- **Issue #77** (closed): Verilator version skew: pins.toml says 5.054, docs/sources.md and iapyx-value/README.md say 5.050
- **PR #80**: docs: clarify conformance untyped-test stages and baseline selection
- **PR #69**: feat: pin a design corpus with fetch, run and CI under both references
- **PR #73**: feat: add conformance runner over the pinned SystemVerilog suite
- **PR #70**: fix: resolve ambiguous strengths by trying both sides of an x driver
- **PR #72**: test: share the docs test helpers and one markdown table reader
- **PR #68**: test: run iapyx-value's differential tests on pinned oracles in CI
- **PR #67**: fix: keep indexed part select len bits wide past u32::MAX
- **PR #66**: test: pin CLAUDE.md's licence-boundary rule to the sources register
- **PR #61**: feat(timing-census): count Liberty attributes per enclosing group
- **PR #43**: feat: add four-state value library with two-plane vectors
- **PR #60**: docs: align the specs README scope rule with the spec route
- **Issue #78** (closed): conformance: DEFAULT_TYPE is (parsing, elaboration) but the README and the committed baselines say simulation
- **Issue #9** (closed): [Epic #7] Design corpus with a pinned manifest
- **Issue #8** (closed): [Epic #7] Conformance runner over the public SystemVerilog test suites
- **Issue #49** (closed): Resolve ambiguous strengths (IEEE 1364-2005 §7.10.4) and stop skipping them in the strength differential
- **Issue #65** (closed): Finish sharing doc-test helpers: repo_root/read and the table reader in vpi_doc.rs
- **Issue #63** (closed): Run iapyx-value's differential tests against the pinned oracles in CI, so AC "matches both reference simulators" stays met
- **Issue #62** (closed): iapyx-value: indexed part select returns fewer than `len` bits when the base is within `len` of 2^32
- **Issue #56** (closed): Two leftovers from the sources-register move: the copyleft gate's stale exempt reason and no pin on CLAUDE.md
- **Issue #42** (closed): timing-census: scope the Liberty related_pin/when/three_state rows to timing() groups
- **Issue #19** (closed): [Epic #17] Four-state value library with portable SIMD
- **Issue #59** (closed): docs: specs README forbids the docs/sources.md change the spec route requires
- **PR #58**: refactor: share one markdown-table reader between the docs tests
- **PR #57**: fix: exempt a spec header's Licence: field from the copyleft scan
- **PR #54**: docs: point the licence boundary at the sources register
- **PR #46**: docs: scope the vendored-tree exclusion to the cargo linters
- **PR #44**: docs: specify event scheduling in the reference simulators
- **PR #37**: docs: add gate-level timing and SDF design note with construct census
- **Issue #52** (closed): Share one markdown-table reader between the docs test files
- **Issue #51** (closed): Licence gate: the copyleft scan rejects the spec header the spec route requires
- **Issue #41** (closed): CLAUDE.md points at the licence table CONTRIBUTING.md no longer has
- **Issue #35** (closed): CONTRIBUTING.md overstates the vendored-tree exclusion: CodeQL's Analyze (python) scans only those trees
- **Issue #27** (closed): [Epic #25] SDF and gate-level semantics from the standards
- **Issue #20** (closed): Spec: event scheduling and same-time ordering in the reference simulators
- **PR #50**: test: skip the CI contract tests only on request, never under CI
- **PR #45**: docs: add the VPI surface cocotb uses as a checked checklist
- **PR #40**: docs: add architecture, benchmark protocol and sources register
- **PR #39**: feat: pin the reference simulators under tools/oracle
- **PR #38**: docs: add design note on batched simulation of many stimuli
- **PR #33**: docs: add note on fewer cocotb crossings with unchanged benches
- **PR #32**: feat: add licence gate: cargo-deny, notice scan, spec-route check
- **PR #31**: chore: add fmt, clippy and test CI on Linux x86-64 and arm64
- **PR #1**: chore(loom): Install Loom 0.20.137
- **Issue #34** (closed): ci_workflow.rs: a skipped run reports ok — make the skip visible
- **Issue #28** (closed): [Epic #25] Design note: batched simulation of many stimuli
- **Issue #24** (closed): [Epic #21] Design note: fewer crossings without changing benches
- **Issue #22** (closed): [Epic #21] The VPI surface cocotb uses
- **Issue #6** (closed): [Epic #2] Docs skeleton: architecture, benchmarks protocol and the sources register
- **Issue #5** (closed): [Epic #2] Pinned reference simulators for CI and local runs
- **Issue #4** (closed): [Epic #2] Licence gate: cargo-deny, a copyleft-notice scan and the spec-route path check
- **Issue #3** (closed): [Epic #2] CI workflow: fmt, clippy, tests on Linux x86-64 and arm64
