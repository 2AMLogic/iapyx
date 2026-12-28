- `iapyx::sdf::annotate` applies the tables of an SDF file to an elaborated
  design at a `min:typ:max` corner: the delays of module paths and
  interconnects, pulse limits, timing check limits and specparam values, with
  a warning for each entry that matches nothing. No simulation uses the
  result yet; see `docs/gate-level.md`, "Annotation".
