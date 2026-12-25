- A parameter override is read once, so `#( )` accepts what a `localparam`
  accepts. `$bits(int)`, `inside`, `type(...)`, `S.len` and a streaming
  concatenation written as an override were refused as not elaborated yet,
  and an undeclared name there was reported twice. An override that a
  `defparam` displaces is now read in full: one that is not a constant
  expression, such as a variable, is reported (IEEE 1800-2017 §11.2.1).
