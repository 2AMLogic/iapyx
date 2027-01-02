- Elaboration now keeps the implicit scalar nets declared by a streaming
  concatenation on the left of a continuous assignment. After
  `assign {>>{a, b, d}} = c;`, later reads resolve and `$bits(d)` returns
  1. Elaboration still reports the stream itself as unsupported.
