- Name resolution gives a generate block that declares no name its implicit
  name, `genblk<n>` (IEEE 1800 §27.6; IEEE 1364-2005 §12.4), and a
  hierarchical name reaches what the block declares through it, a loop
  generate block indexed by it. The number is that of the construct among
  the generate constructs of the scope around the block, and a zero goes
  before it while that scope declares the name.
