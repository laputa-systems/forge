#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Link exactly the guarded isolated Forge provider, no builtin archive.
set -eu
export LC_ALL=C
[ "$#" -eq 3 ] || { echo "usage: $0 CANDIDATE PINNED_RUST_LLD NEW_OUTPUT_PATH" >&2; exit 2; }
candidate=$(realpath "$1")
lld=$(realpath "$2")
w=$3
script=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
[ "$(sha256sum "$lld" | awk '{print $1}')" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
mkdir "$w"
cd "$w"

[ "$(nm -g --defined-only --format=posix "$candidate" | awk 'NF{print $1,$2}')" = '__trunctfdf2 T' ]
[ -z "$(nm -u "$candidate")" ]
objdump -d -Mintel "$candidate" >candidate.asm
! grep -Eiq '\b([xyz]mm[0-9]+|mm[0-9]+|k[0-9]+)\b|\bst\([0-7]\)' candidate.asm
ldonly() {
    "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu -static --no-undefined --gc-sections "$@"
}

"${CC:-cc}" -std=c17 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector \
    -fno-pie -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float \
    -c "$script/oracle.c" -o quant.o
as --64 "$script/start.S" -o start.o
ldonly --trace-symbol=__trunctfdf2 -Map=forge-narrow.map -o forge-narrow.elf \
    start.o quant.o "$candidate" >forge-narrow.trace
grep -Fx "$candidate: definition of __trunctfdf2" forge-narrow.trace
[ -z "$(nm -u forge-narrow.elf)" ]
! readelf -lW forge-narrow.elf | grep -q INTERP
./forge-narrow.elf

if ldonly -o missing.elf start.o quant.o >missing.log 2>&1; then
    echo 'missing provider unexpectedly linked' >&2; exit 2
fi
grep -F 'undefined symbol: __trunctfdf2' missing.log
[ ! -e missing.elf ]

# Make just the known local test symbol visible in a diagnostic copy. No
# compiler provider is substituted and all machine code stays unchanged.
precondition=_RNvNvMs8_NtCs0A0OkH3uqB4_4core3numo13unchecked_shr18precondition_checkCs2aF6zGDbjex_17compiler_builtins
nm --defined-only --format=posix "$candidate" |
    awk -v expected="$precondition" '$1 == expected && $2 == "t" {n++} END {exit n!=1}'
objcopy --globalize-symbol="$precondition" "$candidate" trap-control.o
for input in "$candidate" trap-control.o; do
    objdump -d -Mintel --disassemble="$precondition" "$input" |
        awk '/^[[:space:]]*[0-9a-f]+:/{print}' >"$(basename "$input").precondition"
done
cmp "$(basename "$candidate").precondition" trap-control.o.precondition
grep -qw ud2 trap-control.o.precondition
as --64 "$script/precondition.S" -o valid-shift.o
as --64 --defsym BAD_SHIFT=1 "$script/precondition.S" -o invalid-shift.o
for test in valid-shift invalid-shift; do ldonly -o "$test.elf" "$test.o" trap-control.o; done
./valid-shift.elf
rc=0
(ulimit -c 0; ./invalid-shift.elf) || rc=$?
[ "$rc" -eq 132 ]
sha256sum "$candidate" forge-narrow.elf valid-shift.elf invalid-shift.elf
echo 'Pure Forge narrow conversion passed 299632 cases; exact shift trap control passed'
