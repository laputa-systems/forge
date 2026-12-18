#!/bin/sh
# Restore cost of the two-store status quo on kache-protocol --lib (LLVM scope), n interleaved rounds.
# usage: cost.sh OUTDIR ROUNDS   (SCRATCH, FORGE_ROOT, KSRC set; private kache env exported by the caller)
#   a-kache      : plain cargo test, RUSTC_WRAPPER=kache (private store), LLVM
#   b-forge-llvm : forge test --llvm, Forge store
#   c-forge      : forge test, Forge backend, Forge store
# Every arm: fresh target dir, store seeded once, same RUSTFLAGS-equivalent mold link, CPUs fixed by taskset.
set -u
here=$(cd "$(dirname "$0")" && pwd)
. "$here/env.sh"
OUT=$1 N=$2
CPUS=${CPUS:-8-15}
tgt=x86_64-unknown-linux-musl
mold='-Clink-arg=-B/usr/local/libexec/mold'
K=/home/josh/.cargo/bin/kache
mkdir -p "$OUT"
W=$SCRATCH/mc; rm -rf "$W"; mkdir -p "$W"
cp -R "$KSRC" "$W/src"
SB=$SCRATCH/fstore-cost-b; SC=$SCRATCH/fstore-cost-c
rm -rf "$SB" "$SC"; mkdir -p "$SB" "$SC"
REC=$OUT/cost.tsv
printf 'round\torder\tarm\twall_s\tuser_s\tsys_s\tmaxrss_kb\thits\tmisses\tload1\ttests\n' >"$REC"

run_arm() { # run_arm ARM -> prints one measurement line fields via globals
  arm=$1; td=$W/t-$arm
  rm -rf "$td"
  load=$(cut -d' ' -f1 /proc/loadavg)
  case $arm in
    a-kache)
      ev0=$(kache stats --full --format json --since 1h | jaq '.all_events|length')
      env RUSTC_WRAPPER=$K CARGO_BUILD_RUSTC_WRAPPER=$K RUSTFLAGS="$mold" CARGO_TARGET_DIR=$td \
        /usr/bin/time -f '%e %U %S %M' -o "$OUT/.time" taskset -c "$CPUS" \
        sh -c "cd $W/src && $CARGO test --frozen -p kache-protocol --lib --target $tgt -j2 -- --test-threads=1" >"$OUT/cost-$arm.log" 2>&1
      kache stats --full --format json --since 1h | jaq -r --argjson n "$ev0" '[.all_events[$n:][] | .result] | "\(map(select(startswith("local_hit")))|length) \(map(select(startswith("miss")))|length)"' >"$OUT/.hm"
      ;;
    b-forge-llvm|c-forge)
      if [ $arm = b-forge-llvm ]; then st=$SB; fl=--llvm; else st=$SC; fl=--no-llvm-fallback; fi
      env FORGE_VERBOSE=1 FORGE_STORE=$st CARGO_TARGET_DIR=$td \
        /usr/bin/time -f '%e %U %S %M' -o "$OUT/.time" taskset -c "$CPUS" \
        sh -c "cd $W/src && $FORGE_BIN test --frozen $fl --no-host-macros -p kache-protocol --lib --target $tgt -j2 -- --test-threads=1" >"$OUT/cost-$arm.log" 2>&1
      echo "$(rg -c '^forge: +hit ' "$OUT/cost-$arm.log" || echo 0) $(rg -c '^forge: +miss ' "$OUT/cost-$arm.log" || echo 0)" >"$OUT/.hm"
      ;;
  esac
  tests=$(rg -o 'test result: ok. [0-9]+ passed; [0-9]+ failed' "$OUT/cost-$arm.log" | head -1 | tr ' ' '_')
  set -- $(cat "$OUT/.time" | tail -1); set -- "$@" $(cat "$OUT/.hm")
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$rnd" "$ord" "$arm" "$1" "$2" "$3" "$4" "$5" "$6" "$load" >>"$REC"
  printf '%s\n' "$tests" >>"$OUT/tests-seen.txt"
  # sizes after the run (target while it exists)
  echo "$arm $(du -sk "$td" | cut -f1)" >>"$OUT/target-kib.txt"
}

# seed (cold) once per arm, keep seed measurements apart
rnd=seed; ord=seed
for arm in a-kache b-forge-llvm c-forge; do run_arm "$arm"; done
mv "$REC" "$OUT/cost-seed.tsv"; printf 'round\torder\tarm\twall_s\tuser_s\tsys_s\tmaxrss_kb\thits\tmisses\tload1\n' >"$REC"
: >"$OUT/target-kib.txt"
echo "store a $(du -sk "$KACHE_CACHE_DIR" | cut -f1) KiB; b $(du -sk "$SB" | cut -f1) KiB; c $(du -sk "$SC" | cut -f1) KiB" >"$OUT/store-kib.txt"

i=0
while [ "$i" -lt "$N" ]; do
  case $((i % 6)) in
    0) order="a-kache b-forge-llvm c-forge" ;; 1) order="c-forge b-forge-llvm a-kache" ;;
    2) order="b-forge-llvm c-forge a-kache" ;; 3) order="a-kache c-forge b-forge-llvm" ;;
    4) order="c-forge a-kache b-forge-llvm" ;; 5) order="b-forge-llvm a-kache c-forge" ;;
  esac
  rnd=$i
  ord=$(echo "$order" | sed 's/-[a-z-]*//g; s/ //g')
  for arm in $order; do run_arm "$arm"; done
  i=$((i + 1))
done
echo "store after a $(du -sk "$KACHE_CACHE_DIR" | cut -f1) KiB; b $(du -sk "$SB" | cut -f1) KiB; c $(du -sk "$SC" | cut -f1) KiB" >>"$OUT/store-kib.txt"
