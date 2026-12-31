| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| An uncalled `task static t(ref int n)` or `task static t(const ref int n)` | Reports that reference ports are unsupported for `ref` and a syntax error for `const ref`. | Accepts both declarations. | Reports the lifetime error at the formal in each declaration. | IEEE 1800-2017 §13.5.2 requires automatic lifetime for subroutine arguments passed by reference. See `tests/elaboration_differential/const_ref.rs::reference_types_and_static_lifetime_are_checked_against_both_references`. |
