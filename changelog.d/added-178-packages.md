- Packages are elaborated (IEEE 1800-2017 clause 26): the parameters, the
  typedefs and the constant functions of a package are read by `pkg::name`
  and through an import in a module header, a module body, a generate block,
  another package or the compilation unit, and a package can export what it
  imports. A package declared after its use, a name it does not declare or
  export, an ambiguous wildcard import and a clash of an import with a
  declaration are errors. The variables, the nets, the events and the tasks
  of a package, and a call of a package function as the design runs, are
  still reported as not elaborated yet.
