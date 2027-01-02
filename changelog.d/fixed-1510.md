- The header of a `for` reads a second declaration whose type is a name:
  `for (int i = 0, word_t k = 2; ...)`, and likewise `pkg::t`, a
  specialized class type, `type(...)`, a struct, a union or an enum after a
  comma, with or without `var` (IEEE 1800-2017 §12.7.1, Annex A.6.8). The
  type was read as a variable of the declaration before it, and the name
  after it was a syntax error. `type(...)`, a struct, a union and an enum
  also start the first declaration now. A declaration after an assignment,
  `for (i = 0, word_t k = 2; ...)`, is one error where the declaration
  starts, where it was several. A dimension after the name of a variable
  in the header, `for (int a[2] = b; ...)`, is an error, as Annex A.6.8
  derives none: it was accepted.
- A variable of a `for` header without an initializer, `for (int i; ...)`,
  is an error wherever the loop stands. It was accepted in a constant
  function, where the variable started at the default of its type, and in a
  generate branch that is not taken.
- A file with many selects or dimensions that nothing closes is read in
  time linear in its length: looking past the brackets started over at
  each token.
