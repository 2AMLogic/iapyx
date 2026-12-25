- The names of an inline constraint of `randomize()`, `obj.randomize() with
  { ... }`, are searched in the class of the object being randomized first,
  then where the call is written (IEEE 1800-2017 §18.7). Before, they were
  read where the call was written only, so `q.randomize() with { d > lim; }`
  was reported for the property `d` of the class of `q`, and a name the class
  and the caller both declare was bound to the caller's declaration without
  a diagnostic. The same on an element of an array, in parentheses, after a
  call, as a statement, on a handle that is a member, after `this`, after
  `super` and by name in a method of a class that is not static, where the
  object is the object of the class. An object whose type a type parameter
  gives has the names read in each specialization the design uses.
- With an identifier list, `with (a, b) { ... }`, only a name of the list is
  searched in the class (§18.7.1); the list does not apply to `this`, and a
  name of the list that is no member of the class is reported in the list.
- `this` and `super` in an inline constraint name the object being randomized
  and its base class. A member the class of the object lacks is reported
  after `this` and after `super`, and a member the class hides is reported
  where the call is written outside the class (§8.18).
- `local::` is allowed in an inline constraint only (Annex A, footnote 43),
  where it skips the class and searches the scope of the call, an enclosing
  scope, a wildcard import and `local::this` included. Before, it was read in
  the innermost scope alone, whatever surrounded the call, and accepted
  anywhere. Verilator 5.054 refuses `super` on a handle, `local::this` and
  `local::` in a call on the object of its own class, which the standard
  allows; the resolver follows the standard there.
- `rand_mode()` and `constraint_mode()` are reported in an inline constraint
  on a handle, by name, after `this` and on a handle, as in any constraint
  (§18.5.12), where the class of the object now supplies them.
