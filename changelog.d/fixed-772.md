- A typedef of an array of a class before `::`, as `Via` in `C::Via::TD`
  for `typedef Box#(B) Via[2];`, is reported at the typedef as an array
  type that is no scope, where the name after it was read in the class of
  an element and the path resolved. The class scope resolution operator
  takes a class type (IEEE 1800-2017 §8.23), and an array of class handles
  is not one, whether it is fixed-size, a queue, a dynamic array or an
  associative array, and whether the typedef declares the dimension or is
  a typedef of one that does. The path is reported wherever it is written:
  as the type of a declaration, as the type given to a type parameter, in
  an expression such as the read of a static member `C::Via::s`, and with
  the typedef as its first name or after a package, a class or a type
  parameter. A value declared with such a path has no member of the class
  of an element. The scalar typedef, `typedef Box#(B) Via;`, resolves as
  before. A typedef of an array of another type read after a package or a
  class, `p::nib_t::x` for `typedef logic [3:0] nib_t;`, was reported at
  the name after it and is reported at the typedef, in the same words as
  the others, and one of an array of an enumeration, which was accepted
  there, is reported too. Verilator 5.054 refuses each
  form of the class typedef at the same line and column, except a second
  typedef in a type override, which it refuses at the override; Icarus
  Verilog 13.0 stops at syntax on every form and gives no verdict.
