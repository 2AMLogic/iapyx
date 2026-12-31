- In SystemVerilog, an array of module instances can split an unpacked
  array by element, left to left, as in `leaf u[1:0] (.a(d), .y(q));`.
  Each instance takes the whole actual when it matches the port's unpacked
  dimensions (IEEE 1800 §23.3.3.5).
