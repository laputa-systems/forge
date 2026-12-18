#!/bin/sh
# run.sh KIND WL NBLOCKS [JOBS ADMIT]: balanced blocks. KIND single (P K S, reversed on even blocks) or
# cohort (P S, reversed on even blocks). Serial: never overlaps another block. Skips a block if disk is short.
set -u
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
KIND=$1 WL=$2 N=$3 JOBS=${4:-} ADMIT=${5:-}
OUT=$D/data/$WL; mkdir -p "$OUT"
if [ "$KIND" = single ]; then JOBS=${JOBS:-2}; ADMIT=1; ROSTER=a01:O:long; ARMS="P K S"; COND=single
else JOBS=${JOBS:-1}; ADMIT=${ADMIT:-4}; ROSTER=$(cat "$D/roster.txt"); ARMS="P S"; COND=cohort-j$JOBS-a$ADMIT; fi
START=${START:-1}
b=$START
while [ "$b" -le "$N" ]; do
  avail=$(agent-disk-pressure status | jaq -r .available_bytes)
  [ "$avail" -gt 10737418240 ] || { echo "disk low $avail, stop" >&2; exit 3; }
  if [ $((b % 2)) = 1 ]; then order=$ARMS; else order=$(for a in $ARMS; do echo $a; done | tac | tr '\n' ' '); fi
  for arm in $order; do
    taskset -c "$CPUS" sh "$D/block.sh" "$COND" "$arm" "$WL" "$b" "$JOBS" "$ADMIT" "$OUT" "$ROSTER"
    echo "done $COND $arm $WL $b $(date +%T)"
  done
  b=$((b+1))
done
