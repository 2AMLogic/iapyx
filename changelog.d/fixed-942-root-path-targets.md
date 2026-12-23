- A hierarchical name that starts at `$root` is read as the target of a
  write in SystemVerilog (IEEE 1800-2017 A.9.3, A.8.5): `assign
  $root.top.u.w = 1;`, `$root.top.u.x = 1;` and `<=`, `force`, `release`, a
  procedural `assign` and `deassign`, a concatenation, a select, `+=`, `++`
  and `--`, the event of `->` and `->>`, `disable`, the task of a call,
  `$root.top.u.t(3);`, and the initialization of a `for` header. Each was a
  syntax error, as the `$` of `$root` made the statement a system task
  enable. Each name refers to the object of the instance its path leads to;
  a task called and a block disabled through it are still not elaborated
  yet, as through any hierarchy. Read as Verilog-2005 each stays a syntax
  error. Verilator 5.054 reads every form but the `for` header, which it
  refuses with a path that starts with an identifier too; Icarus Verilog
  13.0 has no `$root` and refuses each. A `defparam` whose target starts at
  `$root` parses and is reported as not elaborated yet until its target is
  resolved (#1019).
