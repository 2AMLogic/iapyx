- Read as Verilog-2005, a default value of an argument of a task or a
  function and a variable declaration assignment in a task, a function or a
  block are now syntax errors wherever they are written, each reported once.
  They were reported only where elaboration reached the declaration, so one
  in a generate branch the design does not take, or in a module no instance
  reaches, was accepted without a diagnostic, and so was an assignment in a
  block of a task or a function no process calls. Icarus Verilog refuses
  each and Verilator reads them. IEEE 1800 still reads every form.
