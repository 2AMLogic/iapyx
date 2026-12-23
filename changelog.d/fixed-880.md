- SystemVerilog `extern module`, `extern macromodule`, `extern interface`
  and `extern program` headers end at their semicolon and can appear inside
  the module and interface bodies that allow them. A missing closer leaves
  the following header intact. Elaboration reports each header once and
  uses the separately written definition for instances and their members.
