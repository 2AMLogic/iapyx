/* Boundary profiler for cocotb's VPI shim, by import renaming.
 *
 * Loaded the way tools/vpi-trace/vpi_shim.c is loaded: patch_undef.py renames
 * the undefined vpi_* imports of a copy of cocotb's shim to xpi_*, and this
 * library defines those xpi_* functions. Where the tracer logs one line per
 * call, this one keeps running totals in memory and writes them once, as
 * JSON, to $IAPYX_PROFILE_OUT when the simulator finishes or the process
 * exits. Nothing is written when that variable is unset.
 *
 * What is measured, all on CLOCK_MONOTONIC (the clock of Python's
 * time.monotonic(), so a caller can place its own stamps on the same line):
 *
 *  - every VPI routine cocotb calls: the number of calls and the time spent
 *    inside, also split by whether the call was made from inside a callback
 *    and from inside Python (cocotb_profile_hook.py marks Python entries);
 *  - every callback the simulator makes into cocotb: vpi_register_cb hands
 *    the simulator a function of ours that times cocotb's handler;
 *  - the rising edges of one signal, the clock, by a value-change callback
 *    this library registers itself; the first few with their simulation time;
 *  - the simulation time at which every timer cocotb registers fires, placed
 *    by the clock, to count the timers that fire at one simulation time;
 *  - the distinct names cocotb asks vpi_handle_by_name for.
 *
 * Build (profile.py install does this):
 *   cc -O2 -shared -fPIC -o libvpi_profile.so profile_shim.c -I<dir with vpi_user.h> -ldl
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include "vpi_user.h"
#include "sv_vpi_user.h"

/* The patched copy binds its renamed imports xpi_* here; they forward to vpi_*. */
#define vpi_chk_error xpi_chk_error
#define vpi_control xpi_control
#define vpi_free_object xpi_free_object
#define vpi_get xpi_get
#define vpi_get_str xpi_get_str
#define vpi_get_time xpi_get_time
#define vpi_get_value xpi_get_value
#define vpi_get_vlog_info xpi_get_vlog_info
#define vpi_handle xpi_handle
#define vpi_handle_by_index xpi_handle_by_index
#define vpi_handle_by_name xpi_handle_by_name
#define vpi_iterate xpi_iterate
#define vpi_put_value xpi_put_value
#define vpi_register_cb xpi_register_cb
#define vpi_remove_cb xpi_remove_cb
#define vpi_scan xpi_scan

/* ----------------------------------------------------------------- clocks */

static uint64_t now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000u + (uint64_t)ts.tv_nsec;
}

/* The timeline. `activity` brackets everything the simulator does through
 * cocotb; lib_load and lib_exit bracket the life of this library. */
static uint64_t t_lib_load, t_lib_exit, t_first_activity, t_last_activity, t_first_callback;
static int have_activity;

static void activity(uint64_t t) {
    if (!have_activity) {
        t_first_activity = t;
        have_activity = 1;
    }
    if (t > t_last_activity) t_last_activity = t;
}

/* --------------------------------------------------------- VPI call totals */

/* name, return type, parameter list, argument list; the three routines with
 * a body of their own follow the two lists. */
#define ROUTINES(X)                                         \
    X(vpi_chk_error, PLI_INT32, (p_vpi_error_info info), (info)) \
    X(vpi_free_object, PLI_INT32, (vpiHandle object), (object)) \
    X(vpi_get, PLI_INT32, (PLI_INT32 property, vpiHandle object), (property, object)) \
    X(vpi_get_str, PLI_BYTE8 *, (PLI_INT32 property, vpiHandle object), (property, object)) \
    X(vpi_get_vlog_info, PLI_INT32, (p_vpi_vlog_info vlog_info), (vlog_info)) \
    X(vpi_handle, vpiHandle, (PLI_INT32 type, vpiHandle ref), (type, ref)) \
    X(vpi_handle_by_index, vpiHandle, (vpiHandle object, PLI_INT32 index), (object, index)) \
    X(vpi_iterate, vpiHandle, (PLI_INT32 type, vpiHandle ref), (type, ref)) \
    X(vpi_put_value, vpiHandle, (vpiHandle object, p_vpi_value value, p_vpi_time time, PLI_INT32 flags), \
      (object, value, time, flags)) \
    X(vpi_remove_cb, PLI_INT32, (vpiHandle cb_obj), (cb_obj)) \
    X(vpi_scan, vpiHandle, (vpiHandle iterator), (iterator))
