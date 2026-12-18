#!/bin/sh
# Timing for both arms. usage: timing.sh WORKTREE cold|pairs
set -u
WT=$1; MODE=$2
RD=$WT/research/rust-stack/r2/forge-native
SRC=$WT/.work/src/kache
PRI=$WT/.work/src/kache-pristine
LOG=$WT/.work/tim
P=crates/kache-protocol
mkdir -p "$LOG"
OUT=$RD/timing-$MODE.tsv
printf 'kind\tseq\torder\tarm\trc\twall_s\tuser_s\tsys_s\tmaxrss_kb\tload1_before\ttests_ok\n' > "$OUT"

cp "$PRI/$P/src/lib.rs" "$SRC/$P/src/lib.rs"; rm -f "$SRC/$P/build.rs"
cp "$PRI/$P/src/execution.rs" "$SRC/$P/src/execution.rs"
sed -i 's/^        self.protocol_version == EXECUTION_VERSION$/        self.protocol_version == EXECUTION_VERSION \&\& r2_probe() != u64::MAX/; /^pub const EXECUTION_VERSION/a fn r2_probe() -> u64 { 0 }' "$SRC/$P/src/execution.rs"

one() { # kind seq order arm
  k=$1; s=$2; o=$3; a=$4
  load=$(cut -d' ' -f1 /proc/loadavg)
  f=$LOG/$k-$s-$a.log
  ( cd "$SRC" && /usr/bin/time -f '%e %U %S %M' -o "$f.time" ${PIN:-} sh -c '. "$0"/env.sh "$1" "$2"; run_arm' "$RD" "$WT" "$a" ) > "$f" 2>&1
  rc=$?
  set -- $(tail -1 "$f.time")
  ok=$(rg -c '^test .* \.\.\. ok$' "$f" || true)
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$k" "$s" "$o" "$a" "$rc" "$1" "$2" "$3" "$4" "$load" "${ok:-0}" >> "$OUT"
}
tgt() { echo "$WT/.work/target-$1"; }

if [ "$MODE" = cold ]; then
  i=0
  for pair in "llvm forge" "forge llvm" "forge llvm" "llvm forge"; do
    i=$((i+1)); n=0
    for a in $pair; do n=$((n+1)); rm -rf "$(tgt $a)"; one cold "$i" "$n" "$a"; done
  done
else
  for a in llvm forge; do ( cd "$SRC" && . "$RD/env.sh" "$WT" "$a" && run_arm ) > "$LOG/warmup-$a.log" 2>&1; done
  i=0
  while [ $i -lt 10 ]; do
    i=$((i+1))
    sed -i "s/r2_probe() -> u64 { [0-9]* }/r2_probe() -> u64 { $i }/" "$SRC/$P/src/execution.rs"
    if [ $((i % 2)) -eq 1 ]; then set -- llvm forge; else set -- forge llvm; fi
    one pair "$i" 1 "$1"; one pair "$i" 2 "$2"
  done
fi
