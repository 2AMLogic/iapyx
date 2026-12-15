/* VPI call tracer for cocotb's VPI shim, by import renaming.
 *
 * A simulator exports the vpi_* routines from its main executable, so neither
 * a preloaded interposer nor a new DT_NEEDED entry wins the symbol binding:
 * the executable is searched first. patch_undef.py instead renames the
 * undefined vpi_* imports of a *copy* of cocotb's shim to xpi_*, and this
 * library defines those xpi_* functions: each one logs the call with its
 * decoded arguments, then forwards to the simulator's vpi_* routine found
 * with dlsym(RTLD_DEFAULT).
 *
 * Build (trace.sh does this):
 *   cc -shared -fPIC -o libvpi_shim.so vpi_shim.c -I<dir with vpi_user.h> -ldl
 * Log: $VPI_AUDIT_LOG, one line per call. aggregate.py summarises it.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#include "vpi_user.h"
#include "names.h"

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
#define vpi_release_handle xpi_release_handle
#define vpi_remove_cb xpi_remove_cb
#define vpi_scan xpi_scan

static int logfd = -1;

static void emit(const char *fmt, ...) {
    if (logfd < 0) {
        const char *p = getenv("VPI_AUDIT_LOG");
        logfd = open(p ? p : "vpi_audit.log", O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (logfd < 0) return;
    }
    char buf[512];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(buf, sizeof buf, fmt, ap);
    va_end(ap);
    if (n > 0) {
        if (n > (int)sizeof buf) n = (int)sizeof buf;
        if (write(logfd, buf, n) < 0) {
        }
    }
}

__attribute__((constructor)) static void shim_loaded(void) { emit("shim loaded\n"); }

/* The simulator's definition. The main executable is first in the default
 * search order, so this never resolves back into this library; checked anyway. */
static void *real(const char *name) {
    void *p = dlsym(RTLD_DEFAULT, name);
    Dl_info info;
    if (p && dladdr(p, &info) && info.dli_fname && strstr(info.dli_fname, "libvpi_shim")) {
        emit("ERROR self-resolved %s\n", name);
        abort();
    }
    return p;
}

static const char *tt(p_vpi_time t) { return t ? name_timetype(t->type) : "null"; }

PLI_INT32 vpi_get(PLI_INT32 property, vpiHandle object) {
    static PLI_INT32 (*r)(PLI_INT32, vpiHandle);
    if (!r) r = real("vpi_get");
    PLI_INT32 v = r(property, object);
    emit("vpi_get %s%s\n", name_prop(property),
         property == vpiType ? (v == vpiUndefined ? " -> vpiUndefined" : name_objtype(v)) : "");
    return v;
}

PLI_BYTE8 *vpi_get_str(PLI_INT32 property, vpiHandle object) {
    static PLI_BYTE8 *(*r)(PLI_INT32, vpiHandle);
    if (!r) r = real("vpi_get_str");
    PLI_BYTE8 *v = r(property, object);
    emit("vpi_get_str %s\n", name_prop(property));
    return v;
}

vpiHandle vpi_iterate(PLI_INT32 type, vpiHandle ref) {
    static vpiHandle (*r)(PLI_INT32, vpiHandle);
    if (!r) r = real("vpi_iterate");
    vpiHandle h = r(type, ref);
    emit("vpi_iterate %s ref=%s -> %s\n", n1m(type), ref ? "h" : "null", h ? "h" : "null");
    return h;
}

vpiHandle vpi_handle(PLI_INT32 type, vpiHandle ref) {
    static vpiHandle (*r)(PLI_INT32, vpiHandle);
    if (!r) r = real("vpi_handle");
    vpiHandle h = r(type, ref);
    emit("vpi_handle %s -> %s\n", name_one2one(type), h ? "h" : "null");
    return h;
}

vpiHandle vpi_handle_by_name(PLI_BYTE8 *name, vpiHandle scope) {
    static vpiHandle (*r)(PLI_BYTE8 *, vpiHandle);
    if (!r) r = real("vpi_handle_by_name");
    vpiHandle h = r(name, scope);
    emit("vpi_handle_by_name \"%s\" scope=%s -> %s\n", name ? (const char *)name : "(null)",
         scope ? "h" : "null", h ? "h" : "null");
    return h;
}

