- Name resolution now reports `extends T` when a used specialization gives
  the header type parameter `T` an interface class. The diagnostic points
  to `T` in the clause and applies to both ordinary and virtual classes
  (IEEE 1800-2017 §8.26.2).
