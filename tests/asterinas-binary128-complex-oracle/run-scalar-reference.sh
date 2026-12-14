#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-scalar-reference.sh PINNED_ARCHIVE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
ref=$(realpath "$1"); ld=$(realpath "$2")
stem=_RNvXs1_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traitsC4f128NtB5_5Float
abs=${stem}3abs
copy=${stem}8copysign
finite=_RNvYC4f128NtNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traits5Float9is_finiteBi_
ilogb=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic5ilogb5ilogbC4f128EBa_
fmax=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic4fmax4fmaxC4f128EBa_
printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
mkdir -m 700 "$3"; cd "$3"
cc -c "$src/start-scale.S" -o start.o
link() { "$ld" -flavor gnu --no-demangle -static --no-undefined --gc-sections -e _start "$@"; }
for mode in correct wrong; do
    case $mode in correct) extra=; want=0 ;; wrong) extra=-DWRONG_SIGN; want=7 ;; esac
    cc -c -g0 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "-DORIGINAL_ABS=\"$abs\"" \
        "-DORIGINAL_COPYSIGN=\"$copy\"" "-DORIGINAL_FINITE=\"$finite\"" "-DORIGINAL_ILOGB=\"$ilogb\"" \
        "-DORIGINAL_FMAX=\"$fmax\"" $extra "$src/probe-scalar.c" -o "$mode.o"
    link -Map="$mode.map" "$mode.o" start.o "$ref" -o "$mode.bin"
    for sym in "$abs" "$copy" "$finite" "$fmax"; do grep -F "cgu.04.rcgu.o):(.text.$sym)" "$mode.map" >/dev/null; done
    grep -F "cgu.11.rcgu.o):(.text.$ilogb)" "$mode.map" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    printf '%s:%s\n' "$mode" "$rc"; test "$rc" = "$want"
done
if link correct.o start.o -o missing >missing.log 2>&1; then exit 43; fi
for sym in "$abs" "$copy" "$finite" "$fmax" "$ilogb"; do grep -F "undefined symbol: $sym" missing.log; done
test ! -s wrong.receipt
test "$(wc -c < correct.receipt)" -eq 2064
printf '%s  %s\n' 9f877946bbff813d345881067e9daf648cc3dd67c36642ab7cdaf348219ad37c correct.receipt | sha256sum -c -
echo '197380 pairs: exact original abs, copysign, is_finite, ilogb, and fmax checks'
