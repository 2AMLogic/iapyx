| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `b::X` when `b` imports `X` and does not export it | rejects it | reads the `X` of `a` | reports that `b` declares no such name | IEEE 1800-2017 §26.6: an imported name is not visible through the importing package without an export. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
