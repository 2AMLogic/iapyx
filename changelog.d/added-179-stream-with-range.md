- Constant streaming concatenations read the `with` range of a stream
  expression, as in `{>>{data with [0 +: len]}}` (IEEE 1800-2017
  §11.4.14.4). The operand gives the elements the range names, of a
  fixed-size array, a dynamic array or a queue, in parameter initializers,
  casts and constant functions.
