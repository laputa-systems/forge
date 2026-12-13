#!/usr/bin/env bash
# Replays the captured Nov 9 OSDK invocation, not a replacement Rust source.
# Run inside the corresponding Alpine scratch with the capture's /work paths.
set -euo pipefail
capt=${1:?pass the exact OSDK capture directory}
out=${2:?pass a fresh absolute scratch output directory}
plugin=${3:?pass the absolute newly built Forge backend}
mode=${4:-add}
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
    i128-div|i128-div-quartet) flag=FORGE_EXPERIMENTAL_X86_NONE_I128_DIV_OBJECT=1
         receipt='i128 div closure emitted an isolated scratch object; no archive or guest link'
         object=forge-i128-div-probe.o ;;
    i128-div-conflict) flag=FORGE_EXPERIMENTAL_X86_NONE_I128_DIV_OBJECT=1
         receipt='select isolated i128 division without another wire mode'
         object= ;;
    i128-div-inventory) flag=FORGE_AUDIT_PINNED_I128_DIV_CLOSURE=1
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
    *) exit 98 ;;
esac
extra=()
case "$mode" in
    sub-refused) extra=(FORGE_EXPERIMENTAL_X86_NONE_QUAD_ADD_OBJECT=1) ;;
    i128-div|i128-div-quartet) extra=(CC_x86_64_unknown_none_elf=/usr/bin/gcc CC_x86_64_unknown_none=/usr/bin/gcc) ;;
    i128-div-conflict|wide-shift-refused|div-refused|div-object-refused) extra=(FORGE_EXPERIMENTAL_X86_NONE_QUAD_TRANSPORT=1) ;;
esac
[[ $capt == /* && $out == /* && $plugin == /* && -f $plugin && ! -e $out ]]
if [[ $mode == i128-div-quartet ]]; then
    extra+=(FORGE_EXPERIMENTAL_X86_NONE_I128_DIV_QUARTET=1)
fi
if [[ $mode == i128-div || $mode == i128-div-quartet ]]; then
    sha256sum -c <<'SHA'
d44e2fec81dd67b0be9608ea49eb995dd182f906b53025c3ecb1dbc036e33e8a  /usr/bin/gcc
de886b8a70a35803ec72072d716461d14bbb526fc7bc8184f8e463da524bb057  /usr/bin/as
SHA
fi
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
    FORGE_AUDIT_PINNED_QUAD_ADD_INSTANCE=1 "$flag" "${extra[@]}" \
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
