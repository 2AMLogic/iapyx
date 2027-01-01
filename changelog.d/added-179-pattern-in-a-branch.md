- An assignment pattern in a branch of a conditional or in a corner of a
  `min:typ:max` takes the type of the target around it (IEEE 1800-2017
  §10.8, §10.9), as a pattern at the top of the right-hand side does:
  `localparam int A[2] = W ? '{1, 2} : '{3, 4};` is read, in a typed
  parameter, an instance override and a `defparam`, as the value of an
  entry of another pattern, and in a constant function in an assignment,
  an initializer, a `return` and an argument.
