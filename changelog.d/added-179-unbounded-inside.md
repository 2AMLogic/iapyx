- Constant expressions and constant functions accept unbounded endpoints in
  SystemVerilog `inside` ranges, including `case ... inside` arms. In a queue
  index, `[$:hi]` and `[lo:$]` keep their open ends as the queue changes size.
  A range with `$` at both ends is an error.
