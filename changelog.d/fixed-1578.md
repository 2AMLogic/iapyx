- Packed part-selects in assignment values now report a variable read
  inside a function used as a bound or width. Long sums in these positions
  evaluate without exhausting the expression nesting limit (#1578).
