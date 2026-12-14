#!/usr/bin/env bash
# Run on pinned Alpine: actual .12 MulAssign through the isolated Forge Mul oracle.
set -euo pipefail
assign=${1:?absolute selected MulAssign object}
mul=${2:?absolute exact isolated Forge Mul object}
vectors=${3:?absolute pinned oracle vectors}
lld=${RUST_LLD:?absolute pinned rust-lld}
case "$assign:$mul:$vectors:$lld" in /*:/*:/*:/*) ;; *) exit 92;; esac
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" \
    2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$mul" | sha256sum -c -
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
prim=_RNvXs6J_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_9MulAssign10mul_assignCs2aF6zGDbjex_17compiler_builtins
test "$(nm -g --defined-only "$assign" | awk '{print $NF}')" = "$prim"
test "$(nm -u "$assign" | awk '{print $NF}')" = __multf3
test "$(nm -g --defined-only "$mul" | awk '{print $NF}')" = __multf3
test -z "$(nm -u "$mul")"
objcopy --redefine-sym __multf3=forge_isolated_mul_provider "$mul" "$w/provider.o"
objcopy --redefine-sym __multf3=forge_isolated_mul_provider --redefine-sym "$prim=forge_mul_assign" "$assign" "$w/mulassign.o"
cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
   -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/original-mulassign-witness.c" -o "$w/witness.o"
"$lld" -flavor gnu -r -o "$w/no-mul.o" "$w/witness.o" "$w/mulassign.o"
test "$(nm -u "$w/no-mul.o" | awk '{print $NF}')" = forge_isolated_mul_provider
"$lld" -flavor gnu -r -o "$w/combined.o" "$w/witness.o" "$w/mulassign.o" "$w/provider.o"
test -z "$(nm -u "$w/combined.o")"
objcopy --keep-global-symbol=__multf3 "$w/combined.o" "$w/test.o"
objdump -dr --disassemble=forge_mul_assign "$w/test.o" > "$w/leaf.dump"
grep -F 'R_X86_64_PLT32' "$w/leaf.dump" | grep -F forge_isolated_mul_provider
sh "$src/run.sh" candidate "$w/test.o" "$vectors" "$w/result"
