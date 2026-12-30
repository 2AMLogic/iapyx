- Name resolution reads an element of an instance array through a virtual
  interface, `vo.sub[0].x`, which it reported as unavailable in the static
  instance tree; a missing or an extra index and a range select before a
  member are reported (IEEE 1800 §25.9). The index is not yet compared with
  the bounds of the array.
