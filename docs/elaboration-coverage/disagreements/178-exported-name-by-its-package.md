| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `b::X` when `b` holds `import a::*; export a::X;` | rejects it, and reads the same name through `import b::*` | reads the `X` of `a` | reads the `X` of `a` | IEEE 1800-2017 §26.6: an exported name is a declaration of the exporting package. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
