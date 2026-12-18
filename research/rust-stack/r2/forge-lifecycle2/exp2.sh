#!/bin/sh
# Experiment 2: agents whose base differs from the seeded store.
# usage: exp2.sh WT FIRST_ROT LAST_ROT  (rot 0 = strace pass of the first step, excluded from timing)
# scenarios (branches of $WT/.work/gitrepo): e1 = base + an earlier agent's body edit (kache-protocol only),
#   e2c = base + new pub fn in kache-core, e2f = base + new pub fn in kache-format.
# stores/seeds (all built at base): store-base-fs, store-base-fsi, seeds/s-fw.
set -u
WT=$1; A=$2; B=$3
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
export OUT=$HERE/exp2-steps.tsv CPUS=${CPUS:-16-23} INSPECT=0 FHOME_DIR=$WT/.work/fhome2
r=$A
while [ "$r" -le "$B" ]; do
  si=0
  for rev in e1 e2c e2f; do
    free=$(df -k / | awk 'NR==2{print $4}'); [ "$free" -gt 10485760 ] || { echo "disk low" >&2; exit 3; }
    s=$(( (r + si) % 4 ))
    set -- FP FS FSI FW
    order=""; i=0
    while [ $i -lt 4 ]; do eval a=\${$(( (i + s) % 4 + 1 ))}; if [ "$r" -gt 5 ]; then order="$a $order"; else order="$order $a"; fi; i=$((i + 1)); done
    echo "exp2 rot $r $rev order:$order load $(cut -d' ' -f1-3 /proc/loadavg)" >> "$WT/.work/run2.log"
    for arm in $order; do
      case $arm in FS) bs=$WT/.work/store-base-fs;; FSI) bs=$WT/.work/store-base-fsi;; *) bs=-;; esac
      case $arm in FP) ai=1;; FS) ai=2;; FSI) ai=3;; *) ai=4;; esac
      if [ "$r" = 0 ]; then STRACE_STEPS=first; else STRACE_STEPS=; fi
      export STRACE_STEPS
      LITBASE=$((800000 + r * 1000 + si * 100 + ai * 10)) KEEP=${KEEP:-0} \
        sh "$HERE/agent.sh" "$WT" "e2-$r-$rev-$arm" "$arm" "$rev" "$r" "$bs" first edit1 edit2 || echo "failed $r $rev $arm" >> "$WT/.work/run2.log"
      [ "$r" = 0 ] && cp "$WT/.work/lc/e2-$r-$rev-$arm/first.strace" "$HERE/trace-first-$rev-$arm.strace" 2>/dev/null
    done
    si=$((si + 1))
  done
  r=$((r + 1))
done
