- A method called on a value whose type has none — an integral type that is
  no enum, a real, a struct or union, or a chandle — is an error at the name,
  `` `len` is not a method of a value of type `int` ``, in a constant
  expression and in a constant function, whether or not the statement runs.
  Before, a statement that does not run was accepted, and elsewhere the call
  was reported as not supported or as a call of the variable (#179).
