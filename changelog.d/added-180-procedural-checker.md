- A checker instantiated in procedural code (IEEE 1800 §17.3) is parsed and
  resolved, where it was reported as a syntax error. One outside an initial or
  an always procedure, in a fork-join block or in a procedure of a checker is
  reported. Elaboration does not build it yet and says so at the statement.
