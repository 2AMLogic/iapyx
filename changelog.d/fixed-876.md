- A method built into a string or into an enum value, such as `compare`,
  `len`, `next` or `size`, called on a class object, on a class whose base
  classes lack it too, on a struct, on a union or on an enum value is now
  reported at the method, as each reference reports it, and a string has no
  `strlen` or `puts` method (IEEE 1800-2017 §6.16, §6.19.5). Name resolution
  reads the names of these methods from the typing layer, which lists them
  once. `srandom` on a class object, the string methods on a string, the six
  enum methods on an enum value, and a string or enum method called on a
  receiver whose members are not all known, a class whose base is a type
  parameter included, resolve as before (§18.13.3, §8.25).
