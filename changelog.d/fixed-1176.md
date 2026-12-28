- A long chain of selects, `v[0][0]...`, in a procedural assignment, a
  hierarchical nonblocking target, a variable initializer, a port connection,
  an instance-array actual or a timing-check condition can now be elaborated
  or diagnosed without overflowing the stack, and reports what a chain of
  800 selects does. Diagnostics write the text of such a chain without
  recursion.
