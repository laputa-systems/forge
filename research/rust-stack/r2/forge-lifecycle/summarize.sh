#!/bin/sh
# usage: summarize.sh steps.tsv  -> metric table (TSV) on stdout.
# Per metric and arm: n, median, min, max of the value; then the paired ratio vs FP
# (same rotation) median, min, max, and wins (ratio < 1) over n pairs.
set -eu
awk -F'\t' '
function med(a, n,   i, j, t, b) {
  for (i = 1; i <= n; i++) b[i] = a[i]
  for (i = 2; i <= n; i++) { t = b[i]; for (j = i - 1; j >= 1 && b[j] > t; j--) b[j + 1] = b[j]; b[j + 1] = t }
  return (n % 2) ? b[(n + 1) / 2] : (b[n / 2] + b[n / 2 + 1]) / 2
}
NR == 1 { next }
{
  r = $1; a = $2; s = $3
  W[r, a, s] = $5; C[r, a, s] = $6 + $7; M[r, a, s] = $8
  if (s == "teardown") { split($18, x, " "); for (k in x) { split(x[k], kv, "="); if (kv[1] == "target_kb") T[r, a] = kv[2]; if (kv[1] == "store_delta_kb") D[r, a] = kv[2] } }
  if (s == "first") H[r, a] = $16
  if (s == "teardown") done[r, a] = 1
  R[r] = 1; A[a] = 1
  tw[r, a] += $5; tc[r, a] += $6 + $7
  if ($8 > pm[r, a]) pm[r, a] = $8
}
END {
  nm = split("ttfr_wall first_wall edits_wall_sum edit1_wall edit2_wall edit3_wall bad_wall fix_wall total_wall first_cpu edit_cpu_sum total_cpu peak_rss_kb target_kb units_from_store_first", names, " ")
  na = split("FP FS FSI FW L", arms, " ")
  for (m = 1; m <= nm; m++) {
    for (i = 1; i <= na; i++) {
      a = arms[i]; n = 0
      for (r in R) {
        if (!((r, a) in done)) continue
        v = ""
        nmn = names[m]
        if (nmn == "ttfr_wall") v = W[r, a, "setup"] + W[r, a, "first"]
        else if (nmn == "first_wall") v = W[r, a, "first"]
        else if (nmn == "edits_wall_sum") v = W[r, a, "edit1"] + W[r, a, "edit2"] + W[r, a, "edit3"]
        else if (nmn == "edit1_wall") v = W[r, a, "edit1"]
        else if (nmn == "edit2_wall") v = W[r, a, "edit2"]
        else if (nmn == "edit3_wall") v = W[r, a, "edit3"]
        else if (nmn == "bad_wall") v = W[r, a, "bad"]
        else if (nmn == "fix_wall") v = W[r, a, "fix"]
        else if (nmn == "total_wall") v = tw[r, a]
        else if (nmn == "first_cpu") v = C[r, a, "first"] + C[r, a, "setup"]
        else if (nmn == "edit_cpu_sum") v = C[r, a, "edit1"] + C[r, a, "edit2"] + C[r, a, "edit3"]
        else if (nmn == "total_cpu") v = tc[r, a]
        else if (nmn == "peak_rss_kb") v = pm[r, a]
        else if (nmn == "target_kb") v = T[r, a]
        else if (nmn == "units_from_store_first") v = H[r, a]
        if (v == "" || v == "-") continue
        n++; val[n] = v; V[nmn, a, r] = v
      }
      if (n == 0) continue
      mn = val[1]; mx = val[1]
      for (j = 1; j <= n; j++) { if (val[j] < mn) mn = val[j]; if (val[j] > mx) mx = val[j] }
      md = med(val, n)
      pn = 0; wins = 0
      if (a != "FP") for (r in R) {
        if (((nmn, a, r) in V) && ((nmn, "FP", r) in V) && V[nmn, "FP", r] > 0) { pn++; q[pn] = V[nmn, a, r] / V[nmn, "FP", r]; if (q[pn] < 1) wins++ }
      }
      if (pn > 0) { qm = med(q, pn); qlo = q[1]; qhi = q[1]; for (j = 1; j <= pn; j++) { if (q[j] < qlo) qlo = q[j]; if (q[j] > qhi) qhi = q[j] }
        printf "%s\t%s\t%d\t%.2f\t%.2f\t%.2f\t%.3f\t%.3f\t%.3f\t%d/%d\n", nmn, a, n, md, mn, mx, qm, qlo, qhi, wins, pn }
      else printf "%s\t%s\t%d\t%.2f\t%.2f\t%.2f\t-\t-\t-\t-\n", nmn, a, n, md, mn, mx
      delete val; delete q
    }
  }
}' "$1"
