- A variable a block declares inherits the lifetime of its scope when it
  writes none (IEEE 1800 §6.21): `automatic` in a module declared
  `automatic` and in a task or a function declared `automatic` or written in
  one, `static` otherwise. An automatic block variable is marked
  `automatic` in the design, created when the block is entered, and its
  declaration assignment is the blocking assignment it stands for, the first
  statement of the block, made on each entry as a `for` header's is; in a
  `fork` block it runs before the branches fork. In an `automatic` task or
  function the assignment was held as a static initializer of the instance,
  reading the arguments before any call; in an `automatic` module it was
  reported as not elaborated yet. Icarus Verilog 13.0 reads a block variable
  of an `automatic` module as static, where Verilator reads it as the
  standard does and as elaboration does. No hierarchical
  name reaches an automatic block variable, and no nonblocking or procedural
  continuous assignment writes one.
