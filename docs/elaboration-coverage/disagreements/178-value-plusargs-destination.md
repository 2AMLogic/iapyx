| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A literal or an operator expression as the destination of `$value$plusargs`, as in `void'($value$plusargs("X=%d", 42));` | rejects it when the program starts | runs the program | rejects it during elaboration | IEEE 1800-2017 §21.6 requires the destination to be a variable written by the system function. Measured on 2026-12-30 in `tests/elaboration_differential/void_casts_of_calls.rs::a_cast_to_void_of_value_plusargs_rejects_a_nonvariable_destination`. |