#define VOID_ROUTINES(X) \
    X(vpi_get_time, void, (vpiHandle object, p_vpi_time time), (object, time)) \
    X(vpi_get_value, void, (vpiHandle expr, p_vpi_value value), (expr, value))

#define ENUM(name, ret, params, args) R_##name,
enum { ROUTINES(ENUM) VOID_ROUTINES(ENUM) R_vpi_handle_by_name, R_vpi_register_cb, R_vpi_control, R_COUNT };
#undef ENUM

static const char *const routine_name[R_COUNT] = {
#define NAME(name, ret, params, args) #name,
    ROUTINES(NAME) VOID_ROUTINES(NAME)
#undef NAME
    "vpi_handle_by_name", "vpi_register_cb", "vpi_control"
};

struct routine {
    uint64_t calls, ns, in_callback_ns, in_python_ns;
};
static struct routine routine[R_COUNT];

static unsigned callback_depth, python_depth;
static uint64_t python_entries;

static void account(int r, uint64_t ns) {
    routine[r].calls++;
    routine[r].ns += ns;
    if (callback_depth) routine[r].in_callback_ns += ns;
    if (python_depth) routine[r].in_python_ns += ns;
}

/* The simulator's definition. The main executable is first in the default
 * search order, so this never resolves back into this library. */
static void *real(const char *name) { return dlsym(RTLD_DEFAULT, name); }

/* -------------------------------------------------------------- callbacks */

#define REASONS(X)                           \
    X(cbValueChange) X(cbAtStartOfSimTime) X(cbReadWriteSynch) X(cbReadOnlySynch) \
    X(cbNextSimTime) X(cbAfterDelay) X(cbStartOfSimulation) X(cbEndOfSimulation)
#define ENUM(name) CB_##name,
enum { REASONS(ENUM) CB_COUNT };
#undef ENUM
static const char *const reason_name[CB_COUNT + 1] = {
#define NAME(name) #name,
    REASONS(NAME)
#undef NAME
    "other"
};
static struct { uint64_t calls, ns, into_python; } callback_stat[CB_COUNT + 1];

static int reason_index(int reason) {
    switch (reason) {
#define CASE(name) case name: return CB_##name;
        REASONS(CASE)
#undef CASE
        default: return CB_COUNT;
    }
}

static PLI_INT32 (*cocotb_callback)(p_cb_data);
static uint64_t callbacks_unwrapped;
static void (*r_get_time)(vpiHandle, p_vpi_time);

static void ensure_clock(void);

/* The function the simulator calls in place of cocotb's handler. cocotb
 * queues a callback that arrives while its handler is reacting and runs it
 * before returning, so one call here is one visit to cocotb. */
static PLI_INT32 profile_callback(p_cb_data cb_data) {
    uint64_t t0 = now_ns();
    activity(t0);
    if (!t_first_callback) {
        t_first_callback = t0;
        ensure_clock();
    }
    int r = reason_index(cb_data->reason);
    callback_stat[r].calls++;
    uint64_t entries = python_entries;
    callback_depth++;
    PLI_INT32 rc = cocotb_callback(cb_data);
    callback_depth--;
    uint64_t t1 = now_ns();
    callback_stat[r].ns += t1 - t0;
    if (python_entries != entries) callback_stat[r].into_python++;
    activity(t1);
    return rc;
}

/* ----------------------------------------------------------- Python entries */

static uint64_t python_ns, python_first_ns;
/* Entries could nest: a reaction that registers a callback the simulator
 * fires at once. Each entry is credited with its own time, what it spent
 * outside the entries nested in it, so the sum is the time Python was on
 * the stack, counted once. */
#define PYTHON_DEPTH_MAX 64
static uint64_t python_t0[PYTHON_DEPTH_MAX], python_nested[PYTHON_DEPTH_MAX];

/* Called by cocotb_profile_hook.py around every function the simulator's
 * GPI layer is given to call in Python. Entries do not nest in practice:
 * cocotb's first, load_entry, returns before the first test runs. The own
 * time of that first entry, python_first_ns, is cocotb's start-up inside the
 * simulation: importing the test modules and discovering the tests. */
