- A hierarchical name written in the body of a class, or in a method of one,
  is searched upward through the instances that enclose the element declaring
  the class, as it is outside a class (IEEE 1800-2017 §23.8, §23.9, §3.2).
  `foo.y` in a method of a class declared in `mid` resolves to the `y` of the
  instance `foo` that encloses each instance of `mid`, and `mid.q + m.q` to
  the `q` of the instance; each was reported as declared nowhere. An element
  two parents instantiate resolves the name in each of them, and a parent
  that lacks it is the one named. A generic interface port read in a class
  body has the interface of its connection in each instance. An enclosing
  instance named `get_randstate` is read before the method built into every
  object. A class of a package or of the compilation unit, which no instance
  encloses, is read from `$root` as before.
