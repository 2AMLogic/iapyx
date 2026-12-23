- A method of a class that calls `randomize()`, `srandom()`,
  `get_randstate()`, `set_randstate()`, `rand_mode()` or `constraint_mode()`
  on the object of its own class, after `this`, after `super` or by name,
  is now read as the method built into every object (IEEE 1800-2017 §18.7,
  §18.8, §18.9, §18.13.3), as it is on a handle. Name resolution reported
  each as not declared, in a derived class, in a nested class and in a
  method declared outside the class. `randomize() with` is read the same
  way, and a method the class declares under the name is still the one
  that is called. A static method has no object, so there the calls are
  reported (§8.10).
