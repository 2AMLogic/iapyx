# Status

How far iapyx on `main` is through the conformance suite and the design corpus. [`tools/status`](../tools/status/README.md) writes this report from a build of `main`; the `status` workflow reruns it on every push to `main` and publishes it when a number moves.

Measured at `c26cc5c` on 2026-12-26: the suite at `ba02493`, the corpus of [`corpus/manifest.toml`](../corpus/manifest.toml) with 33 designs. Pass rate is passes over tests.

Change since `75adbad` on 2026-12-15: `Δ` is against that report.

## Summary

| Measure | iapyx | Change since `75adbad` |
|---|---|---|
| Suite: preprocessing stage | 100 of 100 tests passed (100.0%) | unchanged |
| Suite: parsing stage | 772 of 774 tests passed (99.7%) | first measured |
| Suite: elaboration stage | 351 of 816 tests passed (43.0%) | first measured |
| Suite: simulation stage | not run: status.toml gives no command (307 tests in the selection) | — |
| Corpus: designs completing under iapyx | 0 of 33 | unchanged |
| Corpus: under Icarus Verilog 13.0 | 30 of 33 | reference |
| Corpus: under Verilator 5.054 | 30 of 33 | reference |
| Suite: simulation stage under Icarus Verilog 13.0 | 206 of 307 | reference |
| Suite: simulation stage under Verilator 5.054 | 294 of 307 | reference |

## Suite: preprocessing stage by clause

Each test is given `{target}/debug/iapyx-preproc -o {work}/pp.v -I{include} -D{defines} {file}`; an outcome means what [`tools/conformance`](../tools/conformance/README.md) says it means. 100 of 100 tests passed (100.0%).

| Clause | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate | Δ |
|---|---|---|---|---|---|---|---|---|
| 5.3 | White space | 6 | 6 | 0 | 0 | 0 | 100.0% | — |
| 5.6.4 | Compiler directives | 24 | 24 | 0 | 0 | 0 | 100.0% | — |
| 22.3 | resetall | 3 | 3 | 0 | 0 | 0 | 100.0% | — |
| 22.4 | include | 8 | 8 | 0 | 0 | 0 | 100.0% | — |
| 22.5.1 | define | 29 | 29 | 0 | 0 | 0 | 100.0% | — |
| 22.5.2 | undef | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.5.3 | undefineall | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.6 | ifdef, else, elsif, endif, ifndef | 3 | 3 | 0 | 0 | 0 | 100.0% | — |
| 22.7 | timescale | 4 | 4 | 0 | 0 | 0 | 100.0% | — |
| 22.8 | default_nettype | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.9 | unconnected_drive and nounconnected_drive | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.10 | celldefine and endcelldefine | 2 | 2 | 0 | 0 | 0 | 100.0% | — |
| 22.11 | pragma | 6 | 6 | 0 | 0 | 0 | 100.0% | — |
| 22.12 | line | 7 | 7 | 0 | 0 | 0 | 100.0% | — |

## Suite: parsing stage by clause

Each test is given `{target}/debug/iapyx --stop-after parsing -I{include} -D{defines} {sources}`; an outcome means what [`tools/conformance`](../tools/conformance/README.md) says it means. A step that exits with status 3 counts as unsupported. 772 of 774 tests passed (99.7%).

