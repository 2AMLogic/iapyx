- A hierarchical name read through an instance in a generate block that is
  not elaborated is no longer refused: `int w = foo.y;` in `if (0) begin : g
  ... end`, with `foo` an instance of the block or of the module around it,
  was reported as `` `foo` is an instance unavailable in the static
  instance tree ``. The block is in no instance, so nothing of the path is
  checked, as for an upward name in the same block (IEEE 1800-2017 §23.8,
  §27.5). The same holds in a loop of no iteration, in a branch no
  instantiation selects, in an element instantiated only in such blocks, for
  an array of instances and for an instance of an interface, and a member
  that does not exist, `foo.nosuch`, is not reported there either. Icarus
  Verilog 13.0 reads these the same way; Verilator 5.054 refuses
  `foo.nosuch` in the block, which `docs/name-resolution-coverage.md`
  records. In a block that is elaborated the name is read in that instance,
  and a member it lacks is reported, as before.
