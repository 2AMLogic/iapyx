| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `import a::X; import b::X;` | rejects the second import | reads the `X` of `a` | reports the second import | IEEE 1800-2017 §26.3: an explicit import of a name imported from another package is illegal. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
