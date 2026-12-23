- The nonblocking event trigger `->>`, with the delay or event control
  written before its event, and the `disable fork` and `wait fork`
  statements are elaborated (IEEE 1800-2017 §15.5.1, clause 9), where each
  was reported as not elaborated yet: the trigger holds its event and its
  control, and each of the two statements is held on its own. Read as
  Verilog-2005, each is a syntax error.