vpiHandle vpi_handle_by_index(vpiHandle object, PLI_INT32 index) {
    static vpiHandle (*r)(vpiHandle, PLI_INT32);
    if (!r) r = real("vpi_handle_by_index");
    vpiHandle h = r(object, index);
    emit("vpi_handle_by_index %d -> %s\n", index, h ? "h" : "null");
    return h;
}

void vpi_get_value(vpiHandle expr, p_vpi_value value) {
    static void (*r)(vpiHandle, p_vpi_value);
    if (!r) r = real("vpi_get_value");
    emit("vpi_get_value format=%s\n", value ? name_format(value->format) : "null");
    r(expr, value);
}

vpiHandle vpi_put_value(vpiHandle object, p_vpi_value value, p_vpi_time time, PLI_INT32 flags) {
    static vpiHandle (*r)(vpiHandle, p_vpi_value, p_vpi_time, PLI_INT32);
    if (!r) r = real("vpi_put_value");
    emit("vpi_put_value format=%s flags=%s time=%s\n", value ? name_format(value->format) : "null",
         name_delaymode(flags), tt(time));
    return r(object, value, time, flags);
}

void vpi_get_time(vpiHandle object, p_vpi_time time) {
    static void (*r)(vpiHandle, p_vpi_time);
    if (!r) r = real("vpi_get_time");
    emit("vpi_get_time time=%s\n", tt(time));
    r(object, time);
}

vpiHandle vpi_register_cb(p_cb_data cb_data) {
    static vpiHandle (*r)(p_cb_data);
    if (!r) r = real("vpi_register_cb");
    emit("vpi_register_cb %s time=%s", name_reason(cb_data->reason), tt(cb_data->time));
    if (cb_data->time && cb_data->time->type == vpiSimTime)
        emit("(%u:%u)", cb_data->time->high, cb_data->time->low);
    emit(" value=%s obj=%s index=%d\n", cb_data->value ? name_format(cb_data->value->format) : "none",
         cb_data->obj ? "h" : "null", cb_data->index);
    return r(cb_data);
}

PLI_INT32 vpi_remove_cb(vpiHandle cb_obj) {
    static PLI_INT32 (*r)(vpiHandle);
    if (!r) r = real("vpi_remove_cb");
    emit("vpi_remove_cb\n");
    return r(cb_obj);
}

PLI_INT32 vpi_free_object(vpiHandle object) {
    static PLI_INT32 (*r)(vpiHandle);
    if (!r) r = real("vpi_free_object");
    emit("vpi_free_object\n");
    return r(object);
}

vpiHandle vpi_scan(vpiHandle iterator) {
    static vpiHandle (*r)(vpiHandle);
    if (!r) r = real("vpi_scan");
    vpiHandle h = r(iterator);
    emit("vpi_scan -> %s\n", h ? "h" : "null");
    return h;
}

PLI_INT32 vpi_chk_error(p_vpi_error_info info) {
    static PLI_INT32 (*r)(p_vpi_error_info);
    if (!r) r = real("vpi_chk_error");
    emit("vpi_chk_error\n");
    return r(info);
}

PLI_INT32 vpi_get_vlog_info(p_vpi_vlog_info vlog_info) {
    static PLI_INT32 (*r)(p_vpi_vlog_info);
    if (!r) r = real("vpi_get_vlog_info");
    emit("vpi_get_vlog_info\n");
    return r(vlog_info);
}

PLI_INT32 vpi_release_handle(vpiHandle object) {
    static PLI_INT32 (*r)(vpiHandle);
    if (!r) r = real("vpi_release_handle");
    emit("vpi_release_handle\n");
    return r(object);
}

/* cocotb only calls vpi_control(vpiFinish, vpiDiagTimeLoc); one int argument. */
PLI_INT32 vpi_control(PLI_INT32 operation, ...) {
    static PLI_INT32 (*r)(PLI_INT32, ...);
    if (!r) r = real("vpi_control");
    va_list ap;
    va_start(ap, operation);
    int diag = va_arg(ap, int);
    va_end(ap);
    emit("vpi_control %s diag=%d\n", name_control(operation), diag);
    return r(operation, diag);
}
