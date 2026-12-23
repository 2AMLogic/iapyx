- The `iapyx` command runs the front end over the files of its command
  line, read as one design: preprocessing, parsing and elaboration, with
  `-I` and `-D` as `iapyx-preproc` takes them, `--top` for the module to
  elaborate from, `--verilog` for Verilog-2005 and `--stop-after` for the
  last stage to run, `parsing` or `elaboration`. A run asked to simulate is
  refused, because the kernel is not built. Each diagnostic is printed with
  its file, line and column, and the exit status is 0 for a design that is
  accepted, 1 for one that is rejected and 3 when at least one error is a
  construct iapyx does not read yet, whatever other errors come with it.
- `tools/conformance/conformance run` takes `--unsupported-exit STATUS`: a
  step that exits with that status is unsupported whatever it printed, so a
  simulator that keeps an exit status for what it does not support yet needs
  no `--unsupported-regex`. The results record the status under `options`.
  With it the suite's `parsing` and `elaboration` tests run through the
  `iapyx` command; `tools/conformance/README.md` has both invocations.
