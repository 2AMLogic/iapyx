- The `break` and `continue` statements (IEEE 1800-2017 §12.8) are
  elaborated as statements of their own, where each was reported as not
  elaborated yet: `break;` jumps out of the enclosing loop, and
  `continue;` to the end of its statement and on to the control of the
  loop. Each can only be used in a loop, and neither inside a fork-join
  block to control a loop outside the block; elsewhere each is an error
  at its keyword. Read as Verilog-2005, each is a call of a task.
