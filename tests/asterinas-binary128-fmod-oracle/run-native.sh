#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
set -euo pipefail
export LC_ALL=C
[[ $# == 6 ]] || { echo 'usage: run-native.sh SHARED_FMOD_OBJECTS INTEGER_OBJECTS PROVIDER_ROOT LLVM_REFERENCE RUST_LLD NEW_OUT' >&2; exit 2; }
s=$(realpath "$1"); integer=$(realpath "$2"); p=$(realpath "$3"); ref=$(realpath "$4"); ld=$(realpath "$5")
src=$(CDPATH='' cd -- "$(dirname -- "$(realpath "$0")")" && pwd)
mkdir "$6"; cd "$6"
printf '%s  %s\n' \
    dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$ref" \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" | sha256sum -c -
div=("$p"/primitive-objects/div-numeric-witness/div-??.o "$p"/primitive-objects/div-numeric-witness/primitive-12.o)
ints=("$integer"/int-??.o)
fmod=("$s"/fmod-??.o)
all=("${fmod[@]}" "${div[@]}" "$p"/fmod-mul/fmod-mul-witness/mul-12.o "$p"/mul/forge-quad-mul-probe.o "${ints[@]}")
[[ ${#fmod[@]} == 15 && ${#div[@]} == 13 && ${#ints[@]} == 8 ]]
for o in "${all[@]}"; do
    readelf -hW "$o" | grep -F 'REL (Relocatable file)' >/dev/null
    if readelf -SW "$o" | grep -Ei '[[:space:]](\.llvmbc|\.llvmcmd|\.llvm\.lto|\.gnu\.lto[^[:space:]]*|\.llvm_bc)[[:space:]]'; then exit 31; fi
done
defs() { nm -g --defined-only "$@" | awk '$2 ~ /^[TW]$/ {print $NF}'; }
one_provider() {
    local symbol
    local owners
    owners=$(defs "$@")
    for symbol in __udivti3 __umodti3 __divtf3 __multf3 fmodf128; do
        if [[ $(grep -Fxc "$symbol" <<<"$owners") != 1 ]]; then return 92; fi
    done
}
code=0; one_provider "${all[@]}" "$integer/int-00.o" || code=$?
test "$code" = 92  # two weak copies must not silently pick a winner
one_provider "${all[@]}"
sym=_RNvNtNtCs2aF6zGDbjex_17compiler_builtins3int19specialized_div_rem19u128_by_u64_div_remB5_
objdump -dr --disassemble="$sym" "$integer/int-07.o" >hardware-divide.dis
test "$(grep -Ec '[[:space:]]divq?[[:space:]]' hardware-divide.dis)" -eq 1
grep -F "<$sym>:" hardware-divide.dis
cc_probe() {
    cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
        -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$@"
}
link() { "$ld" -flavor gnu --no-demangle --error-limit=0 -static --no-undefined --gc-sections -e _start "$@"; }
audit_exec() {
    test -z "$(nm -u "$1")"
    if readelf -lW "$1" | grep -Eq 'INTERP|DYNAMIC'; then exit 32; fi
    if objdump -d "$1" | grep -Eiq '%(xmm|ymm|zmm|mm|k)[0-9]+|%st([[:space:],(]|$)'; then exit 33; fi
}
cc_probe "$src/probe-u128.c" -o int.o
cc_probe -DWRONG_QUOTIENT "$src/probe-u128.c" -o int-wrong.o
as --64 "$src/start-u128.S" -o int-start.o
link int.o int-start.o "${ints[@]}" -Map=int-forge.map -o int-forge
link int.o int-start.o "$ref" -Map=int-llvm.map -o int-llvm
link int-wrong.o int-start.o "${ints[@]}" -o int-wrong
for f in int-forge int-llvm; do audit_exec "$f"; timeout 15s "./$f"; done
rc=0; timeout 15s ./int-wrong || rc=$?
test "$rc" -eq 47
if grep -F "$ref" int-forge.map; then exit 34; fi
grep -F '/int-00.o:(.text.__udivti3)' int-forge.map >/dev/null
grep -F '/int-14.o:(.text.__umodti3)' int-forge.map >/dev/null
echo '60,767 u128 quotient and remainder cases matched on each link'
cc_probe "$src/probe.c" -o probe.o
cc_probe -DWRONG_ZERO_SIGN "$src/probe.c" -o wrong-zero.o
as --64 "$src/start.S" -o start.o
as --64 --defsym SWAP_LIMBS=1 "$src/start.S" -o swapped.o
if link probe.o start.o "${fmod[@]}" "${div[@]}" "$p"/fmod-mul/fmod-mul-witness/mul-12.o "$p"/mul/forge-quad-mul-probe.o -o missing >missing.log 2>&1; then exit 35; fi
grep -F 'undefined symbol: __udivti3' missing.log
grep -F 'undefined symbol: __umodti3' missing.log
test ! -e missing
link probe.o start.o "${all[@]}" -Map=fmod-forge.map -o fmod-forge
link probe.o start.o "$ref" -Map=fmod-llvm.map -o fmod-llvm
link wrong-zero.o start.o "${all[@]}" -o wrong-zero
link probe.o swapped.o "${all[@]}" -o swapped
if grep -F "$ref" fmod-forge.map; then exit 36; fi
grep -F '/fmod-03.o:(.text.fmodf128)' fmod-forge.map >/dev/null
grep -F '/fmod-05.o:(.text._RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic4fmod4fmodC4f128EBa_)' fmod-forge.map >/dev/null
for f in fmod-forge fmod-llvm; do audit_exec "$f"; timeout 15s "./$f" >"$f.receipt"; done
for f in wrong-zero swapped; do
    rc=0; timeout 15s "./$f" >"$f.receipt" || rc=$?
    test "$rc" -eq 33
    test ! -s "$f.receipt"
done
cmp fmod-forge.receipt fmod-llvm.receipt
printf '%s  %s\n' \
    ab46d66fe170c0b53fa9016bf69c49aa5775a4d3fe57a1fdff88e60c7cce6803 fmod-forge.receipt \
    dd887160f5a207d933ea4341388eb4d11890042c88b8d55fbc6751a248181d42 fmod-forge | sha256sum -c -
echo '82,556 binary128 remainders matched on both links; raw receipts agree'
