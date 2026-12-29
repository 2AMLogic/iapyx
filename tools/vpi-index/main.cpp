// The main loop of the indexed-lookup probe under Verilator: run the model
// and deliver the value changes of each time step.
#include <memory>

#include "Vtop.h"
#include "verilated.h"
#include "verilated_vpi.h"

extern "C" void (*vlog_startup_routines[])(void);

int main(int argc, char **argv) {
    Verilated::commandArgs(argc, argv);
    Verilated::fatalOnVpiError(false);
    const std::unique_ptr<Vtop> top{new Vtop{""}};
    for (int i = 0; vlog_startup_routines[i]; i++) vlog_startup_routines[i]();
    VerilatedVpi::callCbs(cbStartOfSimulation);
    while (!Verilated::gotFinish()) {
        top->eval();
        while (VerilatedVpi::callValueCbs()) {
        }
        if (!top->eventsPending()) break;
        Verilated::time(top->nextTimeSlot());
    }
    top->final();
    return 0;
}
