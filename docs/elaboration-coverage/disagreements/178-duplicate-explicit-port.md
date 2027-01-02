| Construct | Icarus Verilog 13.0 | Verilator 5.054 | iapyx | Clause |
|---|---|---|---|---|
| `module top(.A(a), .A(b))` with `input a, b` | Accepts both definitions. | Rejects complex ports. | Reports the second definition of `A`. | IEEE 1800-2017 §23.2.2.1 prohibits a second port definition with the same name. Example 6 covers repeated implicit references to one net. Here each dot defines an external name. Measured on 2027-01-02 by `tests/elaboration_differential/non_ansi_ports.rs::two_explicit_ports_cannot_define_the_same_name`. |
