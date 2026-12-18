#!/bin/sh
# usage: exp4-next.sh exp4-steps.tsv -> per gc level and next-agent revision: n, median first-test wall and CPU, hit/compiled units.
# Tags: n-LEVEL-REV-I (levels none s80 s50 s30 s15 old2d; the aged --older-than rerun is n-old2d-touch-t-REV-I and is reported as old2d_aged;
# n-old2d-REV-I is the first, failed ageing attempt (busybox touch) and is reported as old2d_unaged).
awk -F'\t' '
function med(a, n,   i, j, t, b) { for (i = 1; i <= n; i++) b[i] = a[i]
  for (i = 2; i <= n; i++) { t = b[i]; for (j = i - 1; j >= 1 && b[j] > t; j--) b[j + 1] = b[j]; b[j + 1] = t }
  return (n % 2) ? b[(n + 1) / 2] : (b[n / 2] + b[n / 2 + 1]) / 2 }
NR == 1 || $5 != "first" || $1 !~ /^n-/ { next }
{ t = $1; sub(/^n-/, "", t)
  lvl = t; sub(/-(base|e2f)-[0-9]+$/, "", lvl); rev = (t ~ /-e2f-/) ? "e2f" : "base"
  if (lvl == "old2d-touch-t") lvl = "old2d_aged"; else if (lvl == "old2d") lvl = "old2d_unaged"
  k = lvl "\t" rev; n[k]++; w[k, n[k]] = $7; c[k, n[k]] = $8 + $9; h[k] = $18 "/" $19 }
END { printf "level\trev\tn\twall_med\tcpu_med\thit_over_compiled\n"
  for (k in n) { for (i = 1; i <= n[k]; i++) { a[i] = w[k, i]; b[i] = c[k, i] } printf "%s\t%d\t%.2f\t%.2f\t%s\n", k, n[k], med(a, n[k]), med(b, n[k]), h[k] } }' "$1" | sort
