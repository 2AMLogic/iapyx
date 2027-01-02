- Constant expressions can build fixed-size unpacked arrays, dynamic arrays
  and queues with `{...}` (IEEE 1800 §10.10). A constant function can now
  append to a queue with `q = {q, 7}`, prepend with `q = {3, q}` and join
  slices to insert or delete elements (§7.10.4). An associative array
  contributes its stored values in key order when spliced into the result.
