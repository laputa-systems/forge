#!/bin/sh
# Large locals in disjoint scopes share stack, as with LLVM's lifetime
# markers: the program fails when its eight 4 KiB buffers take more than
# 12 KiB of stack. LLVM and Forge must also print the same checksum.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# The plugin links against the pinned nightly's rustc (rust-toolchain.toml), not whatever `nightly` is today.
TOOLCHAIN=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")}
PLUGIN=${PLUGIN:-$ROOT/target-plugin/release/librustc_codegen_forge.so}
OUT=${OUT:-$ROOT/target-tests/stack-lifetimes}
# rustc removes storage markers at -O0 (as LLVM drops lifetime markers there).
OPTS=${OPTS:-1 2 3}
RUSTC_BIN=${RUSTC_BIN:-$([ -x "$HOME/.cargo/bin/rustc" ] && echo "$HOME/.cargo/bin/rustc" || command -v rustc)}
mkdir -p "$OUT"
for opt in $OPTS; do
    "$RUSTC_BIN" "+$TOOLCHAIN" --edition=2021 -Copt-level="$opt" \
        "$ROOT/tests/interop/stack_lifetimes.rs" -o "$OUT/llvm-$opt"
    "$RUSTC_BIN" "+$TOOLCHAIN" --edition=2021 -Copt-level="$opt" "-Zcodegen-backend=$PLUGIN" \
        "$ROOT/tests/interop/stack_lifetimes.rs" -o "$OUT/forge-$opt"
    "$OUT/forge-$opt" > "$OUT/forge-$opt.txt"
    "$OUT/llvm-$opt" > "$OUT/llvm-$opt.txt" 2>/dev/null || true
    cmp "$OUT/llvm-$opt.txt" "$OUT/forge-$opt.txt"
    echo "stack lifetimes O$opt: Forge shares the slots of disjoint scopes"
done
