- Under `default_nettype none`, elaboration now reports each undeclared
  operand of an assignment pattern connected to an input at the name's
  use. It still reports the outer pattern as unsupported (#1539).
