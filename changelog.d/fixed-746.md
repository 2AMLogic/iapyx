- A signed constant of 127 bits whose sign bit is set, such as
  `127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF` (-1), no longer aborts a debug
  build where the typing layer reads it as a number: `$size(a,
  127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF)` is reported as `the dimension
  shall be a positive constant`, where the conversion of the constant to a
  signed integer panicked with `attempt to subtract with overflow`. The
  typing layer and the elaborator now read a signed constant through one
  conversion, the one the elaborator already used for a packed range bound
  such as `[127'sh7FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF:0]`: the sign bit fills
  the bits above the value (IEEE 1364-2005 §5.5.1), at every width from no
  bit, which reads 0, to 128, where the top bit is the sign. An unsigned
  constant is read as before in each: by its 128 bits in the typing layer,
  and only up to `i128::MAX` by the elaborator.
