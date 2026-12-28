- A name that is no method of its receiver has one wording in the typing
  layer, `` `bogus` is not a method of a value of type `string` ``, where it
  had two: a call and a path that is a statement of its own on an array
  were refused as a method that is not, and a path in an expression and such
  a path on another value as a value that has no method.
- A path that is a statement of its own and ends in a name that is no
  method, on a string, an enum, a struct, a member of one or a constant of
  the scope (IEEE 1800-2017 §6.16, §6.19.5; Annex A.8.2, A.6.10), is an
  error at the name in a statement of a constant function that does not
  run, `if (0) s.bogus;`, where it was read, and where the statement runs
  it is refused as the call is, where it was refused as a call of the
  receiver, `a call of `s` in a constant function`. Verilator 5.054 refuses
  the forms; Icarus Verilog 13.0 reads a statement that does not run.
- A method that writes its string, called on the value of an expression as
  a statement, `s.substr(0, 1).putc(0, "z");` or under `void'`, is reported
  as not read at the method, where it was refused as giving no value, the
  error of such a method read where a value is needed.
