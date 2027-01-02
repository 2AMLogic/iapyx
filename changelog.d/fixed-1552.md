- An undeclared count of a string replication in a port connection now
  declares its implicit net also where the string is a local, an argument or
  the return variable of a task or a function, or a local of a named block in
  one, as in `leaf v(.p({m{child.s}}));` with `task child; string s;` (IEEE
  1800-2017 §6.10, §6.16, §23.6). A packed one under the same path as a
  string of an enclosing instance is the nearer of the two, and its count
  declares no net.
