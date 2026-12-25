- A task or a function takes the type of each non-ANSI argument from the
  typing layer, as a constant call does (IEEE 1800 §13.3, §13.4), in place
  of elaboration's own look-ahead. A circular completion, such as
  `input a; reg [$bits(a)-1:0] a;`, in a subroutine a call reaches is now an
  error, where the argument was lowered with a width of 1 bit and no
  message. A body variable that reads the width of an argument completed
  further down reads the completed width.
