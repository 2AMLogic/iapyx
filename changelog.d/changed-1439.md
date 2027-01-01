- `v.index(N)` of the iterator of an array reduction, for a dimension of the
  array after the first, is now an error at `N` that cites IEEE 1800-2017
  §7.12.4, and a key iterator given the `index` of an iterator
  (`a.first(item.index)`) is an error at the argument. Both were reported
  as constructs not read yet.
