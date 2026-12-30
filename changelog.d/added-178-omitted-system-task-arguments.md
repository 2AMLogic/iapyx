- Elaboration reads an argument of a system task left out, `$display(a,,b)`,
  and keeps the one after a comma that ends the list, `$display(a,)`, which
  was dropped. Leaving out an operand the callee requires, `$clog2(,)` or `$fdisplay(, "x")`,
  is an error. The suffix of `$timeformat` can be left out, and a constant
  `$sformatf` writes a space for the argument after a comma that ends it.
