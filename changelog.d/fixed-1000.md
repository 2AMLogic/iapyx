- The upward search of a hierarchical name now stops once the path has
  reached a structure, a union, a class or a covergroup, wherever the path
  fails after it (IEEE 1800-2017 §23.8 b)). A `user` instantiated in `mid`
  that reads `s.h.a.mp.P`, where the nearest `s` has a class handle `h`
  whose virtual interface `a` has a modport `mp` without `P`, and `top` has
  an `s` whose `h`, `a` and `mp` are instances that reach a `P`, was read
  from the `s` of `top`; it is now reported at `P` from the nearest `s`, as
  it was when the path failed in the object itself. The same holds when the
  name read after the virtual interface is a function or a generate block
  of the interface. Verilator 5.054 refuses the modport at `P` as well;
  Icarus Verilog 13.0 reads no virtual interface property of a class.
