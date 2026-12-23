- A hierarchical name reads the loop index of a block of a loop generate
  construct, `g[1].i`, when the genvar is declared before the loop, as it
  already did for a genvar declared in the loop header (IEEE 1800-2017
  §27.4): from the module, from a block of a nested loop and upward from a
  child instance. Each such name was reported as not declared. A block that
  declares its loop index by name is now reported for a genvar declared
  before the loop too, as it was for one declared in the loop header.
