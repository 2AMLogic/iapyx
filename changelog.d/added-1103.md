- `iapyx::memfile` reads the files of `$readmemb` and `$readmemh` into the
  writes they make, with a diagnostic per broken rule of the file and of the
  addresses, and writes the words of a memory as `$writememb` and
  `$writememh` do, so that a written file reads back into the same memory.
  The words are checked against both references. Nothing executes the tasks
  yet. `docs/memory-files.md` holds the rules and where the references part.
