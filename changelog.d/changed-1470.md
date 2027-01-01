- Internal: the type checker's diagnostics take the spelling of a binary operator
  from the syntax crate, which already names every token, where typing kept a
  second table of the same spellings. No diagnostic, range or public signature
  changes.
