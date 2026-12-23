- A `timeunit` or `timeprecision` declaration now reads an underscore in its
  number, as in `timeunit 1_0ns;`, which is read as `10ns` (IEEE 1800-2017
  §5.7.1). It was reported as not reading as a time unit.
