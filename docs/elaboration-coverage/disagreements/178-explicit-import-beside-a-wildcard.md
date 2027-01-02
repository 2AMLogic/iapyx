| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `X` with `import a::*; import b::X;` | reads the `X` of `b` | reads the `X` of `a` | reads the `X` of `b` | IEEE 1800-2017 §26.3: an explicit import is a declaration of the scope and hides a wildcard import. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
