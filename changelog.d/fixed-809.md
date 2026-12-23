- A field, a union member or an enum name declared twice in a type written
  in place as the argument of a class type parameter is reported when a
  class extends or implements a typedef of that specialization (IEEE
  1800-2017 §7.2, §6.19, §8.26). For
  `typedef C#(struct packed {int z; int z;}) td_t;` name resolution
  reported the second `z` only while no class named `td_t` as its base:
  with `class D extends td_t;` the program resolved with no diagnostic,
  and the report that the range of `enum {Z[2]}` is not expanded was lost
  the same way. Each is now reported once, where it is declared, however
  many classes extend the typedef, through a chain of typedefs and for a
  typedef declared in a module or in a class. Verilator 5.054 refuses the
  duplicates at the same line and column; `docs/name-resolution-coverage.md`
  records the probe.
