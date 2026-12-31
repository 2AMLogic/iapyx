- `$shortrealtobits` and `$bitstoshortreal` are elaborated as a parameter's
  whole value, and in ranges, generate conditions and overrides, where each
  was reported as not elaborated yet. An integral argument of
  `$shortrealtobits` is rounded to single precision once.
- A constant `$shortrealtobits` or `$bitstoshortreal` read as Verilog is
  refused as requiring SystemVerilog, and a `shortreal` parameter keeps the
  bits of a NaN that `$bitstoshortreal` gave it, a signaling one included.
