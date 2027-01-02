- A concatenation on the left-hand side of an assignment in a constant
  function is read (IEEE 1364-2005 §9.2, Annex A.8.5; IEEE 1800-2017
  §10.4.1, §11.4.12): `{c, s} = a + b;` gives the value out among its
  operands, the first taking the most significant bits, in Verilog-2005 and
  in SystemVerilog, where it was reported as not supported. The operands
  are variables of the function, its name, selects, elements and members of
  them, and concatenations of these; an assignment operator, `++` and `--`
  take one too. An operand that names no variable, or one of a type that is
  not integral, is one error at the operand, in a branch that is not taken
  too.
