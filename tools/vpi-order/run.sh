#!/bin/sh
# Records the order in which Icarus Verilog and Verilator deliver the probe's
# callbacks, into data/ next to this script. Put tools/oracle first on PATH so
# that the two are the pinned pair.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

iverilog-vpi "$here/probe.c" >build.log
iverilog -g2012 -o probe.vvp "$here/top.v"
verilator --cc --exe --build -j 2 --vpi --timing -Wno-fatal --top-module top \
    --Mdir obj -o model "$here/top.v" "$here/main.cpp" "$here/probe.c" >>build.log

record() {
    sim=$1
    out=$2
    shift 2
    status=0
    "$@" >run.log 2>&1 || status=$?
    # Keep the probe's lines and the simulator's diagnostics, without paths.
    {
        grep -v '^- ' run.log | sed -e "s|$here|.|g" -e "s|$work|.|g"
        echo "exit $status"
    } >"$here/data/$sim-$out.txt"
}

for run in order readwrite-from-readonly zero-from-readonly; do
    record icarus "$run" vvp -n -M. -mprobe probe.vvp "+$run"
    record verilator "$run" ./obj/model "+$run"
done
