#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 7 ] || { echo 'usage: run-finite-native.sh FINITE SIGN CMP TRACKED_MUL QUAD_MUL RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
finite_obj=$(realpath "$1"); sign_obj=$(realpath "$2"); cmp=$(realpath "$3")
tracked=$(realpath "$4"); mul=$(realpath "$5"); ld=$(realpath "$6")
stem=_RNvXs1_NtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traitsC4f128NtB5_5Float
abs=${stem}3absBd_
copy=${stem}8copysignBd_
finite=_RNvYC4f128NtNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7support12float_traits5Float9is_finiteBi_
fmax=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic4fmax4fmaxC4f128EBa_
printf '%s  %s\n' \
    47807843220b263db7944c5bda63f9f2ebd383f8ac9599573b713cc58ff45c41 "$finite_obj" \
    00db1bd02966b794872e6a356e168bfb1e626b08b0a1ca1ad26b8bb3d1b16928 "$sign_obj" \
    8c7969312726dea6e9086d40a1567d26562cfd47cabd8c718eb87e7aa4445bf5 "$cmp" \
    651be79125d83ccefbcb9da51136b84c369912cf15255b29d5ebe3917cfed5c2 "$tracked" \
    2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$mul" \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
mkdir -m 700 "$7"; cd "$7"
cc -c "$src/start-scale.S" -o start.o
link() { "$ld" -flavor gnu --no-demangle -static --no-undefined --gc-sections -e _start "$@"; }
for mode in correct wrong; do
    case $mode in correct) want=0 ;; wrong) want=9 ;; esac
    case $mode in correct) extra= ;; wrong) extra=-DWRONG_FINITE ;; esac
    cc -c -g0 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float -DSKIP_ILOGB "-DORIGINAL_ABS=\"$abs\"" \
        "-DORIGINAL_COPYSIGN=\"$copy\"" "-DORIGINAL_FINITE=\"$finite\"" "-DORIGINAL_FMAX=\"$fmax\"" \
        $extra "$src/probe-scalar.c" -o "$mode.o"
    link -Map="$mode.map" "$mode.o" start.o "$finite_obj" "$sign_obj" "$cmp" "$tracked" "$mul" -o "$mode.bin"
    for sym in "$finite" "$fmax"; do grep -F "${finite_obj##*/}:(.text.$sym)" "$mode.map" >/dev/null; done
    for sym in __lttf2 __netf2; do grep -F "${cmp##*/}:(.text.$sym)" "$mode.map" >/dev/null; done
    grep -F "${mul##*/}:(.text.__multf3)" "$mode.map" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    printf '%s:%s\n' "$mode" "$rc"; test "$rc" = "$want"
done
if link correct.o start.o "$finite_obj" "$sign_obj" "$tracked" "$mul" -o missing >missing-cmp.log 2>&1; then exit 43; fi
for sym in __lttf2 __netf2; do grep -F "undefined symbol: $sym" missing-cmp.log; done
if link correct.o start.o "$finite_obj" "$sign_obj" "$cmp" "$tracked" -o missing >missing-mul.log 2>&1; then exit 43; fi
grep -F 'undefined symbol: __multf3' missing-mul.log
if link correct.o start.o "$finite_obj" "$sign_obj" "$cmp" "$mul" -o missing >missing-tracked.log 2>&1; then exit 43; fi
grep -E 'undefined symbol: .*3Mul3mul' missing-tracked.log
test ! -s wrong.receipt
test "$(wc -c < correct.receipt)" -eq 2064
printf '%s  %s\n' 9f877946bbff813d345881067e9daf648cc3dd67c36642ab7cdaf348219ad37c correct.receipt | sha256sum -c -
sha256sum correct.bin
echo '197380 pairs: exact original native finite and fmax checks'
