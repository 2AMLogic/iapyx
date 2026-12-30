- Names inside a `begin`-`end` or `fork`-`join` block in an action block of
  an assertion written as a module, generate or checker item are now
  resolved: `assert property (p) begin x = y; end` with `y` undeclared was
  accepted. Blocks and labels there are declared in the scope around the
  assertion, so a hierarchical name reaches them and two blocks of one name
  are reported (IEEE 1800 §9.3.5, §16.3, §16.14).
- A diagnostic for a name in a statement with a label, `l: x = y;`, is
  reported once, where it was reported once more for each enclosing label.
