- A terminal of a gate or of a user-defined primitive that is an unpacked
  array, a whole array, a word with a dimension left or a slice, is an error
  at the terminal and the terminal is left unconnected, in a single instance
  as in an array, in Verilog-2005 as in SystemVerilog: ``a terminal of the
  gate `buf` takes a value with no unpacked dimension, and `words` has
  `[1:0]` (IEEE 1800 §28.3.6)``. A single instance read it silently, and an
  array reported it as not elaborated yet. Icarus Verilog 13.0 and Verilator
  refuse a whole array at a one-bit terminal; a word with a dimension left, a
  slice of constant bounds and a whole array as an inner input Verilator
  reads by cutting the bits to the terminal, where Icarus Verilog refuses,
  and `docs/elaboration-coverage.md` records it.
