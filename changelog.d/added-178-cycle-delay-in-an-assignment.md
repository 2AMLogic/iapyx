- A cycle delay written inside a nonblocking assignment is held as the
  timing control of the drive of a signal of a clocking block (IEEE 1800
  §14.16), `cb.q <= ##2 y;`, where it was reported as not elaborated
  yet: `TimingControl::Cycle` holds the count, lowered in the scope the
  assignment stands in, and the drive needs no default clocking block.
  Inside any other assignment, a concatenation, a variable of the module
  or a hierarchical name that leads to any other object, the delay is an
  error at the `##` with the code `clocking`, as Verilator refuses it.
  In a function, a cycle-delayed drive reports a `timing` error unless
  it appears in a `fork ... join_none` branch (IEEE 1800 §13.4, §13.4.4).
- In a `final` procedure, a cycle delay on a statement (`final ##1;`)
  or on a clocking drive (`final cb.q <= ##2 1;`) reports a `timing`
  error at `##`, including inside `fork ... join_none` (IEEE 1800 §9.2.3).
