- A constant function whose body declares a name in error above the
  declaration that completes an argument, as `reg w [zz-1:0];` before
  `reg [$bits(w)-1:0] a;`, is refused with that error alone. A second error
  said the argument was completed from a declaration that reads its own
  type, which the program does not do; an argument whose completing
  declaration does read its type, directly, through a declaration of the
  body or through the type of a port, is still one error naming an argument
  of the circle, and is named after the error where such a circle stands
  beside one. Both references refuse each program, the circle through the
  port as a circle and the others for the error in `w` alone;
  `docs/elaboration-coverage.md` records what each says.
