/* A VPI application that records the order in which a simulator delivers
 * callbacks. Every delivery prints one line, "<time> <label>"; what each
 * callback registers in turn is in fired() below. run.sh builds and runs it.
 * The registry of iapyx::vpi is compared with these records in
 * docs/vpi.md, "Callback registry".
 */
#include <stdio.h>
#include <string.h>
#include "vpi_user.h"

static unsigned now(void) {
    s_vpi_time t = {vpiSimTime, 0, 0, 0.0};
    vpi_get_time(NULL, &t);
    return t.low;
}

static PLI_INT32 fired(p_cb_data data);
static vpiHandle signal_a;

static vpiHandle add(PLI_INT32 reason, unsigned delay, const char *label) {
    s_vpi_time t = {vpiSimTime, 0, delay, 0.0};
    s_vpi_value v = {0};
    s_cb_data cb = {0};
    cb.reason = reason;
    cb.cb_rtn = fired;
    cb.time = &t;
    cb.user_data = (PLI_BYTE8 *)label;
    if (reason == cbValueChange) {
        t.type = vpiSuppressTime;
        v.format = vpiIntVal;
        cb.value = &v;
        cb.obj = signal_a;
    }
    vpiHandle h = vpi_register_cb(&cb);
    if (!h) vpi_printf("%u refused %s\n", now(), label);
    return h;
}

static int mode(const char *name) {
    s_vpi_vlog_info info;
    int i;
    vpi_get_vlog_info(&info);
    for (i = 0; i < info.argc; i++)
        if (strcmp(info.argv[i], name) == 0) return 1;
    return 0;
}

static PLI_INT32 fired(p_cb_data data) {
    const char *label = (const char *)data->user_data;
    static int changes;
    vpi_printf("%u %s\n", now(), label);
    if (!strcmp(label, "start1")) {
        signal_a = vpi_handle_by_name((PLI_BYTE8 *)"top.a", NULL);
        add(cbValueChange, 0, "value1");
        add(cbValueChange, 0, "value2");
        add(cbAfterDelay, 5, "after5");
        add(cbReadOnlySynch, 0, "readonly1");
        add(cbReadOnlySynch, 0, "readonly2");
        add(cbReadWriteSynch, 0, "readwrite1");
        add(cbReadWriteSynch, 0, "readwrite2");
    } else if (!strcmp(label, "after5")) {
        /* Time 5. Both orders of the two reasons, for the step at time 10. */
        add(cbAfterDelay, 5, "delay-first");
        add(cbNextSimTime, 0, "next-second");
        add(cbNextSimTime, 0, "next-third");
        add(cbAfterDelay, 5, "delay-fourth");
    } else if (!strcmp(label, "delay-first")) {
        /* Registered at the start of a time step. */
        add(cbAfterDelay, 0, "zero-from-start");
        add(cbReadWriteSynch, 0, "readwrite-from-start");
        add(cbReadOnlySynch, 0, "readonly-from-start");
        add(cbNextSimTime, 0, "next-from-start");
    } else if (!strcmp(label, "readwrite-from-start")) {
        add(cbReadWriteSynch, 0, "readwrite-from-readwrite");
        add(cbAfterDelay, 0, "zero-from-readwrite");
    } else if (!strcmp(label, "readonly-from-start")) {
        add(cbReadOnlySynch, 0, "readonly-from-readonly");
        add(cbNextSimTime, 0, "next-from-readonly");
        if (mode("+readwrite-from-readonly"))
            add(cbReadWriteSynch, 0, "readwrite-from-readonly");
        if (mode("+zero-from-readonly"))
            add(cbAfterDelay, 0, "zero-from-readonly");
    } else if (!strncmp(label, "value", 5)) {
        changes++;
    }
    return 0;
}

static void startup(void) {
    add(cbStartOfSimulation, 0, "start1");
    add(cbStartOfSimulation, 0, "start2");
    add(cbEndOfSimulation, 0, "end1");
    add(cbEndOfSimulation, 0, "end2");
}

void (*vlog_startup_routines[])(void) = {startup, 0};
