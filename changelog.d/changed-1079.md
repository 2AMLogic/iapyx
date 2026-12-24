- The helpers that give a diagnostic of elaboration its `line:column` and
  collect the errors elaboration reports are held once in the root of the
  differential test of elaboration, beside `ours`, where every module under
  `iapyx/tests/elaboration_differential/` takes them from: four modules
  carried a copy each, and a new module that reports a diagnostic position
  writes none.
