- Name resolution keeps a member read unresolved when an instance supplies
  an invalid type override. For example, `leaf #(.T(q[1])) u()` with
  `int q` reports the error at `q[1]`, and `u.v[0].fallback` no longer
  binds to a field of the default type. An omitted or empty override still
  selects the default (IEEE 1800-2017 §6.20.3).
