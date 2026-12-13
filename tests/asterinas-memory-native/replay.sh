#!/bin/sh
# Replay a provider slice, not the full compiler_builtins archive.
# Run on pinned x86-64 musl host with rustc, cc, binutils, Python and /tmp.
set -eu
export LC_ALL=C
umask 077
here=$(CDPATH= cd -- "$(dirname "$0")" && pwd)
[ "$#" -eq 4 ] || { echo 'usage: replay.sh ABS_RUSTC ABS_FORGE_PLUGIN ABS_GUEST_CORE_RMETA ABS_OUTPUT_PARENT' >&2; exit 2; }
case "$1:$2:$3:$4" in /*:/*:/*:/*) ;; *) echo 'absolute arguments required' >&2; exit 2;; esac
rustc=$1 plugin=$2 core=$3
test -r "$core"
test "$(sha256sum "$core" | cut -d' ' -f1)" = 3862bfc86290b2c5c8d2d8337d8c4b2146991f7224c20aa5fa7c78d2e0a3be17
test "$(sha256sum "$plugin" | cut -d' ' -f1)" = 8aca37b80fecf16a1124824d424d871242a3a3af4da26577e79aae750c04a863
test "$("$rustc" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
src=$("$rustc" --print sysroot)/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins/src
(cd "$src"; sha256sum -c "$here/source.sha256")
d=$(mktemp -d "$4/memory-providers.XXXXXXXX")
printf 'receipts: %s\n' "$d"
cp "$here/memory.rs" "$d/"
ln -s "$(realpath --relative-to="$d" "$src")" "$d/pinned"
export FORGE_EXPERIMENTAL_X86_NONE=1
cd "$d"
compile() {
  name=$1; shift
  "$rustc" --crate-name compiler_builtins --edition=2024 --crate-type rlib \
    --target x86_64-unknown-none --cfg 'feature="arch"' --cfg 'feature="mem"' \
    --cfg 'feature="unmangled-names"' --cfg mem_unaligned -C no-redzone=y \
    -C target-feature=+ermsb -C relocation-model=static -C panic=abort \
    -C opt-level=0 -C debuginfo=0 -C codegen-units=1 --extern "core=$core" \
    "$@" --emit=obj -o "mem-$name.o" ./memory.rs
}
compile forge "-Zcodegen-backend=$plugin"
compile llvm
cc -O2 -ffreestanding -fno-builtin -fno-tree-loop-distribute-patterns \
  -fno-stack-protector -mno-red-zone -c "$here/witness.c" -o witness.o
as "$here/start.S" -o start.o
for mode in forge llvm; do
  test -z "$(nm -u "mem-$mode.o")"
  ld -static --gc-sections --build-id=none -Map "witness-$mode.map" \
    -o "witness-$mode" start.o witness.o "mem-$mode.o"
  python3 "$here/graph.py" "witness-$mode" closure
  timeout 40 "./witness-$mode"
done
if ld -static --gc-sections -o absent start.o witness.o >absent.log 2>&1; then exit 1; fi
for symbol in memcpy memmove memset memcmp strlen; do grep -q "undefined reference to .${symbol}'" absent.log; done
sha256sum mem-*.o witness-forge witness-llvm
