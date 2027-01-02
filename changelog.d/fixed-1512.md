- Name resolution now reads programs declared inside modules and interfaces
  (IEEE 1800-2017 §24.3). A portless program without an explicit instance
  gets one under its own name, so a parent can read members such as `p.v`.
  Elaboration now reports each nested program by name at its keyword.
  Previously the command could silently drop the program's processes.
