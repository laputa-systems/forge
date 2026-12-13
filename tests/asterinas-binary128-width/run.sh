#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# One real provider from the pinned LLVM archive or one isolated Forge object.
set -eu
export LC_ALL=C
[ "$#" -eq 5 ] || { echo "usage: $0 ROOT llvm|forge PROVIDER PINNED_RUST_LLD NEW_OUTPUT_PATH" >&2; exit 2; }
root=$1 mode=$2 provider=$(realpath "$3") lld=$(realpath "$4") w=$5
script=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
case "$root" in
 __extenddftf2) c=1; members='06 01'; counts=90424;;
 __extendsftf2) c=2; members='07 01'; counts=68746;;
 __trunctfsf2) c=3; members='12 04'; counts=267028;;
 *) exit 2;;
esac
sha() { sha256sum "$1" | awk '{print $1}'; }
[ "$(sha "$lld")" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
case "$mode" in
 llvm) [ "$(sha "$provider")" = dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a ];;
 forge)
    [ "$(nm -g --defined-only --format=posix "$provider" | awk 'NF{print $1,$2}')" = "$root T" ]
    [ -z "$(nm -u "$provider")" ];;
 *) exit 2;;
esac
mkdir "$w"
cd "$w"

link() {
  n=$1; shift
  "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu --gc-sections --no-undefined -static \
      --trace-symbol="$root" -Map="$n.map" -o "$n.elf" "$@" >"$n.trace" 2>&1
}
compile() {
  "${CC:-cc}" -std=c17 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector \
      -fno-pie -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float -DWIDTH_CASE="$c" "$@"
}
compile -c "$script/oracle.c" -o oracle.o
as --64 --defsym WIDTH_CASE="$c" "$script/start.S" -o start.o
link exact start.o oracle.o "$provider"
[ -z "$(nm -u exact.elf)" ]
if readelf -lW exact.elf | grep -q INTERP; then exit 2; fi
if [ "$mode" = forge ]; then
    grep -Fx "$provider: definition of $root" exact.trace
    objdump -d -Mintel "$provider" >candidate.asm
    if grep -Eiq '\b([xyz]mm[0-9]+|mm[0-9]+|k[0-9]+)\b|\bst\([0-7]\)' candidate.asm; then exit 2; fi
else
    public=${members% *}; internal=${members#* }
    grep -F "cgu.$public.rcgu.o):(.text.$root)" exact.map >/dev/null
    grep -E "cgu\.$internal\.rcgu\.o\):\(\.text\..*_$root" exact.map >/dev/null
fi
./exact.elf
if link missing start.o oracle.o; then echo 'missing provider linked' >&2; exit 2; fi
grep -F "undefined symbol: $root" missing.trace
[ ! -e missing.elf ]
if [ "$c" = 3 ]; then
  compile -DBACKWARD_TIE -c "$script/oracle.c" -o mutant.o
  expected=13
else
  compile -DWRONG_NAN -c "$script/oracle.c" -o mutant.o
  expected=11
fi
link mutant start.o mutant.o "$provider"
rc=0
./mutant.elf || rc=$?
[ "$rc" = "$expected" ] || { echo "unexpected mutant result: $rc (expected $expected)" >&2; exit 2; }
printf '%s: %s exact vectors; wrong oracle rejected (%s)\n' "$root" "$counts" "$rc"
sha256sum exact.elf
