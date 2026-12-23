- The parser reports an unexpected item keyword once when an attribute
  precedes it in a module, a package or at file scope. When a declaration
  is missing its semicolon, the parser keeps the missing-semicolon error
  without reporting the same token again as an unexpected item.
