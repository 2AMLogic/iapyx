- **`const ref` arguments elaborate** (#178, IEEE 1800 §13.5.2). A write to
  one, or passing it to a `ref` argument that is not `const`, is an error. The
  actual of any `ref` argument is now checked too: a parameter, a specparam, a
  net or a variable of a type that is not equivalent is an error. A subroutine
  with reference arguments must have automatic lifetime.
