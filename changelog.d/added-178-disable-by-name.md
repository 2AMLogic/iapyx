- A `disable` names a task by its name, `disable tk;`, as it names one
  through a hierarchy (IEEE 1364-2005 clause 11; IEEE 1800-2017 §9.6.2),
  where each was reported as not elaborated yet: the statement takes the
  body of that task as its target, in the instance it is written in, from
  another process, from inside the task, where it returns from it, from
  another task and from a generate block that declares the task. A task no
  call reaches, disabled by its name or through a hierarchy, has no body in
  the design: the statement is held with its name and no target, and ends
  nothing, as both references read it. A function cannot be disabled by its
  name, an error at the statement.
