- A range written after the name of a type makes a packed array of the type
  (IEEE 1800-2017 §7.4.1), where it was reported as not elaborated yet:
  `typedef word_t [1:0] pair_t;`, `word_t [1:0] x;` for a variable, a net, a
  port, and the result, an argument and a variable of a task or a function,
  `localparam word_t [1:0] P = -1;`, and the value of a type parameter, in
  its declaration and in the override of an instance, `#(.T(word_t [1:0]))`.
  The name is a typedef or a type parameter of the scope, and the range
  stands before the dimensions of the type it names, with bounds read in
  each instance and each generate block. A range after a `real` or a
  `string` type is an error, as Icarus Verilog refuses it and Verilator does
  not, and so is a size in brackets, `word_t [2] x;`, as Verilator refuses it
  and Icarus Verilog does not. A packed array of a signed type,
  `typedef logic signed [3:0] s_t; s_t [1:0] x;`, and a type named through a
  scope are still reported as not elaborated yet.
