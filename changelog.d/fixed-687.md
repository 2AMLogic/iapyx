- `` `include "/dev/null" `` reads the empty file, as Icarus Verilog 13.0 and
  Verilator 5.054 read it, where the preprocessor reported that it could not
  find the include file. The search passes over directories and reports an error
  at the directive for other special files such as named pipes.
