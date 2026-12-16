#!/bin/sh

[ "$#" -eq 1 ] && [ "$1" = "-V" ] || exit 2
IFS= read -r version < "${0%/*}/version" || exit 1
printf 'Icarus Verilog version %s (stable)\n' "$version"
