#!/bin/sh
# summarize.sh WL: per-block metrics and paired arm/P ratios from data/WL/{steps,blocks}.tsv (awk only).
D=$(cd "$(dirname "$0")" && pwd); WL=$1; DD=$D/data/$WL
awk -F'\t' -v BF="$DD/blocks.tsv" '
function med(a,n,  i,j,t,b){ for(i=1;i<=n;i++)b[i]=a[i]; for(i=2;i<=n;i++){t=b[i];for(j=i-1;j>=1&&b[j]>t;j--)b[j+1]=b[j];b[j+1]=t} if(n==0)return 0; return (n%2)?b[(n+1)/2]:(b[n/2]+b[n/2+1])/2 }
BEGIN{ while((getline l < BF)>0){ split(l,f,"\t"); k=f[1]"|"f[2]"|"f[3]"|"f[4]; mk[k]=f[8]; dcpu[k]=f[9]; l0[k]=f[10]; l1[k]=f[11]; seedw[k]=f[7]; prss[k]=f[15]; pdisk[k]=f[14]; pstore[k]=f[16]; fstore[k]=f[17]; keys[k]=1 } }
{ k=$1"|"$2"|"$3"|"$4; ag=$5; st=$9; w=$11; c=$12+$13
  if(ag=="seed"){ sw[k]+=w; sc[k]+=c; next }
  if(st=="arrive"){ ar[k","ag]=w; ac[k]+=c; next }
  tot[k]+=c; if($14>rss[k])rss[k]=$14
  if(st=="first"){ nf[k]++; fl[k,nf[k]]=w+ar[k","ag]; fr[k]+=$15; frc[k]+=$15 }
  else if(st=="invalid"){ ni[k]++; il[k,ni[k]]=w }
  else if(st!="teardown"){ ne[k]++; el[k,ne[k]]=w; er[k]+=$15 }
  if(st=="teardown"){ split($NF,t,","); sub("target_kb=","",t[1]); tg[k]+=t[1]; nt[k]++ }
  if(st!="teardown"&&st!="arrive"){ if($25 !~ /good=1/) bad[k]++; sig[k]=sig[k] ag ":" st "=" $20 ";" }
  nl[k,ag]=1
}
END{ OFS="\t"
  for(k in keys){ nfl=nf[k]; for(i=1;i<=nfl;i++)A[i]=fl[k,i]; mf=med(A,nfl); nel=ne[k]; for(i=1;i<=nel;i++)B[i]=el[k,i]; me=med(B,nel)
    ni_=ni[k]; for(i=1;i<=ni_;i++)C[i]=il[k,i]; mi=med(C,ni_)
    n=0; for(x in nl){ split(x,y,SUBSEP); if(index(x,k SUBSEP)==1)n++ }
    cpu=tot[k]+dcpu[k]+sc[k]+0; nag=nf[k]
    life=(mk[k]+seedw[k]); lph=(life>0)?nag/life*3600:0
    print k, "n_agents="nag, "first_med_ms="mf, "edit_med_ms="me, "invalid_med_ms="mi, "cpu_s="cpu, "cpu_client_s="tot[k], "cpu_daemon_s="dcpu[k], "cpu_seed_s="sc[k]+0, "seed_wall_s="seedw[k], "makespan_s="mk[k], "lifecycles_per_h="lph, "peak_step_rss_mb="rss[k], "peak_pinned_rss_mb="prss[k]/1024, "peak_disk_kb="pdisk[k], "peak_store_kb="pstore[k], "final_store_kb="fstore[k], "rebuilt_first="fr[k], "rebuilt_edits="er[k], "bad_steps="bad[k]+0, "load0="l0[k], "load1="l1[k] }
}' "$DD/steps.tsv" | sort > "$DD/metrics.tsv"
# paired ratios arm/P per metric
for m in first_med_ms edit_med_ms cpu_s makespan_s lifecycles_per_h; do
awk -F'\t' -v M=$m '
function med(a,n,  i,j,t,b){ for(i=1;i<=n;i++)b[i]=a[i]; for(i=2;i<=n;i++){t=b[i];for(j=i-1;j>=1&&b[j]>t;j--)b[j+1]=b[j];b[j+1]=t} if(n==0)return 0; return (n%2)?b[(n+1)/2]:(b[n/2]+b[n/2+1])/2 }
{ split($1,k,"|"); for(i=2;i<=NF;i++){ if(index($i,M"=")==1){ v=substr($i,length(M)+2); val[k[1]"|"k[3]"|"k[4]"|"k[2]]=v; cond[k[1]]=1; blk[k[1]"|"k[4]]=1; arms[k[2]]=1 } } }
END{ for(c in cond){ for(a in arms){ if(a=="P")continue
   n=0; w=0; mn=1e18; mx=0; na=0; np=0
   for(b in blk){ split(b,q,"|"); if(q[1]!=c)continue; kp=c"|"WLN"|"q[2]"|P"; }
   for(kk in val){ split(kk,z,"|"); if(z[4]!=a||z[1]!=c)continue; kp=z[1]"|"z[2]"|"z[3]"|P"; if(!(kp in val)||val[kp]==0)continue
     r=val[kk]/val[kp]; n++; R[n]=r; if(r<mn)mn=r; if(r>mx)mx=r; if(r<1)w++; VA[n]=val[kk]; VP[n]=val[kp] }
   if(n>0) printf "%s\t%s\t%s\tn=%d\tmed_%s=%.1f\tmed_P=%.1f\tmedratio=%.3f\trange=%.3f-%.3f\tbelowP=%d/%d\n", c, M, a, n, a, med(VA,n), med(VP,n), med(R,n), mn, mx, w, n } } }' "$DD/metrics.tsv"
done | sort > "$DD/paired.tsv"
