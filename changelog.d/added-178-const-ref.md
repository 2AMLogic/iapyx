- **`const ref` arguments elaborate** (#178, IEEE 1800 §13.5.2). A write to
  one, or passing it to a `ref` argument that is not `const`, is an error. A
  parameter or a specparam as the actual of any `ref` argument is now an error
  too.
