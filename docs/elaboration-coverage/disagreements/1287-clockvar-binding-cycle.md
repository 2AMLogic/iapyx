| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A clockvar bound after `=` to an expression that reads that clockvar, directly or through the bindings of others | Rejects the clocking block at parse time, so the cycle is not reached. | Stops with an internal error, `circular, but without value`. | Reports one `clocking` error at the read that closes the cycle. | IEEE 1800-2017 §14.5. See `tests/elaboration_differential/clockvar_selects.rs::a_clockvar_binding_that_reads_itself_stops_both_references`. |
