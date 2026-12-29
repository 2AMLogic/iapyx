- Name resolution expands ranged enum literals. An enum declared with
  `BUSY[3]` puts `BUSY0`, `BUSY1` and `BUSY2` in its enclosing scope,
  where other declarations can reference or import them.
