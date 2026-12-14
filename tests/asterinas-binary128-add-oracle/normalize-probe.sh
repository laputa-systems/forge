#!/bin/sh
set -eu
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
candidate=${1:?provide the absolute Forge normalize probe object}
archive=${ARCHIVE:?provide the absolute pinned LLVM reference archive}
l=${RUST_LLD:?provide the absolute pinned rust-lld}
case "$candidate:$archive:$l" in /*:/*:/*) ;; *) exit 92;; esac
norm=_RNvXs1_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traitsC4f128NtB5_5Float9normalize
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$archive" | sha256sum -c -
test "$(nm -g --defined-only "$candidate" | awk '{print $NF}')" = "$norm"
test -z "$(nm -u "$candidate")"
out=$(mktemp -d)
trap 'rm -rf -- "$out"' EXIT
cd "$out"
readelf -hW "$candidate" > obj.hdr
grep -Eq 'Type:[[:space:]]+REL ' obj.hdr
readelf -rW "$candidate" > object.relocs
if grep -Eq "Relocation section '[.]rela?[.]text" object.relocs; then
    exit 93
fi
objdump -dr "$candidate" > object.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)|[[:space:]](callq?|lcall)[[:space:]]|[[:space:]]jmpq?[[:space:]]+\*' object.dis; then
    exit 93
fi
flags='-O2 -ffreestanding -fno-stack-protector -fno-pie -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float'
cc -c $flags "$src/normalize-probe.c" -o driver.o
cc -c $flags -DCHECK_OVERFLOW_TRAP "$src/normalize-probe.c" -o fail.o
cc -c "$src/start.S" -o start.o
set -- -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
if "$l" "$@" start.o driver.o -o absent > absent.log 2>&1; then exit 94; fi
test ! -e absent
grep -F "undefined symbol: $norm" absent.log
for obj in "$archive" "$candidate"; do
    "$l" "$@" "--trace-symbol=$norm" start.o driver.o "$obj" -o probe > probe.trace
    grep -F 'definition of' probe.trace | grep -F "$norm"
    test -z "$(nm -u probe)"
    readelf -lW probe > probe.phdrs
    if grep -q INTERP probe.phdrs; then exit 95; fi
    timeout 12s ./probe
    "$l" "$@" start.o fail.o "$obj" -o invalid
    # A valid process reaching this shift condition must execute UD2 rather than
    # silently wrapping or invoking a panic provider.
    status=0
    (ulimit -c 0; timeout 12s ./invalid) >/dev/null 2>&1 || status=$?
    test "$status" = 132
    sha256sum "$obj" probe
done
echo '65,648 actual normalize inputs passed independently in the Forge-only and LLVM-only links'
