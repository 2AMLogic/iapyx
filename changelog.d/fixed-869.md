- After a missing `endfunction`, `endgenerate`, generate block `end` or
  `endspecify` inside a module, the parser now reads following packages,
  primitives and configurations as separate top-level declarations. Adding
  more of them no longer produces more errors. In SystemVerilog, a program
  declaration directly inside a generate region now produces a syntax error.
