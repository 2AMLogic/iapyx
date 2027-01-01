- A `typedef` of the body of a module or of a generate block is read (IEEE
  1800-2017 §6.18), where it was reported as not elaborated yet. It names a
  type a type parameter takes: a vector, an integer atom type, a real type or
  `string`, or the name of a type parameter or of another typedef. The type
  is read once in each instance and once in each generate block, where the
  typedef stands, so a bound that names a parameter or a genvar follows the
  instance and the iteration. It is the type of a parameter, a variable, a
  net, a port declared in the body, the result and an argument of a function
  or a task, the target of a cast, the operand of `$bits` and the value of a
  type parameter. A typedef holds no object of the design. An override or
  a defparam that targets it is an error, as is a second declaration of
  its name in the same scope. Uses before the declaration are errors,
  including in casts and `$bits`. When a generate block declares the same
  type name as an outer scope, elaboration rejects early references as
  Verilator does. Icarus Verilog uses the outer type until the inner
  declaration. A forward typedef, a typedef of an unpacked array type,
  of a struct, a union or an enum, of a named type with a range after it,
  and a typedef of the compilation unit, a package, a block or a subroutine
  are still reported as not elaborated yet.
