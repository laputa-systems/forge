#!/usr/bin/env bash
# SPDX-License-Identifier: MIT OR Apache-2.0
set -euo pipefail
export LC_ALL=C
[[ $# == 5 ]] || { echo 'usage: run-original-rint.sh RINT_OBJECTS PROVIDER_ROOT LLVM_REFERENCE RUST_LLD NEW_OUTPUT' >&2; exit 2; }
stage=$(realpath "$1"); providers=$(realpath "$2")
a=$(realpath "$3"); lld=$(realpath "$4")
mkdir "$5"; work=$(realpath "$5")
source_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
printf '%s  %s\n' \
    dd3f2fa73cf382923301557c56e99463bb577f2e46726e0596bd1608e30e4c9a "$a" \
    60af7aeccb86fd2592997a17197ffd2d3f5e121a9d7953459d6825d0f70667e9 "$lld" | sha256sum -c -
echo "$work"
stage_objects=("$stage"/rounding-witness/rint-*.o)
div_objects=("$providers"/primitive-objects/div-numeric-witness/*.o)
arith_objects=("$providers"/rint-arith-objects/rint-arithmetic-witness/*.o)
eq="$providers/rint-eq-object/eq-03.o"
addsub="$providers/addsub/forge-quad-sub-probe.o"
cmp="$providers/cmp/forge-quad-cmp-probe.o"
[[ ${#stage_objects[@]} == 8 && ${#div_objects[@]} == 13 && ${#arith_objects[@]} == 2 ]]
# .14 has one exact u128 shift shared with the already qualified Div CGU.
# Prove its machine code is identical, then use just the Div owner.
shr=_RNvXsfr_NtNtCs0A0OkH3uqB4_4core3ops3bitoINtB6_3ShrmE3shrCs2aF6zGDbjex_17compiler_builtins
shr_obj="$stage/rounding-witness/rint-14.o"
div14="$providers/primitive-objects/div-numeric-witness/div-14.o"
test "$(nm -g --defined-only "$shr_obj" | awk '{print $NF}')" = "$shr"
for pair in "$shr_obj:rounding" "$div14:division"; do
    o=${pair%:*}; tag=${pair#*:}
    objcopy --dump-section ".text.$shr=$work/$tag.shr" "$o" "$work/$tag.copy"
    test -s "$work/$tag.shr"
    if readelf -rW "$o" | grep -F "'.rela.text.$shr'"; then exit 10; fi
done
cmp "$work/rounding.shr" "$work/division.shr"
printf '%s  %s\n' \
    09a88d3c7c8387fd42e3e6dea8e59e2476177cf0c734cd886f744431735c1dc5 "$shr_obj" \
    c9156f26a491e9e15f029a406ca962465b6b5a87a2c4441d41ff2ea9730b7873 "$work/rounding.shr" | sha256sum -c -
keep=()
for o in "${stage_objects[@]}"; do [[ $o == "$shr_obj" ]] || keep+=("$o"); done
objs=("${keep[@]}" "${div_objects[@]}" "${arith_objects[@]}" "$eq" "$addsub" "$cmp")
for obj in "${objs[@]}"; do
    printf '%s  %s\n' "$(sha256sum "$obj" | cut -d' ' -f1)" "${obj##*/}"
done >"$work/inputs.sha256"
printf '%s  %s\n' 6c9ccac00ea61c3ef4d6ed0f1bb9fe43166ee9a1866908916fc852af858bc889 "$work/inputs.sha256" | sha256sum -c -
for obj in "${objs[@]}"; do
    readelf -h "$obj" | grep -Fq 'REL (Relocatable file)'
    if readelf -SW "$obj" | grep -Ei '[[:space:]](\.llvmbc|\.llvmcmd|\.llvm\.lto|\.gnu\.lto[^[:space:]]*|\.llvm_bc)[[:space:]]'; then exit 1; fi
done
"$lld" -flavor gnu -r -Map="$work/native.map" -o "$work/forge-rounding.o" "${objs[@]}"
status=_RINvNtNtNtNtCs2aF6zGDbjex_17compiler_builtins4math9libm_math7generic4rint11rint_statusC4f128EBa_
grep -F "/rint-07.o:(.text.$status)" "$work/native.map"
grep -F '/rint-06.o:(.text.roundevenf128)' "$work/native.map"
grep -F '/rint-13.o:(.text.rintf128)' "$work/native.map"
grep -F '/rint-07.o:(.text._RNCINv' "$work/native.map"
grep -F '/rint-13.o:(.text._RNvMN' "$work/native.map" | grep -F 'FpResultC4f128E3new'
test -z "$(nm -u "$work/forge-rounding.o")"
if "$lld" -flavor gnu -r --no-demangle -o "$work/duplicate.o" "${objs[@]}" "$shr_obj" >"$work/duplicate.log" 2>&1; then
    exit 11
fi
grep -F "duplicate symbol: $shr" "$work/duplicate.log"
for omit in "$eq" "$addsub" "$cmp" "$providers/primitive-objects/div-numeric-witness/primitive-12.o"; do
    missing=()
    for o in "${objs[@]}"; do [[ $o == "$omit" ]] || missing+=("$o"); done
    "$lld" -flavor gnu -r -o "$work/missing.o" "${missing[@]}"
    case "$omit" in
        "$eq") missing_symbol=PartialEq2eq ;;
        "$addsub") missing_symbol=__subtf3 ;;
        "$cmp") missing_symbol=__eqtf2 ;;
        *) missing_symbol=3Div3div ;;
    esac
    nm -u "$work/missing.o" | grep -F "$missing_symbol"
done
printf '%s  %s\n' 71abb5bfa291225f84f0e6ee85c440b1b048f7cc1c3d0be378cc905de1a299a3 "$work/forge-rounding.o" | sha256sum -c -
FORGE_OBJECT="$work/forge-rounding.o" FORGE_OBJECT_SHA256=71abb5bfa291225f84f0e6ee85c440b1b048f7cc1c3d0be378cc905de1a299a3 FORGE_TRUNC_STATUS="$status" \
  sh "$source_dir/../asterinas-binary128-trunc/run.sh" "$a" "$lld" "$work/forge" rint
sh "$source_dir/../asterinas-binary128-trunc/run.sh" "$a" "$lld" "$work/llvm" rint
