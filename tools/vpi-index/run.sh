#!/bin/sh
# Records what Icarus Verilog and Verilator answer to the probe's indexed
# lookups, into data/ next to this script. Put tools/oracle first on PATH, and
# then the pinned Icarus Verilog's bin directory for iverilog-vpi.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"

# iverilog-vpi leaves probe.o where it runs, which the make of the Verilated
# model would take for its own.
mkdir icarus
(cd icarus && iverilog-vpi -DNO_MULTI_INDEX "$here/probe.c") >build.log
iverilog -g2012 -o probe.vvp "$here/top.sv"
verilator --cc --exe --build -j 2 --vpi --public-flat-rw --timing -Wno-fatal \
    --top-module top --Mdir obj -o model \
    "$here/top.sv" "$here/main.cpp" "$here/probe.c" >>build.log

record() {
    out=$1
    shift
    status=0
    "$@" >run.log 2>&1 || status=$?
    # Keep the probe's lines and the simulator's diagnostics, without paths.
    {
        grep -v '^- ' run.log | sed -e "s|$here|.|g" -e "s|$work|.|g"
        echo "exit $status"
    } >"$here/data/$out.txt"
}

record icarus vvp -n -Micarus -mprobe probe.vvp
record verilator ./obj/model
