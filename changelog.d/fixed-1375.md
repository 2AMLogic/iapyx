- A continuous assignment and a net declaration assignment to or from an
  unpacked array are type checked: a value that is not assignment-compatible
  with the net, such as a packed value or an array of another length or
  element type, is an error at the value, where it was accepted silently
  (IEEE 1800 §6.22.2, §7.6).
- A continuous assignment or net declaration assignment that gives an
  unpacked array its elements in braces now reports an unsupported unpacked
  array concatenation at the braces (IEEE 1800 §10.10). Previously the
  elements were concatenated as bits.
- A select of a packed vector or a concatenation as the target of an
  assignment refuses an unpacked array, and so does an unpacked array net
  given the value of an operator on a hierarchical name.
- A select in the value of either assignment now reports a variable bound
  of a part-select or a second select of a single bit (IEEE 1800 §11.5.1).
