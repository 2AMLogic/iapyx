- A call, and a select of a name that is no select of a single packed vector,
  are read as the actual of an instance array, where each was reported as
  not elaborated yet: a call as wide as the port goes to every element
  whole and one as wide as the port times the elements is split between
  them, each element taking a select of it from its least significant bit,
  as the references split it (IEEE 1364-2005 clause 7, §10.3, §12.1; IEEE
  1800 §13.4, §23.3.3, §28.3.6); a word of an unpacked array, a packed
  select of a word and a slice of a multidimensional packed value are read
  so too, as wide as their type (IEEE 1364-2005 §5.2.1; IEEE 1800 §11.5.1).
  The share of a word keeps the packed indices of its declaration, and the
  elements of an array share one evaluation of an actual that calls a
  function.
  A call of another width is an error at the connection, and a task called
  as an actual is the error of the call alone. An unpacked array written
  whole or with a dimension left unindexed, and a call of a function that
  returns a real, are still reported as not elaborated yet.
