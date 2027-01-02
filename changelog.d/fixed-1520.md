- In a constant expression, iapyx now reports a bit-stream cast as
  unsupported where its size depends on a value and the stream fits: a
  cast to a dynamic array, a queue or a struct with a dynamically sized
  member, and a cast from a string or from a streaming concatenation
  whose operands give their size by value. A stream that cannot fit, and
  an associative array as the destination, remain source errors, also
  where the cast is an operand of `?:` or `==` (IEEE 1800-2017 §6.24.3).
