- The rules of the body of a task or a function that need neither a type
  nor a scope are decided once, for elaboration and for the
  constant-function reader, where each held a copy of its own (IEEE 1800
  §12.8, §12.7.3, §13.4, §13.4.1). A function only a constant expression
  calls now refuses a `break` and a `continue` outside a loop and a
  `return` without a value, and one only a process calls now refuses a
  delay control, an event control and a `wait`, as Icarus Verilog 13.0 and
  Verilator 5.054 refuse each; each reader keeps its words and reports
  where the statement stands. A control inside a `fork ... join_none`
  block of a function a process calls is read, as IEEE 1800 §13.4.4
  gives.
