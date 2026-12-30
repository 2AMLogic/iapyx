- Elaboration reads an argument of a system task left out, `$display(a,,b)`,
  and keeps the one after a comma that ends the list, `$display(a,)`, which
  was dropped. Leaving out an operand the callee requires, `$clog2(,)` or `$fdisplay(, "x")`,
  is an error.
