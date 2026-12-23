- A name a task or a function declares twice, in its arguments, its
  parameters or its variables, is reported once, at the later declaration
  with a note at the first, whether a constant expression calls it, a
  process does, both or nothing does, as Icarus Verilog 13.0 and Verilator
  refuse it. A function that both a constant expression and a process
  called reported the name twice, in two wordings, and a constant
  expression alone reported a parameter written before the port of its
  name at the parameter: the constant reader has its own check of a name
  declared twice, which the lowering now answers with its own report. The
  typing layer alone still reports the name in its own words, and a name
  two statements of a body declare twice, in a block or in the header of a
  `foreach`, is its report alone where only a constant expression calls
  the function. A variable declaration written above the port it completes
  is no longer reported as declared twice, and the port is an argument of
  the function, when the type of an argument reads it ahead of the body.
