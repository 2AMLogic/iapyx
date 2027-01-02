- A header can repeat a plain port reference such as `(a, a)`. A named
  connection takes the first position and `.*` fills the remaining named
  positions. Two explicit definitions of the same port name are an error.
- A specify path now requires a port of the right direction for every bit
  of each terminal. If a header lists only `a[1]` of a two-bit input,
  the path can use `a[1]` but cannot use the whole vector.
