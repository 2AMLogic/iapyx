- The pass-rate report, `docs/status.md`, covers the parsing and elaboration
  stages of the conformance suite beside the preprocessing stage: each runs
  through `iapyx --stop-after`, and a `[[conformance]]` entry of
  `tools/status/status.toml` can name an exit status, `unsupported_exit`,
  that its stage reads as unsupported, as `3` is for `iapyx`.
