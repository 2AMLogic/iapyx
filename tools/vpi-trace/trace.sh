#!/usr/bin/env bash
# Build the VPI call tracer and run a cocotb bench under Icarus Verilog or
# Verilator with it.
#
# usage: [SIM=icarus|verilator] trace.sh <cocotb-source-checkout> <venv-dir> <work-dir> [bench-dir] [test-module] [toplevel]
#
# The venv must have cocotb installed at the version of the source checkout,
# plus `patchelf`. The tracer is INSTALLED INTO that venv: cocotb's
# libcocotbvpi_<sim>.so is replaced by a patched copy (the original is kept as
# libcocotbvpi_<sim>.so.orig) and libvpi_shim.so is added beside it. Both are
# installed with mv, which replaces the venv's directory entry instead of
# writing through the file there: uv hardlinks a venv's files into its cache,
# so a cp onto the venv's shim would patch the cache, and every venv later made
# from it. The venv is still modified, so use one no untraced bench depends on.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
sim="${SIM:-icarus}"
src="$1"; venv="$2"; work="$3"
bench="${4:-$here/first-bench}"; module="${5:-test_first_bench}"; top="${6:-sample_dut}"

py="$venv/bin/python"
[ -f "$venv/pyvenv.cfg" ] || { echo "not a venv: $venv" >&2; exit 2; }
for t in cc iverilog vvp verilator; do command -v "$t" >/dev/null || { echo "missing: $t" >&2; exit 2; }; done
pathe="$venv/bin/patchelf"; command -v "$pathe" >/dev/null || { echo "missing: $pathe" >&2; exit 2; }
case "$sim" in icarus|verilator) ;; *) echo "unknown SIM: $sim" >&2; exit 2 ;; esac

want="$(cat "$src/VERSION")"
have="$("$py" -c 'import cocotb; print(cocotb.__version__)')"
[ "$want" = "$have" ] || { echo "cocotb $have installed, $want in $src" >&2; exit 2; }
mkdir -p "$work"

ieee="$src/src/cocotb/_vendor/vpi"
"$py" "$here/gen_names.py" "$ieee/vpi_user.h" "$ieee/sv_vpi_user.h" \
    "$src/src/cocotb/share/include/vpi_user_ext.h" "$work/names.h"
cc -O1 -shared -fPIC -o "$work/libvpi_shim.so" "$here/vpi_shim.c" -I"$ieee" -I"$work" -ldl

libs="$("$py" -c 'import cocotb, os; print(os.path.join(os.path.dirname(cocotb.__file__), "libs"))')"
shimlib="libcocotbvpi_$sim.so"
cp "$libs/$shimlib" "$work/$shimlib"
# shellcheck disable=SC2016  # $ORIGIN is a literal for the dynamic loader
"$pathe" --add-needed libvpi_shim.so --set-rpath '$ORIGIN' "$work/$shimlib"
"$py" "$here/patch_undef.py" "$work/$shimlib"
[ -f "$libs/$shimlib.orig" ] || cp "$libs/$shimlib" "$libs/$shimlib.orig"
mv -f "$work/libvpi_shim.so" "$libs/libvpi_shim.so"
mv -f "$work/$shimlib" "$libs/$shimlib"

"$py" "$here/run_bench.py" "$sim" "$bench" "$work/sim_build" "$module" "$top" "$work/trace.log"
echo "--- distinct VPI call kinds under $sim ($work/trace.log) ---"
"$py" "$here/aggregate.py" --calls "$sim=$work/trace.log"
