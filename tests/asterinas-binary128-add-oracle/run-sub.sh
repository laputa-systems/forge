#!/bin/sh
# The exact LLVM archive supplies only the independent reference run.
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
obj=${1:?pass the absolute Forge two-root candidate object}
vectors=${2:?pass the absolute vector file from sub-vectors.py}
archive=${ARCHIVE:?set absolute pinned LLVM archive path}
l=${RUST_LLD:?set absolute pinned musl rust-lld path}
case "$obj:$vectors:$archive:$l" in /*:/*:/*:/*) ;; *) exit 92;; esac
printf '%s  %s\n' 64e95b6000bd6037c7110e6611fd8bb99cdd94ebaee1cc34630bbf4021ccd547 "$vectors" | sha256sum -c -
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" | sha256sum -c -
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$l" | sha256sum -c -
check_providers() {
    test "$(nm -g --defined-only "$@" | awk '$NF == "__subtf3" || $NF == "__addtf3" {print $NF}' \
        | LC_ALL=C sort)" = "$(printf '__addtf3\n__subtf3')"
}
check_providers "$obj"
test "$(nm -g --defined-only "$obj" | awk '{print $NF}' | wc -l)" -eq 2
test -z "$(nm -u "$obj")"
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cd "$out"
ln -s "$vectors" vectors.bin
cc -c "$src/start.S" -o start.o
cc -c "$src/vdata.S" -o vdata.o
cc -c -D__addtf3=__subtf3 -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
    -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" -o driver.o
test "$(nm -u driver.o | awk '{print $NF}')" = "$(printf '__subtf3\nvectors_begin\nvectors_end')"
set -- "$l"
if [ -n "${MUSL_LOADER:-}" ]; then
    set -- "$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "$@"
fi
set -- "$@" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
if "$@" start.o driver.o vdata.o -o absent > absent.log 2>&1; then exit 93; fi
test ! -e absent
grep -F 'undefined symbol: __subtf3' absent.log
"$@" --trace-symbol=__subtf3 -Map candidate.map start.o driver.o vdata.o "$obj" -o candidate > candidate.trace
test "$(grep -cF 'definition of __subtf3' candidate.trace)" = 1
grep -F "$obj: definition of __subtf3" candidate.trace
test -z "$(nm -u candidate)"
readelf -lW candidate > candidate.phdrs
if grep -Eq 'INTERP|DYNAMIC' candidate.phdrs; then exit 94; fi
objdump -d candidate > candidate.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' candidate.dis; then exit 95; fi

sub=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins5float3sub8___subtf3B5_
add=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins5float3add8___addtf3B5_
core_add=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float3add3addC4f128EB6_
objdump -d --disassemble=__subtf3 candidate | grep -E "call.*<$sub>"
objdump -d --disassemble="$sub" candidate | grep -E "call.*<$add>"
objdump -d --disassemble="$add" candidate | grep -E "call.*<$core_add>"
# A second explicit weak/strong provider cannot participate in the isolated
# link even if ordinary archive extraction would otherwise ignore it.
member=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.10.rcgu.o
ar p "$archive" "$member" > llvm-sub.o
test "$(nm --defined-only llvm-sub.o | awk '$3 == "__subtf3" {print $2}')" = W
if check_providers "$obj" llvm-sub.o; then exit 96; fi
echo 'second LLVM __subtf3 provider refused before link'
"$@" --trace-symbol=__subtf3 -Map reference.map start.o driver.o vdata.o "$archive" -o reference > reference.trace
grep -E 'cgu\.10\.rcgu\.o\): definition of __subtf3$' reference.trace
timeout 15s ./reference
timeout 15s ./candidate
sha256sum "$obj" candidate reference
echo '108,143 binary128 subtractions matched independent integer expectations and the pinned LLVM reference; no LLVM candidate input'
