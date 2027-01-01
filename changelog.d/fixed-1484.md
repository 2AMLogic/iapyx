- When a parameter declares a tagged union type, iapyx now reports the
  unsupported type without asking for a cast on a `tagged` initializer,
  instance override or `defparam` value (IEEE 1800-2017 §10.8, §11.9).
