#!/usr/bin/env bash
# Replays the captured Nov 9 OSDK invocation, not a replacement Rust source.
# Run inside the corresponding Alpine scratch with the capture's /work paths.
set -euo pipefail
capt=${1:?pass the exact OSDK capture directory}
out=${2:?pass a fresh absolute scratch output directory}
plugin=${3:?pass the absolute newly built Forge backend}
mode=${4:-add}
scope=FORGE_AUDIT_PINNED_QUAD_ADD_INSTANCE=1
case "$mode" in
    add) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT=1
         receipt='quad add closure emitted an isolated scratch object; no archive or guest link'
         object=forge-quad-add-probe.o ;;
    sub) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_SUB_OBJECT=1
         receipt='quad sub closure emitted an isolated two-root scratch object; no archive or guest link'
         object=forge-quad-sub-probe.o ;;
    sub-inventory) flag=FORGE_AUDIT_PINNED_QUAD_SUB_CLOSURE=1
         receipt='quad add closure inventory only; no artifact emitted'
         object= ;;
    wide-shift) flag=FORGE_EXPERIMENTAL_X86_NONE_WIDE_SHIFT_OBJECT=1
         receipt='wide shift emitted an isolated integer-only scratch object; no archive or guest link'
         object=forge-wide-shift-probe.o ;;
    wide-shift-refused) flag=FORGE_EXPERIMENTAL_X86_NONE_WIDE_SHIFT_OBJECT=1
         receipt='wide shift requires standalone integer-only mode'
         object= ;;
    div) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_DIV_OBJECT=1
         receipt='quad div closure emitted an isolated scratch object; no archive or guest link'
         object=forge-quad-div-probe.o ;;
    div-object-refused) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_DIV_OBJECT=1
         receipt='select the isolated division mode without another wire mode'
         object= ;;
    powi) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_POWI_OBJECT=1
          receipt='quad powi closure emitted an isolated scratch object; no archive or guest link'
          object=forge-quad-powi-probe.o ;;
    powi-refused) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_POWI_OBJECT=1
          receipt='select the isolated power mode without another wire mode'
          object= ;;
    powi-inventory) flag=FORGE_AUDIT_PINNED_QUAD_POWI_CLOSURE=1
         receipt='quad add closure inventory only; no artifact emitted'
         object= ;;
    div-inventory) flag=FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE=1
         receipt='quad add closure inventory only; no artifact emitted'
         object= ;;
    div-refused) flag=FORGE_AUDIT_PINNED_QUAD_DIV_CLOSURE=1
         receipt='select the isolated division mode without another wire mode'
         object= ;;
    sub-refused) flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_SUB_OBJECT=1
         receipt='select the isolated subtraction closure without another wire mode'
         object= ;;
    trunc-object) scope=FORGE_AUDIT_PINNED_QUAD_TRUNC_STATUS=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRUNC_STATUS_OBJECT=1
         receipt='quad trunc status emitted an isolated object; no archive or guest link'
         object=forge-quad-trunc-status-probe.o ;;
    trunc-inventory) scope=FORGE_AUDIT_PINNED_QUAD_TRUNC_STATUS=1
         flag=TRUNC_WITNESS=1
         receipt='quad trunc status inventory only; no artifact emitted'
         object= ;;
    ceil-object|floor-object|ceil-data-refused|floor-data-refused)
         op=${mode%%-*}
         scope=FORGE_AUDIT_PINNED_QUAD_${op^^}_STATUS=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_${op^^}_OBJECT=1
         if [[ $mode == *-object ]]; then
             receipt="quad $op status emitted an isolated object; no archive or guest link"
             object="forge-quad-$op-status-probe.o"
         else
             receipt='quad ceil/floor status data: data differs from exact reviewed ownership manifest'
             object=
         fi ;;
    ceil-inventory|floor-inventory)
         op=${mode%-inventory}
         scope=FORGE_AUDIT_PINNED_QUAD_${op^^}_STATUS=1
         flag=ROUND_STATUS_WITNESS=1
         receipt="quad $op status inventory only; no artifact emitted"
         object= ;;
    minmax-object) scope=FORGE_AUDIT_PINNED_QUAD_MINMAX=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_MINMAX_OBJECT=1
         receipt='quad min/max emitted an isolated object; no archive or guest link'
         object=forge-quad-minmax-probe.o ;;
    minmax-missing-scope) scope=MINMAX_WITNESS=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_MINMAX_OBJECT=1
         receipt='pinned scalar emission requires its exact root selector'
         object= ;;
    minmax-conflict) scope=FORGE_AUDIT_PINNED_QUAD_MINMAX=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_MINMAX_OBJECT=1
         receipt='quad inventory refuses LLVM fallback, builtins staging, or multiple root scopes'
         object= ;;
    minmax-inventory) scope=FORGE_AUDIT_PINNED_QUAD_MINMAX=1
         flag=MINMAX_WITNESS=1
         receipt='quad min/max inventory only; no artifact emitted'
         object= ;;
    sign-object) scope=FORGE_AUDIT_PINNED_QUAD_SIGN=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_SIGN_OBJECT=1
         receipt='quad sign emitted an isolated object; no archive or guest link'
         object=forge-quad-sign-probe.o ;;
    sign-missing-scope) scope=SIGN_WITNESS=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_SIGN_OBJECT=1
         receipt='pinned scalar emission requires its exact root selector'
         object= ;;
    sign-conflict) scope=FORGE_AUDIT_PINNED_QUAD_SIGN=1
         flag=FORGE_EXPERIMENTAL_X86_NONE_QUAD_SIGN_OBJECT=1
         receipt='quad inventory refuses LLVM fallback, builtins staging, or multiple root scopes'
         object= ;;
    sign-inventory) scope=FORGE_AUDIT_PINNED_QUAD_SIGN=1
         flag=SIGN_WITNESS=1
         receipt='quad sign inventory only; no artifact emitted'
         object= ;;
    *) exit 98 ;;
