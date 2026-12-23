- The `foreach` loop (IEEE 1800-2017 §12.7.3) is elaborated, where it was
  reported as not elaborated yet: the statement holds its array and, for
  each loop variable, the dimension of the array it iterates, from the
  left bound to the right bound, with the bounds of the instance the loop
  stands in. A loop variable is a read-only `int` of the scope the loop
  opens. A loop variable past the dimensions of the array, one with the
  name of the array and a write to one are errors, and so is a loop over
  what has no dimension, a scalar, a `real` or an event, at its name. The
  characters of a string count as one dimension. A select of an array
  or an array through a hierarchy as the array, and a loop over the
  characters of a string, are reported as not elaborated yet.
