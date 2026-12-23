- A select in a port of a non-ANSI header is checked against the declaration
  of its object by the rule that checks a select in a module path or a timing
  check, and is reported in the same words. One outside the range is
  ``the port `a[7]` of the header is out of range: `a` is declared `3:0` ``,
  at the select, where a bit select was ``index 7 of the port reference `a`
  is out of range: 3 to 0`` at its index. A reversed part select is
  ``the port `u[0:1]` of the header is reversed: `u` is declared `3:0` (IEEE
  1800 §11.5.1)``. What is refused has not changed.
- `design::Type::select_range` gives the range a select of a value of the
  type reads: the leftmost packed dimension, or the bits of an integer atom
  type.
