#!/bin/sh
# Recount exp4 gc rows from the store inventories (the in-run counters counted the "units_kb" line as a unit and
# printed blanks for 0). usage: exp4-recount.sh WT > exp4-gc-recount.tsv
WT=$1
printf 'level\tunits_before\tunits_after\tfinal_before\tfinal_after\tnonfinal_before\tnonfinal_after\tincr_before\tincr_after\tblobs_before\tblobs_after\ttotal_kb_before\ttotal_kb_after\n'
c() { n=$(rg -c "$1" "$2"); echo "${n:-0}"; }
for l in none s80 s50 s30 s15 old2d; do
  b=$WT/.work/inv-$l-before.txt; a=$WT/.work/inv-$l-after.txt
  ub=$(c '^unit\t' $b); ua=$(c '^unit\t' $a); fb=$(c '^unit\t.*\t1$' $b); fa=$(c '^unit\t.*\t1$' $a)
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$l" "$ub" "$ua" "$fb" "$fa" $((ub - fb)) $((ua - fa)) "$(c '^incr\t' $b)" "$(c '^incr\t' $a)" "$(rg '^blobs' $b | cut -f2)" "$(rg '^blobs' $a | cut -f2)" "$(rg '^total_kb' $b | cut -f2)" "$(rg '^total_kb' $a | cut -f2)"
done
