#!/bin/sh
# usage: exp3-summary.sh exp3-steps.tsv exp3-blocks.tsv -> per block and variant: makespan, summed CPU of all agent steps, agents' first-test
# hits/compiled summed, slowest and median time to first result (setup+first), store KiB, forge store verify rc.
# Then one line per variant with medians over blocks and the paired ratios against P (separate no-store agents) per block.
awk -F'\t' '
function med(a, n,   i, j, t, b) { for (i = 1; i <= n; i++) b[i] = a[i]
  for (i = 2; i <= n; i++) { t = b[i]; for (j = i - 1; j >= 1 && b[j] > t; j--) b[j + 1] = b[j]; b[j + 1] = t }
  return (n % 2) ? b[(n + 1) / 2] : (b[n / 2] + b[n / 2 + 1]) / 2 }
FNR == 1 { f++; next }
f == 1 { split($1, p, "-"); key = p[2] "\t" p[3]
  if ($5 != "storecopy" && $5 != "teardown") cpu[key] += $8 + $9
  if ($5 == "setup") sw[$1] = $7
  if ($5 == "first") { h[key] += $18; m[key] += $19; tt[key, ++nt[key]] = $7 + sw[$1] }
  next }
f == 2 { key = $1 "\t" $2; make[key] = $3; skb[key] = $5; vrc[key] = $6; ld[key] = $4; K[key] = 1; V[$2] = 1; B[$1] = 1 }
END {
  printf "block\tvariant\tmakespan_s\tcpu_sum_s\thit_sum\tcompiled_sum\tttfr_max_s\tttfr_med_s\tstore_kb\tverify\tload_start\n"
  for (k in K) { n = nt[k]; for (i = 1; i <= n; i++) a[i] = tt[k, i]; mx = 0; for (i = 1; i <= n; i++) if (a[i] > mx) mx = a[i]
    printf "%s\t%.2f\t%.1f\t%d\t%d\t%.1f\t%.1f\t%s\t%s\t%s\n", k, make[k], cpu[k], h[k], m[k], mx, med(a, n), skb[k], vrc[k], ld[k]; X[k] = mx; Y[k] = cpu[k] }
  for (v in V) { if (v == "P") continue
    n = 0; q = 0; for (b in B) { kv = b "\t" v; kp = b "\tP"; if ((kv in K) && (kp in K) && b + 0 <= 9) { n++; mk[n] = make[kv]; cp[n] = cpu[kv]; qm[n] = make[kv] / make[kp]; qc[n] = cpu[kv] / cpu[kp]; qt[n] = X[kv] / X[kp] } }
    if (n == 0) continue
    lo = qm[1]; hi = qm[1]; w = 0; for (i = 1; i <= n; i++) { if (qm[i] < lo) lo = qm[i]; if (qm[i] > hi) hi = qm[i]; if (qm[i] < 1) w++ }
    clo = qc[1]; chi = qc[1]; cw = 0; for (i = 1; i <= n; i++) { if (qc[i] < clo) clo = qc[i]; if (qc[i] > chi) chi = qc[i]; if (qc[i] < 1) cw++ }
    printf "RATIO\t%s_vs_P\tblocks=%d\tmakespan_med=%.2f(%.2f-%.2f,wins %d)\tcpu_med=%.2f(%.2f-%.2f,wins %d)\tttfr_max_med=%.2f\n", v, n, med(qm, n), lo, hi, w, med(qc, n), clo, chi, cw, med(qt, n) } }' "$1" "$2" | sort
