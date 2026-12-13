#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" -eq 4 ] || { echo "usage: $0 ROOT PROVIDER PINNED_RUST_LLD NEW_OUTPUT_PATH" >&2; exit 2; }
root=$1 provider=$(realpath "$2") lld=$(realpath "$3") w=$4
script=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
case "$root" in
 __extenddftf2|__extendsftf2) op=shl;;
 __trunctfsf2) op=shr;;
 *) exit 2;;
esac
[ "$(sha256sum "$lld" | awk '{print $1}')" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
mkdir "$w"
cd "$w"
sed "s/unchecked_shr18precondition_check/unchecked_${op}18precondition_check/g" \
    "$script/../asterinas-binary128-narrow/precondition.S" >precondition.S
sym="_RNvNvMs8_NtCs0A0OkH3uqB4_4core3numo13unchecked_${op}18precondition_checkCs2aF6zGDbjex_17compiler_builtins"

# Reference is the original archive; a candidate exposes only the width
# root. For the latter, compare native instructions after making the
# exact private precondition visible in a diagnostic copy.
if [ "$(sha256sum "$provider" | awk '{print $1}')" = dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a ]; then
    control="$provider"
else
    [ "$(nm -g --defined-only --format=posix "$provider" | awk 'NF{print $1,$2}')" = "$root T" ]
    nm --defined-only --format=posix "$provider" |
        awk -v expected="$sym" '$1 == expected && $2 == "t" {n++} END {exit n!=1}'
    objcopy --globalize-symbol="$sym" "$provider" trap-control.o
    objdump -d -Mintel --disassemble="$sym" "$provider" | awk '/^[[:space:]]*[0-9a-f]+:/{print}' >before.asm
    objdump -d -Mintel --disassemble="$sym" trap-control.o | awk '/^[[:space:]]*[0-9a-f]+:/{print}' >after.asm
    cmp before.asm after.asm
    control=trap-control.o
fi
as --64 precondition.S -o valid.o
as --64 --defsym BAD_SHIFT=1 precondition.S -o invalid.o
for n in valid invalid; do
    "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu --gc-sections --no-undefined -static \
        -Map="$n.map" -o "$n.elf" "$n.o" "$control"
    grep -F ".text.$sym" "$n.map" >/dev/null
    ! grep -F 'panic_nounwind_fmt' "$n.map"
done
objdump -d -Mintel --disassemble="$sym" invalid.elf >trap.asm
grep -qw ud2 trap.asm
./valid.elf
rc=0
(ulimit -c 0; ./invalid.elf) || rc=$?
[ "$rc" -eq 132 ]
echo "$root: exact $op precondition returns for 127, traps for 128; no panic provider"
