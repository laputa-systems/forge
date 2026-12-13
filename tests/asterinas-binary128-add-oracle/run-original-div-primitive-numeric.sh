#!/usr/bin/env bash
# Prove the real .12 primitive's call to the closed Forge-only Div cohort.
set -euo pipefail
input=${1:?absolute primitive-objects witness directory}
vectors=${2:?absolute pinned vectors file}
lld=${RUST_LLD:?absolute pinned rust-lld}
case "$input:$vectors:$lld" in /*:/*:/*) ;; *) exit 92;; esac
src=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
printf '%s  %s\n' 60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
link=("$lld" -flavor gnu)
if [[ -n ${MUSL_LOADER:-} ]]; then
  link=("$MUSL_LOADER" --library-path "${MUSL_LIBDIR:?}" "${link[@]}")
fi
w=$(mktemp -d)
trap 'rm -rf -- "$w"' EXIT
shopt -s failglob
items=("$input"/div-*.o)
ids=(00 01 02 03 05 06 07 08 09 11 12 14)
[[ ${#items[@]} -eq ${#ids[@]} ]]
for i in "${!ids[@]}"; do
    [[ ${items[$i]} == "$input/div-${ids[$i]}.o" && ! -L ${items[$i]} ]]
done
prim=_RNvXs3T_NtNtCs0A0OkH3uqB4_4core3ops5arithC4f128NtB6_3Div3divCs2aF6zGDbjex_17compiler_builtins
test "$(nm -g --defined-only "$input/primitive-12.o" | awk '{print $NF}')" = "$prim"
test "$(nm -u "$input/primitive-12.o" | awk '{print $NF}')" = __divtf3
"${link[@]}" -r -o "$w/original.o" "${items[@]}"
test -z "$(nm -u "$w/original.o")"
objcopy --redefine-sym __divtf3=forge_binary128_div_provider "$w/original.o" "$w/provider.o"
objcopy --redefine-sym "__divtf3=forge_binary128_div_provider" --redefine-sym "$prim=__divtf3" "$input/primitive-12.o" "$w/primitive.o"
test "$(nm -u "$w/primitive.o" | awk '{print $NF}')" = forge_binary128_div_provider
"${link[@]}" -r -o "$w/combined.o" "$w/primitive.o" "$w/provider.o"
test -z "$(nm -u "$w/combined.o")"
objcopy --keep-global-symbol=__divtf3 "$w/combined.o" "$w/test.o"
test "$(nm -g --defined-only "$w/test.o" | awk '{print $NF}')" = __divtf3
objdump -dr --disassemble=__divtf3 "$w/test.o" > "$w/leaf.dump"
grep -F 'R_X86_64_PLT32' "$w/leaf.dump" | grep -F 'forge_binary128_div_provider'
bash "$src/run-div-reference.sh" "$vectors" "$w/test.o"
