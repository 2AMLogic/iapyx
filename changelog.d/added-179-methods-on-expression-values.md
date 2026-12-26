- A method is called on the value of an expression (IEEE 1800-2017 Annex
  A.8.1; §6.16, §6.19.5, §6.24, §7.5, §7.8, §7.10.2), where it was
  reported as not elaborated yet: after a method call,
  `s.substr(0, 1).len()`, a parenthesized expression, `(s).len()`,
  `(q).size()`, a cast, `e_t'(2).name()`, or a call of a function that
  gives an enum value, `ek(0).next()`, and a member or a select of such a
  value, `(T).b[1]` and `s.substr(0, 1)[0]`. Enum type queries leave the
  receiver unevaluated, and selectors and methods see writes made by key
  iterator arguments. A writing method requires a directly named receiver.
  The declaration pass checks nested method calls in untaken branches.
  Verilator 5.054 reads the forms at run time. Icarus Verilog 13.0 rejects
  the string method chain.
