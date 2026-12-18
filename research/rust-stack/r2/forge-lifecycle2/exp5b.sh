#!/bin/sh
# Experiment 5, extra cells: store AND a seed checkout that was itself built WITH the store (s-fs), so its dependency units carry store ids.
#   b3 FSW empty store + store-built seed | c3 FSW populated store + store-built seed | c1 FS populated (reference, same reps)
# usage: exp5b.sh WT NREPS
set -u
WT=$1; N=$2
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
export OUT=$HERE/exp5-steps.tsv CPUS=${CPUS:-0-7} INSPECT=0 FHOME_DIR=$WT/.work/fhome5 STRACE_STEPS=first
UNITS=$HERE/exp5-units.tsv
cell() { # CELL ARM BASESTORE [VAR=VAL ...]
  c=$1; arm=$2; bs=$3; shift 3
  tag=x5-$c-$i
  env "$@" LITBASE=$((985000 + i * 100)) sh "$HERE/agent5.sh" "$WT" "$tag" "$arm" base "$i" "$bs" first || echo "cell $c rep $i failed" >> "$WT/.work/run5.log"
  [ -f "$WT/.work/lc/$tag/first.strace" ] && sh "$HERE/units.sh" "$WT/.work/lc/$tag/first.strace" | awk -F'\t' -v t="$tag" -v c="$c" '{print t "\t" c "\t" $1 "\t" $2 "\t" $3}' >> "$UNITS"
  rm -rf "$WT/.work/lc/$tag/first.strace"
}
i=1
while [ "$i" -le "$N" ]; do
  case $(( i % 3 )) in 0) o="b3 c3 c1x";; 1) o="c3 c1x b3";; *) o="c1x b3 c3";; esac
  for c in $o; do
    case $c in
      b3) cell b3 FSW - SEED=s-fs;;
      c3) cell c3 FSW "$WT/.work/store-base-fs" SEED=s-fs;;
      c1x) cell c1x FS "$WT/.work/store-base-fs" X=1;;
    esac
  done
  i=$((i + 1))
done
