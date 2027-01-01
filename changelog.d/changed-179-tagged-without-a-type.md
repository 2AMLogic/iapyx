- A tagged union expression that nothing gives a type is an error of the
  language at the expression (IEEE 1800-2017 §11.9), where it was reported
  as not supported yet: an operand of an arithmetic or a logical operator,
  two tagged operands of a comparison, the selector of a `case` or of
  `inside`, and the operand of a signing, a size or a `const` cast. When
  the operand that would give the type fails, it is reported once and the
  tagged expression beside it reports nothing more.
- An assignment, a cast or a comparison gives each expression of a
  `min:typ:max` that is a tagged union expression its type, beside
  expressions with a type of their own too, as it gives each branch of a
  conditional (§10.8).
- The second branch of a conditional whose condition is a `matches` gives
  the first its union without reading the variables of the pattern
  (§12.6.3).
- An evaluator asked about one tagged union expression with a target and
  then with another or with none no longer answers in the first.
