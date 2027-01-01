- Constant functions now count queue indices and slice bounds such as
  `q[$-1]` and `q[$-1:$]` from the new last element when the right-hand
  side of an assignment pops the queue. A compound assignment reads the
  original element before the pop (IEEE 1800-2017 §7.10.1, §7.10.2).