void xprof_python_enter(void) {
    python_entries++;
    if (python_depth < PYTHON_DEPTH_MAX) {
        python_nested[python_depth] = 0;
        python_t0[python_depth] = now_ns();
    }
    python_depth++;
}

void xprof_python_exit(void) {
    if (python_depth == 0) return;
    unsigned level = --python_depth;
    if (level < PYTHON_DEPTH_MAX) {
        uint64_t dt = now_ns() - python_t0[level];
        python_ns += dt - python_nested[level];
        if (level) python_nested[level - 1] += dt;
        else if (!python_first_ns) python_first_ns = dt - python_nested[level];
    }
}

/* ------------------------------------------------------------------- clock */

#ifndef PROFILE_EDGE_TIMES
#define PROFILE_EDGE_TIMES 4096
#endif
static struct { uint32_t high, low; } edge_time[PROFILE_EDGE_TIMES];
static unsigned edge_times, rising_edges, falling_edges, clock_last = vpiX;
static uint64_t clock_period; /* simulation units: the smallest gap between two recorded rising edges */
static char clock_full[256];
static int time_precision;

static void (*r_get_value)(vpiHandle, p_vpi_value);
static PLI_BYTE8 *(*r_get_str)(PLI_INT32, vpiHandle);

/* A rising edge is a change of the clock to 1, from 0 or from X or Z. */
static PLI_INT32 clock_callback(p_cb_data cb_data) {
    s_vpi_value value;
    value.format = vpiScalarVal;
    r_get_value(cb_data->obj, &value);
    int v = value.value.scalar;
    if (v == vpi1 && clock_last != vpi1) {
        rising_edges++;
        if (edge_times < PROFILE_EDGE_TIMES) {
            s_vpi_time t;
            t.type = vpiSimTime;
            r_get_time(NULL, &t);
            if (edge_times) {
                uint64_t gap = (((uint64_t)t.high << 32) | t.low)
                    - (((uint64_t)edge_time[edge_times - 1].high << 32) | edge_time[edge_times - 1].low);
                if (!clock_period || gap < clock_period) clock_period = gap;
            }
            edge_time[edge_times].high = t.high;
            edge_time[edge_times].low = t.low;
            edge_times++;
        }
    } else if (v != vpi1 && clock_last == vpi1) {
        falling_edges++;
    }
    clock_last = v;
    return 0;
}

static void try_clock(vpiHandle scope, const char *name) {
    vpiHandle (*by_name)(PLI_BYTE8 *, vpiHandle) = real("vpi_handle_by_name");
    vpiHandle (*register_cb)(p_cb_data) = real("vpi_register_cb");
    vpiHandle clk = by_name((PLI_BYTE8 *)name, scope);
    if (!clk) return;
    static s_cb_data cb;
    static s_vpi_value value;
    const char *full = (const char *)r_get_str(vpiFullName, clk);
    snprintf(clock_full, sizeof clock_full, "%.255s", full ? full : name);
    cb.reason = cbValueChange;
    cb.cb_rtn = clock_callback;
    cb.obj = clk;
    cb.time = NULL;
    cb.value = &value;
    value.format = vpiScalarVal;
    cb.index = 0;
    cb.user_data = NULL;
    register_cb(&cb);
}

/* Once, at the first callback cocotb receives: the simulation has started by
 * then, and iteration is refused earlier, while the simulator is still
 * registering system tasks. The clock is the first signal, under the
 * toplevel cocotb was given, whose name is in IAPYX_PROFILE_CLOCK, a
 * comma-separated list that defaults to clk, clk_i, clock; failing that,
 * the same names in the first root module. A design with another clock, or
 * several, has none counted. The library's own VPI calls
 * go straight to the simulator's routines, so none of them is counted. */
static int clock_tried, clock_found;

