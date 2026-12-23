- A decimal number that writes a second `x` or `z` digit, such as `8'dzz`,
  `8'dz_z`, `8'dxx` and `8'd?z`, is an error wherever it is written,
  reported at the literal as
  ``a decimal number may not have more than one `x` or `z` digit``. The
  grammar writes one such digit, with underscores after it (IEEE 1364-2005
  Annex A.8.7; IEEE 1800-2017 Annex A.8.7), so `8'dx`, `8'dz_` and `8'd?`
  are read as before, and the rule is the same in either case, with `?`,
  and whatever the size and the sign: `8'dZz`, `8'd??`, `'dzz` and `8'sdzz`
  are errors too. Each was read as a number whose every bit is `x` or `z`.
  `8'dxz`, which was already an error, is now reported in these words.
  Icarus Verilog 13.0 refuses each of the four literals named first with a
  syntax error, and Verilator 5.054 reads each.
