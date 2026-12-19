#!/bin/sh
# Sample instructions:u with perf and classify periods by provider/copy symbol.
set -eu
[ "$#" -ge 4 ] || {
    echo "usage: instrruns.sh XSH WORKLOAD-NAME RANGES.tsv OUTDIR [TARGET_SAMPLES] [MAX_RUNS]" >&2
    exit 2
}
bin=$1
workload=$2
ranges=$3
outdir=$4
target=${5:-20000}
maxruns=${6:-120}
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
mkdir -p "$outdir"
samples="$outdir/instr-$workload.samples"
data="$outdir/instr-$workload.data"
: > "$samples"
runs=0
ns=0
while [ "$ns" -lt "$target" ] && [ "$runs" -lt "$maxruns" ]; do
    runs=$((runs + 1))
    env -i PATH=/usr/bin:/bin XSH_PREPARED_CACHE=off DEBUGINFOD_URLS= \
        setarch x86_64 -R perf record -q -e instructions:u -F 99999 -o "$data" \
        -- "$bin" "$workload.xsh" >/dev/null 2>&1
    perf script -i "$data" -F period,ip 2>/dev/null >> "$samples"
    ns=$(wc -l < "$samples")
done
echo "WORKLOAD $workload runs=$runs samples=$ns"
awk -f "$here/classify.awk" "$ranges" "$samples"
