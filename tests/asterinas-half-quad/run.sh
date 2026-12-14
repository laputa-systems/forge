#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" -eq 4 ] || { echo "usage: $0 ROOT FORGE_OBJECT PINNED_RUST_LLD NEW_OUTPUT_PATH" >&2; exit 2; }
root=$1 provider=$(realpath "$2") lld=$(realpath "$3") w=$4
script=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
case "$root" in
  __extendhftf2) c=1; count=65536; mutant=WRONG_NAN; expected=11;;
  __trunctfhf2) c=2; count=585024; mutant=WRONG_TIE; expected=13;;
  *) exit 2;;
esac
sha() { sha256sum "$1" | awk '{print $1}'; }
[ "$(sha "$lld")" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
[ "$(nm -g --defined-only --format=posix "$provider" | awk 'NF{print $1,$2}')" = "$root T" ]
[ -z "$(nm -u "$provider")" ]
mkdir "$w"
cd "$w"
link() {
  name=$1; shift
  "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu --gc-sections --no-undefined -static \
    --trace-symbol="$root" -Map="$name.map" -o "$name.elf" "$@" >"$name.trace" 2>&1
}
compile() {
  "${CC:-cc}" -std=c17 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector \
    -fno-pie -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float -DHALF_QUAD_CASE="$c" "$@"
}
compile -c "$script/oracle.c" -o oracle.o
as --64 --defsym HALF_QUAD_CASE="$c" "$script/start.S" -o start.o
link exact start.o oracle.o "$provider"
[ -z "$(nm -u exact.elf)" ]
readelf -lWd exact.elf >exact.elf-layout
if grep -E '^[[:space:]]*INTERP[[:space:]]|\(NEEDED\)' exact.elf-layout; then exit 2; fi
grep -Fx "$provider: definition of $root" exact.trace
objdump -d -Mintel "$provider" >candidate.asm
if grep -Eiq '\b([xyz]mm[0-9]+|mm[0-9]+|k[0-9]+)\b|\bst\([0-7]\)' candidate.asm; then exit 2; fi
timeout 20 ./exact.elf
if link missing start.o oracle.o; then echo 'missing provider linked' >&2; exit 2; fi
grep -F "undefined symbol: $root" missing.trace
[ ! -e missing.elf ]
compile -D"$mutant" -c "$script/oracle.c" -o mutant.o
link mutant start.o mutant.o "$provider"
rc=0
timeout 20 ./mutant.elf || rc=$?
[ "$rc" = "$expected" ] || { echo "unexpected mutant result: $rc (expected $expected)" >&2; exit 2; }
printf '%s: %s exact integer-oracle comparisons; wrong oracle rejected (%s)\n' "$root" "$count" "$rc"
sha256sum "$provider" exact.elf
