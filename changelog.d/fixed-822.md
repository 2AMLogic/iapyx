- In a constant function, converting an integral value to a `shortreal`
  variable, return value or argument now reads each `x` or `z` bit as
  zero (IEEE 1800-2017 §6.12.2). Assigning `4'b1x01` gives 9.0 where it
  previously gave NaN. The conversion rounds directly to binary32.
