- A type that is no class given to a type parameter of a class header that
  the `extends` clause of the class names, `class D #(type T = Via) extends
  T;` for `typedef K Via[2];`, is reported in each specialization of the
  class the design uses (IEEE 1800-2017 §8.25, §8.13), at the parameter in
  the clause as
  `` `T` is given an array type, which is not a class and cannot be extended ``,
  where nothing was reported. The array may be fixed-size, a queue, a
  dynamic array or an associative array (§7.4), and a built-in type given to
  the parameter, `type T = int`, is reported the same way, naming the type.
  The type may be the default of the parameter or the assignment at a use,
  and it is read where the class is used: through a generic class that
  forwards its own parameter, by the clause of a derived class, through a
  package, as a type argument and in a module instance. A specialization
  that gives a class is not reported, and a class no specialization of which
  is used is not read. The clause gives the class no base there, so a member
  of the class of an element is reported as before. An interface class given
  to the parameter is not reported. Verilator 5.054 refuses each such program
  at the argument that gives the type and elaborates the ones that give a
  class; Icarus Verilog 13.0 stops at the parameterized class header with a
  syntax error, the legal programs included.
