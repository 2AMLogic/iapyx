| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `defparam u[1][2].P = 5;` into such an array | refuses the array | Verilator 5.050 refuses it, `Unsupported: defparam with arrayed instance` | applies it to that element | IEEE 1800-2017 §23.10.1 names a parameter by a hierarchical name, whose names take a constant select (A.9.3). The regression is `tests/elaboration_differential/multidimensional_instance_arrays.rs::a_defparam_into_a_multidimensional_instance_array_is_refused_by_both_references`. Measured on 2027-01-01 with the same builds |
