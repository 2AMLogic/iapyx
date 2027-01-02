- Constant expressions now evaluate bit-stream casts (IEEE 1800-2017
  §6.24.3): an integral value, a string or a streaming concatenation cast
  to an unpacked array, a struct, a dynamic array or a queue, and an
  unpacked array or struct cast to an integral type, a string or another
  unpacked type. The first dynamically sized part of the target takes the
  bits the fixed-size parts leave. An operand whose bits do not fill the
  type is an error at the cast.
- Constant expressions now accept casts between a fixed-size array, a
  dynamic array and a queue, which give what an assignment gives (§6.24.1,
  §7.6).
- A size cast of an unpacked array or struct is now an error at its
  operand, which shall be integral (§6.24.1).
