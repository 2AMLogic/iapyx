- A delay without parentheses is read as the number or the name it is (IEEE
  1364-2005 and IEEE 1800-2017 A.2.2.3 `delay_value`) and no longer as a
  whole expression. `q <= #D -x;`, `q <= #D (x & y);`, `q <= #1 'b0;`,
  `and #D (o, x, y);` and `#D ++i;` are read, where the operand after the
  delay was taken into it and the statement refused. `#r + b r = 1;`,
  `#8'd5 r = 1;` and `wire #1:2:3 w;` are reported, `a delay that is an
  expression requires parentheses`, where they were accepted.
