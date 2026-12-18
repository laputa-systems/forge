#!/bin/sh
# usage: matchwarm.sh WORKTREE ; strace one warm edit per arm with MATCH=1 (targets from timing.sh pairs-matched)
set -u
WT=$1
RD=$WT/research/rust-stack/r2/forge-native
SRC=$WT/.work/src/kache
sed -i "s/r2_probe() -> u64 { [0-9]* }/r2_probe() -> u64 { 99 }/" "$SRC/crates/kache-protocol/src/execution.rs"
for a in llvm forge; do
  ( cd "$SRC" && MATCH=1 && export MATCH && . "$RD/env.sh" "$WT" "$a" && \
    strace -f -qq -e trace=execve -s 20000 -o "$WT/.work/warm-$a.strace" taskset -c 8-15 sh -c ". \"$RD/env.sh\" \"$WT\" $a; run_arm" > "$WT/.work/warm-$a.log" 2>&1; echo "$a rc=$?" )
done