| Clause | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate | Δ |
|---|---|---|---|---|---|---|---|---|
| 5.4 | Comments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.6 | Identifiers, keywords, and system names | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 5.6.1 | Escaped identifiers | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 5.6.3 | System tasks and system functions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.6.4 | Compiler directives | 66 | 66 | 0 | 0 | 0 | 100.0% | new |
| 5.7.1 | Integer literal constants | 9 | 9 | 0 | 0 | 0 | 100.0% | new |
| 5.7.2 | Real literal constants | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 5.8 | Time literals | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.9 | String literals | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 5.9.1 | Special characters in strings | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.10 | Structure literals | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 5.11 | Array literals | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 5.12 | Attributes | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 5.13 | Built-in methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.5 | Nets and variables | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.6.7 | User-defined nettypes | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.6.8 | Generic interconnect | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.9.1 | Specifying vectors | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.9.2 | Vector net accessibility | 3 | 2 | 1 | 0 | 0 | 66.7% | new |
| 6.10 | Implicit declarations | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 6.12 | Real, shortreal, and realtime data types | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 6.13 | Void data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.14 | Chandle data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.15 | Class | 41 | 41 | 0 | 0 | 0 | 100.0% | new |
| 6.16 | String data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.1 | Len() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.2 | Putc() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.3 | Getc() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.4 | Toupper() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.5 | Tolower() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.6 | Compare() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.7 | Icompare() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.8 | Substr() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.9 | Atoi(), atohex(), atooct(), atobin() | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 6.16.10 | Atoreal() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.11 | Itoa() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.12 | Hextoa() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.13 | Octtoa() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.14 | Bintoa() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.15 | Realtoa() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.17 | Event data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.18 | User-defined types | 27 | 27 | 0 | 0 | 0 | 100.0% | new |
| 6.19 | Enumerations | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.19.1 | Defining new data types as enumerated types | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.2 | Enumerated type ranges | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.19.3 | Type checking | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.4 | Enumerated types in numerical expressions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.19.5.1 | First() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.5.2 | Last() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.5.3 | Next() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.5.4 | Prev() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.5.5 | Num() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.19.5.6 | Name() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.20.2 | Value parameters | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 6.20.3 | Type parameters | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.20.4 | Local parameters (localparam) | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 6.20.5 | Specify parameters | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.20.6 | Const constants | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.23 | Type operator | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 6.24.1 | Cast operator | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.24.2 | $cast dynamic casting | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.24.3 | Bit-stream casting | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.2 | Structures | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.2.1 | Packed structures | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 7.2.2 | Assigning to structures | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.3 | Unions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.3.1 | Packed unions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.3.2 | Tagged unions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.4 | Packed and unpacked arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.4.1 | Packed arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.4.2 | Unpacked arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.4.3 | Operations on arrays | 13 | 13 | 0 | 0 | 0 | 100.0% | new |
| 7.4.4 | Memories | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.4.5 | Multidimensional arrays | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 7.5 | Dynamic arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.5.1 | New[ ] | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.5.2 | Size() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.5.3 | Delete() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.6 | Array assignments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.7 | Arrays as arguments to subroutines | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.8.1 | Wildcard index type | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.8.2 | String index | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.8.3 | Class index | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.8.4 | Integral index | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.8.6 | Accessing invalid indices | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.8.7 | Allocating associative array elements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.1 | Num() and size() | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.9.2 | Delete() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.3 | Exists() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.4 | First() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.5 | Last() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.6 | Next() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.7 | Prev() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.8 | Arguments to traversal methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.9 | Associative array assignment | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.10 | Associative array arguments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.9.11 | Associative array literals | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10 | Queues | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.1 | Queue operators | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.1 | Size() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.2 | Insert() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.3 | Delete() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.4 | Pop_front() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.5 | Pop_back() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.6 | Push_front() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.2.7 | Push_back() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.3 | Persistence of references to elements of a queue | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.10.4 | Updating a queue using assignment and unpacked array concatenation | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 7.10.5 | Bounded queues | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.11 | Array querying functions | 8 | 8 | 0 | 0 | 0 | 100.0% | new |
| 7.12.1 | Array locator methods | 10 | 10 | 0 | 0 | 0 | 100.0% | new |
| 7.12.2 | Array ordering methods | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 7.12.3 | Array reduction methods | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 7.12.4 | Iterator index querying | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.3 | Syntax | 28 | 28 | 0 | 0 | 0 | 100.0% | new |
| 8.4 | Objects (class instance) | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.5 | Object properties and object parameter data | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 8.6 | Object methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.7 | Constructors | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 8.8 | Typed constructor calls | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.9 | Static class properties | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.10 | Static methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.11 | This | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.12 | Assignment, renaming, and copying | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.13 | Inheritance and subclasses | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.14 | Overridden members | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.15 | Super | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.16 | Casting | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.17 | Chaining constructors | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.18 | Data hiding and encapsulation | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.19 | Constant class properties | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.20 | Virtual methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.21 | Abstract classes and pure virtual methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.22 | Polymorphism: dynamic method lookup | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.23 | Class scope resolution operator :: | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.24 | Out-of-block declarations | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.25 | Parameterized classes | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.25.1 | Class scope resolution operator for parameterized classes | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.26.2 | Extends versus implements | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 8.26.3 | Type access | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.26.5 | Casting and object reference assignment | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.26.6.1 | Method name conflict resolution | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.26.6.2 | Parameter and type declaration inheritance conflicts and resolution | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.26.6.3 | Diamond relationship | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.26.7 | Partial implementation | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 8.27 | Typedef class | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.1 | Initial procedures | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.1 | General purpose always procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.2 | Combinational logic always_comb procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.3 | Latched logic always_latch procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.4 | Sequential logic always_ff procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.3 | Final procedures | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.3.1 | Sequential blocks | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.3.2 | Parallel blocks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 9.3.3 | Statement block start and finish times | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.3.4 | Block names | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.3.5 | Statement labels | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.4.1 | Delay control | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2 | Event control | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.1 | Event OR operator | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.2 | Implicit event_expression list | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.3 | Conditional event controls | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.4 | Sequence events | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.3 | Level-sensitive event control | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.5 | Intra-assignment timing controls | 7 | 7 | 0 | 0 | 0 | 100.0% | new |
| 9.6.1 | Wait fork statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.6.2 | Disable statement | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.6.3 | Disable fork statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.7 | Fine-grain process control | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 10.3.1 | The net declaration assignment | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 10.3.2 | The continuous assignment statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.3.3 | Continuous assignment delays | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 10.4.1 | Blocking procedural assignments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.4.2 | Nonblocking procedural assignments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.6.1 | The assign and deassign procedural statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.6.2 | The force and release procedural statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.3.5 | Operator expression short circuiting | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.3.6 | Assignment within an expression | 11 | 11 | 0 | 0 | 0 | 100.0% | new |
| 11.4.1 | Assignment operators | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.4.2 | Increment and decrement operators | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.5 | Equality operators | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.4.10 | Shift operators | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.11 | Conditional operator | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.4.12 | Concatenation operators | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.12.1 | Replication operator | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 11.4.12.2 | String concatenation | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.4.13 | Set membership operator | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.4.14.1 | Concatenation of stream_expressions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.4.14.2 | Re-ordering of the generic stream | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.14.3 | Streaming concatenation as an assignment target (unpack) | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 11.4.14.4 | Streaming dynamically sized data | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.5.1 | Vector bit-select and part-select addressing | 12 | 12 | 0 | 0 | 0 | 100.0% | new |
| 11.5.2 | Array and memory addressing | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 11.7 | Signed expressions | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.9 | Tagged union expressions and member access | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.10 | String literal expressions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.10.1 | String literal operations | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.10.3 | Empty string literal handling | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.11 | Minimum, typical, and maximum delay expressions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.12 | Let construct | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.4 | Conditional if-else statement | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 12.4.1 | if-else-if construct | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.4.2 | unique-if, unique0-if, and priority-if | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 12.5 | Case statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.5.1 | Case statement with do-not-cares | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 12.5.2 | Constant expression in case statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.5.4 | Set membership case statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.6.1 | Pattern matching in case statements | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 12.6.2 | Pattern matching in if statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.6.3 | Pattern matching in conditional expressions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.1 | The for-loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.2 | The repeat loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.3 | The foreach-loop | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 12.7.4 | The while-loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.5 | The do...while-loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.6 | The forever-loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.8 | Jump statements | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 13.3 | Tasks | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.3.1 | Static and automatic tasks | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.4 | Functions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.4.1 | Return values and void functions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.4.2 | Static and automatic functions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 13.4.3 | Constant functions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 13.4.4 | Background processes spawned by function calls | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 14.3 | Clocking block declaration | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 15.4 | Mailboxes | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 15.5 | Named Events | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 16.2 | Overview | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 16.4 | Deferred assertions | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 16.7 | Sequences | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 16.9 | Sequence operations | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 16.10 | Local variables | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 16.12 | Declaring properties | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 16.14 | Concurrent assertions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 16.15 | Disable iff resolution | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 16.17 | Expect statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.4.1 | Rand modifier | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.4.2 | Randc modifier | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5 | Constraint blocks | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.1 | External constraint blocks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 18.5.2 | Constraint inheritance | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 18.5.3 | Set membership | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.4 | Distribution | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.5 | Uniqueness constraints | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.6 | Implication | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.7 | if–else constraints | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 18.5.8.1 | foreach iterative constraints | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.8.2 | Array reduction iterative constraints | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.9 | Global constraints | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.10 | Variable ordering | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.11 | Static constraint blocks | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.12 | Functions in constraints | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.13 | Constraint guards | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.14 | Soft constraints | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.5.14.1 | Soft constraint priorities | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.5.14.2 | Discarding soft constraints | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.6.2 | Pre_randomize() and post_randomize() | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.6.3 | Behavior of randomization methods | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.7 | In-line constraints—randomize() with | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 18.7.1 | local:: scope resolution | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.12 | Randomization of scope variables—std::randomize() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.12.1 | Adding constraints to scope variables—std::randomize() with | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.13.1 | $urandom | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.13.2 | $urandom_range() | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.15 | Manually seeding randomize | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.16 | Random weighted case—randcase | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.17 | Random sequence generation—randsequence | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.17.1 | Random production weights | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.17.2 | if–else production statements | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.17.3 | Case production statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.17.4 | Repeat production statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 18.17.5 | Interleaving productions—rand join | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.17.6 | Aborting productions—break and return | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.17.7 | Value passing between productions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 20.2 | Simulation control system tasks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 20.3 | Simulation time system functions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 20.4 | Timescale system tasks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 20.5 | Conversion functions | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 20.6 | Data query functions | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 20.7 | Array query functions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 20.8 | Math functions | 10 | 10 | 0 | 0 | 0 | 100.0% | new |
| 20.9 | Bit vector system functions | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 20.10 | Severity tasks | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 20.14 | Coverage system functions | 1 | 0 | 1 | 0 | 0 | 0.0% | new |
| 20.15 | Probabilistic distribution functions | 8 | 8 | 0 | 0 | 0 | 100.0% | new |
| 21.2 | Display system tasks | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 21.3 | File input/output system tasks and system functions | 17 | 17 | 0 | 0 | 0 | 100.0% | new |
| 21.4 | Loading memory array data from a file | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 21.6 | Command line input | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 21.7 | Value change dump (VCD) files | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 22.3 | resetall | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 22.4 | include | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 23.2 | Module definitions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 24.3 | The program construct | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 25.3 | Interface syntax | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 26.2 | Package declarations | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 26.3 | Referencing data in packages | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| — |  | 1 | 1 | 0 | 0 | 0 | 100.0% | new |

## Suite: elaboration stage by clause

Each test is given `{target}/debug/iapyx --stop-after elaboration -I{include} -D{defines} {sources}`; an outcome means what [`tools/conformance`](../tools/conformance/README.md) says it means. A step that exits with status 3 counts as unsupported. 351 of 816 tests passed (43.0%).

