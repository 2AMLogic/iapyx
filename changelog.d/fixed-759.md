- A type parameter given a named type with packed dimensions after it, as
  in `child #(.U(rec [1:0])) u();` and `child #(.U(C::TD [1:0])) u();`,
  keeps the dimensions, in a module, an interface, a program and a class
  alike (IEEE 1800-2017 §6.20.3, §7.4.1). A member read through an element
  of a value of the parameter, `a.u.v[0].a`, resolves to the field of the
  struct, where name resolution reported `` `v` is a variable and has no
  member `a` ``; a member the struct lacks is still reported, and so is
  one read before each dimension is indexed, `u.v.a`, which was read
  without a diagnostic. Verilator 5.054 reads the element as name
  resolution now does, and so does Icarus Verilog 13.0 where the type is
  not named through a class, which it does not read;
  `docs/name-resolution-coverage.md` records the probes.
