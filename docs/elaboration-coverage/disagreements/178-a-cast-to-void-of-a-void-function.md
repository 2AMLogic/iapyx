| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A cast to `void` as a statement of a function declared `void`, `void'(v());` | refuses it, `void casting user void function 'v' is not allowed.` | runs the function | runs the function as Verilator does | IEEE 1800-2017 A.6.10 casts a `function_subroutine_call`, and a `void` function is a function (§13.4.1). The regression is `tests/elaboration_differential/void_casts_of_calls.rs::a_cast_to_void_calls_the_function_and_refuses_what_the_references_refuse`. Measured on 2026-12-30. |
