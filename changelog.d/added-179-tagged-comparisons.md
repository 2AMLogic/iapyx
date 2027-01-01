- Constant expressions infer the type of a packed `tagged` union value in
  wildcard equality, relational comparisons and `inside` sets. In constant
  functions, `case`, `casez`, `casex` and `case ... inside` also accept
  tagged values in their items and range bounds.
