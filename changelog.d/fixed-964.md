- An `extern` prototype in a class that no declaration outside the class
  completes is reported at its name, where it was accepted: a method with no
  body (IEEE 1800-2017 §8.24) and `extern constraint k;` with no block
  (§18.5.1). The implicit form, `constraint k;`, is still an empty constraint.
  A constraint that is `static` in its prototype or in its external block and
  not in the other is reported at the block (§18.5.11); Verilator 5.054
  accepts it.
