- `iapyx_value::resolve_net` resolves a net under its net type: `wand`, `wor`
  (and `triand`, `trior`), `tri0`, `tri1`, `supply0`, `supply1`, `uwire` and
  the stored charge of a `trireg`, with per-bit strength bounds
  (IEEE 1800-2017 §6.6, §28.12). The simulator does not call it yet. See
  [`docs/net-resolution.md`](docs/net-resolution.md).
