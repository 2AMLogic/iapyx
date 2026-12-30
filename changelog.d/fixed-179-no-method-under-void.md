- A path cast to `void` that names no method, such as `void'(x.len);` for an
  `int`, is an error at the name in a constant function, as `x.len;` is. It
  was accepted in a statement that does not run and reported as not supported
  in one that runs.
