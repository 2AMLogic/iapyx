- A method called on a receiver in parentheses is read at the start of a
  statement, `(c).m();` and, its argument list being optional, `(c).m;`, as
  a subroutine call statement with the parentheses for the receiver
  (IEEE 1800-2017 A.6.9, A.8.2, A.8.4). An assignment to a member of a
  parenthesized expression, `(v).a = 1;`, stays unread, as Annex A derives
  no left-hand side for it (A.8.5), and reports `a member of a
  parenthesized expression is not a left-hand side`; Verilator 5.054 reads
  the form and Icarus Verilog 13.0 refuses it.
