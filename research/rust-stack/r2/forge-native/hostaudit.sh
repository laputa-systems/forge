#!/bin/sh
# usage: hostaudit.sh WORKTREE CONFIG(default|flag|envzero|both)  -> .work/host-CONFIG.strace
set -u
WT=$1; CFG=$2
RD=$WT/research/rust-stack/r2/forge-native
cd "$WT/.work/src/kache" || exit 1
. "$RD/env.sh" "$WT" "host-$CFG"
rm -rf "$CARGO_TARGET_DIR"
FLAG=--no-host-macros
case $CFG in default|envzero) FLAG=;; esac
case $CFG in envzero|both) export FORGE_HOST_MACROS=0;; esac
strace -f -qq -e trace=execve -s 20000 -o "$WT/.work/host-$CFG.strace" \
  taskset -c 8-15 "$FD/bin/forge" test --frozen --no-store --no-llvm-fallback $FLAG -p kache-protocol --lib --target $T -j2 --no-run > "$WT/.work/host-$CFG.log" 2>&1
echo "$CFG rc=$?"
rm -rf "$CARGO_TARGET_DIR"
