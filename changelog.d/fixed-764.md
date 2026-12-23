- The override an instance records for a named parameter override,
  `Override::value`, is what its parentheses hold, as it is for a
  positional one, where it was the first expression found anywhere below
  them. A data type with an expression below it records none, as
  `#(bit [3:0])` and `.T(int)` do (IEEE 1800-2017 §6.20.3, §23.10):
  `.T(bit [3:0])` recorded the bound `3` of its packed dimension, and a
  struct with a dimensioned member, an enumeration with a base type and a
  specialized class type, `.T(C#(8))`, recorded an expression of theirs
  the same way. A conditional, `.W(P ? A : B)`, is recorded whole, where
  only the operand after its `?` was, and an implication `->` or an
  equivalence `<->` whole, where only its left operand was. The value and
  the type on the instantiated parameter were right before and are
  unchanged. A name that the bound of such a dimension does not know,
  `.T(bit [Q:0])`, is reported once, where it was reported twice at the
  same place.
