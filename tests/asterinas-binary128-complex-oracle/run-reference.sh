#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-reference.sh PINNED_ARCHIVE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
ref=$(realpath "$1"); ld=$(realpath "$2"); mkdir "$3"; cd "$3"
printf '%s  %s\n' \
  dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
  60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
for mode in correct swapped spilled; do
    case $mode in
        correct) cflag=; set --; want=0 ;;
        swapped) cflag=-DSWAP_EXPECTED_RESULT; set --; want=33 ;;
        spilled) cflag=; set -- --defsym SWAP_SPILLED_LIMBS=1; want=33 ;;
    esac
    cc -c -g0 -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float $cflag "$src/probe.c" -o "$mode.c.o"
    cc -c -x assembler-with-cpp "$src/start.S" -o "$mode.s.o" ${1:+-Wa,--defsym,SWAP_SPILLED_LIMBS=1}
    "$ld" -flavor gnu -static --no-undefined --gc-sections -e _start -Map="$mode.map" \
        "$mode.c.o" "$mode.s.o" "$ref" -o "$mode.bin"
    grep -F 'cgu.06.rcgu.o):(.text.__rust_divtc3)' "$mode.map" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    [ "$rc" = "$want" ] || { echo "$mode: expected $want, got $rc" >&2; exit 42; }
    [ "$mode" = correct ] || [ ! -s "$mode.receipt" ]
    printf '%s:%s\n' "$mode" "$rc"
done
if "$ld" -flavor gnu -static --no-undefined -e _start correct.c.o correct.s.o -o missing >missing.log 2>&1; then exit 43; fi
grep -F 'undefined symbol: __rust_divtc3' missing.log
printf '%s  %s\n' 0c2e5536c8ece29d98fdb15b4e2b3db1f8482a9bb0f9ecd1726f373a3da13a1c correct.receipt | sha256sum -c -
sha256sum correct.bin
od -An -t u8 -w32 correct.receipt
