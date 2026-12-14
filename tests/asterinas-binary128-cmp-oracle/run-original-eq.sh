#!/bin/sh
# Original Rust pointer-input Eq, independently scored on the comparison corpus.
set -eu
[ "$#" -eq 5 ] || { echo 'usage: run-original-eq.sh EQ_OBJECT FORGE_CMP_OBJECT LLVM_RLIB RUST_LLD NEW_OUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
eq=$(realpath "$1"); provider=$(realpath "$2"); ref=$(realpath "$3"); lld=$(realpath "$4")
sym=_RNvXsy_NtNtCs0A0OkH3uqB4_4core3cmp5implsC4f128NtB7_9PartialEq2eqCs2aF6zGDbjex_17compiler_builtins
printf '%s  %s\n' \
  e4112eba3c8500787b301895cc1da40412a71c6dae8e701a921ae82b613b8f8f "$eq" \
  8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5 "$provider" \
  dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
  60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
test "$(nm -g --defined-only "$eq" | awk '{print $NF}')" = "$sym"
test "$(nm -u "$eq" | awk '{print $NF}')" = __eqtf2
test "$(objdump -r "$eq" | grep -cE 'R_X86_64_PLT32 +__eqtf2-')" -eq 1
mkdir "$5"; cd "$5"
cc -c "$src/../asterinas-binary128-add-oracle/start.S" -o start.o
driver() {
    cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "-DORIGINAL_EQ=$sym" "$@" "$src/driver.c"
}
link() { "$lld" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start start.o driver.o "$@"; }
driver
if link "$eq" -o no-provider > no-provider.log 2>&1; then exit 91; fi
grep -F 'undefined symbol: __eqtf2' no-provider.log
if link "$provider" -o no-eq > no-eq.log 2>&1; then exit 92; fi
grep -F "undefined symbol: $sym" no-eq.log
ar p "$ref" compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu.04.rcgu.o > competing.o
check_providers() {
    test "$(nm -g --defined-only "$@" | awk '$NF=="__eqtf2" {n++} END{print n+0}')" = 1
}
if check_providers "$provider" competing.o; then exit 93; fi
check_providers "$eq" "$provider"
link "$eq" "$provider" -Map=candidate.map --trace-symbol=__eqtf2 --trace-symbol="$sym" -o candidate > candidate.trace
grep -F "$eq: definition of $sym" candidate.trace
grep -F "$provider: definition of __eqtf2" candidate.trace
if grep -Fq "$ref" candidate.map || grep -Fq competing.o candidate.map; then exit 94; fi
test -z "$(nm -u candidate)"
readelf -lW candidate > candidate.phdr
objdump -d candidate > candidate.dis
if grep -Eq 'INTERP|DYNAMIC' candidate.phdr || grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' candidate.dis; then exit 95; fi
timeout 15s ./candidate
link "$ref" -o reference
timeout 15s ./reference
driver -DWRONG_EQ
link "$eq" "$provider" -o wrong-expected
rc=0; timeout 15s ./wrong-expected || rc=$?
test "$rc" -eq 21
sha256sum "$eq" candidate reference
echo '460,304 independent pointer-input PartialEq comparisons passed on Forge-only and LLVM reference links'
