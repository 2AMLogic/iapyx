- `iapyx-preproc` now reads one macro name after `` `elsif ``, just as it
  does after `` `ifdef ``. It keeps code on the same line when the branch is
  taken, including the subtraction in `` `elsif B - 1 ``. This removes the
  constant-expression extension and the public `iapyx_preproc::expr` module.
