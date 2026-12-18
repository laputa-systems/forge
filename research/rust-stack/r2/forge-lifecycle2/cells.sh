#!/bin/sh
# usage: cells.sh STEPS.tsv UNITS.tsv -> per cell (tag x5-CELL-REP or x5g-CELL-REP): n agents whose first test ran, median
# time to first result (setup+first wall) and CPU, units hit/compiled lines seen, distinct rustc units compiled and build scripts run (execve trace), setup failures.
awk -F'\t' '
function med(a, n,   i, j, t, b) { for (i = 1; i <= n; i++) b[i] = a[i]
  for (i = 2; i <= n; i++) { t = b[i]; for (j = i - 1; j >= 1 && b[j] > t; j--) b[j + 1] = b[j]; b[j + 1] = t }
  return (n % 2) ? b[(n + 1) / 2] : (b[n / 2] + b[n / 2 + 1]) / 2 }
FNR == 1 { f++; next }
f == 1 { split($1, p, "-"); c = p[2]; T[$1] = c; C[c] = 1
  if ($5 == "setup") { sw[$1] = $7; sc[$1] = $8 + $9; if ($6 != 0) fail[c]++ }
  if ($5 == "first") { fw[$1] = $7; fc[$1] = $8 + $9; HC[c, $18 "/" $19] = 1; rc[c, $6] = 1 } next }
f == 2 { if ($3 == "rustc") R[$1]++; if ($3 == "build_script_run") B[$1] += $5; if ($3 == "clang_exec") K[$1] = $5 }
END { printf "cell\tn\tsetup_failed\tttfr_wall_med\tcpu_med\thit/compiled\trustc_units\tbuild_scripts_run\tclang_exec_med\n"
  for (c in C) { n = 0; r = 0; b = 0; kn = 0
    for (t in T) if (T[t] == c && (t in fw)) { n++; w[n] = fw[t] + sw[t]; u[n] = fc[t] + sc[t]; rr[n] = R[t] + 0; bb[n] = B[t] + 0; if (t in K) { kn++; kk[kn] = K[t] } }
    hc = ""; for (x in HC) { split(x, y, SUBSEP); if (y[1] == c) hc = hc y[2] " " }
    if (n > 0) printf "%s\t%d\t%d\t%.2f\t%.2f\t%s\t%d\t%d\t%s\n", c, n, fail[c] + 0, med(w, n), med(u, n), hc, med(rr, n), med(bb, n), (kn ? med(kk, kn) : "-")
    else printf "%s\t0\t%d\t-\t-\t-\t-\t-\t-\n", c, fail[c] + 0 } }' "$1" "$2" | sort
