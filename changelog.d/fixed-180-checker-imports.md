- Checker instances now resolve imports in source order, including through
  `$unit::` and in `bind` directives. A later wildcard import preserves the
  checker selected by an earlier instance.
