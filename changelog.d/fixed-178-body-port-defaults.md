- A default value written after a port the body of a task or a function
  declares, `task t; input a = 1;` and `output q = a;` alike, is a syntax
  error at the default, in Verilog-2005 and in SystemVerilog, where iapyx
  read no default and reported nothing at the declaration: the argument
  stood without one, and a call that left it out was refused at the call.
  The grammar of a port declaration of a body gives each port a name and no
  value, and a default is written in the list of the header alone (IEEE
  1364-2005 A.2.4, A.2.5; IEEE 1800-2017 A.2.6, A.2.7, §13.5.3). Icarus
  Verilog 13.0 refuses each such declaration with a syntax error, and
  Verilator reads it and takes no default from it; `docs/elaboration-coverage.md`
  records the disagreement.
