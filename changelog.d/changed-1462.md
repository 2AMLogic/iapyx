- The type checker now uses the resolved bit query to determine its result
  type. `$countones` still returns `int`, and `$onehot`, `$onehot0` and
  `$isunknown` still return `bit`.
