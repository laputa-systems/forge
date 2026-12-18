#!/bin/sh
# sampler.sh OUTFILE ROOT STORE: every 5 s, allocated KB of agent worktrees, kache store, their joint total,
# and summed RSS of processes pinned to exactly $CPUS (the cohort's cpuset).
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"
out=$1 root=$2 store=$3
while :; do
  t=$(up)
  a=$(du -sk "$root" 2>/dev/null | cut -f1); b=0; [ -d "$store" ] && b=$(du -sk "$store" 2>/dev/null | cut -f1)
  if [ -d "$store" ]; then j=$(du -skc "$root" "$store" 2>/dev/null | tail -1 | cut -f1); else j=$a; fi
  r=$(rg -N --no-filename '^(Cpus_allowed_list|VmRSS):' /proc/[0-9]*/status 2>/dev/null | awk -v c="$CPUS" '/^VmRSS/{r=$2} /^Cpus_allowed_list/{ if ($2==c) s+=r; r=0 } END{print s+0}')
  printf '%s\t%s\t%s\t%s\t%s\n' "$t" "${a:-0}" "${b:-0}" "${j:-0}" "$r" >> "$out"
  sleep 5
done
