- A scope of the design is read as the argument of a system task whose
  syntax gives it a module, where each was reported as not elaborated yet:
  `$printtimescale(u)`, `$dumpvars(0, top.u)` after its levels,
  `$dumpports(u, top.v, "p.dump")` before its file and
  `$sdf_annotate("a.sdf", u)` in the place of the module instance (IEEE
  1364-2005 §17.1.1.2, §17.3.1; IEEE 1800 §20.4.1, §21.7.1.2, §21.7.3.1,
  §32.9). The design holds the instance, or the scope of a block, a
  generate block or a task, that the argument names, `ExprKind::Scope`, by
  the search a hierarchical name goes through (§23.6, §23.8), with one
  index after the name selecting an element of an instance array, and
  `Design::expr_text` writes the path. A name that is no scope of the
  design is an error at the name. Where a system task reads an expression,
  a scope is an error at the name, `` `u` names an instance and cannot be
  used as a value ``, as Verilator 5.054 refuses it, `$display(u)` and the
  levels of `$dumpvars` among them, and so is a module named as a value,
  `assign y = top;`, which was reported as not elaborated yet. Which
  variables a dump writes for a scope and its levels is the kernel's.
