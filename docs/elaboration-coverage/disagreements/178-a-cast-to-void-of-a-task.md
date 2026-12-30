| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A cast to `void` as a statement of a task in a process, `void'(t());` | runs the task | runs the task | refuses it at the call | IEEE 1800-2017 A.6.10 casts a `function_subroutine_call`, and §13.4.1 describes the cast for the value of a function; a task has none. The regression is `tests/elaboration_differential/void_casts_of_calls.rs::a_cast_to_void_calls_the_function_and_refuses_what_the_references_refuse`. Measured on 2026-12-30. |
