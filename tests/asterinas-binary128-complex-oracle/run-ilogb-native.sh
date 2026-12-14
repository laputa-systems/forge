#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-ilogb-native.sh PRIVATE_OBJECTS RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
objects=$(realpath "$1"); ld=$(realpath "$2")
ilogb=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic5ilogb5ilogbC4f128EBa_
precheck=_RNvNvNtCs0A0OkH3uqB4_4core3ptr13read_volatile18precondition_checkCs2aF6zGDbjex_17compiler_builtins
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
(cd "$objects"; sha256sum -c "$src/ilogb-native.sha256")
mkdir -m 700 "$3"; cd "$3"
cc -c "$src/start-scale.S" -o start.o
link() { "$ld" -flavor gnu --no-demangle -static --no-undefined --gc-sections -e _start "$@"; }
set -- "$objects"/ilogb-00.o "$objects"/ilogb-01.o "$objects"/ilogb-02.o "$objects"/ilogb-03.o \
    "$objects"/ilogb-05.o "$objects"/ilogb-07.o "$objects"/ilogb-11.o "$objects"/ilogb-12.o
for mode in correct wrong; do
    case $mode in correct) extra=; want=0 ;; wrong) extra=-DWRONG_EXPONENT; want=10 ;; esac
    cc -c -g0 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float \
        -DILOGB_ONLY "-DORIGINAL_ILOGB=\"$ilogb\"" $extra "$src/probe-scalar.c" -o "$mode.o"
    link -Map="$mode.map" "$mode.o" start.o "$@" "$objects"/ilogb-14.o -o "$mode.bin"
    grep -F "ilogb-12.o:" "$mode.map" | grep -F "$ilogb" >/dev/null
    grep -F "ilogb-14.o:" "$mode.map" | grep -F "$precheck" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    printf '%s:%s\n' "$mode" "$rc"; test "$rc" = "$want"
done
if link correct.o start.o "$@" -o missing >missing.log 2>&1; then exit 43; fi
grep -F "undefined symbol: $precheck" missing.log
test ! -s correct.receipt; test ! -s wrong.receipt
printf '%s  %s\n' 73f908b45217ed677b141895c009889d649399030af5e415cc67142302bc4678 correct.bin | sha256sum -c -
echo '197380 inputs: original Forge ilogb compared to an independent integer exponent oracle'
