- Name resolution now reads the items of the compilation unit, of a
  package, of a generate region and of a class, the imports of a module
  header and the items of a modport declaration as it visits them, without
  copying each list first. Declaration order, reference targets and
  diagnostics are unchanged.
