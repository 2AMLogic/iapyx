- A typedef with a dimension after its name, an unpacked array type, is read
  (IEEE 1800-2017 §6.18, §7.4.2), where it was reported as not elaborated
  yet: `typedef logic [W-1:0] mem_t [0:D-1];` in the body of a module or in a
  generate block, with its bounds read in each instance and each block. The
  type is the type of a variable, a net, a port declared in the body, the
  result, an argument and a variable of a task or a function, a parameter,
  which is an array parameter of its dimensions, and the value of a type
  parameter. A dimension a declaration or another typedef writes stands
  before the dimensions of the type named, `mem_t ba [7:4];`, as Verilator
  reads it and Icarus Verilog does not. A range after the name of an
  unpacked array type is an error, as both references refuse it. A typedef
  of a dynamic array, a queue or an associative array is still reported as
  not elaborated yet.
