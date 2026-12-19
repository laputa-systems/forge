NR==FNR { rs[++n]=$1; re[n]=$2; rc[n]=$3; next }
{
  per=$1; ip=$2; sub(/^0+/,"",ip)
  while(length(ip)<12) ip="0" ip
  tot+=per; totn++
  cat="other"
  for(i=1;i<=n;i++){
    if(ip>=rs[i] && ip<re[i]) { cat=rc[i]; break }
  }
  sum[cat]+=per; cnt[cat]++
}
END{
  printf "total_samples=%d total_period=%.0f\n", totn, tot
  for(c in sum) printf "cat=%s samples=%d period=%.0f share=%.6f\n", c, cnt[c], sum[c], sum[c]/tot
}
