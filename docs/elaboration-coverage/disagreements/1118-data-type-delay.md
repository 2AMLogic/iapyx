| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A data type as the delay of a primitive's instance: `ud #(int) u1 (a, b);` | refuses it | reads it | refuses it | IEEE 1800-2017 A.2.2.3 `delay2` derives a `mintypmax_expression`, which no data type is. The standard is with Icarus Verilog. The regression is `tests/elaboration_differential/a_delay_of_an_instance_of_a_primitive.rs::a_delay_of_an_instance_of_a_primitive_is_read_as_recorded` |
