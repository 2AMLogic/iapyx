| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `X` with `import a::*; import b::*;` when both packages declare `X` | rejects the use as ambiguous | reads the `X` of `a` | reports the use as ambiguous | IEEE 1800-2017 §26.3: a name two wildcard imports supply is illegal to reference. Measured on 2027-01-02. See `tests/elaboration_differential/packages.rs::what_the_references_disagree_on_in_a_package_follows_the_standard`. |
