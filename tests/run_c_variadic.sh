#!/bin/sh
# C-variadic definitions and calls: Rust <-> C, LLVM and Forge must agree.
# The default target reads a System V x86-64 `va_list`;
# TARGET=aarch64-apple-darwin covers pointer lists.
# CC compiles the C side and RUNNER runs the programs of a cross target.
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
# The plugin links against the pinned nightly's rustc (rust-toolchain.toml), not whatever `nightly` is today.
TOOLCHAIN=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")}
PLUGIN=${PLUGIN:-$ROOT/target-plugin/release/librustc_codegen_forge.dylib}
OUT=${OUT:-$ROOT/target-tests/c-variadic}
TARGET=${TARGET:-x86_64-unknown-linux-musl}
OPTS=${OPTS:-0 1 2 3}
RUSTC_BIN=${RUSTC_BIN:-$([ -x "$HOME/.cargo/bin/rustc" ] && echo "$HOME/.cargo/bin/rustc" || command -v rustc)}
mkdir -p "$OUT"
case "$TARGET" in
    *-apple-*) set -- -target "$TARGET" ;;
    *) set -- ;;
esac
${CC:-cc} "$@" -O1 -c "$ROOT/tests/interop/c_variadic.c" -o "$OUT/helper.o"
# helper.o follows rustc's libc on the link line, and a static musl libc is
# searched only for what precedes it, hence the second -lc.
after_helper=
case "$TARGET" in
    *-linux-musl) after_helper=-Clink-arg=-lc ;;
esac
for opt in $OPTS; do
    for backend in llvm forge; do
        set --
        [ "$backend" = llvm ] || set -- "-Zcodegen-backend=$PLUGIN"
        [ -z "${LINKER:-}" ] || set -- "$@" "-Clinker=$LINKER"
        "$RUSTC_BIN" "+$TOOLCHAIN" --edition=2021 --target "$TARGET" -Copt-level="$opt" "$@" \
            -Clink-arg="$OUT/helper.o" ${after_helper:+"$after_helper"} "$ROOT/tests/interop/c_variadic.rs" -o "$OUT/$backend-$opt"
        ${RUNNER:-} "$OUT/$backend-$opt" > "$OUT/$backend-$opt.txt"
    done
    cmp "$OUT/llvm-$opt.txt" "$OUT/forge-$opt.txt"
    echo "C variadics $TARGET O$opt: LLVM and Forge match"
done
