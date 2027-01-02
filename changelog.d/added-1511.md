- Elaborate modules declared inside a module and retain the scopes of
  explicitly instantiated local interfaces. A portless nested module gets
  an implicit instance in each parent where no active instance names it.
  Hierarchical references and `defparam` overrides reach these children.
