- An argument of a task or a function that writes only its name takes the
  type of the argument before it in every form (IEEE 1800-2017 §13.3,
  §13.4). Read as Verilog-2005, the `b` of `function [15:0] f(input [7:0] a,
  b);` was one bit wide, and so was a name after an attribute instance in
  either language, `f(input byte a, (* keep *) b)`; neither was reported.
  Icarus Verilog 13.0 and Verilator 5.054 give the first its eight bits,
  and Verilator the second, which Icarus Verilog refuses.
- The first argument of a header may write only its name, as in SystemVerilog
  `function int f(a, b);`, and is an `input` of type `logic`. It was
  reported as not elaborated yet.
