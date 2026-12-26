- The typing layer opens the grouping parentheses of an expression once to
  read an assignment pattern or a sized `new` at its top. Value evaluation,
  the type-only check of an initializer and elaboration's width-context
  reader each walked the expression twice, once for the pattern and once for
  the `new`; the depth that each pair of parentheses and the construct
  charge is now kept in that one place, and no value, type or diagnostic
  changes. A typed call argument, a formal default and the entry of a
  pattern still read a pattern alone, and a `new` in an argument of a call
  is still reported as unsupported where it is written.
