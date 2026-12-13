#!/bin/sh
set -eu
mode=${1:?pass reference or candidate}
provider=${2:?pass one absolute LLVM archive or Forge object}
out=${3:?pass fresh absolute scratch output directory}
l=${RUST_LLD:?set pinned absolute rust-lld}
case "$provider:$out:$l" in /*:/*:/*) ;; *) exit 92;; esac
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
roots='__fixtfsi __fixunstfsi __floatsitf __floatunsitf'
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$l" | sha256sum -c -
case "$mode" in
    reference)
        printf '%s  %s\n' dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$provider" | sha256sum -c -;;
    candidate)
        test "$(nm -g --defined-only "$provider" | awk '{print $NF}' | LC_ALL=C sort)" = "$(printf '%s\n' $roots)"
        test -z "$(nm -u "$provider")"
        readelf -hW "$provider" | grep -Eq 'Type:[[:space:]]+REL ';;
    *) exit 93;;
esac
mkdir -m 700 "$out"
cd "$out"
cc -c "$src/../asterinas-binary128-add-oracle/start.S" -o start.o
build_driver() {
    cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" "$@"
}
build_driver -o driver.o
set -- -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
if "$l" "$@" start.o driver.o -o absent > absent.log 2>&1; then exit 94; fi
test ! -e absent
for root in $roots; do
    grep -F "undefined symbol: $root" absent.log
    set -- "$@" "--trace-symbol=$root"
done
"$l" "$@" -Map fix.map start.o driver.o "$provider" -o fix > fix.trace
for root in $roots; do
    test "$(grep -cF "definition of $root" fix.trace)" = 1
    grep -F "definition of $root" fix.trace
done
test -z "$(nm -u fix)"
readelf -lW fix > fix.phdrs
if grep -q INTERP fix.phdrs; then exit 95; fi
objdump -d fix > fix.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' fix.dis; then exit 96; fi
timeout 15s ./fix
build_driver -DINJECT_NAN_ERROR -o mutant.o
"$l" "$@" start.o mutant.o "$provider" -o mutant > mutant.trace
rc=0
timeout 15s ./mutant || rc=$?
test "$rc" = 14
sha256sum "$provider" fix
echo "1,180,530 pinned 32-bit integer to and from binary128 checks ($mode link)"
