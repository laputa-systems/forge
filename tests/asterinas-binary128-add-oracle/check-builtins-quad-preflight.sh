#!/usr/bin/env bash
# Exercise the real staging front door. All four cases must produce no CGU.
set -euo pipefail
capt=${1:?pass exact OSDK capture directory}
root=${2:?pass trusted private scratch root}
checker=${3:?pass the build-time-pinned native checker inside the root}
bad=${4:?pass a different private checker file inside the root}
plugin=${5:?pass the absolute newly built Forge backend}
[[ $capt == /* && $root == /* && $checker == "$root"/* && $bad == "$root"/* && $plugin == /* ]]
printf '%s  %s\n' f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$capt/argv.nul" | sha256sum -c -
IFS= read -r cwd < "$capt/cwd"
[[ $cwd == /work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins ]]
mapfile -d '' captured < "$capt/argv.nul"
[[ ${captured[0]} == /work/tc09/bin/rustc ]]
test "$("${captured[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
cd "$cwd"
for mode in exact wrong-checker no-staging incompatible; do
    out=$(mktemp -d "$root/quad-preflight-$mode.XXXXXX")
    argv=("${captured[@]}")
    prev=
    count_dir=0 count_emit=0
    for i in "${!argv[@]}"; do
        arg=${argv[$i]}
        case "$prev:$arg" in
            --out-dir:*) argv[$i]=$out; ((++count_dir));;
            *:--emit=*) argv[$i]=--emit=link; ((++count_emit));;
            *:-Zcodegen-backend=*|*:-Cincremental=*|*:-Clto=*|*:--out-dir=*) exit 98;;
        esac
        prev=$arg
    done
    (( count_dir == 1 && count_emit == 1 ))
    stage=(FORGE_SCRATCH_X86_NONE_BUILTINS=1)
    check=$checker
    case $mode in
        exact) expected='37 audited add instances (37 present in CGUs), 223 outside functions with typed f128 ABI or storage; no whole-crate wire admission and no output';;
        wrong-checker) expected='wrong trusted scratch checker fingerprint'; check=$bad;;
        no-staging) expected='quad-add whole-crate preflight requires explicit builtins staging'; stage=();;
        incompatible) expected='Forge builtins scratch mode requires direct Nov 9'; stage+=(FORGE_AUDIT_PINNED_QUAD_ADD_INSTANCE=1);;
    esac
    status=0
    env -i PATH=/work/tc09/bin:/usr/bin:/bin LD_LIBRARY_PATH=/work/tc09/lib \
        FORGE_EXPERIMENTAL_X86_NONE=1 FORGE_NO_LLVM_FALLBACK=1 \
        FORGE_TRY_PINNED_QUAD_ADD_BUILTINS=1 FORGE_ALLOW_PINNED_NOV09_PROBESTACK=1 \
        FORGE_BUILTINS_SCRATCH_ROOT="$root" FORGE_BUILTINS_CHECKER="$check" "${stage[@]}" \
        "${argv[@]}" "-Zcodegen-backend=$plugin" -Clto=off >"$out/stdout" 2>"$out/stderr" || status=$?
    test "$status" = 1
    grep -F "$expected" "$out/stderr" | head -1
    test "$(find "$out" -mindepth 1 -maxdepth 1 | wc -l)" -eq 2
    printf 'Expected refusal at %s: no CGU, archive, metadata or auxiliary output\n' "$out"
done
