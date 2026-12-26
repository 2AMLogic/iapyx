- The setup of the scopes that read a constant during hierarchy construction
  is held once. A private constructor of `Scopes` takes the plan, the builder
  cell and whether a specparam's value may be read, and the six readers that
  each carried a copy of the same seven fields take it from now on: the
  reader of a type, the two of a generate `case` (the types it compares and
  the item a `case` over type references selects), the reader of a name's
  value, and the readers of an expression and of its width. A change to how
  a lookup defaults during construction now reaches every reader at once.
  Behaviour is unchanged.
