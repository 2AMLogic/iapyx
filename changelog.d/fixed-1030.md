- A name that opens with the `package_scope` of the compilation unit,
  `$unit::`, is read as the target of a write where `$root.` is, in
  SystemVerilog (IEEE 1800-2017 A.1.9, §3.12.1, A.8.5): `assign $unit::w =
  1;`, `force $unit::x = 1;`, `release $unit::x;`, a procedural `assign`
  and `deassign`, `++$unit::x;`, `--$unit::x;`, the event of `->` and
  `->>`, `-> $unit::e;`, and the initialization of a `for` header,
  `for ($unit::i = 0; ...)`. Each was a syntax error, ``expected a name``.
  `disable $unit::b;` and `defparam $unit::u.P = 1;` stay syntax errors,
  and a system task at the start of a statement and `$unit` alone are read
  as before. Read as Verilog-2005 each stays a syntax error. Elaboration
  resolves no name through `$unit::` yet and reports each as it reports
  `$unit::x = 1;`. Verilator 5.054 reads every form but the `for` header;
  Icarus Verilog 13.0 refuses each.
