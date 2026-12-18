#!/bin/sh
# events.sh WL: aggregate saved kache event logs (.work/ev) by cond/arm/class(first|edit|seed)/result/cause.
# Event-to-step attribution: the i-th event whose root contains the agent worktree, within the step's [evb,eva] range.
D=$(cd "$(dirname "$0")" && pwd); . "$D/lib.sh"; WL=$1; DD=$D/data/$WL
: > "$DD/events-agg.tsv"
for ev in "$S"/ev/events-*-"$WL"-*.jsonl; do
  [ -e "$ev" ] || continue
  b=$(basename "$ev" .jsonl); b=${b#events-}; blk=${b##*-}; b=${b%-*}; b=${b%-*}; arm=${b##*-}; cond=${b%-*}
  jaq -r '[.root,.result,(.miss_reason//""),((.passthrough_reason//"")|split("|")[0]),.compiler_runs,.compile_time_ms,.restore_ms,.elapsed_ms]|@tsv' "$ev" 2>/dev/null |
  awk -F'\t' -v cond="$cond" -v arm="$arm" -v blk="$blk" -v SF="$DD/steps.tsv" '
  BEGIN{ while((getline l < SF)>0){ split(l,f,"\t"); if(f[1]!=cond||f[2]!=arm||f[4]!=blk)continue; if(f[9]=="arrive"||f[9]=="teardown")continue; ns[f[5]]++; lo[f[5],ns[f[5]]]=f[21]; hi[f[5],ns[f[5]]]=f[22]; nm[f[5],ns[f[5]]]=f[9] } }
  { if(match($1,/\/(a[0-9]+|seed)(\/|$)/)){ ag=substr($1,RSTART+1,RLENGTH-1); sub(/\/$/,"",ag) } else { print "noagent\t" $2; next }
    c[ag]++; cls="?"; for(i=1;i<=ns[ag];i++) if(c[ag]>lo[ag,i]&&c[ag]<=hi[ag,i]){ cls=(ag=="seed")?"seed":((nm[ag,i]=="first")?"first":"edit"); break }
    why=$3; if($2=="passthrough")why=$4; k=cls"\t"$2"\t"why; n[k]++; cr[k]+=$5; cm[k]+=$6; rm[k]+=$7; em[k]+=$8 }
  END{ for(k in n) print cond "\t" arm "\t" blk "\t" k "\t" n[k] "\t" cr[k] "\t" cm[k] "\t" rm[k] "\t" em[k] }' >> "$DD/events-agg.tsv"
done
sort "$DD/events-agg.tsv" -o "$DD/events-agg.tsv"
# totals over blocks: cond arm class result cause n compiler_runs compile_ms restore_ms elapsed_ms
awk -F'\t' '{k=$1"\t"$2"\t"$4"\t"$5"\t"$6; n[k]+=$7; a[k]+=$8; b[k]+=$9; c[k]+=$10; d[k]+=$11; nb[$1"\t"$2"\t"$3]=1} END{for(k in n)print k"\t"n[k]"\t"a[k]"\t"b[k]"\t"c[k]"\t"d[k]}' "$DD/events-agg.tsv" | sort > "$DD/events-total.tsv"
