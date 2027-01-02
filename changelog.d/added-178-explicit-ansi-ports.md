- An ANSI-style port named apart from its object, `input .LO(r[3:0])`, is
  elaborated: it binds the net or the variable the body declares, a constant
  select of it or a concatenation, in each instance (IEEE 1800 §23.2.2.1/2).
  It was reported as not elaborated yet.
- A port with an empty pair of parentheses, `.E()` or `input .E()`, is
  elaborated and connects to nothing inside the module.
