- A generate region inside another generate region or inside a generate block
  is reported at its `generate`: IEEE 1800 A.1.4 and A.4.2 make a region an
  item of a body. Before, it was accepted and its items were dropped, so a
  name they declared was reported as undeclared, or nothing was reported at
  all. The items are now read where the region stands. A checker, whose
  grammar admits the nesting (A.1.8), still reads it.
