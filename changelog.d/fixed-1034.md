- A loop generate construct reads an escaped identifier and the plain
  spelling of the same name as one genvar (IEEE 1800-2017 §5.6.1), in its
  initialization, its condition and its step, for a genvar declared before
  it under either spelling and for one its header declares, and in the
  block of the loop, where the index is read under either spelling:
  `genvar i;` with `for (\i = 0; i < 2; i = i + 1) begin : g reg q; end` is
  read as `for (i = 0; i < 2; i = i + 1)`, `genvar \i ;` declares the
  genvar that `i` names in a loop over `i`, and the header
  `genvar \i = 0` declares it too. Each was refused: the step as assigning
  another variable, the index as no genvar or, as a range bound of the
  block, as a name the scope does not know. Two nested loop generate
  constructs over one genvar are refused when either spells it escaped
  (IEEE 1800-2017 §27.4), as they are spelled plain. An escaped identifier
  that is no simple one, `\a+b `, is a name of its own, as before. Icarus
  Verilog 13.0 and Verilator 5.054 read each program as elaboration does
  and refuse the nested loops.
