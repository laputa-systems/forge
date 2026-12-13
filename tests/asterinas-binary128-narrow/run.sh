#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
set -eu
export LC_ALL=C
[ "$#" -eq 3 ] || { echo "usage: $0 EXACT_OSDK_LLVM_RLIB PINNED_RUST_LLD NEW_OUTPUT_PATH" >&2; exit 2; }
a=$(realpath "$1")
lld=$(realpath "$2")
w=$3
script=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
sha() { sha256sum "$1" | awk '{print $1}'; }
[ "$(sha "$a")" = dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a ]
[ "$(sha "$lld")" = 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 ]
mkdir "$w"
cd "$w"
base=compiler_builtins-ec5498c06180fc36.compiler_builtins.194c668b7234616b-cgu
impl=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins5float5trunc12___trunctfdf2
mono=_RINvNtNtCs2aF6zGDbjex_17compiler_builtins5float5trunc5truncC4f128dEB6_
ar x "$a" "$base.04.rcgu.o" "$base.09.rcgu.o"
objdump -drw -Mintel -j .text.__trunctfdf2 "$base.09.rcgu.o" > wrapper.asm
objdump -drw -Mintel -j ".text.$impl" "$base.04.rcgu.o" > typed.asm
objdump -drw -Mintel -j ".text.$mono" "$base.04.rcgu.o" > concrete.asm
grep -F "$impl" wrapper.asm >/dev/null
grep -F "$mono" typed.asm >/dev/null
awk '/R_X86_64/ {
    for (i=1; i<=NF; i++) if ($i ~ /^R_X86_64_/) {
        if ($i == "R_X86_64_32S" && $(i+1) ~ /^\.rodata\./) data++
        else if ($i == "R_X86_64_PLT32") call++
        else bad++
    }
} END {if (bad) exit 2; print data,call}' concrete.asm >mono-relocations.txt
printf '31 58\n' | cmp - mono-relocations.txt

link() {
    name=$1; shift
    "${RUST_LLD_LAUNCH:-$lld}" -flavor gnu --gc-sections --no-undefined -static \
        -Map="$name.map" --why-extract="$name.extract" --trace-symbol=__trunctfdf2 \
        -o "$name.elf" "$@" >"$name.trace" 2>&1
}

check() {
    name=$1; expected=$2; shift 2
    link "$name" "$@" "$a"
    grep -F "($base.09.rcgu.o):(.text.__trunctfdf2)" "$name.map" >/dev/null
    grep -F "($base.04.rcgu.o):(.text.$impl)" "$name.map" >/dev/null
    grep -F "($base.04.rcgu.o):(.text.$mono)" "$name.map" >/dev/null
    ! nm -u "$name.elf" | grep -q .
    ! readelf -lW "$name.elf" | grep -q INTERP
    rc=0
    "./$name.elf" || rc=$?
    [ "$rc" = "$expected" ] ||
        { echo "$name: expected $expected, got $rc" >&2; exit 1; }
    printf '%s:%s\n' "$name" "$rc"
}
cc_compile() {
    "${CC:-cc}" -std=c17 -O2 -Wall -Wextra -Werror -ffreestanding -fno-stack-protector \
        -fno-pie -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$@"
}
cc_compile -c "$script/oracle.c" -o quant.o
cc_compile -DBACKWARD_TIE -c "$script/oracle.c" -o wrong-tie.o
as --64 "$script/start.S" -o start.o
as --64 --defsym SWAPPED_LIMBS=1 "$script/start.S" -o swapped.o

check exact 0 start.o quant.o
check ties-away-from-even 13 start.o wrong-tie.o
check swapped-limbs 12 swapped.o quant.o
if link missing start.o quant.o; then echo 'missing provider incorrectly linked' >&2; exit 2; fi
grep -F 'undefined symbol: __trunctfdf2' missing.trace
[ ! -e missing.elf ]
sha256sum exact.elf
echo '299632 conversions matched, including signed NaN payload and midpoint carry'

# The source-bound typed closure points to the localized shift precondition.
# Call that original LLVM function, not unchecked arithmetic on invalid inputs.
precondition=_RNvNvMs8_NtCs0A0OkH3uqB4_4core3numo13unchecked_shr18precondition_checkCs2aF6zGDbjex_17compiler_builtins
as --64 "$script/precondition.S" -o valid-shift.o
as --64 --defsym BAD_SHIFT=1 "$script/precondition.S" -o invalid-shift.o
for test in valid-shift invalid-shift; do
    link "$test" "$test.o" "$a"
    grep -F "($base.06.rcgu.o):(.text.$precondition)" "$test.map" >/dev/null
    ! grep -F 'panic_nounwind_fmt' "$test.map"
done
objdump -d -Mintel --disassemble="$precondition" invalid-shift.elf >precondition.asm
grep -qw ud2 precondition.asm
./valid-shift.elf
rc=0
(ulimit -c 0; ./invalid-shift.elf) || rc=$?
[ "$rc" -eq 132 ]
echo 'Exact LLVM shift precondition: 127 returns, 128 SIGILL; no panic provider linked'
sha256sum valid-shift.elf invalid-shift.elf
