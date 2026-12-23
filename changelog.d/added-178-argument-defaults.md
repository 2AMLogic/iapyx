- The default value of an input argument of a task or a function is read
  (IEEE 1800 §13.5.4), where it was reported as not elaborated yet. The
  default is lowered once per declaration, in the scope of the subroutine,
  so it names an argument, a variable of the body and the objects of the
  instance as a statement of the body does, and `Argument::default` holds
  it. A call that leaves the argument out passes it: by position, `f(5)`,
  by name, `f(.c(7))`, with an empty argument, `f(, 6)`, an empty named
  argument, `f(1, .b())`, or a comma that ends the list, `f(5, 6,)`. An
  argument with no default that a call leaves out is an error at the call,
  and a comma after a full list gives one argument more than the
  subroutine takes, as both references refuse it. Read as Verilog-2005, a
  default value is a syntax error at the default, as Icarus Verilog
  refuses it where Verilator reads it. A default on an `output`, an
  `inout` or a `ref` argument is still reported as not elaborated yet.
