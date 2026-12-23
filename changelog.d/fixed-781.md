- A hierarchical name written before a `bind` directive reads the instance
  the directive binds as one written after it does (IEEE 1800-2017 §23.6,
  §23.11). In `m a(); initial $display(a.u.v.c); bind m child
  #(.U(p::t_t)) u();` the member `c` resolves to the field of the struct
  the directive gives the type parameter `U`, where name resolution
  reported `` `v` is a variable and has no member `c` `` unless the
  directive came first. The same holds where the directive names a target
  instance, `bind a child #(.U(p::t_t)) u();`, where another module writes
  it, and where the type is named through a type parameter of the target
  or written in place. Verilator reads the form that names a target scope
  in either order; `docs/name-resolution-coverage.md` records the probe.
