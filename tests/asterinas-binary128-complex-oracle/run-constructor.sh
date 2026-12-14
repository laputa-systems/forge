#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 4 ] || { echo 'usage: run-constructor.sh NATIVE_OBJECT LLVM_REFERENCE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
native=$(realpath "$1"); ref=$(realpath "$2"); ld=$(realpath "$3")
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
mkdir "$4"; cd "$4"
printf '%s  %s\n' \
  dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
  60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" \
  ec6691c678ee6816d1c5ab9b00c7dbd107f1d5a2edee4761bc4e499488ace72e "$native" | sha256sum -c -
symbol=_RNvMNtNtCs0A0OkH3uqB4_4core3num7complexINtB2_7ComplexC4f128E3newCs2aF6zGDbjex_17compiler_builtins
test "$(nm -g --defined-only "$native" | awk '{print $NF}')" = "$symbol"
test -z "$(nm -u "$native")"
cc -c -x assembler-with-cpp -DCOMPLEX_CONSTRUCTOR "$src/start.S" -o start.o
compile() {
  cc -c -g0 -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
    -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$@" "$src/probe-constructor.c"
}
compile -o probe.o
compile -DSWAP_EXPECTED_RESULT -o swapped.o
link() {
  "$ld" -flavor gnu --no-demangle -static --no-undefined --gc-sections -e _start start.o "$@"
}
if link probe.o -o missing >missing.log 2>&1; then exit 54; fi
grep -F "undefined symbol: $symbol" missing.log
link probe.o "$native" -Map=forge.map -o forge
link probe.o "$ref" -Map=llvm.map -o llvm
link swapped.o "$native" -o swapped
grep -F "$native:(.text.$symbol)" forge.map >/dev/null
grep -F "cgu.15.rcgu.o):(.text.$symbol)" llvm.map >/dev/null
if grep -F "$ref" forge.map; then exit 55; fi
for f in forge llvm; do
    test -z "$(nm -u "$f")"
    if readelf -lW "$f" | grep -Eq 'INTERP|DYNAMIC'; then exit 56; fi
    if objdump -d "$f" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 57; fi
    timeout 15s "./$f"
done
rc=0; timeout 15s ./swapped || rc=$?
test "$rc" -eq 53
printf '%s  %s\n' \
    7d3308d7705b0bfec34483f0e21310f7ede80d4664f2affc18e4476cb9c8e21d forge \
    2929e708f6a85ab6943e68e73dc1ddda837f26ae83b25cd74876090cde03502c llvm | sha256sum -c -
echo '65,792 exact Complex<f128> payload pairs passed on each link'
