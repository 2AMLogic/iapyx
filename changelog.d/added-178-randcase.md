- A `randcase`, `randcase weight : statement ... endcase`, is held on the
  statement as it is written (IEEE 1800 §18.16), where it was reported as
  not elaborated yet: each item with its weight and the statement taken
  with it, in a process, in a loop, in a task and in a function. A weight
  that is no integral value, a `randcase` with no item and one with a
  `default` item are errors with the code `randomize`, as the grammar and
  both references give.
