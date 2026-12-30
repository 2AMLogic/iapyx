- `iapyx::vpi::Lookup` finds elements, slices, bits and packed part selects of
  nets and variables, by name (`mem[3]`, `bus[5:2]`) and by index (`index`,
  `multi_index`), reports their types, properties, parents and ranges, and the
  callback registry takes a value change of a word, a part or a bit. The
  behaviour and the reference differences are in
  [`docs/vpi.md`](docs/vpi.md) (#1278).
