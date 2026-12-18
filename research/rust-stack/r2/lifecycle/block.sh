#!/bin/sh
# block.sh: one measured block (one arm, one condition). Run under taskset -c $CPUS.
#   block.sh COND ARM WL BLOCK JOBS ADMIT OUT ROSTER
# ARM P (plain Cargo, incremental default) | K (installed kache, cold private store) | S (kache, store preseeded by
# one base build, counted). ROSTER = space-separated agent specs, e.g. "a01:O:long".
set -u
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
COND=$1 ARM=$2 WL=$3 BLOCK=$4 JOBS=$5 ADMIT=$6 OUT=$7 ROSTER=$8
mkdir -p "$OUT" "$S/ev" "$S/logs"
ROOT=$S/wt-$ARM-$COND; rm -rf "$ROOT"; mkdir -p "$ROOT"
KS=$S/kstore/$ARM-$COND; RT=/home/josh/.s/rsr-lifecycle/$ARM-$COND
store=-
if [ "$ARM" != P ]; then
  store=$KS; rm -rf "$KS" "$RT"; mkdir -p "$KS" "$RT"
  export RUSTC_WRAPPER=$KACHE KACHE_CACHE_DIR=$KS KACHE_RUNTIME_DIR=$RT KACHE_SOCKET_PATH=$RT/d.sock \
         KACHE_CONFIG=$S/kache-private.toml KACHE_HOST_CONFIG= KACHE_CARGO_GC=0
  $KACHE daemon start > "$S/logs/daemon-$ARM-$COND.txt" 2>&1 || true
fi
load0=$(cut -d' ' -f1 /proc/loadavg)
seed=0
if [ "$ARM" = S ]; then
  s0=$(up); sj=$JOBS; [ "$ADMIT" -gt 1 ] && sj=4
  sh "$D/lifecycle.sh" S "$WL" "$sj" "$BLOCK" "$COND" "$ROOT" "$OUT" seed:O:seed
  seed=$(awk -v a="$s0" -v b="$(up)" 'BEGIN{printf "%.2f", b-a}')
  rm -rf "$ROOT/seed"
fi
samp=$S/tmp/samp-$ARM-$COND-$BLOCK.tsv; : > "$samp"
sh "$D/sampler.sh" "$samp" "$ROOT" "$store" & spid=$!
t0=$(up)
printf '%s\n' $ROSTER | xargs -n1 -P "$ADMIT" sh "$D/lifecycle.sh" "$ARM" "$WL" "$JOBS" "$BLOCK" "$COND" "$ROOT" "$OUT"
t1=$(up)
kill $spid 2>/dev/null; wait $spid 2>/dev/null
load1=$(cut -d' ' -f1 /proc/loadavg)
dcpu=0; fstore=0; ents=0
if [ "$ARM" != P ]; then
  dp=$(jaq -r .pid "$RT/d.state.json" 2>/dev/null || echo 0)
  if [ -r /proc/$dp/stat ]; then dcpu=$(sed 's/^.*) //' /proc/$dp/stat | awk '{printf "%.2f", ($12+$13)/100}'); fi
  fstore=$(du -sk "$KS" | cut -f1)
  $KACHE stats --json > "$S/ev/stats-$COND-$ARM-$WL-$BLOCK.json" 2>/dev/null || true
  cp "$RT/events.jsonl" "$S/ev/events-$COND-$ARM-$WL-$BLOCK.jsonl" 2>/dev/null || true
  cp "$KS/gc_stats.json" "$S/ev/gc-$COND-$ARM-$WL-$BLOCK.json" 2>/dev/null || true
  $KACHE daemon stop > /dev/null 2>&1 || true
fi
pk=$(awk -F'\t' 'BEGIN{a=b=c=d=0} {if($2>a)a=$2; if($3>b)b=$3; if($4>c)c=$4; if($5>d)d=$5} END{print a"\t"b"\t"c"\t"d}' "$samp")
printf '%s\n' "$COND	$ARM	$WL	$BLOCK	$JOBS	$ADMIT	$seed	$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.2f", b-a}')	$dcpu	$load0	$load1	$pk	$fstore" >> "$OUT/blocks.tsv"
cp "$samp" "$S/ev/samp-$COND-$ARM-$WL-$BLOCK.tsv"
[ -n "${KEEP:-}" ] || rm -rf "$ROOT" "$KS" "$RT" "$samp"
