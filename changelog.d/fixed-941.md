- The upward search of the first name of a hierarchical name goes on
  through the enclosing scopes until every name of the path is matched
  (IEEE 1800-2017 §23.8 b), c)). A `user` instantiated in `mid` that reads
  `s.x`, where `mid` has an `s` without `x` and `top` one with it, was
  refused with ``error: `x` is not declared in `s` (s.x)``; it now reads
  the `x` of `top.s`. A scope that has the first name and not the rest of
  the path does not end the search, nor does a net or a variable of the
  name, nor an index of an instance array that selects no element of the
  nearest one. A path that reaches a structure, a union, a class or a
  covergroup after its first name goes no further up, and a path that no
  enclosing scope completes is still reported where the nearest scope
  fails. Icarus Verilog 13.0 and Verilator 5.054 stop at the first scope
  that has the name and refuse `s.x`; the standard decides, and
  `docs/name-resolution-coverage.md` records what each reference reads.
