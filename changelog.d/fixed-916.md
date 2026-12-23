- A delay value written as a conditional, `#(r ? 1 : 2, 3)`, or in
  SystemVerilog as `->` or `<->`, is now read without parentheses around it
  wherever a delay is written. Elaboration dropped it from a list of values
  without a diagnostic, and refused it as the only value.
