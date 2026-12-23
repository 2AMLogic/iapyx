- A hierarchical read such as `x.a` now uses the type of `x` in the
  enclosing module instance where lookup finds it. If only some instances
  lack the field, the diagnostic names the readers in those instances.
