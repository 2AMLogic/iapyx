- In a constant expression, iapyx now reports a bit-stream cast from an
  integral value to an unpacked array or struct of the same fixed width
  as unsupported. A width mismatch remains a source error (IEEE 1800-2017
  §6.24.3).
