- Constant streaming concatenations now include unparenthesized conditional,
  implication and equivalence expressions. Dropping these operands could
  change a parameter's value and select the wrong generate branch.
