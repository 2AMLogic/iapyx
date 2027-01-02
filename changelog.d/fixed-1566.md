- Constant functions now check the bodies of functions called inside
  `repeat`, `while` and `for` loops that run zero times. An invalid write
  to a `const` variable in such a function is reported at the write, and
  the skipped call still does not run (#1566).
