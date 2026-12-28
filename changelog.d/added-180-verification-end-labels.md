- Name resolution reports a label after `endgroup`, `endsequence`,
  `endproperty` or `endclocking` that does not name the construct it closes, at
  the label; a label that names it is a reference to the declaration (IEEE 1800
  A.2.10, A.2.11, A.6.11).
- Name resolution reads a clocking block's signals and assertion declarations
  as `cb.name`, and checks that the name in `default clocking name;` is a
  clocking block (IEEE 1800 §14.2, §14.3, §14.11).
