| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A `min:typ:max` as the delay of a primitive's instance: `ud #(1:2:3) u1 (a, b);` | refuses it with a syntax error | refuses it with a syntax error | reads it, and holds the three values | IEEE 1800-2017 A.2.2.3 has `mintypmax_expression` in `delay2`. The standard is with neither reference. The regression is `tests/elaboration_differential/a_delay_of_an_instance_of_a_primitive.rs::a_delay_of_an_instance_of_a_primitive_is_read_as_recorded` |
