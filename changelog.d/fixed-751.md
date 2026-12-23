- A module type override such as `.U(T::Via::TD)` now resolves `TD` in the
  class specialization named by the typedef `Via`. A class type parameter
  can supply the specialization in the same way. Each child receives the
  type selected in its own instance (IEEE 1800 §6.20.3, §8.25.1). An alias
  of an array of a specialization is reported where it is written, as an
  array type that is no scope, and gives the child no type (§8.23).
