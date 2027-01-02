| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `localparam int P = a::X;` above `package a` | rejects it with a syntax error | reads `X` of the package below | reports that the package is declared after the use | IEEE 1800-2017 §26.3: the declaration of a package shall precede its use. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
