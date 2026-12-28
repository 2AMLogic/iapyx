- A method that gives a value and needs no argument is read as a statement
  of a constant function without its parentheses (IEEE 1800-2017 Annex
  A.8.2, A.6.10; §6.16, §6.19.5, §7.5, §7.8; §13.4), where it was refused
  as a call of the name the path starts with: `s.len;`, `s.toupper;`,
  `e.next;`, `e.name;`, `q.size;`, `d.size;`, `a.num;` and `P.len;`, as a
  statement of its own and under `void'`, on a variable of the function, an
  argument, a member or an element of one, a `const` variable and a constant
  of the scope, in a statement that runs and in one that does not. The
  method is read as the expression it stands in is and its value is done
  without. Verilator 5.054 reads the same function bodies at run time, and
  Icarus Verilog 13.0 those of `size` of a queue and of a dynamic array. On an
  enum variable declared around the function, `e.first;`, `e.last;` and
  `e.num;` read its declared type alone, as in an expression.
- A path that is a statement of its own and is one name alone, `s;`, is an
  error at the name where the name is a variable of the function, an
  argument, a `const` variable, a constant or a name of an enum, in a
  statement that runs and in one that does not: `` `s` is a variable of the
  function, not a task or a function, and no statement can call it ``.
  Before, it was refused as a call of `s` in a constant function, and only
  where the statement ran. Verilator 5.054 refuses it at compile time and
  Icarus Verilog 13.0 where the statement runs.
- `$bits` of a pop of a queue is read for its type, and its value only where
  the width depends on it: a queue of strings loses the element and a queue
  of `int` keeps it, as Verilator 5.054 reads it at run time.
  `docs/typing-coverage.md` records the measurement, which it did not.
