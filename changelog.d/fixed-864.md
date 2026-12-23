- In IEEE 1800, a class, a package, an interface or a program that lacks a
  closer no longer takes the rest of the file with it. The parser read all
  that followed as items of the open body and reported nearly every line:
  with 100 good modules after it, one missing `endfunction` in any of the
  four gave 301 errors and none of the 100 was in the tree. The body now
  ends at the next module, primitive, configuration or package, and a
  class, a package or a program also at the next interface or program,
  which the grammar nests in an interface only. That source gives 1 error,
  and all 100 modules are read. The attributes before a description, and
  the `extern` of a program declared elsewhere, stay with it: a body and a
  statement list that lack a closer both end before them, and so does a
  statement that stops short, such as `f = n` without its `;` or `if (n)`
  without its body, which took the first module after it. The name after
  the closer of the body, `endclass : c`, adds no errors of its own, and a
  `fork` without its `join` no longer reads the next token as the closer. A
  program with a name inside a class, a package or another program, which
  IEEE 1800 does not allow (§A.1.7, §A.1.9, §A.1.11), was accepted and is
  now an error.
