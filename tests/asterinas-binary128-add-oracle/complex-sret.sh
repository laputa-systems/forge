#!/bin/sh
# Exact LLVM ABI reference only. No Forge compiler or runtime claim.
set -eu
: "${ARCHIVE:?set ARCHIVE to the pinned LLVM OSDK compiler-builtins archive}"
: "${RUST_LLD:?set RUST_LLD to the pinned x86_64 musl rust-lld}"
here=$(CDPATH='' cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
cd "$work"
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ARCHIVE" | sha256sum -c -
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$RUST_LLD" | sha256sum -c -
set -- "$RUST_LLD"
if [ -n "${MUSL_LOADER:-}" ]; then
    set -- "$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "$@"
fi
set -- "$@" -flavor gnu -nostdlib -static --no-undefined --gc-sections -e _start
cc -c "$here/complex-sret.S" -o correct.o
"$@" --trace-symbol=__rust_multc3 --trace-symbol=__rust_divtc3 correct.o "$ARCHIVE" -o correct.elf > trace
grep -E 'cgu\.14\.rcgu\.o\): definition of __rust_multc3$' trace
grep -E 'cgu\.06\.rcgu\.o\): definition of __rust_divtc3$' trace
timeout 5s ./correct.elf
# A generic i128-like treatment of the third argument misses its register
# plus stack split. Swap stack slots so the expected low bits cannot survive.
sed -e 's/mov %r11,0(%rsp)/mov %r11,8(%rsp)/' -e 's/movq \$3,8(%rsp)/movq $3,0(%rsp)/' \
    "$here/complex-sret.S" > wrong-slot.S
cc -c wrong-slot.S -o wrong-slot.o
"$@" wrong-slot.o "$ARCHIVE" -o wrong-slot.elf
rc=0
timeout 5s ./wrong-slot.elf || rc=$?
test "$rc" -eq 1
echo 'Exact Rust complex quad register/stack split, 16-byte-aligned indirect result, and wrong-slot control passed'
