#!/bin/sh
set -eu
mode=${1:?pass reference or candidate}
provider=${2:?pass one absolute LLVM archive or Forge object}
out=${3:?pass fresh absolute scratch output directory}
l=${RUST_LLD:?set pinned absolute rust-lld}
case "$provider:$out:$l" in /*:/*:/*) ;; *) exit 92;; esac
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
roots='__eqtf2 __getf2 __gttf2 __letf2 __lttf2 __netf2 __unordtf2'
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
cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
    -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/driver.c" -o driver.o
set -- -flavor gnu --no-demangle -nostdlib -static --no-undefined --gc-sections -e _start
if "$l" "$@" start.o driver.o -o absent > absent.log 2>&1; then exit 94; fi
test ! -e absent
for root in $roots; do
    grep -F "undefined symbol: $root" absent.log
    set -- "$@" "--trace-symbol=$root"
done
"$l" "$@" -Map cmp.map start.o driver.o "$provider" -o cmp > cmp.trace
for root in $roots; do
    test "$(grep -cF "definition of $root" cmp.trace)" = 1
    grep -F "definition of $root" cmp.trace
done
test -z "$(nm -u cmp)"
readelf -lW cmp > cmp.phdrs
if grep -q INTERP cmp.phdrs; then exit 95; fi
objdump -d cmp > cmp.dis
if grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)' cmp.dis; then exit 96; fi
timeout 15s ./cmp
sha256sum "$provider" cmp
echo "460,304 pairs, seven roots, 3,222,128 pinned binary128 comparison checks ($mode link)"
