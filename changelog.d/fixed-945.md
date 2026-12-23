- A constant function whose body completes its arguments from a parameter
  that calls another such function no longer multiplies the time of
  elaboration at each function of the chain. The types of the arguments are
  resolved once for each function in an evaluation, not again for every
  call. The types, the values and the diagnostics are as before.
