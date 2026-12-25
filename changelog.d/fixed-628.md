- A statement that opens with `(` and assigns, such as `(v).a = 1;`,
  `(make()).x = 1;` or `(a) = 1;`, is reported once, at its `(`, by a
  diagnostic that names the form. One error node covers the whole
  statement. Surrounding statements and an enclosing `else`
  keep their places in the syntax tree. Annex A excludes a plain parenthesized
  assignment target (IEEE 1800-2017 A.6.2, A.8.5), and both references
  reject it.
