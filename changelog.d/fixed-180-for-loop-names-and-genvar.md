- Name resolution reads the header and the statement of a `for` loop that
  declares no variable, which it skipped, so an undeclared name there is
  reported; and a `genvar` referenced outside a loop generate scheme is
  reported (IEEE 1800 §27.4) (#180).
