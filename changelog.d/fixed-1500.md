- A module or an interface declared inside a module, and an interface declared
  inside an interface, is read (IEEE 1800-2017 §23.4, §25.3, A.1.4, A.1.6). It
  was a syntax error at the inner keyword, followed by errors that had nothing
  to do with it. Name resolution gives the declaration the scope of the body
  that declares it, names it in an instantiation before a definition of the
  same name, and instantiates a nested module without ports once under its own
  name. Elaboration does not build it yet, and reports it once, by name and at
  its keyword. A file read as Verilog-2005 still refuses it.
