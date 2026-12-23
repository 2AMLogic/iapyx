- Read as Verilog-2005, a declaration in a block without a name is now a
  syntax error wherever the block is written, reported once for each block.
  It was reported only where elaboration lowered the block, so one in a
  generate branch the design does not take, in a module no instance
  reaches, or in a task or a function no process calls was accepted without
  a diagnostic. Icarus Verilog refuses each and Verilator reads them. IEEE
  1800 still reads every form.
