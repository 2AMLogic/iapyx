- A constraint block written outside its class, `constraint C::k { ... }`, is
  read in the class: its names bind to the members of the class, inherited
  ones included, where each was reported as not declared or bound to a
  declaration of the enclosing scope. Two classes can each complete a
  constraint of one name. A block that no prototype of the class takes, a
  second block for one prototype, and a block before its class or in another
  scope are each reported once.
