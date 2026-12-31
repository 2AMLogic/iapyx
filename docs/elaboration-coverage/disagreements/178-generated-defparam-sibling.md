| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A loop that an override creates holds `defparam g[1].w.P=4` in a block inside iteration 0. | In both languages, `g[1].w.P` is 4. | Rejects the indexed target as unsupported. | Ignores the statement: `g[1].w.P` stays 0. | IEEE 1364-2005 §12.2.1: a `defparam` in or under a generate block instance does not change a parameter outside that hierarchy. The regression is `tests/elaboration_differential/generated_defparams.rs::a_newly_generated_defparam_does_not_reach_a_sibling_iteration`. |
