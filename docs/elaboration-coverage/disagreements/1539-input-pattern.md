| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A typed assignment pattern `pair_t'{n1, n2}` and a concatenation `{n3, n4}` connected to two inputs under `default_nettype none`. | Rejects the syntax of the typed pattern. | Reports each of the four undeclared names at its use. | Reports the same four names and the unsupported assignment pattern. | IEEE 1800-2017 §6.10, §10.9 and §22.8. Tested on 2027-01-02 in `tests/elaboration_differential/input_pattern.rs::an_input_pattern_reports_undeclared_operands_where_verilator_does`. |
