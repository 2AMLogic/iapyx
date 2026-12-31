- Constant streaming concatenations accept a type as their slice size,
  including a typedef or type parameter. For example, `{<< byte {16'h1234}}`
  evaluates to `16'h3412` (#179).
