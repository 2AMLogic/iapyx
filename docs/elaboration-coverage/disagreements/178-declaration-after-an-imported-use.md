| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `import a::*; localparam int P = X; localparam int X = 5;` | rejects the declaration of `X` | gives `P` the value 5 | reports the declaration of `X` | IEEE 1800-2017 §26.3: the use imports `X` of `a`, so the declaration is a second one. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
