- In a constant function, the `with` clause of an array reduction can pop a
  queue through its iterator (`item.pop_front()`, `item.q.pop_back()`) and
  pass the iterator to `first`, `last`, `next` and `prev` of an associative
  array as the variable that takes the key. The iterator holds a copy of
  its element: later reads in the clause see the write and the array is
  unchanged, a choice IEEE 1800-2017 §7.12 leaves open and Verilator 5.054
  shares.
