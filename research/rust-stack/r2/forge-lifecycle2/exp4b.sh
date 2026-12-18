#!/bin/sh
# Experiment 4, `--older-than` rerun (busybox touch has no -d "N days ago"; this version ages with touch -t).
# Ages the unit manifests and incremental records the base seed does not hold to 2026-12-08 (10 days before the run),
# then gc --older-than 2, then the same next agents. usage: exp4b.sh WT NREPS
set -u
WT=$1; N=$2
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
FD=/home/josh/repos/laputa-systems/forge/.work/wt/rust-stack-research/.work/tools/forge-f69f1891/forge-0.2.0.nightly20261109-x86_64-unknown-linux-musl
export OUT=$HERE/exp4-steps.tsv CPUS=${CPUS:-8-15} INSPECT=0 FHOME_DIR=$WT/.work/fhome4
GCT=$HERE/exp4-gc.tsv; EV=$HERE/exp4-evicted.tsv
G=$WT/.work/stores/grow-FSI
level=old2d
C=$WT/.work/stores/gc-$level; rm -rf "$C"; cp -a "$G" "$C"
base_keys=$(sh "$HERE/storeinv.sh" "$WT/.work/store-base-fsi" | rg '^unit\t' | cut -f2)
base_incr=$(sh "$HERE/storeinv.sh" "$WT/.work/store-base-fsi" | rg '^incr\t' | cut -f2)
for k in $(sh "$HERE/storeinv.sh" "$C" | rg '^unit\t' | cut -f2); do echo "$base_keys" | rg -q -x -F "$k" || touch -t 202612080000 "$C/v2/units/$k"; done
for k in $(sh "$HERE/storeinv.sh" "$C" | rg '^incr\t' | cut -f2); do echo "$base_incr" | rg -q -x -F "$k" || touch -t 202612080000 "$C"/v2/incr/*/"$k"; done
sh "$HERE/storeinv.sh" "$C" > "$WT/.work/inv-$level-before.txt"
t0=$(cut -d' ' -f1 /proc/uptime)
( . "$HERE/env.sh" "$WT" FSI "$C"; "$FD/bin/forge" store gc --older-than 2 > "$WT/.work/lc/gc-$level.log" 2>&1 ); rc=$?
t1=$(cut -d' ' -f1 /proc/uptime)
sh "$HERE/storeinv.sh" "$C" > "$WT/.work/inv-$level-after.txt"
b=$WT/.work/inv-$level-before.txt; a=$WT/.work/inv-$level-after.txt
cnt() { rg -c "$1" "$2" || echo 0; }
printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$level-touch-t" "--older-than 2 (non-base units aged 10 days)" "$rc" "$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.2f", b-a}')" \
  "$(rg '^total_kb' $b | cut -f2)" "$(rg '^total_kb' $a | cut -f2)" "$(cnt '^unit	' $b)" "$(cnt '^unit	' $a)" \
  "$(cnt '^unit.*	1$' $b)" "$(cnt '^unit.*	1$' $a)" "$(cnt '^incr	' $b)" "$(cnt '^incr	' $a)" \
  "$(rg '^blobs' $b | cut -f2)" "$(rg '^blobs' $a | cut -f2)" >> "$GCT"
rg '^unit\t' "$b" | sort > "$WT/.work/ub.txt"; rg '^unit\t' "$a" | sort > "$WT/.work/ua.txt"
comm -23 "$WT/.work/ub.txt" "$WT/.work/ua.txt" | awk -F'\t' -v l="$level-touch-t" '{n[$3 "\t" $4]++} END{for (k in n) print l "\t" k "\t" n[k]}' | sort >> "$EV"
for rev in base e2f; do
  i=1
  while [ $i -le "$N" ]; do
    LITBASE=$((965000 + i * 10)) sh "$HERE/agent.sh" "$WT" "n-$level-touch-t-$rev-$i" FSI "$rev" "$i" "$C" first edit1 > /dev/null 2>&1
    i=$((i + 1))
  done
done
rm -rf "$C"
