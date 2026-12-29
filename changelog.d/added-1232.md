- `iapyx::vpi` has a handle table for design objects, iterators and callbacks
  (`vpi::handles`) and a registry of pending callbacks for the seven reasons
  cocotb registers (`vpi::callbacks`), driven by its caller. No kernel or C
  interface uses them yet. See [`docs/vpi.md`](docs/vpi.md), under "Handles
  and callbacks".
