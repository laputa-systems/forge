#!/bin/sh
# Experiment 4: store growth over a multi-agent sequence, then gc at several levels, then the next agent.
# usage: exp4.sh WT NREPS_NEXT
set -u
WT=$1; N=$2
HERE=$WT/research/rust-stack/r2/forge-lifecycle2
FD=/home/josh/repos/laputa-systems/forge/.work/wt/rust-stack-research/.work/tools/forge-f69f1891/forge-0.2.0.nightly20261109-x86_64-unknown-linux-musl
export OUT=$HERE/exp4-steps.tsv CPUS=${CPUS:-8-15} INSPECT=0 FHOME_DIR=$WT/.work/fhome4
GROW=$HERE/exp4-growth.tsv; GCT=$HERE/exp4-gc.tsv; EV=$HERE/exp4-evicted.tsv
printf 'kind\tafter_agent\tn_agents\ttotal_kb\tunits_kb\tincr_kb\tblobs\tblob_kb\tunit_manifests\tincr_records\n' > "$GROW"
printf 'level\targs\tgc_rc\tgc_wall_s\tbefore_total_kb\tafter_total_kb\tunits_before\tunits_after\tfinal_before\tfinal_after\tincr_before\tincr_after\tblobs_before\tblobs_after\n' > "$GCT"
printf 'level\tcrate\tfinal\tevicted_count\n' > "$EV"
snap() { # STORE -> fields
  inv=$(sh "$HERE/storeinv.sh" "$1")
  nu=$(echo "$inv" | rg -c '^unit' || true); ni=$(echo "$inv" | rg -c '^incr\t' || true)
  nb=$(echo "$inv" | rg '^blobs' | cut -f2); bk=$(echo "$inv" | rg '^blobs' | cut -f3)
  echo "$(echo "$inv" | rg '^total_kb' | cut -f2)	$(echo "$inv" | rg '^units_kb' | cut -f2)	$(echo "$inv" | rg '^incr_kb' | cut -f2)	$nb	$bk	${nu:-0}	${ni:-0}"
}
# phase A: growth
for kind in FS FSI; do
  case $kind in FS) b=$WT/.work/store-base-fs;; *) b=$WT/.work/store-base-fsi;; esac
  G=$WT/.work/stores/grow-$kind; rm -rf "$G"; cp -a "$b" "$G"
  printf '%s\tseed\t0\t%s\n' "$kind" "$(snap "$G")" >> "$GROW"
  n=0
  for rev in e1 e2c e2f g1 g2 g3 g4 g5; do
    n=$((n + 1))
    SHARED_STORE=$G LITBASE=$((950000 + n * 10)) sh "$HERE/agent.sh" "$WT" "g-$kind-$rev" "$kind" "$rev" 0 - first > /dev/null 2>&1
    printf '%s\t%s\t%s\t%s\n' "$kind" "$rev" "$n" "$(snap "$G")" >> "$GROW"
  done
done
# phase B: gc levels on copies of the final FSI store
G=$WT/.work/stores/grow-FSI
sh "$HERE/storeinv.sh" "$G" > "$WT/.work/inv-final.txt"
S=$(rg '^total_kb' "$WT/.work/inv-final.txt" | cut -f2)
echo "final store KiB $S" >> "$WT/.work/run4.log"
base_keys=$(sh "$HERE/storeinv.sh" "$WT/.work/store-base-fsi" | rg '^unit' | cut -f2)
for level in none s80 s50 s30 s15 old2d; do
  C=$WT/.work/stores/gc-$level; rm -rf "$C"; cp -a "$G" "$C"
  case $level in
    none) args="";;
    s80) args="--max-size $((S * 80 / 100))K";;
    s50) args="--max-size $((S * 50 / 100))K";;
    s30) args="--max-size $((S * 30 / 100))K";;
    s15) args="--max-size $((S * 15 / 100))K";;
    old2d) args="--older-than 2"
      # age every unit manifest and incremental record the base seed does not have (10 days)
      for k in $(sh "$HERE/storeinv.sh" "$C" | rg '^unit' | cut -f2); do echo "$base_keys" | rg -q -x -F "$k" || touch -d '10 days ago' "$C/v2/units/$k"; done
      base_incr=$(sh "$HERE/storeinv.sh" "$WT/.work/store-base-fsi" | rg '^incr\t' | cut -f2)
      for k in $(sh "$HERE/storeinv.sh" "$C" | rg '^incr\t' | cut -f2); do echo "$base_incr" | rg -q -x -F "$k" || touch -d '10 days ago' "$C"/v2/incr/*/"$k"; done;;
  esac
  sh "$HERE/storeinv.sh" "$C" > "$WT/.work/inv-$level-before.txt"
  t0=$(cut -d' ' -f1 /proc/uptime)
  if [ "$level" = none ]; then rc=0; else ( . "$HERE/env.sh" "$WT" FSI "$C"; "$FD/bin/forge" store gc $args > "$WT/.work/lc/gc-$level.log" 2>&1 ); rc=$?; fi
  t1=$(cut -d' ' -f1 /proc/uptime)
  sh "$HERE/storeinv.sh" "$C" > "$WT/.work/inv-$level-after.txt"
  b=$WT/.work/inv-$level-before.txt; a=$WT/.work/inv-$level-after.txt
  cnt() { rg -c "$1" "$2" || true; }
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$level" "$args" "$rc" "$(awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.2f", b-a}')" \
    "$(rg '^total_kb' $b | cut -f2)" "$(rg '^total_kb' $a | cut -f2)" "$(cnt '^unit' $b)" "$(cnt '^unit' $a)" \
    "$(cnt '^unit.*	1$' $b)" "$(cnt '^unit.*	1$' $a)" "$(cnt '^incr	' $b)" "$(cnt '^incr	' $a)" \
    "$(rg '^blobs' $b | cut -f2)" "$(rg '^blobs' $a | cut -f2)" >> "$GCT"
  # evicted units by crate/final
  rg '^unit' "$b" | sort > "$WT/.work/ub.txt"; rg '^unit' "$a" | sort > "$WT/.work/ua.txt"
  comm -23 "$WT/.work/ub.txt" "$WT/.work/ua.txt" | awk -F'\t' -v l="$level" '{n[$3 "\t" $4]++} END{for (k in n) print l "\t" k "\t" n[k]}' | sort >> "$EV"
  # next agents on the collected store: base (seed revision) and e2f (a divergent revision)
  for rev in base e2f; do
    i=1
    while [ $i -le "$N" ]; do
      LITBASE=$((960000 + i * 10)) sh "$HERE/agent.sh" "$WT" "n-$level-$rev-$i" FSI "$rev" "$i" "$C" first edit1 > /dev/null 2>&1
      i=$((i + 1))
    done
  done
  rm -rf "$C"
done
