- A typedef of an array of a class named by an `extends` or an
  `implements` clause, as `Via` in `class D extends Via;` for
  `typedef K Via[2];`, is reported at the clause as no class, in the words
  of a typedef of any other type that is none, where the class of an
  element was read as the base and `D` had the members of `K`. The clause
  takes a class type (IEEE 1800-2017 §8.13, §8.26.2, A.1.2), and an array
  of class handles is not one (§7.4), whether it is fixed-size, a queue, a
  dynamic array or an associative array, whether the typedef the clause
  names declares the dimension or a typedef on the way from it to the
  class does, and whether the typedef is named by its simple name or
  through a class, a package or a specialization. The clause gives the
  class no base, so a member of the class of an element read through it,
  `d.k`, is reported too; an interface class that extends such a typedef is
  reported the same way. The scalar typedef, `typedef K Via;`, names the
  class as before, and the array typedef is the type of a declaration as
  before. Verilator 5.054 refuses each array form at the typedef in the
  clause and accepts each scalar one. Icarus Verilog 13.0 agrees for a
  typedef of a class without parameters named by its simple name; it reads
  no typedef named through a class or a package, no parameterized class
  and no interface class, so there it refuses the scalar as it refuses the
  array and gives no verdict.
