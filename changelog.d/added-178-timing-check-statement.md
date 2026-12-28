- A system timing check called as a statement outside a specify block,
  `initial $setup(a, b, 1);` or `$setup;`, is an error at its name with the
  code `timing_check`, where each was read as a statement without a
  diagnostic: in a process, in a task or a function a call reaches, in the
  step of a `for` header, in a named block and in a branch of an `if` or of
  a `fork` block, in Verilog-2005 and in SystemVerilog. A specify block
  alone holds a timing check (IEEE 1364-2005 clause 15; IEEE 1800 §31.2,
  A.7.5.1), and Icarus Verilog 13.0 and Verilator 5.054 refuse each with a
  syntax error.
