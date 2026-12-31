- A module port and its actual are checked when either is an unpacked
  array: another shape or element type, or a value that is no array on an
  unpacked port, is an error at the connection, where it was accepted
  silently (IEEE 1800 §7.6, §23.3.3.5).
