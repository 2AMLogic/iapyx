- An initializer of a variable a task or a function declares, `int c = 0`,
  is read (IEEE 1800 clause 6, clause 13), where it was reported as not
  elaborated yet. It is lowered once per declaration, in the scope of the
  subroutine and as the body is, so it names an argument, a variable of
  the body declared before it and the objects of the instance as a
  statement of the body does, and `Subroutine::initializers` holds each
  with its variable, in the order of the declarations. An initializer on the one
  variable declaration of a function's return variable, or of an input,
  output or inout declared in the body, initializes that object; on a
  `ref` argument it is not supported, and a second declaration of a name
  in a task or a function is reported as a duplicate. A `static` subroutine applies them once, before the
  processes start, and an `automatic` one at each call. Read as
  Verilog-2005, the `=` is a syntax
  error, as Icarus Verilog refuses it where Verilator reads it. An
  initializer can call a function declared later or recursively call its
  owning function. A call in an initializer reads the default and the
  return type of its function in the scope that declares it, so a function
  a generate block declares names a parameter of the block. Automatic
  initializer calls become reachable with
  their subroutine, and their diagnostics are reported then. Static
  initializer diagnostics are reported independently of calls, as are
  those of the variables, parameters, arguments and return variable such
  an initializer can name and of an initialized variable written `static`.
  `docs/elaboration-coverage.md` records the references' disagreements,
  including reads by a static initializer and initialization of an `input` or an `inout`.
  A type error inside such an initializer is reported, and an unpacked
  array concatenation as one is not elaborated yet.
