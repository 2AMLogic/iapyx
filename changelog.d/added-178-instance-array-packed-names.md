- A multidimensional packed name, read whole, is read as the actual of an
  instance array, where it was reported as not elaborated yet while a
  select of it naming every element was read: `m u[1:0] (.b(p), .z(q))` for
  `reg [2:0][1:0] p` binds as `(.b(p[2:0]))` does. As wide as the port
  times the elements it is split between them, each element taking a
  select of its elements by their declared indices, and a share that
  crosses an element a concatenation of the parts, as the references split
  it (IEEE 1800 §7.4.1, §11.5.1, §23.3.3, §28.3.6). Inside a concatenation
  and inside a replication each part's share is its own, and as the output
  of a gate array the name connects to its elements in order. An unpacked
  array read whole is still refused, as both references refuse it.
