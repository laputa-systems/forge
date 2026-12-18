#!/bin/sh
# usage: pairs.sh STEPS.tsv REFARM [STEPS...]  -> per (rev, step, arm): n, median wall, median CPU (user+sys),
# then paired ratios against REFARM matched by rep (rep 0 = traced pass, excluded): median, min, max, wins (ratio < 1).
# Columns of STEPS.tsv are those written by agent.sh. Only the listed steps are summarised (default: first edit1 edit2).
set -eu
F=$1; REF=$2; shift 2
STEPS=${*:-ttfr first edit1 edit2}   # ttfr = setup + first (time to first checked result; includes the FW seed)
awk -F'\t' -v ref="$REF" -v steps="$STEPS" '
function med(a, n,   i, j, t, b) { for (i = 1; i <= n; i++) b[i] = a[i]
  for (i = 2; i <= n; i++) { t = b[i]; for (j = i - 1; j >= 1 && b[j] > t; j--) b[j + 1] = b[j]; b[j + 1] = t }
  return (n % 2) ? b[(n + 1) / 2] : (b[n / 2] + b[n / 2 + 1]) / 2 }
BEGIN { ns = split(steps, sl, " "); for (i = 1; i <= ns; i++) want[sl[i]] = 1 }
NR == 1 { next }
$2 == 0 { next }
($5 == "setup" || $5 == "first") && ("ttfr" in want) { gg = $4 "\tttfr"; W[gg, $3, $2] += $7; C[gg, $3, $2] += $8 + $9; G[gg] = 1; A[$3] = 1; R[$2] = 1 }
!($5 in want) { next }
{ g = $4 "\t" $5; W[g, $3, $2] = $7; C[g, $3, $2] = $8 + $9; G[g] = 1; A[$3] = 1; R[$2] = 1 }
END {
  printf "rev\tstep\tarm\tn\twall_med\tcpu_med\tcpu_ratio_vs_%s_med\tmin\tmax\twins\twall_ratio_med\tmin\tmax\twins\n", ref
  for (g in G) for (a in A) {
    n = 0; for (r in R) if ((g, a, r) in W) { n++; w[n] = W[g, a, r]; c[n] = C[g, a, r] }
    if (n == 0) continue
    line = sprintf("%s\t%s\t%d\t%.2f\t%.2f", g, a, n, med(w, n), med(c, n))
    if (a != ref) {
      m = 0; for (r in R) if (((g, a, r) in W) && ((g, ref, r) in W) && C[g, ref, r] > 0 && W[g, ref, r] > 0) { m++; qc[m] = C[g, a, r] / C[g, ref, r]; qw[m] = W[g, a, r] / W[g, ref, r] }
      if (m > 0) {
        cm = qc[1]; cM = qc[1]; wc = 0; wm = qw[1]; wM = qw[1]; ww = 0
        for (k = 1; k <= m; k++) { if (qc[k] < cm) cm = qc[k]; if (qc[k] > cM) cM = qc[k]; if (qc[k] < 1) wc++; if (qw[k] < wm) wm = qw[k]; if (qw[k] > wM) wM = qw[k]; if (qw[k] < 1) ww++ }
        line = line sprintf("\t%.2f\t%.2f\t%.2f\t%d/%d\t%.2f\t%.2f\t%.2f\t%d/%d", med(qc, m), cm, cM, wc, m, med(qw, m), wm, wM, ww, m)
      }
    }
    print line
  }
}' "$F" | sort
