- The parser now reports a syntax error at the semicolon in `{a, b};` and
  in standalone SystemVerilog streaming concatenations such as `{<<{a, b}};`.
  It previously read these statements as task calls.
