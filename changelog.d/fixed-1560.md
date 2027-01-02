- Elaboration reports a nonblocking write to an argument, a body variable or
  the return variable of an `automatic` task or function, and a procedural
  `assign`, a `force` or a `$monitor` that names one, which it accepted
  (IEEE 1800-2017 §6.21). Such a write in a constant function is one error
  wherever the constant call stands (#1560).
