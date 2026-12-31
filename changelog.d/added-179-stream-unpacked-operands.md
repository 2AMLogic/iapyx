- A constant streaming concatenation takes an unpacked array or struct of a
  fixed size as an operand, element by element from the left bound and member
  by member. For example, with `localparam byte A[2] = '{8'h12, 8'h34}`,
  `{<< byte {A}}` evaluates to `16'h3412` (IEEE 1800-2017 §11.4.14.1, #179).
  Strings and arrays of a variable size are still reported as unsupported.
- A constant stream assigned to a wider target is now left-justified and
  filled with zeros on the right
  (IEEE 1800-2017 §11.4.14, #179).
