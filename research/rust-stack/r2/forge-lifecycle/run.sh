#!/bin/sh
# usage: run.sh WT FIRST_ROT LAST_ROT  -- balanced rotations over the five arms.
# Rotation r (1..10): arm order is the cyclic shift (r-1)%5 of FP FS FSI FW L, reversed for r>5,
# so every arm holds every position twice. Stops if free disk drops below 10 GiB.
set -u
WT=$1; A=$2; B=$3
RD=$WT/research/rust-stack/r2/forge-lifecycle
r=$A
while [ "$r" -le "$B" ]; do
  free=$(df -k / | awk 'NR==2{print $4}')
  [ "$free" -gt 10485760 ] || { echo "disk low, stop" >&2; exit 3; }
  s=$(( (r - 1) % 5 ))
  set -- FP FS FSI FW L
  order=""
  i=0
  while [ $i -lt 5 ]; do
    eval a=\${$(( (i + s) % 5 + 1 ))}
    if [ "$r" -gt 5 ]; then order="$a $order"; else order="$order $a"; fi
    i=$((i + 1))
  done
  echo "rot $r order:$order load $(cut -d' ' -f1-3 /proc/loadavg)" >> "$WT/.work/run.log"
  for a in $order; do
    sh "$RD/lifecycle.sh" "$WT" "$a" "$r" || echo "lifecycle $a $r failed" >> "$WT/.work/run.log"
  done
  r=$((r + 1))
done
echo done >> "$WT/.work/run.log"
