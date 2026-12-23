- A task called as a statement of a function, `t(x);` in the body of a
  function a process calls, is an error at the call, with the code `call`,
  in Verilog-2005 and in SystemVerilog, where it was read without a
  diagnostic: a function calls no task, whether or not the task waits (IEEE
  1800 §13.4). It is reported once, for a module instantiated twice and for
  a function a parameter calls as well. A call inside a `fork ... join_none`
  block of the function (§13.4.4), a system task and a `void` function are
  read as before. The error of a task in the step of a `for` header of a
  function now has the same words. Icarus Verilog 13.0 and Verilator 5.054
  both refuse the call; Icarus Verilog reads it inside a named block of the
  function and refuses it inside a `fork ... join_none` block, where the
  standard is with Verilator.
