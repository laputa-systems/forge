#!/bin/sh
# Experiment 1: is the restored incremental session consumed on the first edit?
# usage: exp1.sh WT FIRST_REP LAST_REP  (rep 0 = strace pass, excluded from timing; arm order rotates)
set -u
WT=$1; A=$2; B=$3
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
export OUT=$HERE/exp1-steps.tsv INSPECT=1 INSPECT_OUT=$HERE/exp1-inspect.tsv PASSES_OUT=$HERE/exp1-passes.tsv EXTRA_RUSTFLAGS=-Ztime-passes
[ -f "$INSPECT_OUT" ] || printf 'tag\tarm\tstep\tpending_ptrs\tincr_entries\tincr_kb\trustc_incremental_flag\trustc_remap_cwd\n' > "$INSPECT_OUT"
[ -f "$PASSES_OUT" ] || printf 'tag\tarm\tstep\tpass\tseconds\n' > "$PASSES_OUT"
r=$A
while [ "$r" -le "$B" ]; do
  free=$(df -k / | awk 'NR==2{print $4}'); [ "$free" -gt 10485760 ] || { echo "disk low" >&2; exit 3; }
  case $(( r % 3 )) in 0) order="FP FS FSI";; 1) order="FS FSI FP";; 2) order="FSI FP FS";; esac
  [ $(( (r / 3) % 2 )) = 1 ] && order=$(echo $order | awk '{print $3, $2, $1}')
  [ "$r" = 0 ] && order="FP FS FSI"
  echo "exp1 rep $r order $order load $(cut -d' ' -f1-3 /proc/loadavg)" >> "$WT/.work/run.log"
  for arm in $order; do
    case $arm in FS) bs=$WT/.work/store-base-fs-tp;; FSI) bs=$WT/.work/store-base-fsi-tp;; *) bs=-;; esac
    if [ "$r" = 0 ]; then STRACE_STEPS="first edit1"; else STRACE_STEPS=; fi
    export STRACE_STEPS
    case $arm in FP) ai=10;; FS) ai=20;; *) ai=30;; esac
    LITBASE=$((740000 + r * 100 + ai)) \
      sh "$HERE/agent.sh" "$WT" "e1-$r-$arm" "$arm" base "$r" "$bs" first edit1 edit2 || echo "failed $r $arm" >> "$WT/.work/run.log"
  done
  r=$((r + 1))
done
