- `iapyx::sdf` reads SDF 3.0 files into typed delay and timing-check tables,
  with times in femtoseconds scaled exactly from the file's `TIMESCALE`, one
  diagnostic per malformed or unknown construct, and printing of the tables
  back as SDF. Nothing annotates a design with them yet; see
  `docs/gate-level.md`, "SDF reader coverage", for what is read, ignored and
  refused.
