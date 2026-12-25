| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A named entry as the delay of a primitive's instance: `ud #(.a(1)) u1 (a, b);` | reads it | refuses it | refuses it | IEEE 1800-2017 A.2.2.3 `delay2` derives values by position alone. The standard is with Verilator. The regression is `tests/elaboration_differential/a_delay_of_an_instance_of_a_primitive.rs::a_delay_of_an_instance_of_a_primitive_is_read_as_recorded` |
