| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A cast as the actual of an output argument: `t(int'(i));` for `task t(output int q)` | reports `Assignment l-value too complex.` and compiles the program anyway | reads it | an error at the actual, which is no lvalue | IEEE 1800-2017 §13.5 takes an lvalue for an output argument, and a cast is none. The regression is `tests/elaboration_differential/static_casts_in_processes.rs::a_cast_as_an_output_actual_is_pinned_as_the_references_read_it`. Measured on 2026-12-31 |
