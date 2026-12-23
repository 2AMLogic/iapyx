- The parser reports a `modport` declaration without its port list, as in
  `modport m;`, once: the missing `(` is no longer followed by a second
  error, `expected a name`, at the same token.
