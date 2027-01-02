- In a port connection such as `leaf v(.p({m{child.s}}));`, the count
  `m` now declares an implicit net when `child.s` names a static string
  in a task, function or named block (IEEE 1800-2017 §6.10, §6.16, §23.6).
  This includes arguments and function return variables. A nearer packed
  local hides an enclosing string and the count declares no net. A
  hierarchical reference to an automatic local is rejected even when no
  call reaches the subroutine.
- A dimension of a variable of a task or function reads the declarators
  before it in the same declaration: in `string a[2], s[$size(a)];`, `s`
  has two elements whatever an enclosing `a` is (IEEE 1800-2017 §23.9).
