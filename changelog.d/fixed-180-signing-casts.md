- Give `signed'(x)` and `unsigned'(x)` a vector of the operand's bits in
  constant evaluation, as name resolution already reads them (IEEE 1800-2017
  §6.24.1). Array queries on a cast packed array used to report the operand's
  dimensions, and a cast of an enum value was rejected.
