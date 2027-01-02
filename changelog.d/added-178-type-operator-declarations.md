- A declaration whose data type is the type operator, `var type(a) v` and
  `wire type(a[0]) w`, is read (IEEE 1800-2017 §6.23), where it was reported
  as not elaborated yet: the type of the operand as the typing layer reads
  it, as a typedef's data type is, once in each instance and each generate
  block, for a variable, a net, a port of the header and one declared in the
  body, the result and an argument of a task or a function and a variable of
  a block. A dimension after the name stands before the unpacked dimensions
  of the type. A variable declared by the operator writes `var`, and the
  operator takes no packed dimension: each is an error where it stands.
  Icarus Verilog 13.0 refuses the operator with a syntax error wherever it
  is written; Verilator 5.054 reads it, and reads a variable without `var`
  too.
