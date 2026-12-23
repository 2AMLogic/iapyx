- A real constant that overflows to an infinity prints as `1e999`, and a
  time literal that overflows prints in its digits and its unit, which
  Icarus Verilog and Verilator each read as an infinity. The tree printed
  `inf` and `infs`, names neither reference binds, so a design printed from
  the tree did not elaborate. A finite real and a finite time literal print
  as before.
