- A unary operator applied to a unary expression prints its operand in
  parentheses, for every unary operator and at any depth: `q = -(-1);`
  and `q = -(-(-a));`. The tree printed `q = - -1;` and `q = - - -a;`
  before, which Icarus Verilog refuses with a syntax error. A unary
  operator applied to a primary prints as before, as in `a - -1`, `-a[0]`
  and `-{a, b}`.
