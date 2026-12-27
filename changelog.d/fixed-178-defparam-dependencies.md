- A `defparam` whose value reads a parameter another `defparam` sets is
  read again once that one is applied, until no value changes, as Icarus
  Verilog 13.0 and Verilator read a chain: `defparam m.P = 7;` in `top`
  with `defparam u.W = P + 1;` in `m` gives `W = 8`, where the value was
  read once, before `P` changed, and stayed `2`. A target that exists once
  another defparam creates its generate block is found the same way. A
  cycle of defparams, each setting a parameter another reads, is an error
  at each defparam of the cycle, `` `P` is defined in terms of itself: a
  recursive parameter reference ``, where the cycle was read silently.
