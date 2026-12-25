- The loop variables of a `foreach` in a constraint block and in an inline
  constraint are declared for its body (IEEE 1800-2017 §18.5.8.1), so a
  constrained array no longer reports each of its indices as undeclared.
- Each argument of the `randomize` built into every object is read in the
  class of the object (§18.11), so `q.randomize(d)` finds the property `d`;
  a name the class declares no variable as is reported once, and a `local`
  or `protected` property as hidden.
- The scope randomize function is read where it is called, as `std::randomize(a)`
  and, outside a class, as `randomize(a)` (§18.12, §26.7); `null`, an
  expression and a list of variables after `with` are reported (Syntax 18-11).
