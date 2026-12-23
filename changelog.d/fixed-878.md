- An attribute instance before a declaration at the start of a task, a
  function or a named block is read as the declaration's own, in
  Verilog-2005 and in SystemVerilog. `(* keep *) reg [7:0] x;` in a
  function body, `(* keep *) input [7:0] a;` in the body of a function or
  a task and `(* keep *) integer i;` in a named block were each refused
  with ``expected a statement, found `reg` ``, as if the instance opened a
  statement, and the declaration was lost. The grammar gives the port of a
  body and each block item declaration an `attribute_instance` (IEEE
  1364-2005 A.2.6, A.2.7, A.2.8; IEEE 1800-2017 A.2.6, A.2.7, A.2.8).
  Icarus Verilog 13.0 reports the syntax error and Verilator 5.054 reads
  each form; the standard decides. The declaration now declares what it
  names, the instance is dropped, and an instance before the first
  statement of a body still belongs to the statement.