esac
extra=()
case "$mode" in
    sign-conflict) extra=(FORGE_AUDIT_PINNED_QUAD_CMP_INSTANCE=1) ;;
    minmax-conflict) extra=(FORGE_AUDIT_PINNED_QUAD_CMP_INSTANCE=1) ;;
    sub-refused) extra=(FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT=1) ;;
    wide-shift-refused|div-refused|div-object-refused|powi-refused) extra=(FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=1) ;;
esac
[[ $capt == /* && $out == /* && $plugin == /* && -f $plugin && ! -e $out ]]
printf '%s  %s\n' f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$capt/argv.nul" | sha256sum -c -
IFS= read -r cwd < "$capt/cwd"
[[ $cwd == /work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins ]]
mapfile -d '' argv < "$capt/argv.nul"
[[ ${argv[0]} == /work/tc09/bin/rustc ]]
test "$("${argv[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
mkdir -m 700 "$out"
previous=
emits=0 dirs=0
for i in "${!argv[@]}"; do
    arg=${argv[$i]}
    case "$previous:$arg" in
        --out-dir:*) argv[$i]=$out; ((++dirs));;
        *:--emit=*) argv[$i]=--emit=link=$out/must-not-exist.rlib; ((++emits));;
        *:-Zcodegen-backend=*|*:-Cincremental=*|*:-Clto=*|*:--out-dir=*) exit 98;;
    esac
    previous=$arg
done
(( emits == 1 && dirs == 1 ))
cd "$cwd"
status=0
env -i PATH=/work/tc09/bin:/usr/bin:/bin \
    LD_LIBRARY_PATH=/work/tc09/lib \
    FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 \
    "$scope" "$flag" "${extra[@]}" \
    "${argv[@]}" "-Zcodegen-backend=$plugin" > "$out/stdout" 2> "$out/stderr" || status=$?
test "$status" = 1
grep -F "$receipt" "$out/stderr"
if [[ -n $object ]]; then
    test -f "$out/$object"
    test "$(find "$out" -maxdepth 1 -type f | wc -l)" -eq 3
    sha256sum "$plugin" "$out/$object"
else
    test "$(find "$out" -maxdepth 1 -type f | wc -l)" -eq 2
fi
if [[ $mode == div-inventory ]]; then
    test "$(awk -F '\t' '$1=="QAC_ROW" {n[$2]++} END{print n["N"],n["E"],n["I"],n["X"]}' "$out/stderr")" = '104 221 2 14'
fi
if [[ $mode == trunc-inventory ]]; then
    test "$(awk -F '\t' '$1=="QTS_ROW" {n[$2]++} $1=="QTS_DATA" {d++} END{print n["N"],n["E"],d}' "$out/stderr")" = '21 22 16'
    grep -xF $'QTS_LAYOUT\t1822944698280730987:12325587896976349799:Discriminant(0):[f128]\t32\t16\tval@0/f128\tstatus@16/1' "$out/stderr"
fi

case "$mode" in
    ceil-inventory) expected='27 34 31'; hash=683524138755185802 ;;
    floor-inventory) expected='25 33 26'; hash=5241780792256337040 ;;
esac
if [[ $mode == ceil-inventory || $mode == floor-inventory ]]; then
    test "$(awk -F '\t' '$1=="QTS_ROW" {n[$2]++} $1=="QTS_DATA" {d++} END{print n["N"],n["E"],d}' "$out/stderr")" = "$expected"
    grep -xF $'QTS_LAYOUT\t1822944698280730987:'"$hash"$':Discriminant(0):[f128]\t32\t16\tval@0/f128\tstatus@16/1' "$out/stderr"
fi
