#!/bin/sh
# Compares AArch64 inline-assembly branch labels with LLVM: a loop with spaced
# numeric labels counts 5 down to 0 under both backends.
#
# Usage: PLUGIN=<backend> FORGE_TOOLCHAIN=<nightly> scripts/ci/aarch64-label-compare.sh
set -eu

: "${PLUGIN:?PLUGIN is not set}"
: "${FORGE_TOOLCHAIN:?FORGE_TOOLCHAIN is not set}"
machine=$(uname -m)
test "$machine" = aarch64
tmp=$(mktemp -d)
cleanup() { rm -rf "$tmp"; }
trap cleanup EXIT
trap 'cleanup; trap - INT; kill -INT $$' INT
trap 'cleanup; trap - TERM; kill -TERM $$' TERM
cat >"$tmp/labels.rs" <<'RS'
fn main() {
    let mut n = std::hint::black_box(5u64);
    unsafe {
        std::arch::asm!(
            "b 3 f",
            "2:",
            "sub {n}, {n}, #1",
            "3:",
            "cbnz {n}, 2 b",
            n = inout(reg) n
        );
    }
    println!("{n}");
}
RS
rustc "+$FORGE_TOOLCHAIN" -C opt-level=2 "$tmp/labels.rs" -o "$tmp/llvm"
rustc "+$FORGE_TOOLCHAIN" -C opt-level=2 "-Zcodegen-backend=$PLUGIN" "$tmp/labels.rs" -o "$tmp/forge"
llvm=$("$tmp/llvm")
forge=$("$tmp/forge")
printf 'AArch64 spaced labels: LLVM=%s Forge=%s\n' "$llvm" "$forge"
test "$llvm" = 0
test "$forge" = 0
