#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
[ "$#" -ge 3 ]
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
out=$1 lld=$(realpath "$2"); shift 2
[ "$(sha256sum "$lld"|cut -d' ' -f1)" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
mkdir "$out"; cd "$out"
as --64 "$src/start.S" -o start.o
build() {
  cc -std=c17 -O2 -ffreestanding -fno-stack-protector -fno-pie -mno-red-zone \
    -mno-sse -mno-sse2 -mno-mmx -msoft-float "$@" -c "$src/oracle.c" -o oracle.o
}
link() {
  name=$1; shift
  "$lld" -flavor gnu --gc-sections --no-undefined -static --trace-symbol=fminf128 \
    --trace-symbol=fmaxf128 -Map="$name.map" -o "$name.elf" start.o oracle.o "$@"
}
build; link test "$@" >provider.trace
for root in fminf128 fmaxf128; do grep -F "definition of $root" provider.trace; done
test -z "$(nm -u test.elf)"
if readelf -lW test.elf | grep -F INTERP; then exit 2; fi
timeout 20 ./test.elf
sha256sum test.elf
for control in WRONG_ZERO WRONG_NAN; do
  build "-D$control"; link "$control" "$@" >/dev/null
  rc=0; timeout 20 "./$control.elf" || rc=$?
  case "$control:$rc" in WRONG_ZERO:11|WRONG_NAN:12) ;; *) exit 2;; esac
done
if link missing >missing.trace 2>&1; then exit 2; fi
for root in fminf128 fmaxf128; do grep -F "undefined symbol: $root" missing.trace; done
echo '1,000,400 binary128 pairs through each exact min/max root; signed-zero, NaN and absent-provider controls pass'
