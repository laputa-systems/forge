#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" = 3 ] || { echo 'usage: run-reference.sh PINNED_ARCHIVE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
a=$(realpath "$1"); ld=$(realpath "$2")
printf '%s  %s\n' \
  dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$a" \
  60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
mkdir "$3"; cd "$3"
for mode in good wrong-zero swapped; do
  case $mode in
    good) cflag=; set --; want=0 ;;
    wrong-zero) cflag=-DWRONG_ZERO_SIGN; set --; want=33 ;;
    swapped) cflag=; set -- --defsym SWAP_LIMBS=1; want=33 ;;
  esac
  cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
    -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float $cflag "$src/probe.c" -o "$mode.c.o"
  as --64 "$@" "$src/start.S" -o "$mode.s.o"
  "$ld" -flavor gnu -static --no-undefined --gc-sections -e _start -Map="$mode.map" \
    "$mode.c.o" "$mode.s.o" "$a" -o "$mode.bin"
  test -z "$(nm -u "$mode.bin")"
  grep -F 'cgu.03.rcgu.o):(.text.fmodf128)' "$mode.map" >/dev/null
  grep -F 'cgu.12.rcgu.o):(.text._RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic4fmod4fmodC4f128EBa_)' "$mode.map" >/dev/null
  if readelf -lW "$mode.bin" | grep -F INTERP; then exit 41; fi
  if objdump -d "$mode.bin" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 42; fi
  rc=0; timeout 15s "./$mode.bin" >"$mode.receipt" || rc=$?
  [ "$rc" = "$want" ]
  [ "$mode" = good ] || [ ! -s "$mode.receipt" ]
  printf '%s:%s\n' "$mode" "$rc"
done
if "$ld" -flavor gnu -static --no-undefined -e _start good.c.o good.s.o -o missing.bin >missing.log 2>&1; then exit 43; fi
grep -F 'undefined symbol: fmodf128' missing.log
printf '%s  %s\n' \
  5960971abab90fa72a1fb3892cc0b3cd01dc1e288be4be931c34565267ad0902 good.bin \
  ab46d66fe170c0b53fa9016bf69c49aa5775a4d3fe57a1fdff88e60c7cce6803 good.receipt | sha256sum -c -
od -An -t u8 -w64 good.receipt
