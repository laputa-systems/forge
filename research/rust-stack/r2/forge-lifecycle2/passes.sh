#!/bin/sh
# usage: passes.sh exp1-passes.tsv STEP -> median seconds (and n) per pass and arm over reps >= 1 (tag e1-REP-ARM)
set -eu
awk -F'\t' -v step="$2" '
function med(a, n,   i, j, t, b) { for (i = 1; i <= n; i++) b[i] = a[i]
  for (i = 2; i <= n; i++) { t = b[i]; for (j = i - 1; j >= 1 && b[j] > t; j--) b[j + 1] = b[j]; b[j + 1] = t }
  return (n % 2) ? b[(n + 1) / 2] : (b[n / 2] + b[n / 2 + 1]) / 2 }
NR == 1 || $3 != step { next }
{ split($1, p, "-"); if (p[2] == 0) next
  want = ($4 == "total" || $4 == "expand_crate" || $4 == "type_check_crate" || $4 == "MIR_checking" || $4 == "coherence_checking" || $4 == "find_cgu_reuse" || $4 == "codegen_to_LLVM_IR" || $4 == "LLVM_passes" || $4 == "codegen_crate" || $4 == "link" || $4 == "incr_comp_persist_result_cache")
  if (!want) next
  k = $4 SUBSEP $2; n[k]++; v[k, n[k]] = $5; P[$4] = 1 }
END {
  printf "pass\tFP_med\tFP_n\tFS_med\tFS_n\tFSI_med\tFSI_n\n"
  for (q in P) {
    line = q
    for (a = 1; a <= 3; a++) { arm = (a == 1) ? "FP" : (a == 2) ? "FS" : "FSI"; k = q SUBSEP arm
      if (n[k] > 0) { for (i = 1; i <= n[k]; i++) t[i] = v[k, i]; line = line sprintf("\t%.3f\t%d", med(t, n[k]), n[k]) } else line = line "\t-\t0" }
    print line }
}' "$1" | sort
