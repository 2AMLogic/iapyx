- A call through a hierarchy, `u.f(1)`, `u.t(2, r);`, `u.t;` and
  `$root.top.u.t(3, r);`, names the task or the function of the instance
  its path leads to (IEEE 1364-2005 §10.2.2, §12.5; IEEE 1800-2017 §13.5,
  §23.6), where each was reported as not elaborated yet. The call is
  checked as a call by name is, and the body of the callee is lowered in
  the instance the path leads to. A `disable` through a hierarchy,
  `disable u.b;` and `disable u.tk;`, ends the named block or the task of
  the instance its path leads to (IEEE 1800 §9.6.2). A `disable` of a block
  of an element of an instance array, `disable u[1].b;`, is still a syntax
  error of the parser, and one of a task no call reaches is still reported
  as not elaborated yet.
