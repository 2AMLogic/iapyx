- Elaboration now declares implicit nets for operands in port connections,
  gate terminals and concatenations driven by continuous assignments
  (IEEE 1364-2005 §4.5, IEEE 1800 §6.10). For example, `leaf u(.p(~x));`
  declares `x`, and `assign {a, b} = 2;` declares `a` and `b`. Under
  `` `default_nettype none `` each undeclared operand gets an error at its
  name. An input can introduce a net for a select index. A driven net
  select cannot. A call or replication is rejected as a continuous
  assignment target. A generate block that assigns to `x` before the
  module declares `wire x;` drives its own implicit net. Earlier reads,
  selects and constant operands can no longer bind to the later declaration.
  The shorthand `.p` and wildcard `.*` require a previously declared signal.
  A bit select on a scalar in an assignment value is now diagnosed.
