- `iapyx::elab::eval`, the elaborator's own constant-expression evaluator with
  its `Constants` trait. A constant expression is read by the typing layer's
  `Evaluator` over the scope of the instance, in a parameter initializer, a
  range bound, a generate condition, an instance override, a defparam value, a
  declaration bound and a `$display` probe alike (IEEE 1800-2017 clause 11).
