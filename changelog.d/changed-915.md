- A specparam or a specify block written in a generate region nested in
  another generate region of an interface or of a program is now reported as
  declared where it may not be, as one a single region deep already was.
  Nothing reported it before, so a design with one can now fail where it
  elaborated before. Icarus Verilog and Verilator refuse the nesting itself.
- Where a specparam or a specify block may be declared is now checked once,
  with its definition, and lowering no longer repeats a report it had to
  drop. Each message keeps its wording, position, code and section. The
  reports are found in source order, so in an interface or a program a
  misplaced item in the body is found before a later one inside a generate
  block, and an `extern` header before a misplaced item after it. What the
  command prints does not change, as it sorts by position.
