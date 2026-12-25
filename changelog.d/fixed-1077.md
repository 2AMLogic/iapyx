- A part select whose bounds run against the direction of the declaration,
  `a[1:2]` of `input [3:0] a`, is refused where the statement can run in
  every position it is lowered in, not only in the value of a procedural
  assignment: as the value or the target of a continuous assignment, as
  the assignment of a net declaration, as the target of a procedural
  assignment, in a port connection, in an event control, as a task
  argument, as a condition, as the expression of a `case` and as a system
  task argument, each with one error at the select, as Icarus Verilog 13.0
  refuses each. A select of a statement that cannot run is still read
  there, as a target and as an index too. A select after a concatenation
  or after a replication is refused as a constant expression refuses it.
  Verilator reads every form, warning `SELRANGE`. A part select with a
  bound that is not constant is refused in the value of an assignment
  alone, as before.
