#!/bin/sh
# x86_64-unknown-none (FRG-3): a small freestanding crate, tests/rust/x86_none_wire.rs.
#
#   - Without FORGE_EXPERIMENTAL_X86_NONE=1 the backend refuses the target
#     with the documented message, and (FORGE_NO_LLVM_FALLBACK=1) rustc fails
#     rather than falling back to LLVM.
#   - With it, the backend compiles the crate to an ELF object with no
#     undefined symbols, and Forge, not LLVM, generated the code.
#   - On x86-64 Linux the object links with a C driver and prints what the
#     LLVM-built object prints.
#
# Only objects are built, so any host with the target's standard library runs
# it: `rustup target add --toolchain <toolchain> x86_64-unknown-none`.
#
#   PLUGIN=/abs/librustc_codegen_forge.so tests/run_x86_none.sh
#   FORGE_TOOLCHAIN=nightly-YYYY-MM-DD tests/run_x86_none.sh   (default: rust-toolchain.toml)
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TOOLCHAIN=${FORGE_TOOLCHAIN:-$(sed -n 's/^channel *= *"\([^"]*\)".*/\1/p' "$ROOT/rust-toolchain.toml")}
PLUGIN=${PLUGIN:-$ROOT/target-plugin/release/librustc_codegen_forge.so}
RUSTC=${RUSTC:-$(command -v rustc || printf '%s/.cargo/bin/rustc' "$HOME")}
SRC=$ROOT/tests/rust/x86_none_wire.rs
DRIVER=$ROOT/tests/x86_none_driver.c
OUT=$(mktemp -d "${TMPDIR:-/tmp}/forge-x86-none.XXXXXX")
trap 'rm -rf "$OUT"' EXIT HUP INT TERM
export LC_ALL=C
unset __FORGE_LLVM_CODEGEN FORGE_EXPERIMENTAL_X86_NONE

build() { # build OBJ [rustc flags...]
    o=$1; shift
    "$RUSTC" "+$TOOLCHAIN" --edition=2024 --crate-name x86_none_wire --crate-type=lib \
        --target=x86_64-unknown-none -Copt-level=2 -Cpanic=abort -Crelocation-model=static \
        --emit=obj "$@" -o "$o" "$SRC"
}

build "$OUT/llvm.o"

# Refused without the opt-in.
if FORGE_NO_LLVM_FALLBACK=1 build "$OUT/refused.o" "-Zcodegen-backend=$PLUGIN" >"$OUT/refused.log" 2>&1; then
    echo "FAIL: the backend accepted x86_64-unknown-none without FORGE_EXPERIMENTAL_X86_NONE=1" >&2
    exit 1
fi
if ! grep -Fq 'experimental in Forge: set FORGE_EXPERIMENTAL_X86_NONE=1' "$OUT/refused.log"; then
    echo "FAIL: no documented refusal" >&2
    cat "$OUT/refused.log" >&2
    exit 1
fi
[ ! -e "$OUT/refused.o" ] || { echo "FAIL: a refused build left an object" >&2; exit 1; }
echo "ok   refused without FORGE_EXPERIMENTAL_X86_NONE=1"

# Compiled with it.
if ! FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 FORGE_DUMP_MIR=1 \
    build "$OUT/forge.o" "-Zcodegen-backend=$PLUGIN" >"$OUT/forge.log" 2>&1; then
    echo "FAIL: the backend did not compile x86_64-unknown-none with FORGE_EXPERIMENTAL_X86_NONE=1" >&2
    cat "$OUT/forge.log" >&2
    exit 1
fi
for f in none_sum none_table none_collatz none_copy; do
    grep -Fq "machine code of $f (before register allocation)" "$OUT/forge.log" || {
        echo "FAIL: Forge did not generate $f" >&2; exit 1; }
done
[ "$(head -c4 "$OUT/forge.o" | od -An -c | tr -d ' ')" = '177ELF' ] || { echo "FAIL: not an ELF object" >&2; exit 1; }
[ -z "$(nm -u "$OUT/forge.o")" ] || { echo "FAIL: undefined symbols:" >&2; nm -u "$OUT/forge.o" >&2; exit 1; }
for f in none_sum none_table none_collatz none_copy; do
    nm "$OUT/forge.o" | grep -Eq " T $f\$" || { echo "FAIL: $f is not defined" >&2; exit 1; }
done
echo "ok   compiled with FORGE_EXPERIMENTAL_X86_NONE=1"

# Run natively where the host is x86-64 Linux.
if [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ]; then
    for k in llvm forge; do
        cc -O2 -no-pie "$DRIVER" "$OUT/$k.o" -o "$OUT/$k.run"
        "$OUT/$k.run" >"$OUT/$k.out"
    done
    cmp "$OUT/llvm.out" "$OUT/forge.out" || { echo "FAIL: Forge's object computes differently from LLVM's" >&2; exit 1; }
    echo "ok   Forge and LLVM objects print the same $(wc -l <"$OUT/forge.out") lines"
fi
