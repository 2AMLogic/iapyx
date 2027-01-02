| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `import a::X;` in a scope that declares `X` | rejects it | reads the declaration of the scope | reports the import | IEEE 1800-2017 §26.3: an explicit import of a name the scope declares is illegal. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
