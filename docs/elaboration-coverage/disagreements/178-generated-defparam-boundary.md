| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A block that an override creates holds `defparam w.P=3`, where `w` is an instance outside the block. | In both languages, `w.P` stays 0. | Applies it: `w.P` is 3. | Matches Icarus in both languages. | IEEE 1364-2005 §12.2.1: a `defparam` in or under a generate block instance or an array of instances does not change a parameter outside that hierarchy. The regression is `tests/elaboration_differential/generated_defparams.rs::a_newly_generated_defparam_does_not_leave_its_hierarchy`. |
