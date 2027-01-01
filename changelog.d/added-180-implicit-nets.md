- Name resolution declares an implicit net for an identifier that nothing
  declares in a port connection of an instance, in a terminal of a gate or
  of a primitive, or on the left of a continuous assignment, a simple name
  within a concatenation included, where each was reported as not declared
  (IEEE 1800 §6.10; IEEE 1364-2005 §4.5). The net is declared in the scope
  the identifier is written in, a generate block included, so `g.x` of a
  block that assigns to an undeclared `x` resolves, and where its
  identifier stands: a use before that position is a use before its
  declaration (§6.5). A `.name` connection, a `.*`, a procedural assignment
  and a select or a hierarchical name on the left declare none, and while
  `default_nettype none` is in effect none is declared and the identifier
  is reported there. Icarus Verilog 13.0 and Verilator 5.054 accept and
  refuse the same programs on 25 probes; on 6 they disagree, Verilator
  5.054 declaring the net in the module where Icarus Verilog 13.0 declares
  it in the generate block, and accepting a use before the declaring
  position, and the resolver follows the standard.
