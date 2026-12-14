#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 6 ] || { echo 'usage: run-tracked-mul.sh WIRE PROVIDER VECTORS LLVM_REFERENCE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
wire=$(realpath "$1"); provider=$(realpath "$2"); vectors=$(realpath "$3"); ref=$(realpath "$4"); ld=$(realpath "$5")
src=$(CDPATH='' cd -- "$(dirname -- "$0")/../asterinas-binary128-add-oracle" && pwd)
printf '%s  %s\n' \
  2ea90dd2537086844b978e4c38ee84d9939d1d0b512c88737e82ea461f79eaa7 "$vectors" \
  dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
  60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" \
  2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$provider" \
  651be79125d83ccefbcb9da51136b84c369912cf15255b29d5ebe3917cfed5c2 "$wire" | sha256sum -c -
actual=_RNvXs2h_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_3Mul3mulCs2aF6zGDbjex_17compiler_builtins
defs() { nm -g --defined-only "$@" | awk '$2 ~ /^[TW]$/ {print $3}'; }
test "$(defs "$wire")" = "$actual"
test "$(defs "$provider")" = __multf3
test -z "$(nm -u "$provider")"
test "$(nm -u "$wire" | awk '{print $NF}')" = __multf3
test "$(objdump -r "$wire" | awk '$2 == "R_X86_64_PLT32" && index($3, "__multf3")==1 {n++} END {print n+0}')" = 1
mkdir "$6"; cd "$6"
ln -s "$vectors" vectors.bin
cc -c "$src/start.S" -o start.o
cc -c "$src/vdata.S" -o vectors.o
cc -c -DTEST_TRACKED_QUAD "-D__addtf3=$actual" -O2 -ffreestanding -fno-stack-protector -fno-pie \
   -fno-asynchronous-unwind-tables -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" -o driver.o
link() {
    "$ld" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start \
        start.o driver.o vectors.o "$@"
}
if link "$provider" -o no-wire >no-wire.log 2>&1; then exit 91; fi
grep -F "undefined symbol: $actual" no-wire.log
if link "$wire" -o no-provider >no-provider.log 2>&1; then exit 92; fi
grep -F 'undefined symbol: __multf3' no-provider.log
base=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu
ar p "$ref" "$base.01.rcgu.o" > llvm-mul.o
checked_link() {
    [ "$(defs "$@" | grep -xc __multf3)" = 1 ] || return 93
    link --trace-symbol=__multf3 --trace-symbol="$actual" -Map=forge.map "$@" -o forge >forge.trace
}
code=0; checked_link "$wire" "$provider" llvm-mul.o || code=$?
test "$code" = 93
test ! -e forge
checked_link "$wire" "$provider"
grep -F "$wire: definition of $actual" forge.trace
grep -F "$provider: definition of __multf3" forge.trace
if grep -F -e "$ref" -e llvm-mul.o forge.map; then exit 94; fi
link "$ref" -Map=llvm.map -o llvm
grep -F "$base.12.rcgu.o):(.text.$actual)" llvm.map >/dev/null
grep -F "$base.01.rcgu.o):(.text.__multf3)" llvm.map >/dev/null
for f in forge llvm; do
    test -z "$(nm -u "$f")"
    if readelf -lW "$f" | grep -Eq 'INTERP|DYNAMIC'; then exit 95; fi
    if objdump -d "$f" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 96; fi
    timeout 15s "./$f"
done
printf '%s  %s\n' \
  10f89537eee99d99b1d352e8fd8a8f8580665cdd1be4ab1429a95769269e52a1 forge \
  ffff788b88567f3d55406a5e86b4aa551077c2fd7493dfbe534e0cb8b861edf7 llvm | sha256sum -c -
echo '140,826 pinned binary128 products passed through the original tracked Mul (Forge and LLVM links)'
