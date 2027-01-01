- Internal: the checks of a constant function collect the terms of an `if`
  condition and of a `?:` condition once per visit, where they collected them
  twice. No diagnostic or result changes.
