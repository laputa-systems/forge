#!/bin/sh
# Experiment 3: 4 agents at once (revisions base e1 e2c e2f) on one 8-CPU taskset.
# variants: W = FSI, ONE shared store pre-seeded at base; C = FSI, ONE shared EMPTY store; P = FP (no store, 4 separate targets)
# usage: exp3.sh WT FIRST_BLOCK LAST_BLOCK
set -u
WT=$1; A=$2; B=$3
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
FD=/home/josh/repos/laputa-systems/forge/.work/wt/rust-stack-research/.work/tools/forge-f69f1891/forge-0.2.0.nightly20261109-x86_64-unknown-linux-musl
export OUT=$HERE/exp3-steps.tsv CPUS=${CPUS:-24-31} INSPECT=0 FHOME_DIR=$WT/.work/fhome3
VER=$HERE/exp3-blocks.tsv
[ -f "$VER" ] || printf 'block\tvariant\tmakespan_s\tload_start\tstore_kb_end\tverify_rc\tverify_lines\tstatus_line\tfailed_agents\n' > "$VER"
r=$A
while [ "$r" -le "$B" ]; do
  case $(( r % 3 )) in 0) vs="W C P";; 1) vs="C P W";; 2) vs="P W C";; esac
  [ $(( (r / 3) % 2 )) = 1 ] && vs=$(echo $vs | awk '{print $3, $2, $1}')
  vs=${VARIANTS:-$vs}   # extra blocks: VARIANTS="N C" (N = C with FORGE_SINGLE_FLIGHT=0)
  for v in $vs; do
    free=$(df -k / | awk 'NR==2{print $4}'); [ "$free" -gt 10485760 ] || { echo "disk low" >&2; exit 3; }
    arm=FSI; [ $v = P ] && arm=FP
    SD=$WT/.work/stores/c-$r-$v; rm -rf "$SD"
    case $v in W) cp -a "$WT/.work/store-base-fsi" "$SD";; C|N) mkdir -p "$SD";; esac
    case $v in N) export FORGE_SINGLE_FLIGHT=0;; *) unset FORGE_SINGLE_FLIGHT;; esac
    echo "exp3 block $r $v load $(cut -d' ' -f1-3 /proc/loadavg)" >> "$WT/.work/run3.log"
    l0=$(cut -d' ' -f1 /proc/loadavg)
    t0=$(cut -d' ' -f1 /proc/uptime)
    ai=0
    for rev in base e1 e2c e2f; do
      ai=$((ai + 1))
      case $v in P) unset SHARED_STORE;; *) export SHARED_STORE=$SD;; esac
      LITBASE=$((900000 + r * 1000 + $(case $v in W) echo 100;; C) echo 200;; N) echo 400;; *) echo 300;; esac) + ai * 10)) \
        sh "$HERE/agent.sh" "$WT" "c-$r-$v-$rev" "$arm" "$rev" "$r" - first edit1 edit2 edit3 bad fix > /dev/null 2>&1 &
    done
    wait
    t1=$(cut -d' ' -f1 /proc/uptime)
    ms=$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.2f", b-a}')
    vrc=NA; vl=NA; sl=NA; skb=0
    if [ $v != P ]; then
      skb=$(du -sk "$SD" | cut -f1)
      vo=$( ( . "$HERE/env.sh" "$WT" FSI "$SD"; "$FD/bin/forge" store verify 2>&1; echo "rc=$?" ) )
      vrc=$(echo "$vo" | rg -o 'rc=[0-9]+' | tail -1); vl=$(echo "$vo" | rg -c . )
      sl=$( ( . "$HERE/env.sh" "$WT" FSI "$SD"; "$FD/bin/forge" store status 2>&1 | rg -i 'units|size|total' | head -3 | tr '\n' ' ' ) )
      echo "$vo" > "$WT/.work/lc/verify-c-$r-$v.log"
    fi
    nf=$(rg -c "^c-$r-$v-.*\tfirst\t[^0\t]" "$OUT" || true)
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$r" "$v" "$ms" "$l0" "$skb" "$vrc" "$vl" "$sl" "${nf:-0}" >> "$VER"
    [ $v != P ] && rm -rf "$SD"
  done
  r=$((r + 1))
done
