- `iapyx::scan` reads the formatted input of `$sscanf` and `$fscanf`: a
  buffer of bytes, a format and the types of the destinations into the
  values the call assigns, what it returns, how many bytes it consumed and
  a diagnostic per broken rule, checked against both references, with
  `%b %o %d %h %x %f %e %g %c %s %t %u %z` and `%%`. Nothing executes the
  tasks and no file is read. `docs/formatted-input.md` lists each
  conversion and where the references part.
