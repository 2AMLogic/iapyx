- An ANSI-style port named apart from its object, `input .LO(r[3:0])`, is
  elaborated: it binds the net or the variable the body declares, a constant
  select of it or a concatenation, in each instance (IEEE 1800 §23.2.2.1/2).
  Input connections to a variable or `uwire` must drive disjoint bits.
  An `inout` connection requires a net on both sides. SDF path entries
  use the direction and selected bits of the named port.
- A port written `.E()` or `input .E()` connects to nothing inside the
  module. An empty `ref .E()` is reported as unsupported.
