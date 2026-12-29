- A constant function whose argument types are completed from its body, as
  `input [7:0] a;` completed by `reg [N-1:0] a;` where `N` calls the function
  again, reached its call-depth limit on a debug build with a stack of at
  least 1.9 MB and overflowed the 2 MiB test thread of the ARM64 CI job. Each
  level of that recursion now takes about a third less stack: the functions on
  its path keep fewer temporaries in their frames while the nested call runs.
  Measured on an x86-64 debug build, the limit is now reached within 1250 KiB
  where 1900 KiB were needed before; `max_call_depth` and the diagnostic are
  unchanged.
