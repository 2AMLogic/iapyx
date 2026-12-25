- A comma before the `)` that closes a parameter port list, as in
  `module m #(parameter N = 2,)();`, is a syntax error at the `)`, where
  the parser read the header without a diagnostic in Verilog-2005 and in
  SystemVerilog. The list has a comma between two elements and none after
  the last (IEEE 1364-2005 A.1.3 `module_parameter_port_list`, IEEE
  1800-2017 A.1.3 `parameter_port_list`), in the header of a module, an
  interface, a program and a class alike. Every list with a comma between
  its elements parses as before. Icarus Verilog 13.0 and Verilator 5.054
  refuse the comma in a module header in both languages and in an interface
  and a class header.
