- An `edge [01, 10]` list before the event of a timing check argument, the
  `edge_control_specifier` of IEEE 1364-2005 A.7.5.3 and IEEE 1800 A.7.5.3,
  is parsed with its ten edge descriptors, where it was refused with a
  cascade of parse errors. A bare `edge` before an event is read as IEEE 1800
  (A.7.5.3) and reported once as IEEE 1364-2005. Empty lists, missing or
  trailing commas, invalid or split descriptors, and edge controls in limit
  arguments each produce one diagnostic and preserve the following timing
  check (A.7.5.1, A.7.5.2, A.7.5.3). iapyx also accepts upper-case `X` and
  `Z` as specified by A.7.5.3's `z_or_x` production. Icarus Verilog 13.0
  rejects those upper-case spellings, and Verilator 5.054 accepts them with
  its warning that it ignores specify constructs.
