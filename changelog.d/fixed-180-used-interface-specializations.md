- A collision of names that arises in one specialization of a generic
  interface class is now reported wherever the design uses that
  specialization, as it was where a class extends it: through a handle, a
  typedef, a typed constructor call, an `implements` clause, in each
  specialization of the class that writes it, and in each instantiation of
  the module the interface class is declared in (IEEE 1800-2017 §8.26.6.2,
  §8.26.6.3, §6.20.3).