| Clause | Title | Tests | Pass | Fail | Unsupported | Timeout | Pass rate | Δ |
|---|---|---|---|---|---|---|---|---|
| 5.4 | Comments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.6 | Identifiers, keywords, and system names | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 5.6.1 | Escaped identifiers | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 5.6.3 | System tasks and system functions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.6.4 | Compiler directives | 66 | 11 | 0 | 55 | 0 | 16.7% | new |
| 5.7.1 | Integer literal constants | 9 | 9 | 0 | 0 | 0 | 100.0% | new |
| 5.7.2 | Real literal constants | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 5.8 | Time literals | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.9 | String literals | 4 | 3 | 1 | 0 | 0 | 75.0% | new |
| 5.9.1 | Special characters in strings | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 5.10 | Structure literals | 4 | 1 | 0 | 3 | 0 | 25.0% | new |
| 5.11 | Array literals | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 5.12 | Attributes | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 5.13 | Built-in methods | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.5 | Nets and variables | 4 | 2 | 2 | 0 | 0 | 50.0% | new |
| 6.6.7 | User-defined nettypes | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 6.6.8 | Generic interconnect | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.9.1 | Specifying vectors | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.9.2 | Vector net accessibility | 3 | 2 | 1 | 0 | 0 | 66.7% | new |
| 6.10 | Implicit declarations | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 6.12 | Real, shortreal, and realtime data types | 6 | 4 | 2 | 0 | 0 | 66.7% | new |
| 6.13 | Void data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.14 | Chandle data type | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.15 | Class | 41 | 0 | 0 | 41 | 0 | 0.0% | new |
| 6.16 | String data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.16.1 | Len() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.2 | Putc() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.3 | Getc() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.4 | Toupper() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.5 | Tolower() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.6 | Compare() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.7 | Icompare() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.8 | Substr() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.9 | Atoi(), atohex(), atooct(), atobin() | 4 | 0 | 0 | 4 | 0 | 0.0% | new |
| 6.16.10 | Atoreal() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.11 | Itoa() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.12 | Hextoa() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.13 | Octtoa() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.14 | Bintoa() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.16.15 | Realtoa() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.17 | Event data type | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.18 | User-defined types | 30 | 3 | 0 | 27 | 0 | 10.0% | new |
| 6.19 | Enumerations | 5 | 3 | 0 | 2 | 0 | 60.0% | new |
| 6.19.1 | Defining new data types as enumerated types | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.19.2 | Enumerated type ranges | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 6.19.3 | Type checking | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 6.19.4 | Enumerated types in numerical expressions | 3 | 1 | 0 | 2 | 0 | 33.3% | new |
| 6.19.5.1 | First() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.19.5.2 | Last() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.19.5.3 | Next() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.19.5.4 | Prev() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.19.5.5 | Num() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.19.5.6 | Name() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.20.2 | Value parameters | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 6.20.3 | Type parameters | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 6.20.4 | Local parameters (localparam) | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 6.20.5 | Specify parameters | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.20.6 | Const constants | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.23 | Type operator | 3 | 1 | 0 | 2 | 0 | 33.3% | new |
| 6.24.1 | Cast operator | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 6.24.2 | $cast dynamic casting | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 6.24.3 | Bit-stream casting | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.2 | Structures | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 7.2.1 | Packed structures | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 7.2.2 | Assigning to structures | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 7.3 | Unions | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 7.3.1 | Packed unions | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.3.2 | Tagged unions | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 7.4 | Packed and unpacked arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.4.1 | Packed arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.4.2 | Unpacked arrays | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.4.3 | Operations on arrays | 14 | 7 | 1 | 6 | 0 | 50.0% | new |
| 7.4.4 | Memories | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 7.4.5 | Multidimensional arrays | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 7.5 | Dynamic arrays | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.5.1 | New[ ] | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.5.2 | Size() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.5.3 | Delete() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.6 | Array assignments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.7 | Arrays as arguments to subroutines | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 7.8.1 | Wildcard index type | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 7.8.2 | String index | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.8.3 | Class index | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.8.4 | Integral index | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.8.6 | Accessing invalid indices | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.8.7 | Allocating associative array elements | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.1 | Num() and size() | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 7.9.2 | Delete() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.3 | Exists() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.4 | First() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.5 | Last() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.6 | Next() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.7 | Prev() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.8 | Arguments to traversal methods | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.9 | Associative array assignment | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.10 | Associative array arguments | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.9.11 | Associative array literals | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10 | Queues | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.1 | Queue operators | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 7.10.2.1 | Size() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.2.2 | Insert() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.2.3 | Delete() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.2.4 | Pop_front() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.2.5 | Pop_back() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.2.6 | Push_front() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.2.7 | Push_back() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.3 | Persistence of references to elements of a queue | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.10.4 | Updating a queue using assignment and unpacked array concatenation | 6 | 0 | 0 | 6 | 0 | 0.0% | new |
| 7.10.5 | Bounded queues | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 7.11 | Array querying functions | 8 | 8 | 0 | 0 | 0 | 100.0% | new |
| 7.12.1 | Array locator methods | 10 | 0 | 0 | 10 | 0 | 0.0% | new |
| 7.12.2 | Array ordering methods | 4 | 0 | 0 | 4 | 0 | 0.0% | new |
| 7.12.3 | Array reduction methods | 5 | 0 | 0 | 5 | 0 | 0.0% | new |
| 7.12.4 | Iterator index querying | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.3 | Syntax | 29 | 1 | 0 | 28 | 0 | 3.4% | new |
| 8.4 | Objects (class instance) | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.5 | Object properties and object parameter data | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 8.6 | Object methods | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.7 | Constructors | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 8.8 | Typed constructor calls | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 8.9 | Static class properties | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.10 | Static methods | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.11 | This | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.12 | Assignment, renaming, and copying | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 8.13 | Inheritance and subclasses | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.14 | Overridden members | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.15 | Super | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 8.16 | Casting | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.17 | Chaining constructors | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.18 | Data hiding and encapsulation | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 8.19 | Constant class properties | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 8.20 | Virtual methods | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.21 | Abstract classes and pure virtual methods | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 8.22 | Polymorphism: dynamic method lookup | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.23 | Class scope resolution operator :: | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.24 | Out-of-block declarations | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.25 | Parameterized classes | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.25.1 | Class scope resolution operator for parameterized classes | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 8.26.2 | Extends versus implements | 4 | 0 | 0 | 4 | 0 | 0.0% | new |
| 8.26.3 | Type access | 3 | 1 | 0 | 2 | 0 | 33.3% | new |
| 8.26.4 | Type usage restrictions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 8.26.5 | Casting and object reference assignment | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 8.26.6.1 | Method name conflict resolution | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 8.26.6.2 | Parameter and type declaration inheritance conflicts and resolution | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 8.26.6.3 | Diamond relationship | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 8.26.7 | Partial implementation | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 8.27 | Typedef class | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 9.2.1 | Initial procedures | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.1 | General purpose always procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.2 | Combinational logic always_comb procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.3 | Latched logic always_latch procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.2.4 | Sequential logic always_ff procedure | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.2.3 | Final procedures | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.3.1 | Sequential blocks | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.3.2 | Parallel blocks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 9.3.3 | Statement block start and finish times | 3 | 2 | 1 | 0 | 0 | 66.7% | new |
| 9.3.4 | Block names | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.3.5 | Statement labels | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.4.1 | Delay control | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2 | Event control | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.1 | Event OR operator | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.2 | Implicit event_expression list | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.3 | Conditional event controls | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.2.4 | Sequence events | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 9.4.3 | Level-sensitive event control | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.4.5 | Intra-assignment timing controls | 7 | 7 | 0 | 0 | 0 | 100.0% | new |
| 9.6.1 | Wait fork statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.6.2 | Disable statement | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 9.6.3 | Disable fork statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 9.7 | Fine-grain process control | 4 | 0 | 0 | 4 | 0 | 0.0% | new |
| 10.3 | Continuous assignments | 1 | 0 | 1 | 0 | 0 | 0.0% | new |
| 10.3.1 | The net declaration assignment | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 10.3.2 | The continuous assignment statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.3.3 | Continuous assignment delays | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 10.4.1 | Blocking procedural assignments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.4.2 | Nonblocking procedural assignments | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.6.1 | The assign and deassign procedural statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 10.6.2 | The force and release procedural statements | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.3.5 | Operator expression short circuiting | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.3.6 | Assignment within an expression | 11 | 1 | 0 | 10 | 0 | 9.1% | new |
| 11.4.1 | Assignment operators | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.4.2 | Increment and decrement operators | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.5 | Equality operators | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.4.10 | Shift operators | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.11 | Conditional operator | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.4.12 | Concatenation operators | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.4.12.1 | Replication operator | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 11.4.12.2 | String concatenation | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.4.13 | Set membership operator | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 11.4.14.1 | Concatenation of stream_expressions | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 11.4.14.2 | Re-ordering of the generic stream | 4 | 0 | 0 | 4 | 0 | 0.0% | new |
| 11.4.14.3 | Streaming concatenation as an assignment target (unpack) | 6 | 1 | 0 | 5 | 0 | 16.7% | new |
| 11.4.14.4 | Streaming dynamically sized data | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 11.5.1 | Vector bit-select and part-select addressing | 12 | 12 | 0 | 0 | 0 | 100.0% | new |
| 11.5.2 | Array and memory addressing | 5 | 5 | 0 | 0 | 0 | 100.0% | new |
| 11.7 | Signed expressions | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 11.9 | Tagged union expressions and member access | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 11.10 | String literal expressions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.10.1 | String literal operations | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 11.10.3 | Empty string literal handling | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 11.11 | Minimum, typical, and maximum delay expressions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 11.12 | Let construct | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 12.4 | Conditional if-else statement | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 12.4.1 | if-else-if construct | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.4.2 | unique-if, unique0-if, and priority-if | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 12.5 | Case statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.5.1 | Case statement with do-not-cares | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 12.5.2 | Constant expression in case statement | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.5.4 | Set membership case statement | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 12.6.1 | Pattern matching in case statements | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 12.6.2 | Pattern matching in if statements | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 12.6.3 | Pattern matching in conditional expressions | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 12.7.1 | The for-loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.2 | The repeat loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.7.3 | The foreach-loop | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 12.7.4 | The while-loop | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 12.7.5 | The do...while-loop | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 12.7.6 | The forever-loop | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 12.8 | Jump statements | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 13.3 | Tasks | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.3.1 | Static and automatic tasks | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.4 | Functions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 13.4.1 | Return values and void functions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 13.4.2 | Static and automatic functions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 13.4.3 | Constant functions | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 13.4.4 | Background processes spawned by function calls | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 14.3 | Clocking block declaration | 5 | 4 | 1 | 0 | 0 | 80.0% | new |
| 15.4 | Mailboxes | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 15.5 | Named Events | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 16.2 | Overview | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 16.4 | Deferred assertions | 6 | 0 | 6 | 0 | 0 | 0.0% | new |
| 16.7 | Sequences | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 16.9 | Sequence operations | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 16.10 | Local variables | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 16.12 | Declaring properties | 5 | 0 | 0 | 5 | 0 | 0.0% | new |
| 16.14 | Concurrent assertions | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 16.15 | Disable iff resolution | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 16.17 | Expect statement | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.4.1 | Rand modifier | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.4.2 | Randc modifier | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5 | Constraint blocks | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.1 | External constraint blocks | 4 | 1 | 0 | 3 | 0 | 25.0% | new |
| 18.5.2 | Constraint inheritance | 4 | 1 | 0 | 3 | 0 | 25.0% | new |
| 18.5.3 | Set membership | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.4 | Distribution | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 18.5.5 | Uniqueness constraints | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.6 | Implication | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.7 | if–else constraints | 4 | 0 | 0 | 4 | 0 | 0.0% | new |
| 18.5.8.1 | foreach iterative constraints | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.8.2 | Array reduction iterative constraints | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.9 | Global constraints | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.10 | Variable ordering | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 18.5.11 | Static constraint blocks | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.12 | Functions in constraints | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.13 | Constraint guards | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.5.14 | Soft constraints | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 18.5.14.1 | Soft constraint priorities | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.5.14.2 | Discarding soft constraints | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.6.2 | Pre_randomize() and post_randomize() | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.6.3 | Behavior of randomization methods | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 18.7 | In-line constraints—randomize() with | 3 | 0 | 0 | 3 | 0 | 0.0% | new |
| 18.7.1 | local:: scope resolution | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.8 | Disabling random variables with rand_mode() | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 18.12 | Randomization of scope variables—std::randomize() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.12.1 | Adding constraints to scope variables—std::randomize() with | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.13.1 | $urandom | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.13.2 | $urandom_range() | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.15 | Manually seeding randomize | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.16 | Random weighted case—randcase | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.17 | Random sequence generation—randsequence | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.17.1 | Random production weights | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.17.2 | if–else production statements | 4 | 2 | 0 | 2 | 0 | 50.0% | new |
| 18.17.3 | Case production statements | 2 | 1 | 0 | 1 | 0 | 50.0% | new |
| 18.17.4 | Repeat production statements | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 18.17.5 | Interleaving productions—rand join | 2 | 0 | 0 | 2 | 0 | 0.0% | new |
| 18.17.6 | Aborting productions—break and return | 3 | 1 | 0 | 2 | 0 | 33.3% | new |
| 18.17.7 | Value passing between productions | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 20.2 | Simulation control system tasks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 20.3 | Simulation time system functions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 20.4 | Timescale system tasks | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 20.5 | Conversion functions | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 20.6 | Data query functions | 5 | 2 | 0 | 3 | 0 | 40.0% | new |
| 20.7 | Array query functions | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 20.8 | Math functions | 10 | 10 | 0 | 0 | 0 | 100.0% | new |
| 20.9 | Bit vector system functions | 4 | 4 | 0 | 0 | 0 | 100.0% | new |
| 20.10 | Severity tasks | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 20.14 | Coverage system functions | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 20.15 | Probabilistic distribution functions | 8 | 8 | 0 | 0 | 0 | 100.0% | new |
| 21.2 | Display system tasks | 6 | 6 | 0 | 0 | 0 | 100.0% | new |
| 21.3 | File input/output system tasks and system functions | 17 | 17 | 0 | 0 | 0 | 100.0% | new |
| 21.6 | Command line input | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 21.7 | Value change dump (VCD) files | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 22.5.1 | define | 1 | 1 | 0 | 0 | 0 | 100.0% | new |
| 22.7 | timescale | 2 | 2 | 0 | 0 | 0 | 100.0% | new |
| 22.9 | unconnected_drive and nounconnected_drive | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 23.2 | Module definitions | 3 | 3 | 0 | 0 | 0 | 100.0% | new |
| 24.3 | The program construct | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 25.3 | Interface syntax | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 26.2 | Package declarations | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| 26.3 | Referencing data in packages | 1 | 0 | 0 | 1 | 0 | 0.0% | new |
| — |  | 1 | 1 | 0 | 0 | 0 | 100.0% | new |

