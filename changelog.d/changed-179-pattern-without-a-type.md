- An assignment pattern that no assignment-like context gives a type is an
  error of the language at the pattern (IEEE 1800-2017 §10.9, §10.8), where
  it was reported as not supported yet: the value of a parameter written
  without a type, an operand of an operator or of a comparison, the
  argument of a system function, a condition and the operand of a cast.
  Writing the type before it, `T'{...}`, gives it one.
- An assignment pattern for a union is an error at the pattern, where it
  was reported as not supported yet: a pattern gives values to the elements
  of an array or to the members of a structure (§10.9.1, §10.9.2).
