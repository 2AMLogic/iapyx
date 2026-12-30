- Names inside a `begin`-`end` or `fork`-`join` block in an action block of
  an assertion written as a module, generate or checker item are now
  resolved: `assert property (p) begin x = y; end` with `y` undeclared was
  accepted. The label of an assertion item opens a scope for the assertion
  and its actions. In an unlabelled assertion item, action blocks and labels
  belong to the surrounding scope (IEEE 1800 §9.3.5, §16.3, §16.14).
- Each `randsequence` production code block keeps its labels local (§18.17).
  Two productions can use the same block name, and an assertion label
  exposes only the names declared outside those code blocks.
- A checker instantiation in the action of an assertion item is reported
  because a procedural checker requires an initial or always procedure (§17.3).
- A diagnostic for a name in a statement with a label, `l: x = y;`, is
  reported once, where it was reported once more for each enclosing label.
