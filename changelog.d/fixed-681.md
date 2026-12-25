- `Vec2`, the two-state vector of `iapyx-value`, gives what `Vec4` gives for
  `/`, `%` and `**` at a context narrower than an operand: the operand is no
  longer narrowed to the context before the operator runs, so `9'd256 / 9'd2`
  at 8 bits is `8'b10000000`, where it was `8'b00000000`. Both types now run
  one signed-division kernel and one power kernel, `limbs::divmod_signed` and
  `limbs::pow`.
