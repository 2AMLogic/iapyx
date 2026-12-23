- An instance of a user-defined primitive with a drive strength and fewer
  than two terminals, `p (strong0, strong1) u1 (o);` and
  `p (strong0, strong1) (o);`, is reported by the parser once, at the `(`
  of its terminals, and the item after it is still read (IEEE 1364-2005
  and IEEE 1800-2017 Annex A `udp_instance`); each was accepted without a
  diagnostic. Where the design declares the name a module, elaboration
  reports the strength alone, as before. The terminals are counted only under a drive strength, which
  a module instance cannot carry, since a bare `#` may be a module's
  parameter values: `sub #1 u1 (a);` and `sub #(1:2:3) u1 (a);` parse as
  before, as does `assert #0 (a != 0);` read as Verilog-2005. Read as
  Verilog-2005, Icarus Verilog 13.0 parses `p #1 u1 (o);` and refuses it at
  elaboration, and Verilator 5.054 reads it with a `PINMISSING` warning;
  both refuse a drive strength with a syntax error, whatever the number of
  terminals.
