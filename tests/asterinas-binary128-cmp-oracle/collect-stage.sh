#!/usr/bin/env bash
# Report the actual typed compare closure and Forge CGU ownership, never emit.
# Run inside the corresponding Alpine scratch with the capture's /work paths.
set -euo pipefail
capt=${1:?pass the exact OSDK capture directory}
out=${2:?pass a fresh absolute scratch output directory}
plugin=${3:?pass the absolute reviewed 71a4c151-code diagnostic backend}
[[ $capt == /* && $out == /* && $plugin == /* && -f $plugin && ! -e $out ]]
printf '%s  %s\n' f82ba3bb581ffe564611a725b477587365e6c5447684003c6628ae5d49029a0c "$capt/argv.nul" | sha256sum -c -
IFS= read -r cwd < "$capt/cwd"
[[ $cwd == /work/tc09/lib/rustlib/src/rust/library/compiler-builtins/compiler-builtins ]]
mapfile -d '' argv < "$capt/argv.nul"
[[ ${argv[0]} == /work/tc09/bin/rustc ]]
test "$("${argv[0]}" -vV | sed -n 's/^commit-hash: //p')" = 5b7b37aefcb5b2fba3c2392bc9065b9e4602d494
printf '%s  %s\n' 8fa772ccf69a68300088d5fedd999227791342ea30e730b0ee46868b3acedfa9 "$plugin" | sha256sum -c -
printf '%s  %s\n' abdfdd19f5d73f1915dfd33744434169fd6263bcd55db764b18f22127c5b051c "$capt/env.nul" | sha256sum -c -
printf '%s  %s\n' 5d8ced8633f111b9487bf670447975deca9ff1bbbac6f7aefdd864f30d883c0b "$cwd/src/float/cmp.rs" | sha256sum -c -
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
    FORGE_AUDIT_PINNED_QUAD_CMP_INSTANCE=1 \
    "${argv[@]}" "-Zcodegen-backend=$plugin" -Zprint-mono-items=yes > "$out/stdout" 2> "$out/stderr" || status=$?
test "$status" = 1
grep -F 'quad cmp closure inventory only; no artifact emitted' "$out/stderr"
test -z "$(find "$out" -mindepth 1 -maxdepth 1 ! -name stderr ! -name stdout -print)"
printf '%s  %s\n' 8fa772ccf69a68300088d5fedd999227791342ea30e730b0ee46868b3acedfa9 "$plugin" | sha256sum -c -
