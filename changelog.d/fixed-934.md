- A `case` generate construct selects the arm the same `case` selects in a
  constant function. The selector and the items are read at the width of the
  longest of them, and as unsigned when one is unsigned (IEEE 1800-2017
  §12.5), where each was read on its own: `case (A + B) 8'h10: ...` lost the
  carry of two 4-bit parameters and took the `default`.
- A constant function runs a `case`, a `casez` or a `casex` with a real among
  its expressions, which compare as reals. The real was reported as an error.
- An `x` or a `z` bit beside a string in a `case` of a constant function
  matches no character; it was read as 0. `casez` and `casex` pass over the
  bits that are do-not-cares to them, beside a string too.
- A `case` generate construct that holds a string and a real, or an unpacked
  array, reports it whichever item matches. It was reported only when the
  search for a match reached it.
