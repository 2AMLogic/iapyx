- Elaboration holds a cast to `void` as a statement, `void'(f(x));`,
  `void'(f);` and `void'($urandom);`, as the call it makes (IEEE 1800
  §13.4.1), where it was reported as not elaborated yet. A task and what is
  no call are errors under the cast.
