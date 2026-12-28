- Two specializations of an interface class that differ in what a typedef, a
  class or a type with dimensions gives a parameter are now told apart, so
  the names a class inherits from both are reported as colliding, and a
  collision that arises in one specialization of a generic interface class
  alone is reported at that class where a class extends the specialization
  (IEEE 1800-2017 §8.26.6.2, §8.26.6.3).
