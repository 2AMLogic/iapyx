- Elaboration declares an implicit net for an undeclared identifier that is
  an operand of a port connection, of a terminal of a gate or of a
  concatenation a continuous assignment drives (IEEE 1364-2005 §4.5; IEEE
  1800 §6.10): `leaf u(.p(~x));`, `leaf u(.p({x, y}));`, `and g(y, ~a, b);`
  and `assign {x, y} = 2;` were each reported as ``nothing declares `x` ``
  and are read now, as Icarus Verilog 13.0 and Verilator read them. A name
  in the index of a select in a connection, `leaf u(.p(w[i]));`, declares
  its net too, as Verilator reads it and the standard words it. Under
  `` `default_nettype none `` each such name is one error that names the
  directive. A declaration an enclosing scope writes after the
  identifier no longer takes it: a generate block that assigns to `x` above
  the `wire x;` of its module drives an implicit net of its own, which
  `g.x` names, where the assignment drove the net of the module and `g.x`
  was refused.
