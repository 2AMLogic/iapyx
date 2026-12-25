- A `disable` by the name of a named block that does not enclose the
  statement ends that block (IEEE 1364-2005 clause 11; IEEE 1800-2017
  §9.6, §9.6.2), where each was reported as not elaborated yet: the
  statement takes the block its name declares as its target, a block of
  another process of the module, a sibling branch of a `fork` block, a
  block of the body of a task, a block of the generate loop the statement
  is in and a block of an instance around the statement. A name nothing
  declares is an error at the name, and a name that leads to an instance, a
  generate block or a genvar cannot be disabled.