## Corpus, design by design

A design completes under iapyx when the commands in `status.toml` build its testbench and the run exits with status 0 after `$finish`, the rule of [`tools/corpus`](../tools/corpus/README.md); the references' columns are what the manifest records for them.

| Design | Testbench | iapyx | Δ | Icarus Verilog 13.0 | Verilator 5.054 |
|---|---|---|---|---|---|
| picorv32-ez | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| uart-rx | Verilog | not run: no command for a Verilog testbench | — | fails | completes |
| uart-tx | Verilog | not run: no command for a Verilog testbench | — | fails | completes |
| uart-loopback | Verilog | not run: no command for a Verilog testbench | — | fails | completes |
| sqrt-pipelined | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| mulacc-pipelined | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| crc32-stream | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| cocotb-adder | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| cocotb-dff | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| cocotb-counter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| cocotb-matrix-multiplier | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| gate-counter | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| gate-shift | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| gate-johnson | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| gate-bank | Verilog | not run: no command for a Verilog testbench | — | completes | completes |
| axil-ram | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-fifo | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-register | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-adapter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-register | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-adapter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-ram | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-cdc | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-register | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-adapter | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-rate-limit | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axis-srl-fifo | cocotb | not run: no command for a cocotb bench | — | completes | fails |
| eth-axis-rx | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| eth-axis-tx | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-cdma | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axil-dp-ram | cocotb | not run: no command for a cocotb bench | — | completes | fails |
| axi-dma-rd | cocotb | not run: no command for a cocotb bench | — | completes | completes |
| axi-dma-wr | cocotb | not run: no command for a cocotb bench | — | completes | fails |

## How this was measured

iapyx is `main` at `c26cc5c` (2026-12-26), built by `cargo build --workspace`; `{target}` in a command is cargo's target directory. The suite is sv-tests at `ba02493469aec57e6706c736c126a892e319b785` (ISC), fetched by `tools/conformance/conformance`; the corpus is [`corpus/manifest.toml`](../corpus/manifest.toml), fetched by `tools/corpus/corpus`. The references are Icarus Verilog 13.0 and Verilator 5.054 at the pins of [`tools/oracle/pins.toml`](../tools/oracle/pins.toml); their numbers are the committed records, [`tools/conformance/baselines/`](../tools/conformance/baselines) for the suite and the manifest for the corpus, each made by the command its README names. From the repository root:

```sh
cargo build --workspace
tools/conformance/conformance fetch
tools/status/status --out docs/status.md
```

