- A port the body of a task or a function declares when the header lists
  its ports in parentheses is a syntax error at the declaration, in
  Verilog-2005 and in SystemVerilog, whether or not anything calls the
  subroutine and whether or not the design reaches the declaration, as
  in a generate branch it does not take.
  `function [7:0] f(input [3:0] a); input [7:0] b; ...` was accepted and
  `b` dropped without a diagnostic, while a call of `f` in a constant
  expression counted `b` as a second argument. The production with a
  list, which may be empty, is followed by block item declarations alone
  (IEEE 1800-2017 A.2.6, A.2.7). Icarus Verilog 13.0 reports the syntax
  error and Verilator 5.054 adds the port to the list; the standard
  decides. The arguments are now the ones the header lists in a process
  and in a constant expression alike, so a call that gives the body port
  a value, `f(3, 4)` here or `f(1)` after an empty list, is refused for
  its argument count as well.
