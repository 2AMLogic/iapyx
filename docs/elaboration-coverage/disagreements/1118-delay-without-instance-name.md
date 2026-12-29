| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A delay on an instance of a primitive without a name: `ud #1 (a, b);`, `ud #(3, 4) (a, b);` | reads each | refuses each with a syntax error | reads each, and holds the delay | IEEE 1800-2017 A.5.4 has `[ name_of_instance ]` in `udp_instance`. The standard is with Icarus Verilog. The regression is `tests/elaboration_differential/a_delay_of_an_instance_of_a_primitive.rs::a_delay_of_an_instance_of_a_primitive_is_read_as_recorded` |