/* The first name of a comma-separated list that is a signal of `scope`. */
static void try_candidates(const char *candidates, vpiHandle scope) {
    char name[256], qualified[512];
    const char *top = NULL;
    if (!scope) {
        top = getenv("COCOTB_TOPLEVEL");
        if (!top || !*top) return;
    } else {
        top = (const char *)r_get_str(vpiFullName, scope);
    }
    for (const char *p = candidates; p && *p && !clock_full[0];) {
        const char *comma = strchr(p, ',');
        size_t n = comma ? (size_t)(comma - p) : strlen(p);
        if (n && n < sizeof name) {
            memcpy(name, p, n);
            name[n] = 0;
            snprintf(qualified, sizeof qualified, "%s.%s", top, name);
            try_clock(NULL, qualified);
        }
        p = comma ? comma + 1 : NULL;
    }
}

static void ensure_clock(void) {
    if (clock_tried) return;
    clock_tried = 1;
    r_get_value = real("vpi_get_value");
    r_get_time = real("vpi_get_time");
    r_get_str = real("vpi_get_str");
    PLI_INT32 (*get)(PLI_INT32, vpiHandle) = real("vpi_get");
    vpiHandle (*iterate)(PLI_INT32, vpiHandle) = real("vpi_iterate");
    vpiHandle (*scan)(vpiHandle) = real("vpi_scan");
    PLI_INT32 (*free_object)(vpiHandle) = real("vpi_free_object");
    time_precision = get(vpiTimePrecision, NULL);
    const char *candidates = getenv("IAPYX_PROFILE_CLOCK");
    if (!candidates || !*candidates) candidates = "clk,clk_i,clock";
    try_candidates(candidates, NULL);
    vpiHandle roots = iterate(vpiModule, NULL);
    if (roots) {
        vpiHandle root = scan(roots);
        if (root && !clock_full[0]) try_candidates(candidates, root);
        free_object(roots);
    }
    clock_found = clock_full[0] != 0;
}

/* ------------------------------------------------------------------ timers */

/* Open-addressed tables of simulation times and of names. The timer table
 * holds a distinct time per half period over half a million clocks; what
 * does not fit is counted as overflow and changes no other count. */
#define TIMER_BITS 20
#define TABLE_BITS 16
#define TIMER_SIZE (1u << TIMER_BITS)
#define TABLE_SIZE (1u << TABLE_BITS)
struct slot {
    uint64_t key;
    uint32_t used, count;
};
static struct slot timer_table[TIMER_SIZE];
static uint64_t timers_registered, timer_times, timers_at_one_time, timer_overflow;

static uint64_t mix(uint64_t x) {
    x ^= x >> 33;
    x *= 0xff51afd7ed558ccdULL;
    x ^= x >> 33;
    x *= 0xc4ceb9fe1a85ec53ULL;
    x ^= x >> 33;
    return x;
}

/* Simulation times at which the timers cocotb registers fire, counted per
 * distinct time. cocotb gives cbAfterDelay a delay relative to now, and this
 * library makes no VPI call of its own during a bench, so now is placed by
 * the clock: the last rising edge, plus half a period while the clock is
 * low. The figure is exact for the constant clock every corpus bench runs,
 * and counts the delays alone when no clock was found. */
static uint64_t timer_fire_time(uint32_t high, uint32_t low) {
    uint64_t fire = ((uint64_t)high << 32) | low;
    if (clock_period)
        fire += (uint64_t)rising_edges * clock_period + (clock_last == vpi1 ? 0 : clock_period / 2);
    return fire;
}

static void note_timer(uint32_t high, uint32_t low) {
    uint64_t key = timer_fire_time(high, low);
    timers_registered++;
    for (uint64_t h = mix(key), probes = 0; probes < TIMER_SIZE; probes++, h++) {
        struct slot *slot = &timer_table[h & (TIMER_SIZE - 1)];
        if (!slot->used) {
            if (timer_times == TIMER_SIZE) break;
            slot->used = 1;
            slot->key = key;
            slot->count = 1;
            timer_times++;
            if (!timers_at_one_time) timers_at_one_time = 1;
            return;
        }
        if (slot->key == key) {
            if (++slot->count > timers_at_one_time) timers_at_one_time = slot->count;
            return;
        }
    }
    timer_overflow++;
}

/* ------------------------------------------------------------------- names */

static struct slot name_table[TABLE_SIZE];
static uint64_t names_asked, names_distinct, names_overflow;

