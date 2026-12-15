# preproc-fuzz

The fuzz target of [`iapyx-preproc`](../../iapyx-preproc): programs spliced
from directive fragments and random bytes, preprocessed for a bounded time,
each checked for what must hold for every input:

- no panic;
- a source map that covers the whole output and names only files and
  expansions that exist ([`SourceMap::check`](../../iapyx-preproc/src/source.rs));
- no more output than `Options::max_output`;
- diagnostics that name a line inside their file.

```sh
cargo run -p preproc-fuzz -- --seconds 60   # one minute, the CI run
cargo run -p preproc-fuzz -- --seconds 600 --seed 1
cargo run -p preproc-fuzz -- --replay preproc-fuzz-crash-*.v
```

A failure prints the input as a Rust byte string, writes it next to the
working directory and exits 1. The generator is seeded, so `--seed` replays
a run exactly. [`.github/workflows/fuzz.yml`](../../.github/workflows/fuzz.yml)
runs one minute on each CI platform; the three cargo commands of
`ci.yml` do not see this crate's run, only its build.
