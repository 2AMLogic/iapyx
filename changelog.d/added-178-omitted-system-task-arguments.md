- Elaboration reads an argument of a system task left out, `$display(a,,b)`,
  and keeps the one after a comma that ends the list, `$display(a,)`, which
  was dropped. A system function with an argument left out is an error.
