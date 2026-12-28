- `iapyx::scan` keeps the low bits of a partial byte when `%s` or `%c`
  reads into a packed destination. Reading `"ab"` with `%s` into 12 bits
  now gives `12'h162`.
- Scanning an integer into a real rounds the full magnitude to binary64
  once, including when it spans multiple 64-bit words.
