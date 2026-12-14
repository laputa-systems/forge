#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-scale-reference.sh PINNED_ARCHIVE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
ref=$(realpath "$1"); ld=$(realpath "$2")
name=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic6scalbn6scalbnC4f128EBa_
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
mkdir -m 700 "$3"; cd "$3"
cc -c "$src/start-scale.S" -o start.o
for mode in correct wrong; do
    case $mode in correct) extra=; want=0 ;; wrong) extra=-DWRONG_SCALE; want=7 ;; esac
    cc -c -g0 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "-DORIGINAL_SCALE=\"$name\"" $extra "$src/probe-scale.c" -o "$mode.o"
    "$ld" -flavor gnu --no-demangle -static --no-undefined --gc-sections -e _start -Map="$mode.map" \
        "$mode.o" start.o "$ref" -o "$mode.bin"
    grep -F "cgu.01.rcgu.o):(.text.$name)" "$mode.map" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    printf '%s:%s\n' "$mode" "$rc"
    test "$rc" = "$want"
done
if "$ld" -flavor gnu --no-demangle -static --no-undefined -e _start correct.o start.o -o missing >missing.log 2>&1; then exit 43; fi
grep -F "undefined symbol: $name" missing.log
test "$(wc -c < correct.receipt)" -eq 89600
test ! -s wrong.receipt
printf '%s  %s\n' 99571734f7d10ccb9bb622e46fb56975a7a7d17f81f61180463678f00442462e correct.receipt | sha256sum -c -
sha256sum correct.bin
echo '262694 independent exact scaling checks; 5600 raw NaN outcomes'
