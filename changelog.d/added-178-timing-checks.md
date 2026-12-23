- The system timing checks of a specify block are read into the design (IEEE
  1364-2005 clause 15; IEEE 1800 clause 31), where each was reported as not
  elaborated yet: `$setup`, `$hold`, `$setuphold`, `$recovery`, `$removal`,
  `$recrem`, `$skew`, `$timeskew`, `$fullskew`, `$period`, `$width` and
  `$nochange`. Each instance holds its checks, `Design::timing_checks_of`,
  with the reference and the data event on ports of the instance or constant
  selects of them, their edges, `edge [01, x1]` lists and `&&&` conditions,
  the limits as they are written, the notifier, and the conditions, the
  delayed signals and the flags some checks take;
  `Design::timing_check_text` writes a check back and the `elaborate`
  example lists them. The rules of clause 31 are errors, under the new
  diagnostic code `timing_check`: an argument that is missing or one too
  many (A.7.5.1), a name that is no timing check (§31.2), an event that is
  not on a port (A.7.3), an event of `$width` or `$period` without an edge
  (§31.4.4, §31.4.5), a reference event of `$nochange` other than a `posedge`
  or a `negedge` (§31.4.6), a limit that is no constant or is negative where
  the check takes none, a condition that calls a system task or computes
  with a named event and so has no value, and a notifier that is no variable
  (§31.6). SystemVerilog may compare two events in a condition or test one
  (IEEE 1800-2017 §15.5.5.3). A check with a syntax error is held by no instance. The
  parser now reads a `min:typ:max` without parentheses as an argument of a
  timing check, `$setuphold(posedge clk, d, 0:0:0, 1:2:3)`, but for a
  threshold and an event-based flag, which take it in parentheses, and for
  a notifier and a delayed signal, which are names (A.7.5.2). The
  design holds the checks and nothing runs them yet: no violation is
  reported and no notifier toggles. Pulse style declarations and
  `PATHPULSE$` specparams are still reported as not elaborated yet.
