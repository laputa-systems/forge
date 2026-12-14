#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-sign-native.sh SIGN_OBJECT RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
object=$(realpath "$1"); ld=$(realpath "$2")
stem=_RNvXs1_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traitsC4f128NtB5_5Float
abs=${stem}3absBd_
copy=${stem}8copysignBd_
printf '%s  %s\n' 00db1bd02966b794872e6a356e168bfb1e626b08b0a1ca1ad26b8bb3d1b16928 "$object" \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
test -z "$(nm -u "$object")"
mkdir -m 700 "$3"; cd "$3"
cc -c "$src/start-scale.S" -o start.o
link() { "$ld" -flavor gnu --no-demangle -static --no-undefined --gc-sections -e _start "$@"; }
for mode in correct wrong; do
    case $mode in correct) extra=; want=0 ;; wrong) extra=-DWRONG_SIGN; want=7 ;; esac
    cc -c -g0 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float -DSIGN_ONLY "-DORIGINAL_ABS=\"$abs\"" \
        "-DORIGINAL_COPYSIGN=\"$copy\"" $extra "$src/probe-scalar.c" -o "$mode.o"
    link -Map="$mode.map" "$mode.o" start.o "$object" -o "$mode.bin"
    for sym in "$abs" "$copy"; do grep -F "${object##*/}:(.text.$sym)" "$mode.map" >/dev/null; done
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    printf '%s:%s\n' "$mode" "$rc"; test "$rc" = "$want"; test ! -s "$mode.receipt"
done
if link correct.o start.o -o missing >missing.log 2>&1; then exit 43; fi
for sym in "$abs" "$copy"; do grep -F "undefined symbol: $sym" missing.log; done
sha256sum correct.bin
echo '197380 pairs: exact original native abs and copysign checks'
