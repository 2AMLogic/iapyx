- A name that is no method of its receiver has one wording in the typing
  layer, `` `bogus` is not a method of a value of type `string` ``, where it
  had two: a call and a path that is a statement of its own on an array
  were refused as a method that is not, and a path in an expression and such
  a path on another value as a value that has no method.
- The declaration pass rejects an unknown method name at the name itself
  in a standalone path such as `s.bogus;` or `if (0) s.bogus;`. It checks
  both statements before the constant function runs. This covers strings,
  enums, structs, their members and constants in scope (IEEE 1800-2017
  §6.16, §6.19.5 and Annex A.8.2, A.6.10). Verilator 5.054 rejects these
  forms. Icarus Verilog 13.0 accepts the forms in untaken branches.
- A method that writes its string, called on the value of an expression as
  a statement, `s.substr(0, 1).putc(0, "z");` or under `void'`, is reported
  as not read at the method, where it was refused as giving no value, the
  error of such a method read where a value is needed.
