- A port type that needs an argument reads the declaration that completes
  it with what the body declares above it, as the body reads its
  declarations in their order (IEEE 1800-2017 §13.3, §13.4, §6.20.2,
  §6.5): a variable the body declares, `reg [7:0] c; reg [$bits(c)-1:0]
  a;`, and a port after the port being read, `input [7:0] c;`, were
  refused with `` a port type that names an argument whose later
  declaration reads a name of the body ``, and each is now read once, as
  Verilator 5.054 reads it: `b` is 8 bits wide. Completed through a type
  parameter of the body, Icarus Verilog 13.0 reads the same programs. What
  stands below the declaration is not read: in `reg [$bits(c)-1:0] a;
  reg [7:0] c;` the declaration of `a` reads the module's `c`, and `b`
  is 32 bits, as Icarus Verilog reads it, where Verilator reads the
  body's. A port written above the variable still reads the name as it
  stood there, so `input [$bits(a)+$bits(c)-1:0] b;` is 40 bits, as
  Icarus Verilog reads it and not as Verilator, which gives 16. A body
  that reads its own widths in a circle is an error still.
