#!/bin/sh
set -eu
root=$(cd "$(dirname "$0")/../.." && pwd)
case ${TARGET:-} in
    x86_64-unknown-linux-musl|aarch64-unknown-linux-musl) ;;
    *) echo "expected a Linux musl TARGET (x86_64 or aarch64)" >&2; exit 1 ;;
esac
case ${PLUGIN:-} in
    /*) test -s "$PLUGIN" || { echo "missing Forge plugin: $PLUGIN" >&2; exit 1; } ;;
    *) echo "expected absolute PLUGIN path" >&2; exit 1 ;;
esac
lib=$(cd "${CRABC:?expected extracted Crabc product}/sysroot/usr/lib" && pwd)
mkdir "$1"
cd "$1"
export FORGE_OUT="$PWD"
export RUSTUP_TOOLCHAIN="${FORGE_TOOLCHAIN:-nightly-2026-11-13}"
case $RUSTUP_TOOLCHAIN in
    nightly-2026-11-09|nightly-2026-11-13) ;;
    *) echo "unsupported Forge nightly" >&2; exit 1 ;;
esac
RUSTC=$(rustup which rustc)
export RUSTC PATH="${RUSTC%/*}:$PATH"
version=$(rustc -vV)
host=$(printf '%s\n' "$version" | awk '/^host:/ {print $2}')
sysroot=$(rustc --print sysroot)
export FORGE_TOOLS="$sysroot/lib/rustlib/$host/bin"
export FORGE_DEPS="$FORGE_OUT/stage/lib/rustlib/$TARGET/lib"
export CRABC_LIB="$FORGE_OUT/crabc"
mkdir crabc src
cp "$lib/rcrt1.o" "$lib/crti.o" "$lib/crtn.o" crabc/
# The published no_std archive exports its private panic handler alongside std's.
"$FORGE_TOOLS/llvm-nm" -g --defined-only "$lib/libc.a" > libc.symbols
panic=$(awk '/___rustc17rust_begin_unwind$/ {symbol=$3; n++} END {if (n == 1) print symbol}' libc.symbols)
test -n "$panic" || { echo "expected one Crabc panic handler in $lib/libc.a" >&2; exit 1; }
"$FORGE_TOOLS/llvm-objcopy" --localize-symbol="$panic" "$lib/libc.a" crabc/libc.a
cat >Cargo.toml <<'MANIFEST'
[package]
name = "forge-sysroot"
version = "0.0.0"
edition = "2021"

[profile.release]
panic = "abort"

[workspace]
MANIFEST
echo '#![no_std]' >src/lib.rs
cat >probe.rs <<'PROBE'
fn main() {
    let mut bytes = Vec::with_capacity(1);
    bytes.push(42u8);
    bytes.resize(std::hint::black_box(8192), 7);
    assert_eq!(std::hint::black_box(&bytes)[0], 42);
    assert_eq!(bytes[8191], 7);
    println!("forge abort");
}
PROBE
unset FORGE_CARGO_BUILD RUSTFLAGS __FORGE_LLVM_CODEGEN __FORGE_LTO_CACHE_ID FORGE_CGU_CACHE FORGE_STORE
export CARGO_INCREMENTAL=0 RUSTC_WRAPPER='' RUSTC_WORKSPACE_WRAPPER='' FORGE_NO_LLVM_FALLBACK=1
export FORGE_TIME=1 __FORGE_TIME_LOG="$FORGE_OUT/codegen.log"
: >codegen.log
set -- "-Zcodegen-backend=$PLUGIN" -Zunstable-options -Cpanic=immediate-abort -Clink-self-contained=no -Crelocation-model=pic
flags=$(IFS=$(printf '\037'); printf '%s' "$*")
export CARGO_ENCODED_RUSTFLAGS="$flags"
# Naming std directly makes Cargo add panic_unwind. proc_macro depends on std.
cargo build --release -vv -Zbuild-std=core,alloc,proc_macro,panic_abort -Zbuild-std-features=compiler-builtins-mem \
    --target "$TARGET" --target-dir "$FORGE_OUT/target" >build.log 2>&1 || {
    status=$?
    tail -n 20 build.log >&2
    exit "$status"
}
mkdir -p "$FORGE_DEPS"
for file in target/"$TARGET"/release/build/*/*/out/lib*.rlib target/"$TARGET"/release/build/*/*/out/lib*.rmeta; do
    case ${file##*/} in
        libpanic_unwind-*) echo "unexpected panic_unwind" >&2; exit 1 ;;
        libforge_sysroot-*) continue ;;
    esac
    cp "$file" "$FORGE_DEPS/"
done
rustc "$@" -Clinker-flavor=ld.lld "-Clinker=$root/scripts/linux/crabc-abort-link.sh" \
    --sysroot "$FORGE_OUT/stage" --target "$TARGET" -O probe.rs -o "$FORGE_OUT/probe"
for unit in core alloc compiler_builtins std panic_abort probe; do
    if ! awk -v unit="$unit" '$1 == "[forge]" && $2 == "cgu" && index($3, unit ".") == 1 && $6 > 0 && $8 == "backend" { found=1 } END { exit !found }' codegen.log; then
        echo "no Forge object generation for $unit" >&2
        exit 1
    fi
done
awk -v lib="$CRABC_LIB" -v deps="$FORGE_DEPS" -v out="$FORGE_OUT" -f "$root/scripts/linux/crabc-abort-map.awk" probe.map
"$FORGE_TOOLS/llvm-readobj" --elf-output-style=GNU --file-headers --program-headers \
    --dynamic-table --relocations --dyn-symbols --symbols probe >probe.elf
awk -v target="$TARGET" -f "$root/scripts/linux/crabc-abort-elf.awk" probe.elf
mv stage/lib lib
