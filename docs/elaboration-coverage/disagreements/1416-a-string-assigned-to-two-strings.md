| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| Two string targets, `initial {a, b} = s;` and `assign {a, b} = s;` with `string a, b, s;` | aborts on an internal assertion in both forms and gives no verdict | accepts both | accepts both | IEEE 1800-2017 §6.16. Both parts take a string directly. The regression is `tests/elaboration_differential/a_continuous_assignment_of_a_string.rs::braces_around_string_parts_take_a_string`. Measured on 2026-12-31 with Icarus Verilog 13.0 and Verilator 5.054. |
