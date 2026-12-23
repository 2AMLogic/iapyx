- A package declared with a lifetime, `package automatic p;` or `package
  static p;`, parses. The parser read the lifetime as the start of an item
  of the package and the name of the package as that item's type, and
  reported two ``expected a name`` errors; after a class that lacks its
  `endclass`, the package that followed was split the same way instead of
  ending the class. Icarus Verilog 13.0 and Verilator 5.054 read both
  forms.
