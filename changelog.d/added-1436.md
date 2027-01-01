- The reduction methods `sum`, `product`, `and`, `or` and `xor` of fixed-size
  arrays, dynamic arrays, queues and associative arrays are read in constant
  expressions and constant functions, with an optional `with` clause, a named
  iterator and its `index` (IEEE 1800-2017 §7.12.3, §7.12.4). A method that
  gives a value may also be called with its parentheses as a statement of a
  constant function, as in `a.sum();` or `void'(q.size());`.
