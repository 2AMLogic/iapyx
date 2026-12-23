- A method built into a string, an enum value or an array is now reported at
  the method when it is called on a value whose members lack it, as each
  reference reports it: the string methods `compare` and `len`, the enum
  method `next` and the array method `size` on a class object, also when its
  base classes lack the method too, and a string or an array method on a
  struct, a union or an enum value (IEEE 1800-2017 §6.16, §6.19.5, §7.12). A
  string has no `strlen` or `puts` method. Name resolution reads the names
  of the string and enum methods from the typing layer, which lists them
  once. `srandom` on a class object, the string methods on a string, the six
  enum methods on an enum value, and a call on a receiver whose type or base
  class is not known resolve as before (§18.13.3, §6.23, §8.25).
