#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" -eq 4 ]
mode=$1 out=$2 lld=$(realpath "$3") provider=$(realpath "$4")
[ "$(sha256sum "$lld"|cut -d' ' -f1)" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
if [ "$mode" = llvm ]; then
    [ "$(sha256sum "$provider"|cut -d' ' -f1)" = dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a ]
else
    [ "$mode" = forge ]
    [ "$(sha256sum "$provider"|cut -d' ' -f1)" = "2a5ba813ddd1f4f94c37fc74f306c8b7834f953773a48899b2674664b32d7568" ]
    [ "$(nm -gu "$provider")" = "" ]
    [ "$(nm -g --defined-only "$provider" | awk '{print $3}' | sort | tr '\n' ' ')" = 'copysignf128 fabsf128 ' ]
fi
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
mkdir "$out"; cd "$out"
as --64 "$here/start.S" -o start.o
build() {
    cc -std=c17 -O2 -ffreestanding -fno-stack-protector -fno-pie \
       -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$@" -c "$here/oracle.c" -o oracle.o
}
link() {
    name=$1; shift
    "$lld" -flavor gnu --no-undefined --gc-sections -static -e _start \
        -Map="$name.map" -o "$name.elf" start.o oracle.o "$@"
}
build; link witness "$provider"
[ -z "$(nm -u witness.elf)" ]
if readelf -lW witness.elf | grep -F INTERP; then exit 2; fi
if objdump -d -Mintel witness.elf | grep -Eiq '\b([xyz]mm[0-9]+|mm[0-9]+|k[0-9]+)\b|\bst\([0-7]\)'; then exit 2; fi
if [ "$mode" = llvm ]; then
    grep -F 'cgu.11.rcgu.o):(.text.fabsf128)' witness.map
    grep -F 'cgu.12.rcgu.o):(.text.copysignf128)' witness.map
else
    for root in fabsf128 copysignf128; do grep -F "$provider:(.text.$root)" witness.map; done
fi
timeout 20 ./witness.elf
for control in WRONG_SIGN WRONG_QUIET; do
    build "-D$control"; link "$control" "$provider"
    rc=0; timeout 20 "./$control.elf" || rc=$?
    case "$control:$rc" in WRONG_SIGN:12|WRONG_QUIET:11) ;; *) exit 2;; esac
done
if link missing >missing.log 2>&1; then exit 2; fi
for root in fabsf128 copysignf128; do grep -F "undefined symbol: $root" missing.log; done
sha256sum witness.elf
echo '524,288 exact sign-bit encodings per root; donor, NaN-quieting and missing-provider controls pass'
