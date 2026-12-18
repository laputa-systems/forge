#!/bin/sh
# usage: matchaudit.sh WORKTREE -> strace of the LLVM arm with MATCH=1
set -u
WT=$1
RD=$WT/research/rust-stack/r2/forge-native
cd "$WT/.work/src/kache" || exit 1
MATCH=1; export MATCH
. "$RD/env.sh" "$WT" llvmm
rm -rf "$CARGO_TARGET_DIR"
strace -f -qq -e trace=execve -s 20000 -o "$WT/.work/match-llvm.strace" taskset -c 8-15 "$TC/bin/cargo" test --frozen -p kache-protocol --lib --target $T -j2 --no-run > "$WT/.work/match-llvm.log" 2>&1
echo rc=$?
rm -rf "$CARGO_TARGET_DIR"
