#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# Until the original u128 helper closure is qualified, require the exact
# fail-closed link gap. Do not publish a partially linked fmod.
set -euo pipefail
export LC_ALL=C
[[ $# == 5 ]] || { echo 'usage: audit-native-stage.sh FULL_OBJECTS SHARED_OBJECTS PROVIDER_ROOT RUST_LLD NEW_OUT' >&2; exit 2; }
full=$(realpath "$1"); stage=$(realpath "$2"); providers=$(realpath "$3")
ld=$(realpath "$4"); mkdir "$5"; work=$(realpath "$5")
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
shared=$src/../../crates/rustc_codegen_forge/src/quad_fmod_shared_div.txt
div=$providers/primitive-objects/div-numeric-witness
mul=$providers/fmod-mul/fmod-mul-witness/mul-12.o
native_mul=$providers/mul/forge-quad-mul-probe.o
printf '%s  %s\n' \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$ld" \
    651be79125d83ccefbcb9da51136b84c369912cf15255b29d5ebe3917cfed5c2 "$mul" \
    2f36ff4f7fa265c86244dea13fc0ada63f35a965aa0e73a20036fa81b92e70b3 "$native_mul" | sha256sum -c -
cd "$work"
count=0
while IFS=$'\t' read -r group symbol; do
    a=$full/fmod-$group.o
    b=$div/div-$group.o
    for n in a b; do
        objcopy --dump-section ".text.$symbol=$n.text" "${!n}" "$n.tmp.o"
        test -s "$n.text"
        objdump -r -j ".text.$symbol" "${!n}" | awk '$1 ~ /^[0-9a-f]+$/ && $2 ~ /^R_/ {print}' >"$n.reloc"
    done
    cmp a.text b.text
    cmp a.reloc b.reloc
    if nm -g --defined-only "$stage/fmod-$group.o" | awk '{print $NF}' | grep -Fx "$symbol"; then exit 21; fi
    ((++count))
done <"$shared"
test "$count" -eq 26
cc -c -O2 -ffreestanding -fno-stack-protector -fno-pie -fno-asynchronous-unwind-tables \
    -mno-red-zone -mno-sse -mno-sse2 -mno-mmx -msoft-float "$src/probe.c" -o probe.o
as --64 "$src/start.S" -o start.o
link() {
    "$ld" -flavor gnu --no-demangle --error-limit=0 -static --no-undefined \
        --gc-sections -e _start probe.o start.o "$@"
}
providers=("$div"/div-??.o "$div"/primitive-12.o "$mul" "$native_mul")
if link "$full"/fmod-??.o "${providers[@]}" -o duplicate >duplicate.log 2>&1; then exit 22; fi
awk '/error: duplicate symbol:/ {print $NF}' duplicate.log | sort -u >duplicate.symbols
cut -f2 "$shared" | sort -u | cmp - duplicate.symbols
if link "$stage"/fmod-??.o "${providers[@]}" -Map=fmod.map -o fmod >fmod.log 2>&1; then exit 23; fi
grep '^rust-lld: error:' fmod.log | sort >fmod.errors
printf '%s\n' 'rust-lld: error: undefined symbol: __udivti3' 'rust-lld: error: undefined symbol: __umodti3' | cmp - fmod.errors
cat fmod.errors
test ! -e fmod
