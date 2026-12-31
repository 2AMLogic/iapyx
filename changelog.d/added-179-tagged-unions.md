- Constant expressions and constant functions read packed tagged unions,
  including `void` members, `tagged` expressions, member accesses checked
  against the tag, and `tagged` patterns in `case ... matches`. A `void`
  member in a structure or union that is not tagged is reported as an error.
