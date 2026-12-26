- Name resolution now applies instance overrides to the right module
  parameter when an escaped name such as `\Q+ ` is passed to a class
  specialization. It could previously ignore the override or apply it to
  `\\Q+ `. Symbol names and diagnostics now keep the backslash for these
  names, as elaboration does. An escaped simple name such as `\Q ` still
  names `Q`.
