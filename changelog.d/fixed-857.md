- In a module, a function, a task or a `randsequence` that lacks its
  `endfunction`, `endtask`, `}` or `endsequence` no longer takes the rest
  of the file with it. The parser read all that followed as statements of
  the open body and reported nearly every line: with 100 good modules after
  it, one missing `endfunction` gave 401 errors and none of the 100 was in
  the tree. The body now ends where the next module, primitive or
  configuration starts, or in IEEE 1800 the next interface, package or
  program, as the statements of a `begin` that lacks its `end` do. That
  source gives 3 errors, and 99 of the 100 modules are read; recovery still
  skips the header of the first.
