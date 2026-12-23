- The type of a port that needs an argument a variable declaration of the
  body completes reads that declaration with what the body declares above
  it (IEEE 1800-2017 §13.3, §13.4, §6.20). `input a; input
  [$bits(a)-1:0] b; localparam N = 2; reg [N-1:0] a;` was refused with
  `` a port type that names an argument whose later declaration reads a
  name of the body ``, and `b` is now 2 bits wide, as Verilator 5.054
  reads it. A type named by an identifier, `T a;`, was taken for a
  declaration of its own, so it waited wherever `T` was declared; it is
  now the type the module declares, or the one the body declares above,
  through other parameters. The parameters the body declares are read
  ahead of the port once, and reported once, each after the arguments it
  names are completed. The order of the body is kept: in `reg [N-1:0] a;
  localparam N = 8;` the declaration of `a` reads the module's `N`,
  where Verilator reads the body's, and Icarus Verilog 13.0 refuses each
  of these programs for its own reason. A body whose declarations read
  each other's types in a circle is still an error, and so is a port
  type that needs a variable of the body, `reg [7:0] c; reg
  [$bits(c)-1:0] a;`, which is not elaborated yet: it is never read as a
  name of the module.
