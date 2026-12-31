- Constant streaming concatenations accept a type as their slice size,
  including a type parameter or a typedef declared inside a constant function.
  For example, `{<< byte {16'h1234}}` evaluates to `16'h3412` (#179).
