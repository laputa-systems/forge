#!/bin/sh
# usage: storeinv.sh STORE -> one line "unit<TAB>key<TAB>crate<TAB>final(0|1)" per unit manifest,
# "incr<TAB>k1/k2" per incremental session record, then "blobs<TAB>count<TAB>bytes" and "incr_kb", "units_kb".
S=$1/v2
rg --files "$S/units" 2>/dev/null | xargs -r awk -F'\t' '$1=="crate"{c[FILENAME]=$2} $1=="final-link"{f[FILENAME]=1} END{for (k in c) { n=k; sub(/.*units\//, "", n); print "unit\t" n "\t" c[k] "\t" ((k in f) ? 1 : 0) }}' | sort
rg --files "$S/incr" 2>/dev/null | sed 's|.*/incr/[0-9a-f][0-9a-f]/||' | sort | sed 's/^/incr\t/'
nb=$(rg --files "$S/blobs" 2>/dev/null | wc -l)
printf 'blobs\t%s\t%s\n' "$nb" "$(du -sk "$S/blobs" 2>/dev/null | cut -f1)K"
printf 'incr_kb\t%s\nunits_kb\t%s\ntotal_kb\t%s\n' "$(du -sk "$S/incr" 2>/dev/null | cut -f1)" "$(du -sk "$S/units" 2>/dev/null | cut -f1)" "$(du -sk "$1" | cut -f1)"
