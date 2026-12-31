- **`const ref` arguments elaborate** (#178, IEEE 1800 §13.5.2). A write to
  one, or passing it to a `ref` argument that is not `const`, is an error. The
  actual of any `ref` argument is now checked too: a parameter, a specparam, a
  net or a variable of a type that is not equivalent is an error. A subroutine
  with reference arguments must have automatic lifetime. A
  `fork ... join_any` or `join_none` block that uses a reference argument,
  outside the initializers of its own variables, is an error (§9.3.2).
