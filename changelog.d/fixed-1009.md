- `super` in an inline constraint of an object whose class has no base class,
  `q.randomize() with { super.d > 1; }`, is reported once, at `super`. A
  second message that the member was not declared in the class of the object
  being randomized followed it, though the class may declare it.
