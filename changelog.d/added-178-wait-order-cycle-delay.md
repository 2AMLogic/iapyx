- A `wait_order`, `wait_order ( event, ... ) statement [else statement]`,
  and a cycle delay, `## count statement`, are held on the statement as
  they are written (IEEE 1800 §15.5, §14.13), where each was reported as
  not elaborated yet: the named events of the first and the count of the
  second, with the statements they hold, in a process, in a loop and in a
  task. An event of a `wait_order` that is no named event is an error at
  the event with the code `event_control`.
