- Name resolution declares the classes of the built-in package `std` (IEEE
  1800-2017 §26.7): `mailbox`, `semaphore` and `process`, with their methods
  and `process::state`, are read with no declaration of the user, also after
  `std::` and through `import std::*;`, where each was reported as not
  declared. A name one of the classes lacks is reported where it is written.
  A declaration of the user with one of these names comes first, and a
  variable of such a name left undeclared is still reported. A process
  constructed with `new` and a class that extends `process` are reported
  (§9.7). `std::randomize` is not supported yet. Verilator 5.054 refuses a
  mailbox with no type argument, which §15.4.9 allows.
