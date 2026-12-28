- A constant function returns a string, an unpacked struct or an array of
  any kind, a fixed-size unpacked array, a dynamic array, a queue and an
  associative array (IEEE 1800-2017 §13.4, §13.4.1; §6.16, §6.8, §7.4 to
  §7.10), where its return type was refused: `return expression;` converts
  to the return type, the variable of the function's name has that type,
  and a member, an element, a method or a select after the call reads the
  value as a constant's does, `greet(3).len()`, `mk(7).a` and `arr(10)[2]`.
  The call is typed where no value is read and checked where it is not
  taken. Verilator 5.054 reads each at run time; Icarus Verilog 13.0 aborts
  on a function that returns a string.
