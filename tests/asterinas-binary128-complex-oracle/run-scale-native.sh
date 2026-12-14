#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 6 ] || { echo 'usage: run-scale-native.sh WITNESS_DIR MUL_ASSIGN TRACKED_MUL MUL_PROVIDER RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
w=$(realpath "$1"); assign=$(realpath "$2"); mul=$(realpath "$3"); provider=$(realpath "$4"); ld=$(realpath "$5")
name=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic6scalbn6scalbnC4f128EBa_
printf '%s  %s\n' \
  194b78fced10b9df0affc844308f1b571172231e5c27d312bab53b1a4cfa34dd "$w/scale-00.o" \
  634de95f54988c42e08b9b6b019ce5f8db5430f074ef31ee8a9a428a86031094 "$w/scale-01.o" \
  363bbc4a071a54da8572c6a4330ffbbe90208bb3ab330dc8f948d8c9c06ebfb7 "$w/scale-03.o" \
  60e9c5df336081fc6a9571fe549270f04542cfc5538772704b00ec202400fedb "$w/scale-09.o" \
  338e000f808799109133291ff447b5a438a5801a736f76c58088d6e63f824560 "$w/scale-14.o" \
  cd40429c8f78d1e6ae8f29096c4951f17fe15bafea226f530b0cd4e0860957a1 "$assign" \
  651be79125d83ccefbcb9da51136b84c369912cf15255b29d5ebe3917cfed5c2 "$mul" \
  2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$provider" \
  60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
mkdir -m 700 "$6"; cd "$6"
cc -c "$src/start-scale.S" -o start.o
link() {
    "$ld" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start "$@"
}
for mode in correct wrong; do
    case $mode in correct) extra=; want=0 ;; wrong) extra=-DWRONG_SCALE; want=7 ;; esac
    cc -c -g0 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "-DORIGINAL_SCALE=\"$name\"" $extra "$src/probe-scale.c" -o "$mode.o"
    link "-Map=$mode.map" "$mode.o" start.o "$w/scale-09.o" "$w/scale-00.o" "$w/scale-01.o" "$w/scale-03.o" "$w/scale-14.o" "$assign" "$mul" "$provider" -o "$mode.bin"
    grep -F "scale-09.o:(.text.$name)" "$mode.map" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    printf '%s:%s\n' "$mode" "$rc"
    test "$rc" = "$want"
done
if link correct.o start.o "$w/scale-09.o" "$w/scale-00.o" "$w/scale-01.o" "$w/scale-03.o" "$w/scale-14.o" "$assign" "$mul" -o missing >missing.log 2>&1; then exit 43; fi
grep -F 'undefined symbol: __multf3' missing.log
if link correct.o start.o "$w/scale-09.o" "$w/scale-00.o" "$w/scale-03.o" "$w/scale-14.o" "$assign" "$mul" "$provider" -o missing-cast >missing-cast.log 2>&1; then exit 44; fi
grep -F 'undefined symbol: _RNvXNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support10int_traitsoINtB2_8CastFrommE9cast_fromBa_' missing-cast.log
test ! -e missing
test ! -e missing-cast
test "$(wc -c < correct.receipt)" -eq 89600
test ! -s wrong.receipt
printf '%s  %s\n' 99571734f7d10ccb9bb622e46fb56975a7a7d17f81f61180463678f00442462e correct.receipt | sha256sum -c -
sha256sum correct.bin
echo '262694 independent exact scaling checks; 5600 raw NaN outcomes identical to LLVM'
