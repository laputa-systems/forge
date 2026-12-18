#!/bin/sh
# Experiment 5 (cells a-f): where does `forge worktree seed` give reuse the store does not?
# usage: exp5.sh WT NREPS. Cells (arm, revision, store, tweak):
#   a1 FP base | a2 FW base (seed s-fw)                         no store
#   b1 FS base empty store | b2 FSW base empty store + seed       store before restore (CI)
#   c1 FS base populated | c2 FSW base populated + seed           store populated
#   d1 FS base populated, FORGE_STORE_LINK_MODE=copy               copy path (proxy for a store on another filesystem)
#   e1 FS populated, non-git export | e2 FW non-git export         no .git
#   f1 FW e2f ... no: FW base with a seed checkout built at e2f   seed built at another revision
# Each agent: first test only, execve-traced (rustc units compiled, build scripts run).
set -u
WT=$1; N=$2
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
export OUT=$HERE/exp5-steps.tsv CPUS=${CPUS:-0-7} INSPECT=0 FHOME_DIR=$WT/.work/fhome5 STRACE_STEPS=first
UNITS=$HERE/exp5-units.tsv
[ -f "$UNITS" ] || printf 'tag\tcell\tkind\tname\tcount\n' > "$UNITS"
cell() { # CELL ARM REV BASESTORE [VAR=VAL ...]
  c=$1; arm=$2; rev=$3; bs=$4; shift 4
  tag=x5-$c-$i
  env "$@" LITBASE=$((980000 + i * 100)) sh "$HERE/agent5.sh" "$WT" "$tag" "$arm" "$rev" "$i" "$bs" first || echo "cell $c rep $i failed" >> "$WT/.work/run5.log"
  [ -f "$WT/.work/lc/$tag/first.strace" ] && sh "$HERE/units.sh" "$WT/.work/lc/$tag/first.strace" | awk -F'\t' -v t="$tag" -v c="$c" '{print t "\t" c "\t" $1 "\t" $2 "\t" $3}' >> "$UNITS"
  rm -rf "$WT/.work/lc/$tag/first.strace"
}
i=1
while [ "$i" -le "$N" ]; do
  free=$(df -k / | awk 'NR==2{print $4}'); [ "$free" -gt 10485760 ] || { echo "disk low" >&2; exit 3; }
  echo "exp5 rep $i load $(cut -d' ' -f1-3 /proc/loadavg)" >> "$WT/.work/run5.log"
  # rotate the cell order per rep
  set -- a1 a2 b1 b2 c1 c2 d1 e1 e2 f1
  k=$(( (i - 1) % 10 )); order=""; j=0
  while [ $j -lt 10 ]; do eval x=\${$(( (j + k) % 10 + 1 ))}; order="$order $x"; j=$((j + 1)); done
  for c in $order; do
    case $c in
      a1) cell a1 FP base - X=1;;
      a2) cell a2 FW base - X=1;;
      b1) cell b1 FS base - X=1;;
      b2) cell b2 FSW base - X=1;;
      c1) cell c1 FS base "$WT/.work/store-base-fs" X=1;;
      c2) cell c2 FSW base "$WT/.work/store-base-fs" X=1;;
      d1) cell d1 FS base "$WT/.work/store-base-fs" FORGE_STORE_LINK_MODE=copy;;
      e1) cell e1 FS base "$WT/.work/store-base-fs" NOGIT=1;;
      e2) cell e2 FW base - NOGIT=1;;
      f1) cell f1 FW base - SEED=s-fw-e2f;;
    esac
  done
  i=$((i + 1))
done
