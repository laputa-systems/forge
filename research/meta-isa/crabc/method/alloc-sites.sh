#!/bin/sh
# Capture per-allocation-site counts and backtraces for one XSH binary/workload.
# Run from the workload directory (e.g. $R0/src/xsh/bench/stdlib-port).
# Usage: alloc-sites.sh BINARY OUTDIR WORKLOAD...
# Defaults to SITE_SAMPLE=1 and SITE_FRAMES=14; override in the environment.
set -eu
[ "$#" -ge 3 ] || {
    echo "usage: alloc-sites.sh XSH OUTDIR WORKLOAD..." >&2
    exit 2
}
bin=$1
outdir=$2
shift 2
method=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
mkdir -p "$outdir"
syms=$(sh "$method/syms.sh" "$bin")
for workload in "$@"; do
    name=${workload%.xsh}
    nice -n 15 env -i \
        PATH=/usr/bin:/bin \
        MEASURE_SYMS="$syms" \
        SITE_OUT="$outdir/sites-$name.tsv" \
        SITE_SAMPLE="${SITE_SAMPLE:-1}" \
        SITE_FRAMES="${SITE_FRAMES:-14}" \
        setarch x86_64 -R gdb -q -batch -x "$method/alloc-sites.gdb" \
        --args "$bin" "$workload.xsh" >"$outdir/sites-$name.log" 2>&1
    tail -1 "$outdir/sites-$name.log"
done
