- A task or a function declared in a module is held in the design (IEEE
  1364-2005 clause 10; IEEE 1800 clause 13): its name in the scope of the
  module, its arguments, the variable a function returns its result
  through and the variables of its body in a scope of its own, and the
  body a call reaches, lowered as a process is. A call in an expression or
  as a statement names the subroutine, a named argument binds to the
  argument of its name, and the actuals are held in the order the
  declaration lists them. A call that does not fit is an error at the
  call, `return` is held in the body it stands in and is an error
  elsewhere, and read as Verilog-2005 a function called as a statement is
  an error, as Icarus Verilog refuses it. A function only a constant
  expression calls is read by the constant evaluator alone and keeps its
  body out of the design.
