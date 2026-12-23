- A module type override that names its type through a type parameter of
  the instantiating module may write a parameter assignment on a nested
  class of the path, `child #(.U(T::Inner#(byte)::TD)) u();` in `module m
  #(type T = Outer)`: name resolution gives `U` the type `TD` names in that
  specialization of the class each instantiation of `m` gives `T` (IEEE
  1800-2017 §6.20.3, §8.25.1), where the override was reported as not
  supported yet. An argument that forwards a type parameter of `m` is read
  in each instance of `m`, and the empty `Inner#()` gives the defaults.
  Verilator 5.054 refuses every such path, with `Parameter type pin value
  isn't a type` and an internal error, and reads the same override written
  through the class, where it agrees with the resolver; Icarus Verilog
  13.0 stops at the nested class with a syntax error.
