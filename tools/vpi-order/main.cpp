// The main loop of the callback-order probe under Verilator. A Verilated
// model delivers no callback by itself: the main program says which reason is
// due, so the order between reasons is this file's. It follows the order the
// main program of cocotb 2.1.0 uses (see docs/vpi.md, "Callback registry").
#include <memory>

#include "Vtop.h"
#include "verilated.h"
#include "verilated_vpi.h"

extern "C" void (*vlog_startup_routines[])(void);

static void values() {
    while (VerilatedVpi::callValueCbs()) {
    }
}

int main(int argc, char **argv) {
    Verilated::commandArgs(argc, argv);
    Verilated::fatalOnVpiError(false);
    const std::unique_ptr<Vtop> top{new Vtop{""}};
    for (int i = 0; vlog_startup_routines[i]; i++) vlog_startup_routines[i]();
    VerilatedVpi::callCbs(cbStartOfSimulation);
    values();
    while (!Verilated::gotFinish()) {
        do {
            do {
                top->eval_step();
                VerilatedVpi::clearEvalNeeded();
                VerilatedVpi::doInertialPuts();
                values();
            } while (VerilatedVpi::evalNeeded());
            VerilatedVpi::callCbs(cbReadWriteSynch);
            VerilatedVpi::doInertialPuts();
            values();
        } while (VerilatedVpi::evalNeeded());
        top->eval_end_step();
        VerilatedVpi::callCbs(cbReadOnlySynch);

        const uint64_t none = ~0ULL;
        const uint64_t mine = VerilatedVpi::cbNextDeadline();
        const uint64_t design = top->eventsPending() ? top->nextTimeSlot() : none;
        const uint64_t next = mine < design ? mine : design;
        if (next == none) break;
        Verilated::time(next);
        VerilatedVpi::callCbs(cbNextSimTime);
        values();
        VerilatedVpi::callTimedCbs();
        values();
    }
    VerilatedVpi::callCbs(cbEndOfSimulation);
    top->final();
    return 0;
}
