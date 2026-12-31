- Unnamed generate blocks now avoid names reserved by escaped declarations.
  A local wire declared as `\middle` also hides an enclosing module named
  `middle` when resolving a `defparam` target.
