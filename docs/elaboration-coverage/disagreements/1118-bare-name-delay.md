| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A name as the delay of a primitive's instance without parentheses: `ud #d u1 (a, b);` | refuses it with a syntax error | reads it | reads it, and holds the delay | IEEE 1800-2017 A.2.2.3 has `ps_identifier` as a `delay_value`. The standard is with Verilator. The regression is `tests/elaboration_differential/a_delay_of_an_instance_of_a_primitive.rs::a_delay_of_an_instance_of_a_primitive_is_read_as_recorded` |
