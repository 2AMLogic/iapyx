- The `edge` keyword and the `iff` qualifier of an event control are
  elaborated (IEEE 1800-2017 §9.4.2, §9.4.2.3), where each was reported
  as not elaborated yet: an item of the control holds its edge, `edge`
  being a posedge or a negedge, and the condition after `iff`, which
  qualifies that item alone. Read as Verilog-2005, both are syntax
  errors. An event control requires parentheses around an edge keyword
  or an `iff` qualifier, and rejects the `edge [01]` descriptor of a
  timing check.
