- Name resolution declares an implicit net for an identifier that nothing
  declares before it in a port connection of an instance, in a terminal of
  a gate or of a primitive, or on the left of a continuous assignment,
  where each was reported as not declared (IEEE 1800 §6.10; IEEE 1364-2005
  §4.5). A connection and a terminal declare one for each simple name of
  their expression, `.p(~x)` and `.p(f(x))` included, and the left of an
  assignment for a simple name within a concatenation or a streaming
  concatenation. The net is declared in the scope the identifier is written
  in, a generate block and the body of a checker included, so `g.x` of a
  block that assigns to an undeclared `x` resolves, whatever the module
  declares as `x` after the block, and where its identifier stands: a use
  before that position is a use before its declaration (§6.5). A name that
  is selected, a hierarchical name, a name within a constant, the index of
  an instance array included, an argument a call binds, as the iterator of
  an array method is, a `.name` connection, a `.*`, a procedural assignment
  and a procedural checker instance declare none. While
  `default_nettype none` is in effect, in the files after its own as well,
  none is declared and the identifier is reported there. Where Icarus
  Verilog 13.0 and Verilator 5.054 disagree, on the scope of the net, on a
  use before the declaring position, on the index of a select and on the
  files a directive reaches, the resolver follows the standard.
- A block comment between `default_nettype` and its net type is part of the
  directive, `` `default_nettype /* strict */ none ``, where the net type was
  read as source text and reported. The directive ends with its net type,
  so another directive after it on the line takes effect.