<!-- iapyx-status
{
"format": 1, "kind": "iapyx-status", "revision": "c26cc5c87de99c8900134d2d756e570b9513ccc1", "date": "2026-12-26", "suite": {"name": "sv-tests", "revision": "ba02493469aec57e6706c736c126a892e319b785", "licence": "ISC"}, "references": {"icarus": "Icarus Verilog 13.0", "verilator": "Verilator 5.054"}, "baselines": {"icarus": "206 of 307", "verilator": "294 of 307"},
"stages": {
"preprocessing": {"command": "{target}/debug/iapyx-preproc -o {work}/pp.v -I{include} -D{defines} {file}", "outcomes": {"pass": 100, "fail": 0, "unsupported": 0, "timeout": 0}, "selected": 100},
"parsing": {"command": "{target}/debug/iapyx --stop-after parsing -I{include} -D{defines} {sources}", "outcomes": {"pass": 772, "fail": 2, "unsupported": 0, "timeout": 0}, "selected": 774, "unsupported_exit": 3},
"elaboration": {"command": "{target}/debug/iapyx --stop-after elaboration -I{include} -D{defines} {sources}", "outcomes": {"pass": 351, "fail": 16, "unsupported": 449, "timeout": 0}, "selected": 816, "unsupported_exit": 3},
"simulation": {"command": null, "selected": 307}
},
"clauses": {
"preprocessing": {
"5.3": {"title": "White space", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.4": {"title": "Compiler directives", "tests": 24, "pass": 24, "fail": 0, "unsupported": 0, "timeout": 0},
"22.3": {"title": "resetall", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"22.4": {"title": "include", "tests": 8, "pass": 8, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.1": {"title": "define", "tests": 29, "pass": 29, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.2": {"title": "undef", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.3": {"title": "undefineall", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.6": {"title": "ifdef, else, elsif, endif, ifndef", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"22.7": {"title": "timescale", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"22.8": {"title": "default_nettype", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.9": {"title": "unconnected_drive and nounconnected_drive", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.10": {"title": "celldefine and endcelldefine", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.11": {"title": "pragma", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"22.12": {"title": "line", "tests": 7, "pass": 7, "fail": 0, "unsupported": 0, "timeout": 0}
},
"parsing": {
"5.4": {"title": "Comments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6": {"title": "Identifiers, keywords, and system names", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.1": {"title": "Escaped identifiers", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.3": {"title": "System tasks and system functions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.4": {"title": "Compiler directives", "tests": 66, "pass": 66, "fail": 0, "unsupported": 0, "timeout": 0},
"5.7.1": {"title": "Integer literal constants", "tests": 9, "pass": 9, "fail": 0, "unsupported": 0, "timeout": 0},
"5.7.2": {"title": "Real literal constants", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"5.8": {"title": "Time literals", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.9": {"title": "String literals", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"5.9.1": {"title": "Special characters in strings", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.10": {"title": "Structure literals", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"5.11": {"title": "Array literals", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"5.12": {"title": "Attributes", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"5.13": {"title": "Built-in methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.5": {"title": "Nets and variables", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.6.7": {"title": "User-defined nettypes", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.6.8": {"title": "Generic interconnect", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.9.1": {"title": "Specifying vectors", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.9.2": {"title": "Vector net accessibility", "tests": 3, "pass": 2, "fail": 1, "unsupported": 0, "timeout": 0},
"6.10": {"title": "Implicit declarations", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"6.12": {"title": "Real, shortreal, and realtime data types", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"6.13": {"title": "Void data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.14": {"title": "Chandle data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.15": {"title": "Class", "tests": 41, "pass": 41, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16": {"title": "String data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.1": {"title": "Len()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.2": {"title": "Putc()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.3": {"title": "Getc()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.4": {"title": "Toupper()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.5": {"title": "Tolower()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.6": {"title": "Compare()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.7": {"title": "Icompare()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.8": {"title": "Substr()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.9": {"title": "Atoi(), atohex(), atooct(), atobin()", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.10": {"title": "Atoreal()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.11": {"title": "Itoa()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.12": {"title": "Hextoa()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.13": {"title": "Octtoa()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.14": {"title": "Bintoa()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.15": {"title": "Realtoa()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.17": {"title": "Event data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.18": {"title": "User-defined types", "tests": 27, "pass": 27, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19": {"title": "Enumerations", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.1": {"title": "Defining new data types as enumerated types", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.2": {"title": "Enumerated type ranges", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.3": {"title": "Type checking", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.4": {"title": "Enumerated types in numerical expressions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.5.1": {"title": "First()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.5.2": {"title": "Last()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.5.3": {"title": "Next()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.5.4": {"title": "Prev()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.5.5": {"title": "Num()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.19.5.6": {"title": "Name()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.2": {"title": "Value parameters", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.3": {"title": "Type parameters", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.4": {"title": "Local parameters (localparam)", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.5": {"title": "Specify parameters", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.6": {"title": "Const constants", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.23": {"title": "Type operator", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"6.24.1": {"title": "Cast operator", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.24.2": {"title": "$cast dynamic casting", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.24.3": {"title": "Bit-stream casting", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.2": {"title": "Structures", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.2.1": {"title": "Packed structures", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"7.2.2": {"title": "Assigning to structures", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.3": {"title": "Unions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.3.1": {"title": "Packed unions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.3.2": {"title": "Tagged unions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4": {"title": "Packed and unpacked arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.1": {"title": "Packed arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.2": {"title": "Unpacked arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.3": {"title": "Operations on arrays", "tests": 13, "pass": 13, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.4": {"title": "Memories", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.5": {"title": "Multidimensional arrays", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"7.5": {"title": "Dynamic arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.5.1": {"title": "New[ ]", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.5.2": {"title": "Size()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.5.3": {"title": "Delete()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.6": {"title": "Array assignments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.7": {"title": "Arrays as arguments to subroutines", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.1": {"title": "Wildcard index type", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.2": {"title": "String index", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.3": {"title": "Class index", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.4": {"title": "Integral index", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.6": {"title": "Accessing invalid indices", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.7": {"title": "Allocating associative array elements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.1": {"title": "Num() and size()", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.2": {"title": "Delete()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.3": {"title": "Exists()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.4": {"title": "First()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.5": {"title": "Last()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.6": {"title": "Next()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.7": {"title": "Prev()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.8": {"title": "Arguments to traversal methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.9": {"title": "Associative array assignment", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.10": {"title": "Associative array arguments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.9.11": {"title": "Associative array literals", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10": {"title": "Queues", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.1": {"title": "Queue operators", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.1": {"title": "Size()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.2": {"title": "Insert()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.3": {"title": "Delete()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.4": {"title": "Pop_front()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.5": {"title": "Pop_back()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.6": {"title": "Push_front()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.2.7": {"title": "Push_back()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.3": {"title": "Persistence of references to elements of a queue", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.4": {"title": "Updating a queue using assignment and unpacked array concatenation", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"7.10.5": {"title": "Bounded queues", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.11": {"title": "Array querying functions", "tests": 8, "pass": 8, "fail": 0, "unsupported": 0, "timeout": 0},
"7.12.1": {"title": "Array locator methods", "tests": 10, "pass": 10, "fail": 0, "unsupported": 0, "timeout": 0},
"7.12.2": {"title": "Array ordering methods", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"7.12.3": {"title": "Array reduction methods", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"7.12.4": {"title": "Iterator index querying", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.3": {"title": "Syntax", "tests": 28, "pass": 28, "fail": 0, "unsupported": 0, "timeout": 0},
"8.4": {"title": "Objects (class instance)", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.5": {"title": "Object properties and object parameter data", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"8.6": {"title": "Object methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.7": {"title": "Constructors", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"8.8": {"title": "Typed constructor calls", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.9": {"title": "Static class properties", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.10": {"title": "Static methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.11": {"title": "This", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.12": {"title": "Assignment, renaming, and copying", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.13": {"title": "Inheritance and subclasses", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.14": {"title": "Overridden members", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.15": {"title": "Super", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.16": {"title": "Casting", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.17": {"title": "Chaining constructors", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.18": {"title": "Data hiding and encapsulation", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.19": {"title": "Constant class properties", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.20": {"title": "Virtual methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.21": {"title": "Abstract classes and pure virtual methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.22": {"title": "Polymorphism: dynamic method lookup", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.23": {"title": "Class scope resolution operator ::", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.24": {"title": "Out-of-block declarations", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.25": {"title": "Parameterized classes", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.25.1": {"title": "Class scope resolution operator for parameterized classes", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.2": {"title": "Extends versus implements", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.3": {"title": "Type access", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.5": {"title": "Casting and object reference assignment", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.6.1": {"title": "Method name conflict resolution", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.6.2": {"title": "Parameter and type declaration inheritance conflicts and resolution", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.6.3": {"title": "Diamond relationship", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.7": {"title": "Partial implementation", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"8.27": {"title": "Typedef class", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.1": {"title": "Initial procedures", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.1": {"title": "General purpose always procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.2": {"title": "Combinational logic always_comb procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.3": {"title": "Latched logic always_latch procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.4": {"title": "Sequential logic always_ff procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.3": {"title": "Final procedures", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.1": {"title": "Sequential blocks", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.2": {"title": "Parallel blocks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.3": {"title": "Statement block start and finish times", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.4": {"title": "Block names", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.5": {"title": "Statement labels", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.1": {"title": "Delay control", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2": {"title": "Event control", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.1": {"title": "Event OR operator", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.2": {"title": "Implicit event_expression list", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.3": {"title": "Conditional event controls", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.4": {"title": "Sequence events", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.3": {"title": "Level-sensitive event control", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.5": {"title": "Intra-assignment timing controls", "tests": 7, "pass": 7, "fail": 0, "unsupported": 0, "timeout": 0},
"9.6.1": {"title": "Wait fork statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.6.2": {"title": "Disable statement", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.6.3": {"title": "Disable fork statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.7": {"title": "Fine-grain process control", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"10.3.1": {"title": "The net declaration assignment", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"10.3.2": {"title": "The continuous assignment statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.3.3": {"title": "Continuous assignment delays", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"10.4.1": {"title": "Blocking procedural assignments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.4.2": {"title": "Nonblocking procedural assignments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.6.1": {"title": "The assign and deassign procedural statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.6.2": {"title": "The force and release procedural statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.3.5": {"title": "Operator expression short circuiting", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.3.6": {"title": "Assignment within an expression", "tests": 11, "pass": 11, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.1": {"title": "Assignment operators", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.2": {"title": "Increment and decrement operators", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.5": {"title": "Equality operators", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.10": {"title": "Shift operators", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.11": {"title": "Conditional operator", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.12": {"title": "Concatenation operators", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.12.1": {"title": "Replication operator", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.12.2": {"title": "String concatenation", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.13": {"title": "Set membership operator", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.14.1": {"title": "Concatenation of stream_expressions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.14.2": {"title": "Re-ordering of the generic stream", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.14.3": {"title": "Streaming concatenation as an assignment target (unpack)", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.14.4": {"title": "Streaming dynamically sized data", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.5.1": {"title": "Vector bit-select and part-select addressing", "tests": 12, "pass": 12, "fail": 0, "unsupported": 0, "timeout": 0},
"11.5.2": {"title": "Array and memory addressing", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"11.7": {"title": "Signed expressions", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.9": {"title": "Tagged union expressions and member access", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.10": {"title": "String literal expressions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.10.1": {"title": "String literal operations", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.10.3": {"title": "Empty string literal handling", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.11": {"title": "Minimum, typical, and maximum delay expressions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.12": {"title": "Let construct", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.4": {"title": "Conditional if-else statement", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"12.4.1": {"title": "if-else-if construct", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.4.2": {"title": "unique-if, unique0-if, and priority-if", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5": {"title": "Case statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5.1": {"title": "Case statement with do-not-cares", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5.2": {"title": "Constant expression in case statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5.4": {"title": "Set membership case statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.6.1": {"title": "Pattern matching in case statements", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"12.6.2": {"title": "Pattern matching in if statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.6.3": {"title": "Pattern matching in conditional expressions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.1": {"title": "The for-loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.2": {"title": "The repeat loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.3": {"title": "The foreach-loop", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.4": {"title": "The while-loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.5": {"title": "The do...while-loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.6": {"title": "The forever-loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.8": {"title": "Jump statements", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"13.3": {"title": "Tasks", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.3.1": {"title": "Static and automatic tasks", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4": {"title": "Functions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.1": {"title": "Return values and void functions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.2": {"title": "Static and automatic functions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.3": {"title": "Constant functions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.4": {"title": "Background processes spawned by function calls", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"14.3": {"title": "Clocking block declaration", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"15.4": {"title": "Mailboxes", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"15.5": {"title": "Named Events", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"16.2": {"title": "Overview", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"16.4": {"title": "Deferred assertions", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"16.7": {"title": "Sequences", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"16.9": {"title": "Sequence operations", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"16.10": {"title": "Local variables", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"16.12": {"title": "Declaring properties", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"16.14": {"title": "Concurrent assertions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"16.15": {"title": "Disable iff resolution", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"16.17": {"title": "Expect statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.4.1": {"title": "Rand modifier", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.4.2": {"title": "Randc modifier", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5": {"title": "Constraint blocks", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.1": {"title": "External constraint blocks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.2": {"title": "Constraint inheritance", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.3": {"title": "Set membership", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.4": {"title": "Distribution", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.5": {"title": "Uniqueness constraints", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.6": {"title": "Implication", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.7": {"title": "if\u2013else constraints", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.8.1": {"title": "foreach iterative constraints", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.8.2": {"title": "Array reduction iterative constraints", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.9": {"title": "Global constraints", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.10": {"title": "Variable ordering", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.11": {"title": "Static constraint blocks", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.12": {"title": "Functions in constraints", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.13": {"title": "Constraint guards", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.14": {"title": "Soft constraints", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.14.1": {"title": "Soft constraint priorities", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.5.14.2": {"title": "Discarding soft constraints", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.6.2": {"title": "Pre_randomize() and post_randomize()", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.6.3": {"title": "Behavior of randomization methods", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.7": {"title": "In-line constraints\u2014randomize() with", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"18.7.1": {"title": "local:: scope resolution", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.12": {"title": "Randomization of scope variables\u2014std::randomize()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.12.1": {"title": "Adding constraints to scope variables\u2014std::randomize() with", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.13.1": {"title": "$urandom", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.13.2": {"title": "$urandom_range()", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.15": {"title": "Manually seeding randomize", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.16": {"title": "Random weighted case\u2014randcase", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17": {"title": "Random sequence generation\u2014randsequence", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.1": {"title": "Random production weights", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.2": {"title": "if\u2013else production statements", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.3": {"title": "Case production statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.4": {"title": "Repeat production statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.5": {"title": "Interleaving productions\u2014rand join", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.6": {"title": "Aborting productions\u2014break and return", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.17.7": {"title": "Value passing between productions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"20.2": {"title": "Simulation control system tasks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"20.3": {"title": "Simulation time system functions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"20.4": {"title": "Timescale system tasks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"20.5": {"title": "Conversion functions", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"20.6": {"title": "Data query functions", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"20.7": {"title": "Array query functions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"20.8": {"title": "Math functions", "tests": 10, "pass": 10, "fail": 0, "unsupported": 0, "timeout": 0},
"20.9": {"title": "Bit vector system functions", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"20.10": {"title": "Severity tasks", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"20.14": {"title": "Coverage system functions", "tests": 1, "pass": 0, "fail": 1, "unsupported": 0, "timeout": 0},
"20.15": {"title": "Probabilistic distribution functions", "tests": 8, "pass": 8, "fail": 0, "unsupported": 0, "timeout": 0},
"21.2": {"title": "Display system tasks", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"21.3": {"title": "File input/output system tasks and system functions", "tests": 17, "pass": 17, "fail": 0, "unsupported": 0, "timeout": 0},
"21.4": {"title": "Loading memory array data from a file", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"21.6": {"title": "Command line input", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"21.7": {"title": "Value change dump (VCD) files", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.3": {"title": "resetall", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"22.4": {"title": "include", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"23.2": {"title": "Module definitions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"24.3": {"title": "The program construct", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"25.3": {"title": "Interface syntax", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"26.2": {"title": "Package declarations", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"26.3": {"title": "Referencing data in packages", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"\u2014": {"title": "", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0}
},
"elaboration": {
"5.4": {"title": "Comments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6": {"title": "Identifiers, keywords, and system names", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.1": {"title": "Escaped identifiers", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.3": {"title": "System tasks and system functions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.6.4": {"title": "Compiler directives", "tests": 66, "pass": 11, "fail": 0, "unsupported": 55, "timeout": 0},
"5.7.1": {"title": "Integer literal constants", "tests": 9, "pass": 9, "fail": 0, "unsupported": 0, "timeout": 0},
"5.7.2": {"title": "Real literal constants", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"5.8": {"title": "Time literals", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.9": {"title": "String literals", "tests": 4, "pass": 3, "fail": 1, "unsupported": 0, "timeout": 0},
"5.9.1": {"title": "Special characters in strings", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"5.10": {"title": "Structure literals", "tests": 4, "pass": 1, "fail": 0, "unsupported": 3, "timeout": 0},
"5.11": {"title": "Array literals", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"5.12": {"title": "Attributes", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"5.13": {"title": "Built-in methods", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.5": {"title": "Nets and variables", "tests": 4, "pass": 2, "fail": 2, "unsupported": 0, "timeout": 0},
"6.6.7": {"title": "User-defined nettypes", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"6.6.8": {"title": "Generic interconnect", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.9.1": {"title": "Specifying vectors", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.9.2": {"title": "Vector net accessibility", "tests": 3, "pass": 2, "fail": 1, "unsupported": 0, "timeout": 0},
"6.10": {"title": "Implicit declarations", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"6.12": {"title": "Real, shortreal, and realtime data types", "tests": 6, "pass": 4, "fail": 2, "unsupported": 0, "timeout": 0},
"6.13": {"title": "Void data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.14": {"title": "Chandle data type", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.15": {"title": "Class", "tests": 41, "pass": 0, "fail": 0, "unsupported": 41, "timeout": 0},
"6.16": {"title": "String data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.16.1": {"title": "Len()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.2": {"title": "Putc()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.3": {"title": "Getc()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.4": {"title": "Toupper()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.5": {"title": "Tolower()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.6": {"title": "Compare()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.7": {"title": "Icompare()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.8": {"title": "Substr()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.9": {"title": "Atoi(), atohex(), atooct(), atobin()", "tests": 4, "pass": 0, "fail": 0, "unsupported": 4, "timeout": 0},
"6.16.10": {"title": "Atoreal()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.11": {"title": "Itoa()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.12": {"title": "Hextoa()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.13": {"title": "Octtoa()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.14": {"title": "Bintoa()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.16.15": {"title": "Realtoa()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.17": {"title": "Event data type", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.18": {"title": "User-defined types", "tests": 30, "pass": 3, "fail": 0, "unsupported": 27, "timeout": 0},
"6.19": {"title": "Enumerations", "tests": 5, "pass": 3, "fail": 0, "unsupported": 2, "timeout": 0},
"6.19.1": {"title": "Defining new data types as enumerated types", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.2": {"title": "Enumerated type ranges", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"6.19.3": {"title": "Type checking", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.4": {"title": "Enumerated types in numerical expressions", "tests": 3, "pass": 1, "fail": 0, "unsupported": 2, "timeout": 0},
"6.19.5.1": {"title": "First()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.5.2": {"title": "Last()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.5.3": {"title": "Next()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.5.4": {"title": "Prev()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.5.5": {"title": "Num()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.19.5.6": {"title": "Name()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.20.2": {"title": "Value parameters", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.3": {"title": "Type parameters", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.4": {"title": "Local parameters (localparam)", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.5": {"title": "Specify parameters", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.20.6": {"title": "Const constants", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.23": {"title": "Type operator", "tests": 3, "pass": 1, "fail": 0, "unsupported": 2, "timeout": 0},
"6.24.1": {"title": "Cast operator", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"6.24.2": {"title": "$cast dynamic casting", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"6.24.3": {"title": "Bit-stream casting", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.2": {"title": "Structures", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"7.2.1": {"title": "Packed structures", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"7.2.2": {"title": "Assigning to structures", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"7.3": {"title": "Unions", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"7.3.1": {"title": "Packed unions", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.3.2": {"title": "Tagged unions", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"7.4": {"title": "Packed and unpacked arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.1": {"title": "Packed arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.2": {"title": "Unpacked arrays", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.3": {"title": "Operations on arrays", "tests": 14, "pass": 7, "fail": 1, "unsupported": 6, "timeout": 0},
"7.4.4": {"title": "Memories", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"7.4.5": {"title": "Multidimensional arrays", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"7.5": {"title": "Dynamic arrays", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.5.1": {"title": "New[ ]", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.5.2": {"title": "Size()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.5.3": {"title": "Delete()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.6": {"title": "Array assignments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.7": {"title": "Arrays as arguments to subroutines", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"7.8.1": {"title": "Wildcard index type", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"7.8.2": {"title": "String index", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.8.3": {"title": "Class index", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.8.4": {"title": "Integral index", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.8.6": {"title": "Accessing invalid indices", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.8.7": {"title": "Allocating associative array elements", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.1": {"title": "Num() and size()", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"7.9.2": {"title": "Delete()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.3": {"title": "Exists()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.4": {"title": "First()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.5": {"title": "Last()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.6": {"title": "Next()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.7": {"title": "Prev()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.8": {"title": "Arguments to traversal methods", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.9": {"title": "Associative array assignment", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.10": {"title": "Associative array arguments", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.9.11": {"title": "Associative array literals", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10": {"title": "Queues", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.1": {"title": "Queue operators", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"7.10.2.1": {"title": "Size()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.2.2": {"title": "Insert()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.2.3": {"title": "Delete()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.2.4": {"title": "Pop_front()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.2.5": {"title": "Pop_back()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.2.6": {"title": "Push_front()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.2.7": {"title": "Push_back()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.3": {"title": "Persistence of references to elements of a queue", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.10.4": {"title": "Updating a queue using assignment and unpacked array concatenation", "tests": 6, "pass": 0, "fail": 0, "unsupported": 6, "timeout": 0},
"7.10.5": {"title": "Bounded queues", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"7.11": {"title": "Array querying functions", "tests": 8, "pass": 8, "fail": 0, "unsupported": 0, "timeout": 0},
"7.12.1": {"title": "Array locator methods", "tests": 10, "pass": 0, "fail": 0, "unsupported": 10, "timeout": 0},
"7.12.2": {"title": "Array ordering methods", "tests": 4, "pass": 0, "fail": 0, "unsupported": 4, "timeout": 0},
"7.12.3": {"title": "Array reduction methods", "tests": 5, "pass": 0, "fail": 0, "unsupported": 5, "timeout": 0},
"7.12.4": {"title": "Iterator index querying", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.3": {"title": "Syntax", "tests": 29, "pass": 1, "fail": 0, "unsupported": 28, "timeout": 0},
"8.4": {"title": "Objects (class instance)", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.5": {"title": "Object properties and object parameter data", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"8.6": {"title": "Object methods", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.7": {"title": "Constructors", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"8.8": {"title": "Typed constructor calls", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"8.9": {"title": "Static class properties", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.10": {"title": "Static methods", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.11": {"title": "This", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.12": {"title": "Assignment, renaming, and copying", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"8.13": {"title": "Inheritance and subclasses", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.14": {"title": "Overridden members", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.15": {"title": "Super", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"8.16": {"title": "Casting", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.17": {"title": "Chaining constructors", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.18": {"title": "Data hiding and encapsulation", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"8.19": {"title": "Constant class properties", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"8.20": {"title": "Virtual methods", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.21": {"title": "Abstract classes and pure virtual methods", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"8.22": {"title": "Polymorphism: dynamic method lookup", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.23": {"title": "Class scope resolution operator ::", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.24": {"title": "Out-of-block declarations", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.25": {"title": "Parameterized classes", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.25.1": {"title": "Class scope resolution operator for parameterized classes", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"8.26.2": {"title": "Extends versus implements", "tests": 4, "pass": 0, "fail": 0, "unsupported": 4, "timeout": 0},
"8.26.3": {"title": "Type access", "tests": 3, "pass": 1, "fail": 0, "unsupported": 2, "timeout": 0},
"8.26.4": {"title": "Type usage restrictions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"8.26.5": {"title": "Casting and object reference assignment", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"8.26.6.1": {"title": "Method name conflict resolution", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"8.26.6.2": {"title": "Parameter and type declaration inheritance conflicts and resolution", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"8.26.6.3": {"title": "Diamond relationship", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"8.26.7": {"title": "Partial implementation", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"8.27": {"title": "Typedef class", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"9.2.1": {"title": "Initial procedures", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.1": {"title": "General purpose always procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.2": {"title": "Combinational logic always_comb procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.3": {"title": "Latched logic always_latch procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.2.4": {"title": "Sequential logic always_ff procedure", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.2.3": {"title": "Final procedures", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.1": {"title": "Sequential blocks", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.2": {"title": "Parallel blocks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.3": {"title": "Statement block start and finish times", "tests": 3, "pass": 2, "fail": 1, "unsupported": 0, "timeout": 0},
"9.3.4": {"title": "Block names", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.3.5": {"title": "Statement labels", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.1": {"title": "Delay control", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2": {"title": "Event control", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.1": {"title": "Event OR operator", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.2": {"title": "Implicit event_expression list", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.3": {"title": "Conditional event controls", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.2.4": {"title": "Sequence events", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"9.4.3": {"title": "Level-sensitive event control", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.4.5": {"title": "Intra-assignment timing controls", "tests": 7, "pass": 7, "fail": 0, "unsupported": 0, "timeout": 0},
"9.6.1": {"title": "Wait fork statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.6.2": {"title": "Disable statement", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"9.6.3": {"title": "Disable fork statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"9.7": {"title": "Fine-grain process control", "tests": 4, "pass": 0, "fail": 0, "unsupported": 4, "timeout": 0},
"10.3": {"title": "Continuous assignments", "tests": 1, "pass": 0, "fail": 1, "unsupported": 0, "timeout": 0},
"10.3.1": {"title": "The net declaration assignment", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"10.3.2": {"title": "The continuous assignment statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.3.3": {"title": "Continuous assignment delays", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"10.4.1": {"title": "Blocking procedural assignments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.4.2": {"title": "Nonblocking procedural assignments", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.6.1": {"title": "The assign and deassign procedural statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"10.6.2": {"title": "The force and release procedural statements", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.3.5": {"title": "Operator expression short circuiting", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.3.6": {"title": "Assignment within an expression", "tests": 11, "pass": 1, "fail": 0, "unsupported": 10, "timeout": 0},
"11.4.1": {"title": "Assignment operators", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.2": {"title": "Increment and decrement operators", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.5": {"title": "Equality operators", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.10": {"title": "Shift operators", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.11": {"title": "Conditional operator", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.12": {"title": "Concatenation operators", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.12.1": {"title": "Replication operator", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.12.2": {"title": "String concatenation", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.4.13": {"title": "Set membership operator", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"11.4.14.1": {"title": "Concatenation of stream_expressions", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"11.4.14.2": {"title": "Re-ordering of the generic stream", "tests": 4, "pass": 0, "fail": 0, "unsupported": 4, "timeout": 0},
"11.4.14.3": {"title": "Streaming concatenation as an assignment target (unpack)", "tests": 6, "pass": 1, "fail": 0, "unsupported": 5, "timeout": 0},
"11.4.14.4": {"title": "Streaming dynamically sized data", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"11.5.1": {"title": "Vector bit-select and part-select addressing", "tests": 12, "pass": 12, "fail": 0, "unsupported": 0, "timeout": 0},
"11.5.2": {"title": "Array and memory addressing", "tests": 5, "pass": 5, "fail": 0, "unsupported": 0, "timeout": 0},
"11.7": {"title": "Signed expressions", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"11.9": {"title": "Tagged union expressions and member access", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"11.10": {"title": "String literal expressions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.10.1": {"title": "String literal operations", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"11.10.3": {"title": "Empty string literal handling", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"11.11": {"title": "Minimum, typical, and maximum delay expressions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"11.12": {"title": "Let construct", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"12.4": {"title": "Conditional if-else statement", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"12.4.1": {"title": "if-else-if construct", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.4.2": {"title": "unique-if, unique0-if, and priority-if", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5": {"title": "Case statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5.1": {"title": "Case statement with do-not-cares", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5.2": {"title": "Constant expression in case statement", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.5.4": {"title": "Set membership case statement", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"12.6.1": {"title": "Pattern matching in case statements", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"12.6.2": {"title": "Pattern matching in if statements", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"12.6.3": {"title": "Pattern matching in conditional expressions", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"12.7.1": {"title": "The for-loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.2": {"title": "The repeat loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.7.3": {"title": "The foreach-loop", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"12.7.4": {"title": "The while-loop", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"12.7.5": {"title": "The do...while-loop", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"12.7.6": {"title": "The forever-loop", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"12.8": {"title": "Jump statements", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"13.3": {"title": "Tasks", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.3.1": {"title": "Static and automatic tasks", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4": {"title": "Functions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.1": {"title": "Return values and void functions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.2": {"title": "Static and automatic functions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.3": {"title": "Constant functions", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"13.4.4": {"title": "Background processes spawned by function calls", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"14.3": {"title": "Clocking block declaration", "tests": 5, "pass": 4, "fail": 1, "unsupported": 0, "timeout": 0},
"15.4": {"title": "Mailboxes", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"15.5": {"title": "Named Events", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"16.2": {"title": "Overview", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"16.4": {"title": "Deferred assertions", "tests": 6, "pass": 0, "fail": 6, "unsupported": 0, "timeout": 0},
"16.7": {"title": "Sequences", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"16.9": {"title": "Sequence operations", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"16.10": {"title": "Local variables", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"16.12": {"title": "Declaring properties", "tests": 5, "pass": 0, "fail": 0, "unsupported": 5, "timeout": 0},
"16.14": {"title": "Concurrent assertions", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"16.15": {"title": "Disable iff resolution", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"16.17": {"title": "Expect statement", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.4.1": {"title": "Rand modifier", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.4.2": {"title": "Randc modifier", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5": {"title": "Constraint blocks", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.1": {"title": "External constraint blocks", "tests": 4, "pass": 1, "fail": 0, "unsupported": 3, "timeout": 0},
"18.5.2": {"title": "Constraint inheritance", "tests": 4, "pass": 1, "fail": 0, "unsupported": 3, "timeout": 0},
"18.5.3": {"title": "Set membership", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.4": {"title": "Distribution", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.5": {"title": "Uniqueness constraints", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.6": {"title": "Implication", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.7": {"title": "if\u2013else constraints", "tests": 4, "pass": 0, "fail": 0, "unsupported": 4, "timeout": 0},
"18.5.8.1": {"title": "foreach iterative constraints", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.8.2": {"title": "Array reduction iterative constraints", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.9": {"title": "Global constraints", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.10": {"title": "Variable ordering", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.11": {"title": "Static constraint blocks", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.12": {"title": "Functions in constraints", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.13": {"title": "Constraint guards", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.14": {"title": "Soft constraints", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"18.5.14.1": {"title": "Soft constraint priorities", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.5.14.2": {"title": "Discarding soft constraints", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.6.2": {"title": "Pre_randomize() and post_randomize()", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.6.3": {"title": "Behavior of randomization methods", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"18.7": {"title": "In-line constraints\u2014randomize() with", "tests": 3, "pass": 0, "fail": 0, "unsupported": 3, "timeout": 0},
"18.7.1": {"title": "local:: scope resolution", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.8": {"title": "Disabling random variables with rand_mode()", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"18.12": {"title": "Randomization of scope variables\u2014std::randomize()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.12.1": {"title": "Adding constraints to scope variables\u2014std::randomize() with", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.13.1": {"title": "$urandom", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.13.2": {"title": "$urandom_range()", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.15": {"title": "Manually seeding randomize", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.16": {"title": "Random weighted case\u2014randcase", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.17": {"title": "Random sequence generation\u2014randsequence", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.17.1": {"title": "Random production weights", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.17.2": {"title": "if\u2013else production statements", "tests": 4, "pass": 2, "fail": 0, "unsupported": 2, "timeout": 0},
"18.17.3": {"title": "Case production statements", "tests": 2, "pass": 1, "fail": 0, "unsupported": 1, "timeout": 0},
"18.17.4": {"title": "Repeat production statements", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"18.17.5": {"title": "Interleaving productions\u2014rand join", "tests": 2, "pass": 0, "fail": 0, "unsupported": 2, "timeout": 0},
"18.17.6": {"title": "Aborting productions\u2014break and return", "tests": 3, "pass": 1, "fail": 0, "unsupported": 2, "timeout": 0},
"18.17.7": {"title": "Value passing between productions", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"20.2": {"title": "Simulation control system tasks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"20.3": {"title": "Simulation time system functions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"20.4": {"title": "Timescale system tasks", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"20.5": {"title": "Conversion functions", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"20.6": {"title": "Data query functions", "tests": 5, "pass": 2, "fail": 0, "unsupported": 3, "timeout": 0},
"20.7": {"title": "Array query functions", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"20.8": {"title": "Math functions", "tests": 10, "pass": 10, "fail": 0, "unsupported": 0, "timeout": 0},
"20.9": {"title": "Bit vector system functions", "tests": 4, "pass": 4, "fail": 0, "unsupported": 0, "timeout": 0},
"20.10": {"title": "Severity tasks", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"20.14": {"title": "Coverage system functions", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"20.15": {"title": "Probabilistic distribution functions", "tests": 8, "pass": 8, "fail": 0, "unsupported": 0, "timeout": 0},
"21.2": {"title": "Display system tasks", "tests": 6, "pass": 6, "fail": 0, "unsupported": 0, "timeout": 0},
"21.3": {"title": "File input/output system tasks and system functions", "tests": 17, "pass": 17, "fail": 0, "unsupported": 0, "timeout": 0},
"21.6": {"title": "Command line input", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"21.7": {"title": "Value change dump (VCD) files", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.5.1": {"title": "define", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0},
"22.7": {"title": "timescale", "tests": 2, "pass": 2, "fail": 0, "unsupported": 0, "timeout": 0},
"22.9": {"title": "unconnected_drive and nounconnected_drive", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"23.2": {"title": "Module definitions", "tests": 3, "pass": 3, "fail": 0, "unsupported": 0, "timeout": 0},
"24.3": {"title": "The program construct", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"25.3": {"title": "Interface syntax", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"26.2": {"title": "Package declarations", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"26.3": {"title": "Referencing data in packages", "tests": 1, "pass": 0, "fail": 0, "unsupported": 1, "timeout": 0},
"\u2014": {"title": "", "tests": 1, "pass": 1, "fail": 0, "unsupported": 0, "timeout": 0}
}
},
"designs": {
"picorv32-ez": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"uart-rx": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "fails", "verilator": "completes"},
"uart-tx": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "fails", "verilator": "completes"},
"uart-loopback": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "fails", "verilator": "completes"},
"sqrt-pipelined": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"mulacc-pipelined": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"crc32-stream": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"cocotb-adder": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"cocotb-dff": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"cocotb-counter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"cocotb-matrix-multiplier": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"gate-counter": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"gate-shift": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"gate-johnson": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"gate-bank": {"testbench": "verilog", "iapyx": "not run", "reason": "no command for a Verilog testbench", "icarus": "completes", "verilator": "completes"},
"axil-ram": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-fifo": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-register": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-adapter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-register": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-adapter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-ram": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-cdc": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-register": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-adapter": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-rate-limit": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axis-srl-fifo": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "fails"},
"eth-axis-rx": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"eth-axis-tx": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-cdma": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axil-dp-ram": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "fails"},
"axi-dma-rd": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "completes"},
"axi-dma-wr": {"testbench": "cocotb", "iapyx": "not run", "reason": "no command for a cocotb bench", "icarus": "completes", "verilator": "fails"}
}
}
-->
