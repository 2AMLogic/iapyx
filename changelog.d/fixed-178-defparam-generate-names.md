- A `defparam` that uses the generated name of an unnamed block now reports
  an error at the name. An explicitly named block such as `begin : genblk1`
  can still receive the override, including from a nested instance.
