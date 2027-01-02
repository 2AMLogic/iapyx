| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| A variable `logic a` connected to `module leaf(inout x)` by `leaf u(a)`, with `wire a` as a control | rejects the variable and accepts the wire | accepts both | rejects the variable and accepts the wire | An inout connection joins nets (IEEE 1800 §23.3.3). Measured on 2027-01-02 by `tests/elaboration_differential/an_explicit_port_of_an_ansi_header.rs::an_inout_port_requires_a_net_in_the_parent`. |
