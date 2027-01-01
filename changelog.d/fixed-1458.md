- Elaboration now declares implicit nets for operands in port connections,
  gate terminals and concatenations driven by continuous assignments
  (IEEE 1364-2005 §4.5, IEEE 1800 §6.10). For example, `leaf u(.p(~x));`
  declares `x`, and `assign {a, b} = 2;` declares `a` and `b`. Under
  `` `default_nettype none `` each undeclared operand gets an error at its
  name. An input can introduce a net for a select index. A driven net
  select cannot, and neither can the index of an instance in `u[i].w`.
  A call or replication is rejected as a continuous
  assignment target. A generate block that assigns to `x` before the
  module declares `wire x;` drives its own implicit net. Earlier reads,
  selects and constant operands can no longer bind to the later declaration.
  The shorthand `.p`, wildcard `.*` and explicit `.p(p)` all see the same
  earlier declarations. Only the explicit connection can introduce a net.
  Elaboration rejects scalar selects in procedural reads and primitive
  terminals, and runtime indices, bounds or widths on continuously driven
  nets and variables, including output connections, unpacked array
  elements and string bytes.
  Parameters, declaration bounds, generate branches and instance arrays
  use the same implicit nets as their connections. A string replication
  in a port can use an integral runtime count, including a hierarchical one.
  A gate, block or subroutine the module declares later does not claim the
  name either, and a connection still reads a parameter its own scope
  declares later. A port query such as `$bits(x)` can declare a local net
  before an enclosing typedef of the same name. Connections and driven
  targets reject nonintegral counts and select positions, nonpositive
  indexed widths, negative replication counts and misplaced zero counts,
  including a select on an empty replication.
