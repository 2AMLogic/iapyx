| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `for (int i = 0; i < 1; i++) i <= #3 7;` in a static module process | Accepts the scheduled write | Rejects the automatic target | Rejects the automatic target | IEEE 1800 §6.21, §12.7.1. When the loop is inside an automatic task, both references reject it. Measured on 2026-12-28 with the pinned references. Regression in `tests/elaboration_differential/an_automatic_block_variable.rs::the_references_check_the_lifetime_of_assignment_operands`. |
