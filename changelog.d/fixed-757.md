- In Verilog-2005, an empty parameter port list in a module header, as in
  `module m #()(); endmodule`, is an error at the `)`, where the parser
  read it without a diagnostic. IEEE 1364-2005 A.1.3
  `module_parameter_port_list` has no empty form; IEEE 1800-2017 A.1.3
  `parameter_port_list` does, so SystemVerilog reads it as before. Verilator
  5.054 accepts it in both languages and Icarus Verilog 13.0 rejects it in
  both, as `docs/syntax.md` records.
