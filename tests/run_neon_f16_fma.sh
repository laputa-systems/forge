#!/bin/sh
# AArch64 fused multiply-add on half lanes compared with LLVM and a scalar
# model. RUNNER names an emulator for the test programs, such as
# "qemu-aarch64 -cpu max".
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# The plugin links against the pinned nightly's rustc (rust-toolchain.toml), not whatever `nightly` is today.
TOOLCHAIN=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")}
PLUGIN=${PLUGIN:-$ROOT/target-plugin/release/librustc_codegen_forge.dylib}
OUT=$(mktemp -d "${TMPDIR:-/tmp}/forge-neon-f16-fma.XXXXXX")
trap 'rm -rf "$OUT"' EXIT HUP INT TERM
TARGET=${TARGET:-aarch64-apple-darwin}
RUSTC_BIN=${RUSTC_BIN:-$([ -x "$HOME/.cargo/bin/rustc" ] && echo "$HOME/.cargo/bin/rustc" || command -v rustc)}
for opt in ${OPTS:-0 1 2 3}; do
    for backend in llvm forge; do
        set --
        [ "$backend" = llvm ] || set -- --cfg forge "-Zcodegen-backend=$PLUGIN"
        # shellcheck disable=SC2086 # RUSTC_ARGS and RUNNER hold several words
        "$RUSTC_BIN" "+$TOOLCHAIN" --edition=2021 --target "$TARGET" ${RUSTC_ARGS:-} -Copt-level="$opt" "$@" \
            "$ROOT/tests/rust/neon_f16_fma.rs" -o "$OUT/$backend-$opt"
        # shellcheck disable=SC2086
        ${RUNNER:-} "$OUT/$backend-$opt" > "$OUT/$backend-$opt.txt"
    done
    cmp "$OUT/llvm-$opt.txt" "$OUT/forge-$opt.txt"
    echo "half fma $TARGET O$opt: LLVM and Forge match"
done
