- A continuous assignment and a net declaration assignment to or from an
  unpacked array are type checked: a value that is not assignment-compatible
  with the net, such as a packed value or an array of another length or
  element type, is an error at the value, where it was accepted silently
  (IEEE 1800 §6.22.2, §7.6).
