#!/bin/sh
# Run the gdb entry/argument counter for one XSH workload.
set -eu
[ "$#" -eq 3 ] || { echo "usage: counts.sh XSH WORKLOAD.xsh OUT.tsv" >&2; exit 2; }
bin=$1
workload=$2
out=$3
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
syms=$(cat "$here/syms-forge.txt")
env -i PATH=/usr/bin:/bin MEASURE_SYMS="$syms" MEASURE_OUT="$out" \
    setarch x86_64 -R gdb -q -batch -x "$here/measure.gdb" --args "$bin" "$workload"
