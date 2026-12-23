- Two loop generate constructs nested over one genvar, `genvar i;` with
  `for (i = 0; i < 2; i = i + 1) begin : g` around
  `for (i = 0; i < 2; i = i + 1) begin : h reg q; end`, are refused by name
  resolution and by elaboration, at the index of the nested loop (IEEE
  1800-2017 §27.4). Each was accepted without a diagnostic. A conditional or
  a generate block between the two loops does not end the nesting, nor does
  the loop around running no iteration, and a loop that declares its genvar
  in its header is refused the same way. A nested loop whose header declares
  a genvar of its own, two loops side by side over one genvar and two nested
  loops over two genvars are read as before. Icarus Verilog 13.0 and
  Verilator 5.054 refuse the nested loops; around a loop of no iteration
  Icarus Verilog accepts the program and iapyx refuses it.
