- A number written after the name of a module, an interface or a program
  without parentheses, `sub #5 u1 (a);`, is the first ordered parameter
  value of each instance, as `sub #(5) u1 (a);` writes it, and a real
  rounds to an integer parameter. Icarus Verilog and Verilator read it so;
  it was reported as not elaborated yet. A `min:typ:max` in parentheses,
  `sub #(1:2:3) u1 (a);`, which both refuse, is an error of the language
  now and no longer a construct not read yet. A name or a time literal
  without parentheses, `sub #W u1 (a);` and `sub #1ns u1 (a);`, which
  Icarus Verilog refuses and Verilator reads, is an error that says to
  write `#(W)`.