/* The names cocotb asks for, by hash: a count, not a list. */
static void note_name(const char *name) {
    uint64_t key = 1469598103934665603ULL;
    for (const unsigned char *p = (const unsigned char *)name; *p; p++) {
        key ^= *p;
        key *= 1099511628211ULL;
    }
    names_asked++;
    for (uint64_t h = mix(key), probes = 0; probes < TABLE_SIZE; probes++, h++) {
        struct slot *slot = &name_table[h & (TABLE_SIZE - 1)];
        if (!slot->used) {
            if (names_distinct == TABLE_SIZE) break;
            slot->used = 1;
            slot->key = key;
            names_distinct++;
            return;
        }
        if (slot->key == key) return;
    }
    names_overflow++;
}

/* ------------------------------------------------------------ the routines */

#define DEFINE(name, ret, params, args)                  \
    static ret (*real_##name) params;                    \
    ret name params {                                    \
        if (!real_##name) {                              \
            real_##name = (ret(*) params) real(#name);   \
        }                                                \
        uint64_t t0 = now_ns();                          \
        activity(t0);                                    \
        ret v = real_##name args;                        \
        uint64_t t1 = now_ns();                          \
        account(R_##name, t1 - t0);                      \
        activity(t1);                                    \
        return v;                                        \
    }
ROUTINES(DEFINE)
#undef DEFINE

#define DEFINE_VOID(name, ret, params, args)               \
    static ret (*real_##name) params;                      \
    ret name params {                                      \
        if (!real_##name) {                                \
            real_##name = (ret(*) params) real(#name);     \
        }                                                  \
        uint64_t t0 = now_ns();                            \
        activity(t0);                                      \
        real_##name args;                                  \
        uint64_t t1 = now_ns();                            \
        account(R_##name, t1 - t0);                        \
        activity(t1);                                      \
    }
VOID_ROUTINES(DEFINE_VOID)
#undef DEFINE_VOID

static vpiHandle (*real_vpi_handle_by_name)(PLI_BYTE8 *, vpiHandle);
vpiHandle vpi_handle_by_name(PLI_BYTE8 *name, vpiHandle scope) {
    if (!real_vpi_handle_by_name) {
        real_vpi_handle_by_name = (vpiHandle(*)(PLI_BYTE8 *, vpiHandle)) real("vpi_handle_by_name");
    }
    uint64_t t0 = now_ns();
    activity(t0);
    vpiHandle v = real_vpi_handle_by_name(name, scope);
    uint64_t t1 = now_ns();
    account(R_vpi_handle_by_name, t1 - t0);
    activity(t1);
    if (name) note_name((const char *)name);
    return v;
}

static vpiHandle (*real_vpi_register_cb)(p_cb_data);
vpiHandle vpi_register_cb(p_cb_data cb_data) {
    if (!real_vpi_register_cb) {
        real_vpi_register_cb = (vpiHandle(*)(p_cb_data)) real("vpi_register_cb");
    }
    if (cb_data) {
        /* cocotb registers every callback with one handler function; the
         * simulator keeps this structure, so the swap outlives the call. */
        if (cb_data->cb_rtn && cb_data->cb_rtn != profile_callback) {
            if (cocotb_callback && cocotb_callback != cb_data->cb_rtn) callbacks_unwrapped++;
            else {
                cocotb_callback = cb_data->cb_rtn;
                cb_data->cb_rtn = profile_callback;
            }
        }
        if (cb_data->reason == cbAfterDelay && cb_data->time && cb_data->time->type == vpiSimTime)
            note_timer(cb_data->time->high, cb_data->time->low);
    }
    uint64_t t0 = now_ns();
    activity(t0);
    vpiHandle v = real_vpi_register_cb(cb_data);
    uint64_t t1 = now_ns();
    account(R_vpi_register_cb, t1 - t0);
    activity(t1);
    return v;
}

/* ----------------------------------------------------------------- output */

static uint32_t end_high, end_low;
static int finish_seen;

static void write_json(void) {
    const char *path = getenv("IAPYX_PROFILE_OUT");
    if (!path || !*path) return;
    FILE *out = fopen(path, "w");
    if (!out) return;
#define W(...) fprintf(out, __VA_ARGS__)
    W("{\n  \"schema\": 1,\n");
    W("  \"lib_load\": %llu, \"lib_exit\": %llu, \"finish_seen\": %d,\n",
      (unsigned long long)t_lib_load, (unsigned long long)(t_lib_exit ? t_lib_exit : now_ns()), finish_seen);
    W("  \"first_activity\": %llu, \"last_activity\": %llu, \"first_callback\": %llu,\n",
      (unsigned long long)(have_activity ? t_first_activity : 0),
      (unsigned long long)(have_activity ? t_last_activity : 0), (unsigned long long)t_first_callback);
    W("  \"vpi\": {");
    for (int i = 0; i < R_COUNT; i++) {
        W("%s\n    \"%s\": {\"calls\": %llu, \"ns\": %llu, \"in_callback_ns\": %llu, \"in_python_ns\": %llu}",
          i ? "," : "", routine_name[i], (unsigned long long)routine[i].calls, (unsigned long long)routine[i].ns,
          (unsigned long long)routine[i].in_callback_ns, (unsigned long long)routine[i].in_python_ns);
    }
    W("\n  },\n  \"callbacks\": {");
    for (int i = 0; i <= CB_COUNT; i++) {
        W("%s\n    \"%s\": {\"calls\": %llu, \"ns\": %llu, \"into_python\": %llu}", i ? "," : "", reason_name[i],
          (unsigned long long)callback_stat[i].calls, (unsigned long long)callback_stat[i].ns,
          (unsigned long long)callback_stat[i].into_python);
    }
    W("\n  },\n  \"callbacks_unwrapped\": %llu,\n", (unsigned long long)callbacks_unwrapped);
    W("  \"python\": {\"entries\": %llu, \"ns\": %llu, \"first_entry_ns\": %llu},\n",
      (unsigned long long)python_entries, (unsigned long long)python_ns, (unsigned long long)python_first_ns);
    W("  \"sim\": {\"time_precision\": %d, \"end_high\": %u, \"end_low\": %u, \"clock\": ",
      time_precision, end_high, end_low);
    if (clock_found) W("\"%s\"", clock_full);
    else W("null");
    W(", \"rising_edges\": %u, \"falling_edges\": %u, \"period\": %llu, \"edges\": [",
      rising_edges, falling_edges, (unsigned long long)clock_period);
    for (unsigned i = 0; i < edge_times && i < 4; i++)
        W("%s[%u, %u]", i ? ", " : "", edge_time[i].high, edge_time[i].low);
    W("]},\n");
    W("  \"timers\": {\"registered\": %llu, \"distinct_times\": %llu, \"most_at_one_time\": %llu, \"overflow\": %llu},\n",
      (unsigned long long)timers_registered, (unsigned long long)timer_times,
      (unsigned long long)timers_at_one_time, (unsigned long long)timer_overflow);
    W("  \"names\": {\"asked\": %llu, \"distinct\": %llu, \"overflow\": %llu}\n",
      (unsigned long long)names_asked, (unsigned long long)names_distinct,
      (unsigned long long)names_overflow);
    W("}\n");
#undef W
    fclose(out);
}

static PLI_INT32 (*real_vpi_control)(PLI_INT32, ...);
/* cocotb only calls vpi_control(vpiFinish, vpiDiagTimeLoc); one int argument. */
PLI_INT32 vpi_control(PLI_INT32 operation, ...) {
    if (!real_vpi_control) {
        real_vpi_control = (PLI_INT32(*)(PLI_INT32, ...)) real("vpi_control");
    }
    va_list ap;
    va_start(ap, operation);
    int diag = va_arg(ap, int);
    va_end(ap);
    int finish = (operation == vpiFinish || operation == vpiStop) && !finish_seen;
    if (finish && r_get_time) {
        s_vpi_time t;
        t.type = vpiSimTime;
        r_get_time(NULL, &t);
        end_high = t.high;
        end_low = t.low;
    }
    uint64_t t0 = now_ns();
    activity(t0);
    PLI_INT32 v = real_vpi_control(operation, diag);
    uint64_t t1 = now_ns();
    account(R_vpi_control, t1 - t0);
    activity(t1);
    if (finish) {
        finish_seen = 1;
        /* The end-of-simulation callbacks follow this call; the destructor
         * writes the complete picture, this is the snapshot if it cannot. */
        write_json();
    }
    return v;
}

__attribute__((constructor)) static void loaded(void) { t_lib_load = now_ns(); }

__attribute__((destructor)) static void unloading(void) {
    t_lib_exit = now_ns();
    write_json();
}
