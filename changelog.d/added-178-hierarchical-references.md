- A hierarchical name in an expression refers to the object its path leads
  to (IEEE 1364-2005 §12.5 to §12.7; IEEE 1800 §23.6 to §23.9), where each
  was reported as not elaborated yet: `u.x`, `a[1].x`, `g[i-1].q`, `b.v`
  and `t.r` downward, the name of an enclosing module or instance upward,
  another top-level module, and `$root.top.u.x`, which was read as a system
  function without a diagnostic. It is read in continuous assignments,
  statements, event controls, triggers, delays, port and gate connections
  and declaration assignments, as a value and as a target, whichever of the
  name and the object the source declares first. The design holds an
  `ExprKind::Ref` to the object, and `Design::expr_text` writes the path. A
  name no path reaches is an error at the name that is not found, under
  `undeclared`: also an array of instances without an index, an index past
  it, an instance or a block used as a value, a member of a vector, an
  object of an automatic task or function (§6.21) and the external name of a
  generate block written without one (§27.6), which Icarus Verilog 13.0 and
  Verilator 5.054 read. A bound of a part-select, the width of an indexed
  one and a replication count take no hierarchical name (§11.2.1). An output
  port connected to a hierarchical name is no longer reported as unable to
  take the value. A call or a `disable` through a hierarchy, a scope as an
  argument of a system task, a member of a structure, and a hierarchical
  name in the connection of an instance array, of a `ref` port, in a
  `foreach` header or in a specify block are still reported as not
  elaborated yet.
