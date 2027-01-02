- A packed dimension after the type operator, `var type(a) [1:0] v;`, is an
  error in a constant function as it is in a module (IEEE 1800-2017 §6.23,
  Annex A.2.2.1): in a variable, the header of a `for` loop, a local
  parameter, an argument and the result, and in a statement the call does not
  reach. Before, the function was evaluated with the wider type and no
  diagnostic.
