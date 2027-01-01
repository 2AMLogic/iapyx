- A cast of an unpacked array or struct to a type that matches its own or is
  equivalent to it, `a_t'(b)`, `type(a)'(b)` and `const'(b)`, is now read
  where a constant expression stands: it gives what a variable of that type
  holds once assigned the operand, under the bounds the type declares (IEEE
  1800-2017 §6.22.2, §6.24.1). It was reported as not supported while the
  §6.24 row of `docs/typing-coverage.md` said done. The row is now partial
  and names what is still not read: a bit-stream cast of an unpacked array
  or struct and a cast between kinds of array.
