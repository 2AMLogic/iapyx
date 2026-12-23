- Verilog-2005 and SystemVerilog tasks and functions accept ports interleaved
  with body declarations. A port range uses preceding local parameters and
  variable types, including in constant function calls. For example, a body
  parameter `N = 4` gives a following `input [N-1:0] a` four bits even
  when the enclosing module declares `N = 2`.
