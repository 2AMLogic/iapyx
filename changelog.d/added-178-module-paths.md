- The module paths of a specify block are read into the design (IEEE
  1364-2005 clause 14; IEEE 1800 clause 30), where each path declaration
  was reported as not elaborated yet. Each instance holds its paths,
  `Design::paths_of`, with the condition of a state-dependent path, `if
  (expression)` or `ifnone`, the edge and the data source of an
  edge-sensitive path, the polarity operators, the sources and the
  destinations as ports of the instance or constant selects of them,
  whether the connection is parallel or full, and the delays as they are
  written; `Design::path_text` writes a path back and the `elaborate`
  example lists them. The restrictions of clause 30 are errors, under the
  new diagnostic code `path`: an end that is no port of the right
  direction (§30.4.1), a parallel connection of more than one source or
  destination or of ends of different widths (§30.4.5), `ifnone` before
  an edge-sensitive path or beside an unconditional path for the same
  module path (§30.4.4.4), a number of delays other than 1, 2, 3, 6 or 12
  and a delay that is no constant expression (§30.5.1). The parser now
  reads a list of path delays without parentheses, `(a => y) = 1, 2;`, and
  `edge` as the edge of a path read as IEEE 1800 (A.7.4). The design holds
  the paths and nothing runs them yet: no delay is applied to a
  transition. System timing checks, pulse style declarations and
  `PATHPULSE$` specparams are still reported as not elaborated yet.
