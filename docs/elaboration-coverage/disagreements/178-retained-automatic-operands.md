| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `force s = u.same(a)` where `a` belongs to a block of an automatic task and `u.same` returns its argument | Rejects the automatic operand | Accepts the force in lint | Rejects the reference to `a` after binding the call | IEEE 1800 §6.21. With procedural `assign` both references reject the operand. Measured on 2026-12-28 with the pinned references. Regression in `tests/elaboration_differential/an_automatic_block_variable.rs::the_references_check_the_lifetime_of_assignment_operands`. |
