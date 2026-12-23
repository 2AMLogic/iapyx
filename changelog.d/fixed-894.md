- A `const ref` port declared in the body of a task or a function, as in
  `const ref int r;`, is read as a port, with and without an attribute
  instance before it, and the declarations after it are read too. It was
  read as a variable declaration instead, which reported `expected a data
  type` at `ref` and lost the declarations after it. The grammar gives the
  port of a body the direction `const ref` (IEEE 1800-2017 A.2.7). Icarus
  Verilog 13.0 reports a syntax error and Verilator 5.054 reads it; the
  standard decides. In a `begin`/`end` block, which declares no port, the
  line is still an error.
