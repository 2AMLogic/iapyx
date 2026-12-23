- A `fork ... join` or a `fork ... join_any` block in the body of a function
  is now an error at the block, with the code `timing` (IEEE 1800 §13.4),
  where elaboration accepted it without a diagnostic. A `fork ... join_none`
  block of a function may still hold either (IEEE 1800 §13.4.4), and a task
  and a process may hold both. Verilator refuses the block and Icarus Verilog
  reads it. Read as Verilog-2005 the block is read as it was: the rule was
  not checked against IEEE 1364-2005.
