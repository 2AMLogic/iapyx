- A system task called where an expression is read, as in `assign q =
  $display(d);`, `if ($display(d))` or the condition of a module path, is
  an error at the call, with the code `call`, in Verilog-2005 and in
  SystemVerilog, where each was read without a diagnostic: a system task is
  a statement and returns no value (IEEE 1364-2005 clause 17; IEEE 1800
  clauses 20 and 21). A system timing check called outside a specify block is
  reported the same way. Called as a statement, with or without its
  parentheses, or as the step of a `for` header, a system task is read as
  before, and so is a system function in an expression. A call that was an
  error stays one: the condition of a timing check and a constant expression
  report it once. Icarus Verilog 13.0 refuses the call in a continuous
  assignment and reads it in a procedural statement without a diagnostic,
  and Verilator 5.054 refuses it with a syntax error; the standard decides.
