- A constant expression and a constant function read `$` as an operand in an
  index and in a slice bound of a queue, `q[$-1]`, `q[$+1] = x` and
  `q[1:$-1]` (IEEE 1800-2017 §7.10.1), where each was reported as not
  supported yet. `$` is the index of the last element, -1 for a queue that
  holds none. Where the queue's length changes before the element is used,
  as in `q[$-1] = q.pop_back()`, it is still reported as not supported.
