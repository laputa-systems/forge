#!/bin/sh
# Fresh-target restore cost, kache-protocol --lib (25 units): Forge store (stock release binary) vs FKC-01 provider.
# usage: SCRATCH=<abs> PKIND=fake|kache PEXE=<exe> cost.sh OUTDIR ROUNDS     (taskset CPUS, default 8-15)
set -u
. "$SCRATCH/env.sh"
export PATH=/home/josh/.cargo/bin:$PATH
OUT=$1 N=$2; CPUS=${CPUS:-8-15}
mkdir -p "$OUT"; REC=$OUT/cost.tsv
W=$SCRATCH/mc; rm -rf "$W"; mkdir -p "$W"; cp -R "$SCRATCH/ksrc" "$W/src"
SS=$SCRATCH/fs-cost-stock; rm -rf "$SS"; mkdir -p "$SS"
PS=$SCRATCH/p-cost; export PS; rm -rf "$PS"; mkdir -p "$PS"
printf 'round\torder\tarm\twall_s\tuser_s\tsys_s\tmaxrss_kb\tdaemon_cpu_ticks\thits\tmisses\ttests\tload1\n' >"$REC"
dcpu() { sh "$SCRATCH/pdcpu-$PKIND.sh" 2>/dev/null || echo 0; }
run_arm() { # run_arm ARM: S stock+Forge store, P new binary + provider
  arm=$1; td=$W/t-$arm; rm -rf "$td"
  load=$(cut -d' ' -f1 /proc/loadavg)
  if [ "$arm" = S ]; then bin=$FORGE_STOCK; st=$SS; useP=0; else bin=$FORGE_NEW; st=$SCRATCH/fs-cost-p; useP=1; fi
  mkdir -p "$st"
  ( . "$SCRATCH/penv-$PKIND.sh" "$PS"
    [ "$useP" = 1 ] || unset FORGE_ARTIFACT_PROVIDER
    d0=$(dcpu)
    env FORGE_VERBOSE=1 FORGE_STORE=$st CARGO_TARGET_DIR=$td /usr/bin/time -f '%e %U %S %M' -o "$OUT/.time" taskset -c "$CPUS" \
      sh -c "cd $W/src && $bin test --frozen --no-llvm-fallback --no-host-macros -p kache-protocol --lib --target $tgt -j2 -- --test-threads=1" >"$OUT/cost-$arm.log" 2>&1
    echo "$(( $(dcpu) - d0 ))" >"$OUT/.d" )
  hits=$(rg -c '^forge: +hit ' "$OUT/cost-$arm.log" || echo 0); miss=$(rg -c '^forge: +miss ' "$OUT/cost-$arm.log" || echo 0)
  tests=$(rg -o 'test result: ok. [0-9]+ passed; [0-9]+ failed' "$OUT/cost-$arm.log" | head -1 | tr ' ' '_')
  set -- $(tail -1 "$OUT/.time")
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$rnd" "$ord" "$arm" "$1" "$2" "$3" "$4" "$(cat "$OUT/.d")" "$hits" "$miss" "$tests" "$load" >>"$REC"
  echo "$arm $(du -sk "$td" | cut -f1)" >>"$OUT/target-kib.txt"
}
: >"$OUT/target-kib.txt"
rnd=seed; ord=seed; run_arm S; run_arm P
mv "$REC" "$OUT/cost-seed.tsv"; printf 'round\torder\tarm\twall_s\tuser_s\tsys_s\tmaxrss_kb\tdaemon_cpu_ticks\thits\tmisses\ttests\tload1\n' >"$REC"; : >"$OUT/target-kib.txt"
echo "store stock-forge $(du -sk "$SS" | cut -f1) KiB; provider-side $(sh "$SCRATCH/pbytes-$PKIND.sh") KiB; forge-store-in-provider-arm $(du -sk "$SCRATCH/fs-cost-p" | cut -f1) KiB" >"$OUT/store-kib.txt"
i=0
while [ "$i" -lt "$N" ]; do
  if [ $((i % 2)) = 0 ]; then order="S P"; else order="P S"; fi
  rnd=$i; ord=$(echo "$order" | tr -d ' ')
  for arm in $order; do run_arm "$arm"; done
  i=$((i + 1))
done
