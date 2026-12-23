- The methods built into every object, `randomize()`, `srandom()`,
  `get_randstate()`, `set_randstate()`, `rand_mode()` and
  `constraint_mode()`, are now read by name wherever a class has an object,
  as they are after `this`: in the initializer of a property, in a
  constraint, in a covergroup of the class and in the arguments its header
  gives the base class (IEEE 1800-2017 §8.7, §8.11, §8.17). Name resolution
  reported each as not declared. `randomize` and `get_randstate` are read by
  name without parentheses too, `s = get_randstate;` and
  `get_randstate.len()` (§13.5.5).
- The same methods are now reported after `this` and `super` where a class
  has no object: in the initializer of a static property and in a constant
  expression in the body of a class, such as a dimension (§8.9, §8.11).
  `rand_mode()` and `constraint_mode()` are reported in a constraint, which
  does not change the constraints (§18.5.12). All of them were accepted. By
  name in a static method, the diagnostic now says that there is no object.
