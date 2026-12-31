| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A `const'` cast in a process: `w = const'(a);` | refuses: `syntax error` | reads it | holds it | IEEE 1800-2017 §6.24.1 lists `const` among the casting types. The regression is `tests/elaboration_differential/static_casts_in_processes.rs::static_casts_in_processes_are_read_as_the_references_read_them`. Measured on 2026-12-31 |
