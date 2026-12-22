- An escaped identifier is no longer read as the keyword it spells, so a
  `` `resetall `` after the last module of a file is not reported as
  `` `resetall` is not allowed inside a design element `` because that
  module declares `wire \module ;`, `wire \x.module ;`, `wire \a//b ;` or
  `wire \a"module ;`. An escaped identifier (IEEE 1800-2023 §5.6.1) runs
  from its backslash to the next white space: what it spells is its name,
  and a quote or the start of a comment inside it opens neither. The
  preprocessor now reads it that way, so an `endmodule` inside one closes
  nothing either, and a `` `resetall `` that stands inside a module is
  still reported after `wire \endmodule ;`. A macro use inside an
  identifier expands as before, and nothing separates its expansion from
  the identifier: `` \x`EMPTY-module `` still gives `\x-module`.
