- The constant evaluator reads an assignment pattern `default` that reaches into
  an associative array, which then has no entry and reads the pattern's value for
  a key without one (IEEE 1800-2017 §10.9.1, §7.9.11) (#179).
