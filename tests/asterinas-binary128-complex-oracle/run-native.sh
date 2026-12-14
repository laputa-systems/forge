#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-native.sh PRIVATE_OBJECT_DIR PINNED_RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
input=$(realpath "$1"); ld=$(realpath "$2")
readonly input ld
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
mkdir -m 700 "$3"; cd "$3"
(cd "$input"; sha256sum -c "$src/native.sha256")
awk '{ print $2 }' "$src/native.sha256" > expected
for f in "$input"/*.o; do basename "$f"; done | sort > object-files
sort expected | cmp - object-files
: > definitions
while IFS= read -r name; do
    test -f "$input/$name"; test ! -L "$input/$name"
    readelf -hW "$input/$name" | grep -F 'REL (Relocatable file)' >/dev/null
    readelf -hW "$input/$name" | grep -F 'Advanced Micro Devices X86-64' >/dev/null
    nm -g --defined-only --format=posix "$input/$name" | awk '{print $1}' >> definitions
done < object-files
sort definitions | uniq -d > duplicate
test ! -s duplicate
set -- "$input"/*.o
link() { "$ld" -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start "$@"; }
for mode in correct swapped spilled; do
    unset cflag aflag
    case $mode in
        correct) want=0 ;;
        swapped) cflag=-DSWAP_EXPECTED_RESULT; want=33 ;;
        spilled) aflag=-Wa,--defsym,SWAP_SPILLED_LIMBS=1; want=33 ;;
    esac
    cc -c -g0 -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float ${cflag:+"$cflag"} "$src/probe.c" -o "$mode.c.o"
    cc -c -x assembler-with-cpp "$src/start.S" -o "$mode.s.o" ${aflag:+"$aflag"}
    link -Map="$mode.map" "$mode.c.o" "$mode.s.o" "$@" -o "$mode.bin"
    grep -F 'complex-div-06.o:(.text.__rust_divtc3)' "$mode.map" >/dev/null
    test -z "$(nm -u "$mode.bin")"
    if readelf -lW "$mode.bin" | grep -Eq 'INTERP|DYNAMIC'; then exit 40; fi
    if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 41; fi
    rc=0; timeout 20s "./$mode.bin" >"$mode.receipt" || rc=$?
    [ "$rc" = "$want" ] || { echo "$mode: expected $want, got $rc" >&2; exit 42; }
    [ "$mode" = correct ] || [ ! -s "$mode.receipt" ]
    printf '%s:%s\n' "$mode" "$rc"
done
set --
while IFS= read -r name; do
    if [ "$name" != ilogb-12.o ]; then set -- "$@" "$input/$name"; fi
done < object-files
if link correct.c.o correct.s.o "$@" -o missing >missing.log 2>&1; then exit 43; fi
grep -F 'undefined symbol: _RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic5ilogb5ilogbC4f128EBa_' missing.log
printf '%s  %s\n' 0c2e5536c8ece29d98fdb15b4e2b3db1f8482a9bb0f9ecd1726f373a3da13a1c correct.receipt | sha256sum -c -
sha256sum correct.bin
echo '58000 independent finite cases, 7 specials, and 16000 raw differential pairs'
