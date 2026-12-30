/* A VPI application that asks a simulator for elements, bits and part
 * selects of nets and variables, by name and by index, and prints what it
 * answers. run.sh builds and runs it; docs/vpi.md, "Object lookup", compares
 * the records with iapyx::vpi::Lookup.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "vpi_user.h"
#include "sv_vpi_user.h"

/* Icarus Verilog's headers give neither; IEEE 1800-2017 annex K numbers. */
#ifndef vpiRange
#define vpiRange 115
#endif

static const char *names[] = {
    "mem[3]", "mem[0]", "mem[4]", "mem[-1]", "mem[3][7]", "mem[3][8]", "mem[3][7][0]",
    "grid[1]", "grid[1][2]", "grid[2][3][1]", "grid[0][0]", "grid[1][4]",
    "flags[3]", "flags[4]", "cells[1]", "cells[1][0]",
    "mixed[-2]", "mixed[2][7]", "mixed[3]", "mixed[-3]",
    "bus[7]", "bus[0]", "bus[8]", "bus[-1]",
    "asc[0]", "asc[7]", "asc[8]", "asc[-1]",
    "neg[-2]", "neg[2]", "neg[-3]", "neg[3]",
    "packed2[1]", "packed2[1][3]", "packed2[4]",
    "scalar[0]", "words[1]", "words[1][31]",
    "wbus[7]", "wmem[1]", "wmem[1][4]",
    "bus[5:2]", "bus[2:5]", "bus[9:6]", "bus[1:-1]",
    "asc[2:5]", "asc[5:2]", "asc[6:9]",
    "wbus[5:2]", "mem[3][5:2]", "packed2[2:1]",
};

static void property(vpiHandle h, const char *label, int code) {
    vpi_printf(" %s=%d", label, (int)vpi_get(code, h));
}

static void bound(vpiHandle h, const char *label, int code) {
    vpiHandle expr = vpi_handle(code, h);
    s_vpi_value v;
    if (!expr) {
        vpi_printf(" %s=-", label);
        return;
    }
    v.format = vpiIntVal;
    vpi_get_value(expr, &v);
    vpi_printf(" %s=%d", label, (int)v.value.integer);
}

static void describe(const char *query, vpiHandle h) {
    const char *text;
    vpiHandle parent, iterator, range;
    if (!h) {
        vpi_printf("%s: null\n", query);
        return;
    }
    text = vpi_get_str(vpiType, h);
    vpi_printf("%s: %s", query, text ? text : "-");
    property(h, "size", vpiSize);
    property(h, "vector", vpiVector);
    property(h, "signed", vpiSigned);
    text = vpi_get_str(vpiName, h);
    vpi_printf(" name=%s", text ? text : "-");
    text = vpi_get_str(vpiFullName, h);
    vpi_printf(" full=%s", text ? text : "-");
    parent = vpi_handle(vpiParent, h);
    text = parent ? vpi_get_str(vpiFullName, parent) : NULL;
    vpi_printf(" parent=%s", text ? text : "-");
    bound(h, "left", vpiLeftRange);
    bound(h, "right", vpiRightRange);
    vpi_printf(" ranges=");
    iterator = vpi_iterate(vpiRange, h);
    while (iterator && (range = vpi_scan(iterator))) {
        vpi_printf("(");
        bound(range, "l", vpiLeftRange);
        bound(range, "r", vpiRightRange);
        vpi_printf(")");
    }
    vpi_printf("\n");
}

static vpiHandle named(const char *name) {
    char path[64];
    snprintf(path, sizeof path, "top.%s", name);
    return vpi_handle_by_name((PLI_BYTE8 *)path, NULL);
}

static PLI_INT32 changed(p_cb_data data) {
    vpi_printf("changed %s\n", (const char *)data->user_data);
    return 0;
}

/* Watches what `name` finds, or what `object` is when it is given. */
static void watch(const char *name, vpiHandle object) {
    static s_vpi_time t = {vpiSuppressTime, 0, 0, 0.0};
    static s_vpi_value v = {vpiSuppressVal, {0}};
    s_cb_data cb;
    vpiHandle callback;
    memset(&cb, 0, sizeof cb);
    cb.reason = cbValueChange;
    cb.cb_rtn = changed;
    cb.time = &t;
    cb.value = &v;
    cb.obj = object ? object : named(name);
    cb.user_data = (PLI_BYTE8 *)name;
    callback = cb.obj ? vpi_register_cb(&cb) : NULL;
    vpi_printf("watch %s: %s\n", name, callback ? "registered" : "refused");
}

/* "mem" 3, "grid" 1 2: one step of vpi_handle_by_index() at a time. */
static void by_index(const char *name, int count, const int *indices) {
    char query[96];
    vpiHandle h = named(name);
    int i, used = snprintf(query, sizeof query, "by_index %s", name);
    for (i = 0; i < count; i++) {
        used += snprintf(query + used, sizeof query - used, " %d", indices[i]);
        if (h) h = vpi_handle_by_index(h, indices[i]);
    }
    describe(query, h);
}

/* Icarus Verilog has no vpi_handle_by_multi_index(); run.sh says so. */
static void by_multi_index(const char *name, int count, PLI_INT32 *indices) {
    char query[96];
    vpiHandle h = named(name);
    int i, used = snprintf(query, sizeof query, "by_multi_index %s", name);
    for (i = 0; i < count; i++)
        used += snprintf(query + used, sizeof query - used, " %d", (int)indices[i]);
#ifdef NO_MULTI_INDEX
    (void)h;
    vpi_printf("%s: unsupported\n", query);
#else
    describe(query, h ? vpi_handle_by_multi_index(h, count, indices) : NULL);
#endif
}

static PLI_INT32 start(p_cb_data data) {
    size_t i;
    (void)data;
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        vpiHandle h;
        vpi_printf("? %s\n", names[i]);
        h = named(names[i]);
        describe(names[i], h);
    }
    {
        static const int three[] = {3}, four[] = {4}, grid[] = {1, 2}, leaf[] = {1, 2, 0};
        static const int top[] = {7}, past[] = {8}, zero[] = {0};
        static PLI_INT32 pair[] = {1, 2}, triple[] = {1, 2, 0};
        by_index("mem", 1, three);
        by_index("mem", 1, four);
        by_index("grid", 1, grid);
        by_index("grid", 2, grid);
        by_index("grid", 3, leaf);
        by_index("bus", 1, top);
        by_index("bus", 1, past);
        by_index("scalar", 1, zero);
        by_index("wbus", 1, top);
        {
            static const int word[] = {1, 4};
            by_index("wmem", 2, word);
        }
        by_multi_index("grid", 2, pair);
        by_multi_index("grid", 3, triple);
    }
    watch("mem[3]", NULL);
    watch("bus[7]", NULL);
    watch("bus[2]", NULL);
    watch("bus[5:2]", NULL);
    watch("wbus[5]", NULL);
    /* The same bits by index, for a simulator that has no name for them. */
    watch("bus 7 by index", vpi_handle_by_index(named("bus"), 7));
    watch("wbus 5 by index", vpi_handle_by_index(named("wbus"), 5));
    return 0;
}

static void startup(void) {
    s_cb_data cb;
    memset(&cb, 0, sizeof cb);
    cb.reason = cbStartOfSimulation;
    cb.cb_rtn = start;
    vpi_register_cb(&cb);
}

void (*vlog_startup_routines[])(void) = {startup, 0};
